//! Synced lyrics: LRCLIB first, then the catalogue's own timing.
use crate::{innertube::Client, model::Track, titles};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Line { pub at: u64, pub text: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Lyrics { pub synced: bool, pub lines: Vec<Line>, pub source: String }

/// Chinese lyrics in the writing the reader uses. Many songs from Taiwan only have simplified lyrics and the other way round.
/// Text that is already in that writing, or in another language, stays untouched.
pub fn written(lines: &mut [Line], language: &str) {
    use ferrous_opencc::{config::BuiltinConfig as C, OpenCC};
    let trad = match language { "zh-TW" | "zh-HK" => true, "zh-CN" => false, _ => return }; let all = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
    if !all.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) || all.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) && c != '・') { return; }
    let turn = |c: C| OpenCC::from_config(c).ok().map(|o| o.convert(&all)); let (Some(t), Some(s)) = (turn(match language { "zh-HK" => C::S2hk, _ => C::S2tw }), turn(C::T2s)) else { return };
    let moved = |o: &str| o.chars().zip(all.chars()).filter(|(a, b)| a != b).count(); let (up, down) = (moved(&t), moved(&s));
    // In songs hair, tears and glasses run dry far more often than work gets done.
    let t = t.replace("幹了", "乾了").replace("乾了什", "幹了什").replace("乾了啥", "幹了啥");
    // A few characters are the same in both, so the greater number tells what the text is written in.
    let out = if trad && up > down { t } else if !trad && down > 0 { s } else { return };
    // The official 臺 is not how songs are written.
    let out: String = if out.chars().count() == all.chars().count() { out.chars().zip(all.chars()).map(|(a, b)| if b == '台' { b } else { a }).collect() } else { out };
    if out.lines().count() == all.lines().count() { for (l, n) in lines.iter_mut().zip(out.split('\n')) { l.text = n.into(); } }
}

pub fn parse_lrc(s: &str) -> Vec<Line> {
    let mut out = vec![];
    for l in s.lines() {
        let (mut rest, mut at) = (l.trim(), vec![]);
        while let Some(end) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
            let tag = &rest[1..=end];
            let Some((m, sec)) = tag.split_once(':') else { break };
            let (Ok(m), Ok(sec)) = (m.parse::<u64>(), sec.parse::<f64>()) else { break };
            at.push(m * 60000 + (sec * 1000.0) as u64); rest = &rest[end + 2..];
        }
        for a in at { out.push(Line { at: a, text: rest.trim().into() }); }
    }
    out.sort_by_key(|l| l.at);
    out
}

fn lrclib(agent: &ureq::Agent, artist: &str, title: &str, dur: u32) -> Option<Lyrics> {
    let v: Value = agent.get("https://lrclib.net/api/search").query("track_name", title).query("artist_name", artist)
        .set("User-Agent", "Euterpe/0.2").call().ok()?.into_json().ok()?;
    let best = v.as_array()?.iter().filter_map(|x| {
        let gap = (x["duration"].as_f64()? - dur as f64).abs();
        // Timing from a different edit would drift, so require a close length.
        if dur > 0 && gap > 4.0 { return None; }
        let s = titles::similar(title, x["trackName"].as_str()?);
        if s < 0.5 { return None; }
        let synced = x["syncedLyrics"].as_str().is_some_and(|s| !s.is_empty());
        Some((s + synced as u8 as f32 - gap as f32 * 0.05, x))
    }).max_by(|a, b| a.0.total_cmp(&b.0))?.1;
    if let Some(s) = best["syncedLyrics"].as_str() {
        let lines = parse_lrc(s);
        if !lines.is_empty() { return Some(Lyrics { synced: true, lines, source: "LRCLIB".into() }); }
    }
    let p = best["plainLyrics"].as_str()?;
    Some(Lyrics { synced: false, lines: p.lines().map(|t| Line { at: 0, text: t.into() }).collect(), source: "LRCLIB".into() })
}

/// Timed lyrics written for other recordings of the same song: artist, seconds, lines.
pub fn others(agent: &ureq::Agent, name: &str) -> Vec<(String, f64, Lyrics)> {
    let Ok(r) = agent.get("https://lrclib.net/api/search").query("track_name", name).set("User-Agent", "Euterpe/0.2").call() else { return vec![] };
    let Ok(v) = r.into_json::<Value>() else { return vec![] }; let mut seen = std::collections::HashSet::new();
    v.as_array().into_iter().flatten().filter_map(|x| {
        if titles::similar(&titles::parse(x["trackName"].as_str()?).title, name) < 0.8 { return None; }
        let a = x["artistName"].as_str()?.to_string(); if !seen.insert(titles::norm(&a)) { return None; }
        let lines = parse_lrc(x["syncedLyrics"].as_str()?); if lines.len() < 6 { return None; }
        Some((a, x["duration"].as_f64()?, Lyrics { synced: true, lines, source: "LRCLIB".into() }))
    }).take(6).collect()
}

pub fn find(c: &Client, agent: &ureq::Agent, t: &Track) -> Result<Lyrics> {
    let p = titles::parse_in(&t.title, &t.artist);
    let artist = if p.artist.is_empty() || !t.video { t.artist.split('、').next().unwrap_or("").to_string() } else { p.artist };
    let a = lrclib(agent, &artist, &p.title, t.dur);
    if let Some(l) = &a { if l.synced { return Ok(l.clone()); } }
    if let Ok(l) = c.timed_lyrics(&t.id) {
        return Ok(Lyrics { synced: true, lines: l.into_iter().map(|(at, text)| Line { at, text }).collect(), source: "YouTube Music".into() });
    }
    a.ok_or_else(|| anyhow::anyhow!("none"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn writing() {
        use super::*;
        let w = |t: &str, l: &str| { let mut v: Vec<Line> = t.split('/').map(|x| Line { at: 0, text: x.into() }).collect(); written(&mut v, l); v.into_iter().map(|x| x.text).collect::<Vec<_>>().join("/") };
        assert_eq!(w("头发干了/在后面里头/台北没有你", "zh-TW"), "頭髮乾了/在後面裡頭/台北沒有你"); assert_eq!(w("皇后和公里/這裡沒有誰", "zh-TW"), "皇后和公里/這裡沒有誰");
        assert_eq!(w("這裡沒有誰//聽說", "zh-CN"), "这里没有谁//听说"); assert_eq!(w("君の声が聞こえる", "zh-TW"), "君の声が聞こえる"); assert_eq!(w("头发", "en"), "头发");
    }
    #[test]
    fn lrc() {
        let l = super::parse_lrc("[ar:x]\n[00:01.50]one\n[00:03.00][01:00.25] two \n");
        assert_eq!(l.iter().map(|l| (l.at, l.text.as_str())).collect::<Vec<_>>(), [(1500, "one"), (3000, "two"), (60250, "two")]);
    }
}
