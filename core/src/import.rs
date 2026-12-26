//! Bring in liked songs, playlists and listening history from exported files.
use crate::{db::Db, innertube::{Client, F_SONGS, F_VIDEOS}, model::Track, now_ms, titles};
use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::Value;
use parking_lot::Mutex;
use std::{collections::HashMap, sync::atomic::{AtomicUsize, Ordering}};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report { pub added: usize, pub plays: usize, pub lists: usize, pub missed: Vec<String>, /// Matches that may be another recording: what was asked for, and up to three candidates, the one taken first.
    /// What could be meant by a line, best first. The first one is in already, unless it was only a guess.
    pub unsure: Vec<(String, Vec<Track>, bool)>, /// The playlist a list file became.
    pub list: Option<(i64, String)>, /// Saved songs that an earlier import most likely took for others, each with what was meant if that is known.
    pub strays: Vec<(Track, Option<Track>)> }

const SURE: f32 = 0.74;
/// Below this a match is only offered. It comes in when the person picks it.
const GUESS: f32 = 0.57;
/// What the addresses in a text point to.
#[derive(Clone, Debug, PartialEq)]
pub enum Link { Song(String), List(String) }
/// YouTube addresses in a text, in order, each once. A song played from within a list counts as the song, unless the address is that of the list.
pub fn links(text: &str) -> Vec<Link> {
    let good = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'); let mut out = vec![];
    for w in text.split(|c: char| c.is_whitespace() || "<>\"'，、「」（）".contains(c)) {
        let Some(u) = w.split_once("://").map(|x| x.1) else { continue }; let (host, rest) = u.split_once('/').unwrap_or((u, "")); let host = host.to_lowercase(); let host = host.trim_start_matches("www.").trim_start_matches("m.");
        if !["youtube.com", "music.youtube.com", "youtu.be"].contains(&host) { continue; }
        let (path, query) = rest.split_once('?').unwrap_or((rest, "")); let query = query.split('#').next().unwrap_or(""); let path = path.split('#').next().unwrap_or(""); let arg = |k: &str| query.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).map(String::from);
        let id = if host == "youtu.be" { Some(path.to_string()) } else if path == "watch" { arg("v") } else { ["shorts/", "live/", "embed/"].iter().find_map(|p| path.strip_prefix(p)).map(String::from) }.filter(|i| i.len() == 11 && good(i));
        let l = match (id, arg("list")) { (Some(i), _) => Link::Song(i), (None, Some(l)) if l.len() > 8 && good(&l) => Link::List(l), _ => match path.strip_prefix("browse/VL") { Some(l) if good(l) => Link::List(l.into()), _ => continue } }; if !out.contains(&l) { out.push(l); }
    }
    out
}
/// Best catalogue match for a free-form title.
pub fn resolve(c: &Client, raw: &str, artist: &str) -> Option<(Track, f32)> { find(c, raw, artist).into_iter().next() }
static LOOP: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| titles::pattern(r"(?i)單曲循環|单曲循环|\b\d+\s*(h|hr|hrs|hours?)\b|\d+\s*小時|\d+\s*小时|一小時|一小时|\bloop(ed)?\b"));
static ORIGIN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| titles::pattern(r"(?i)(?:原唱|翻自|original(?:ly)? by|cover of)\s*[:：/]?\s*([^)）\]】」』|｜]{1,40})"));
/// The singer a cover names as the original one.
fn origin(raw: &str) -> Option<String> { ORIGIN.captures(raw).map(|c| c[1].trim().to_string()).filter(|s| !titles::norm(s).is_empty()) }
/// How well an upload answers what was asked for. `rank` is its place in the service's own answer.
fn rate(raw: &str, artist: &str, title: &str, t: &Track, rank: usize) -> f32 {
    let q = titles::parse_in(&t.title, &t.artist); let whole = titles::similar(raw, &t.title); let name = titles::similar(title, &q.title).max(titles::similar(title, &t.title)); let len = |s: &str| titles::norm(s).len();
    // A whole upload title says more than the song's name alone.
    let rich = len(raw) > len(title) + 3; let who = [t.artist.as_str(), q.artist.as_str()].iter().map(|a| titles::similar(artist, a)).fold(0.0, f32::max);
    let mut s = if artist.is_empty() { name * 0.62 + 0.25 } else { name * 0.56 + who * 0.44 };
    // The catalogue may write a singer in another script. Then the name and the service's order have to do.
    if !artist.is_empty() && who < 0.4 && name > 0.85 && !t.video && rank < 2 && artist.is_ascii() != t.artist.is_ascii() { s = s.max(0.78 - rank as f32 * 0.1); }
    if rich { s = s.max(whole * if whole > 0.97 { 1.0 } else { 0.94 }); } else if !t.video { s += 0.03; }
    // A long title that names no singer and looks different as a whole only shares a word or two. Unless it names the singer after all, many songs have that name.
    if rich && artist.is_empty() && whole < 0.5 { let all = titles::norm(raw); let named = [t.artist.as_str(), q.artist.as_str()].iter().map(|a| titles::norm(a)).any(|a| a.len() > 1 && all.windows(a.len()).any(|w| *w == a[..])); s = s.min(if named { 0.7 } else { 0.55 }); }
    // The title says whom the song is from, and this is that singer's own recording: the person kept a cover.
    if who < 0.6 && origin(raw).is_some_and(|o| [t.artist.as_str(), q.artist.as_str()].iter().any(|a| titles::similar(&o, a) > 0.7)) { s -= 0.4; }
    // The song once is not the song for an hour.
    if (t.dur > 720 || LOOP.is_match(&t.title)) && !LOOP.is_match(raw) { s -= 0.35; }
    let extra = titles::kind(&t.title) & !titles::kind(raw); if extra & (titles::BACKING | titles::COVER | titles::ALTERED) != 0 { s -= 0.32; } else if extra & titles::WORDS != 0 { s -= 0.06; }
    // The same song sung in another language is another recording.
    match (titles::tongues(raw), titles::tongues(&t.title)) { (_, 0) => {} (0, _) => s -= 0.12, (a, b) if a & b == 0 => s -= 0.4, _ => {} } s.clamp(0.0, 1.0)
}
/// Candidates for a free-form title, best first.
pub fn find(c: &Client, raw: &str, artist: &str) -> Vec<(Track, f32)> { find_by(raw, artist, &|q, f| { c.turn_soon("search"); c.search_tracks(q, f) }).0 }
/// Also says whether a search went unanswered. What is left then may only be the second best.
fn find_by(raw: &str, artist: &str, search: &dyn Fn(&str, &str) -> Result<Vec<Track>>) -> (Vec<(Track, f32)>, bool) {
    let p = titles::parse(raw); let artist = if artist.is_empty() { p.artist.clone() } else { artist.to_string() }; let short = format!("{artist} {}", p.title); let rich = titles::norm(raw).len() > titles::norm(&p.title).len() + 3;
    let query: String = raw.chars().take(110).collect(); let (mut all, mut cut): (Vec<(Track, f32)>, bool) = (vec![], false);
    // An upload title is looked for as it stands first: covers and edits are often what the person actually liked. A plain name means the release.
    let ways = if rich { [(query.as_str(), F_VIDEOS), (short.as_str(), F_SONGS), (short.as_str(), F_VIDEOS)] } else { [(short.as_str(), F_SONGS), (short.as_str(), F_VIDEOS), (query.as_str(), F_SONGS)] };
    for (q, f) in ways {
        let l = search(q, f).unwrap_or_else(|_| { cut = true; vec![] });
        for (i, t) in l.into_iter().take(6).enumerate() { let s = rate(raw, &artist, &p.title, &t, i); match all.iter_mut().find(|x| x.0.id == t.id) { Some(x) => x.1 = x.1.max(s), None => all.push((t, s)) } }
        if all.iter().any(|b| b.1 >= 0.86) { cut = false; break; }
    }
    settle(&artist, &p.title, &mut all); (all, cut)
}
/// Best first. A singer who only might be the same one in another script stands behind a recording by the singer who was asked for.
fn settle(artist: &str, title: &str, all: &mut Vec<(Track, f32)>) {
    let by = |t: &Track| { let q = titles::parse_in(&t.title, &t.artist); let (a, b) = (titles::norm(artist), [titles::norm(&t.artist), titles::norm(&q.artist)]); let who = b.iter().any(|x| *x == a || (!a.is_empty() && x.starts_with(&a)) || titles::similar(&a.iter().collect::<String>(), &x.iter().collect::<String>()) > 0.7); (who, titles::similar(title, &q.title).max(titles::similar(title, &t.title)) > 0.85) };
    if !artist.is_empty() && all.iter().any(|x| x.1 >= 0.6 && by(&x.0) == (true, true)) { for x in all.iter_mut() { if x.1 < 0.86 && !by(&x.0).0 { x.1 = x.1.min(0.58); } } }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
}

/// Songs that are already known here need no search: the same name and singer, a long upload title only one song has, or a name that was looked up before.
struct Have<'a> { db: &'a Db, both: HashMap<(Vec<char>, Vec<char>), Track>, long: HashMap<Vec<char>, Option<Track>>, asked: Mutex<HashMap<String, String>> }
impl<'a> Have<'a> {
    fn new(db: &'a Db) -> Self {
        let (mut both, mut long): (HashMap<_, _>, HashMap<_, Option<Track>>) = Default::default();
        for t in db.all_tracks().unwrap_or_default() { let (n, a) = (titles::norm(&t.title), titles::norm(&t.artist)); if n.is_empty() { continue; } if n.len() >= 14 { long.entry(n.clone()).and_modify(|x| *x = None).or_insert_with(|| Some(t.clone())); } if !a.is_empty() { both.insert((n, a), t); } }
        Self { db, both, long, asked: Mutex::new(db.kv("asked").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()) }
    }
    fn name(t: &str, a: &str) -> String { format!("{}|{}", titles::norm(t).into_iter().collect::<String>(), titles::norm(a).into_iter().collect::<String>()) }
    fn get(&self, t: &str, a: &str) -> Option<Track> {
        let (n, b) = (titles::norm(t), titles::norm(a)); if b.is_empty() { if let Some(Some(x)) = self.long.get(&n) { return Some(x.clone()); } } else if let Some(x) = self.both.get(&(n, b)) { return Some(x.clone()); }
        let id = self.asked.lock().get(&Self::name(t, a)).cloned()?; self.db.get(std::slice::from_ref(&id)).ok()?.remove(&id)
    }
    fn note(&self, t: &str, a: &str, id: &str) { self.asked.lock().insert(Self::name(t, a), id.into()); }
    fn keep(&self) { let mut m = self.asked.lock(); if m.len() > 6000 { m.clear(); } if let Ok(s) = serde_json::to_string(&*m) { let _ = self.db.set_kv("asked", &s); } }
}
fn many(c: &Client, have: &Have, rows: Vec<(String, String)>, save: &(dyn Fn(usize, &Track) + Sync), tick: &(dyn Fn(usize, usize, Option<&Track>) + Sync)) -> Vec<(String, Vec<(Track, f32)>)> {
    let (next, done, total) = (AtomicUsize::new(0), AtomicUsize::new(0), rows.len()); tick(0, total, None);
    let mut out: Vec<(usize, String, Vec<(Track, f32)>)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..6).map(|_| s.spawn(|| {
            let mut v = vec![];
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed); let Some((t, a)) = rows.get(i) else { break v };
                let ask = || find_by(t, a, &|q, f| { c.turn_soon("search"); c.search_tracks(q, f) }); let (mut hit, mut cut) = match have.get(t, a) { Some(x) => (vec![(x, 1.0)], false), None => ask() };
                // A pause asked for by the service is neither a miss nor a reason to take the second best.
                while cut && c.rests("search").is_some() { tick(done.load(Ordering::Relaxed), total, None); std::thread::sleep(std::time::Duration::from_secs(2)); if c.rests("search").is_none() { (hit, cut) = ask(); } }
                hit.retain(|b| b.1 >= 0.5); hit.truncate(3); if let Some((x, s)) = hit.first().filter(|b| b.1 >= GUESS) { save(i, x); if *s >= SURE { have.note(t, a, &x.id); } }
                tick(done.fetch_add(1, Ordering::Relaxed) + 1, total, hit.first().filter(|b| b.1 >= GUESS).map(|x| &x.0));
                v.push((i, if a.is_empty() { t.clone() } else { format!("{t}　{a}") }, hit));
            }
        })).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    have.keep(); out.sort_by_key(|o| o.0);
    out.into_iter().map(|(_, t, r)| (t, r)).collect()
}

pub fn file(c: &Client, db: &Db, name: &str, text: &str, tick: &(dyn Fn(usize, usize, Option<&Track>) + Sync)) -> Result<Report> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim_start().starts_with('{') { db.restore(&serde_json::from_str(text).map_err(|_| anyhow::anyhow!("format"))?) } else if name.to_lowercase().ends_with(".json") || text.starts_with('[') { history(db, text) } else if let Some(l) = listing(name, text) { playlist(c, db, name, l, tick) } else { csv(c, db, text, tick) }
}

/// The songs of an M3U playlist or of a plain text with one song per line, as (title, singer).
fn listing(name: &str, text: &str) -> Option<Vec<(String, String)>> {
    let n = name.to_lowercase(); let m3u = n.ends_with(".m3u") || n.ends_with(".m3u8") || text.starts_with("#EXTM3U"); if !m3u && !(n.ends_with(".txt") && !text.lines().next().unwrap_or("").contains('\t')) { return None; }
    let split = |s: &str| -> (String, String) { let s = s.trim(); match s.split_once(" - ").or_else(|| s.split_once(" – ")) { Some((a, t)) => (t.trim().into(), a.trim().into()), None => (s.into(), String::new()) } };
    let (mut out, mut info) = (vec![], None::<(String, String)>);
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(x) = l.strip_prefix("#EXTINF:") { info = x.split_once(',').map(|x| split(x.1)).filter(|x| !x.0.is_empty()); continue; } if m3u && l.starts_with('#') { continue; }
        out.push(info.take().unwrap_or_else(|| { let f = if m3u { l.rsplit(['/', '\\']).next().unwrap_or(l) } else { l }; let f = if m3u { f.rsplit_once('.').map(|x| x.0).unwrap_or(f) } else { f }; let bare = f.trim_start_matches(|c: char| c.is_ascii_digit()); let f = if bare.len() < f.len() && bare.starts_with(['.', ' ', '-', '_', ')']) && bare.len() > 2 { bare.trim_start_matches(['.', ' ', '-', '_', ')']) } else { f }; split(f) }));
    }
    Some(out)
}
fn playlist(c: &Client, db: &Db, name: &str, l: Vec<(String, String)>, tick: &(dyn Fn(usize, usize, Option<&Track>) + Sync)) -> Result<Report> {
    if l.is_empty() { bail!("empty"); } let mut rep = Report::default(); let mut got = vec![];
    let back: Vec<(String, String)> = l.iter().map(|(t, a)| (a.clone(), t.clone())).collect(); let known = Have::new(db); let mut got1 = many(c, &known, l, &|_, _| {}, tick);
    // Some lists write the song first. What was not found that way round is looked for the other way.
    let weak = |h: &[(Track, f32)]| h.first().map_or(0.0, |b| b.1); let again: Vec<usize> = (0..got1.len()).filter(|&i| weak(&got1[i].1) < SURE && !back[i].0.is_empty()).collect();
    if !again.is_empty() { let two = many(c, &known, again.iter().map(|&i| back[i].clone()).collect(), &|_, _| {}, &|_, _, _| {}); for (&i, (_, h)) in again.iter().zip(two) { if weak(&h) > weak(&got1[i].1) { got1[i].1 = h; } } }
    for (raw, hit) in got1 { note(&mut rep, raw, &hit); if let Some((t, _)) = hit.into_iter().next().filter(|b| b.1 >= GUESS) { got.push(t); } }
    if !got.is_empty() { let title = name.rsplit_once('.').map(|x| x.0).unwrap_or(name).to_string(); let id = db.new_playlist(&title)?; db.add_to(id, &got)?; rep.lists = 1; rep.list = Some((id, title)); } Ok(rep)
}
fn note(rep: &mut Report, raw: String, hit: &[(Track, f32)]) { match hit.first() { None => rep.missed.push(raw), Some(b) => { let taken = b.1 >= GUESS; rep.added += taken as usize; if b.1 < SURE { rep.unsure.push((raw, hit.iter().map(|x| x.0.clone()).collect(), taken)); } } } }

fn csv(c: &Client, db: &Db, text: &str, tick: &(dyn Fn(usize, usize, Option<&Track>) + Sync)) -> Result<Report> {
    let head = text.lines().next().unwrap_or(""); let cut = [b'\t', b';', b','].into_iter().max_by_key(|d| (head.bytes().filter(|b| b == d).count(), *d == b',')).unwrap_or(b',');
    let mut r = csv::ReaderBuilder::new().delimiter(cut).flexible(true).from_reader(text.as_bytes());
    let head: Vec<String> = r.headers()?.iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let id = col(&["video id", "影片 id", "動画 id", "视频 id"]);
    let title = col(&["track name", "title", "song", "song title", "name", "歌曲名稱", "曲名", "標題"]);
    let artist = col(&["artist name", "artist", "artists", "artist name(s)", "artist name 1", "歌手", "演出者", "アーティスト"]);
    let rows: Vec<csv::StringRecord> = r.records().filter_map(|r| r.ok()).collect();
    let cell = |r: &csv::StringRecord, i: Option<usize>| i.and_then(|i| r.get(i)).unwrap_or("").trim().to_string();
    if id.is_none() && title.is_none() { bail!("format"); }
    // Rows keep file order: newest first in every exporter seen so far.
    let base = now_ms();
    let mut rep = Report::default();
    if title.is_none() {
        // Google Takeout playlists only list ids; details arrive when each is first opened.
        for (i, r) in rows.iter().enumerate() {
            let v = cell(r, id); if v.len() != 11 { if !v.is_empty() { rep.missed.push(v); } continue; }
            c.turn_soon("next");
            match c.radio(&v).ok().and_then(|l| l.into_iter().find(|t| t.id == v)) {
                Some(t) => if db.bring(&t, 0.6, base - i as i64)? { rep.added += 1; },
                None => rep.missed.push(v),
            }
            tick(i + 1, rows.len(), None);
        }
        return Ok(rep);
    }
    // A song in three playlists is looked for once. Rows that name a playlist go into it, all others count as liked.
    let (named, kind) = (col(&["playlist name", "playlist", "播放清單名稱", "播放清單", "プレイリスト名"]), col(&["type", "類型", "类型"]));
    let mut at: std::collections::HashMap<(String, String), usize> = Default::default(); let mut list: Vec<(String, String)> = vec![]; let mut into: Vec<Vec<Option<String>>> = vec![];
    for r in &rows {
        let k = (cell(r, title), cell(r, artist)); if k.0.is_empty() { continue; } let l = cell(r, named); let l = (!l.is_empty() && !favourite(&l) && !cell(r, kind).to_lowercase().contains("favorite")).then_some(l);
        let i = *at.entry(k.clone()).or_insert_with(|| { list.push(k); into.push(vec![]); list.len() - 1 }); if !into[i].contains(&l) { into[i].push(l); }
    }
    let got = many(c, &Have::new(db), list, &|i, t| { if into[i].contains(&None) { let _ = db.bring(t, 0.6, base - i as i64); } else { let _ = db.put(std::slice::from_ref(t)); } }, tick);
    let mut lists: Vec<(String, Vec<Track>)> = vec![];
    for (i, (raw, hit)) in got.into_iter().enumerate() {
        // Saved as each one lands. A like is moderate evidence; listening strengthens it.
        if let Some((t, _)) = hit.first().filter(|b| b.1 >= GUESS) { for n in into[i].iter().flatten() { match lists.iter_mut().find(|l| l.0 == *n) { Some(l) => l.1.push(t.clone()), None => lists.push((n.clone(), vec![t.clone()])) } } }
        note(&mut rep, raw, &hit);
    }
    for (n, ts) in &lists { let id = match db.playlists()?.into_iter().find(|p| p.name == *n) { Some(p) => p.id, None => db.new_playlist(n)? }; db.add_to(id, ts)?; if lists.len() == 1 && !into.iter().any(|x| x.contains(&None)) { rep.list = Some((id, n.clone())); } } rep.lists = lists.len();
    Ok(rep)
}

/// The names services give to the list of liked songs.
pub fn favourite(name: &str) -> bool { ["喜歡", "喜欢", "我喜歡的音樂", "我喜欢的音乐", "你喜歡的音樂", "喜歡的歌曲", "已按讚的歌曲", "liked music", "liked songs", "favorites", "favourites", "favorite songs", "お気に入り", "高評価した曲", "お気に入りの曲"].contains(&name.trim().to_lowercase().as_str()) }

fn history(db: &Db, text: &str) -> Result<Report> {
    let v: Value = serde_json::from_str(text)?;
    let Some(a) = v.as_array() else { bail!("format") };
    let mut rep = Report::default();
    for e in a {
        let url = e["titleUrl"].as_str().unwrap_or("");
        if e["header"].as_str() != Some("YouTube Music") && !url.contains("music.youtube.com") { continue; }
        let Some(id) = url.split("v=").nth(1).and_then(|s| s.get(..11)) else { continue };
        let mut title = e["title"].as_str().unwrap_or("").to_string();
        for p in ["Watched ", "已觀看", "觀看了", "看了", "已观看"] { if let Some(t) = title.strip_prefix(p) { title = t.trim_matches(|c: char| " 「」:：".contains(c)).to_string(); break; } }
        title = title.trim_end_matches(" を視聴しました").to_string();
        let artist = e["subtitles"][0]["name"].as_str().unwrap_or("").trim_end_matches(" - Topic").to_string();
        let Some(at) = e["time"].as_str().and_then(epoch).filter(|t| crate::sane(*t)) else { continue };
        let t = Track { id: id.into(), title, artist, cover: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"), ..Default::default() };
        if db.played(&t, at, 1.0)? { rep.plays += 1; }
    }
    Ok(rep)
}
/// RFC 3339 in UTC to epoch milliseconds.
fn epoch(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * y2 + y2 / 4 - y2 / 100 + y2 / 400 + (m2 * 306 + 5) / 10 + d - 1 - 719468;
    Some((days * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_songs_are_not_looked_up() {
        let db = Db::memory().unwrap(); let t = |id: &str, title: &str, by: &str| Track { id: id.into(), title: title.into(), artist: by.into(), dur: 200, video: true, ..Default::default() };
        db.put(&[t("aaaaaaaaaaa", "Somebody - A Very Long Upload Title", "Channel"), t("bbbbbbbbbbb", "Short", "One"), t("ccccccccccc", "Short", "Two"), t("ddddddddddd", "The same long upload title", "X"), t("eeeeeeeeeee", "The same long upload title", "Y")]).unwrap();
        let h = Have::new(&db); let id = |a: &str, b: &str| h.get(a, b).map(|t| t.id);
        assert_eq!(id("Somebody - A Very Long Upload Title!", "").as_deref(), Some("aaaaaaaaaaa")); assert_eq!(id("short", "TWO").as_deref(), Some("ccccccccccc")); assert_eq!(id("Short", ""), None); assert_eq!(id("The same long upload title", ""), None);
        h.note("Short", "", "bbbbbbbbbbb"); h.keep(); assert_eq!(Have::new(&db).get("Short", "").unwrap().id, "bbbbbbbbbbb");
        let r = file(&Client::default(), &db, "a.csv", "Track name,Artist name\nSomebody - A Very Long Upload Title,\nShort,Two\n", &|_, _, _| {}).unwrap(); assert_eq!((r.added, r.missed.len(), db.liked().unwrap().len()), (2, 0, 2));
    }
    #[test]
    fn another_language_is_another_recording() {
        let t = |id: &str, title: &str, by: &str, video: bool| Track { id: id.into(), title: title.into(), artist: by.into(), dur: 230, video, ..Default::default() };
        let raw = "《潘多拉》完整版 -造物法則主题曲 (日文)"; let l = [t("zh", "《潘多拉》—造物法则主题曲(中文版+歌詞)", "甲", true), t("name", "潘多拉", "乙", false), t("ja", "《潘多拉》完整版 -造物法則主题曲 (日文)", "丙", true)];
        let some = |have: Vec<Track>| find_by(raw, "", &move |_, f| Ok(if f == F_VIDEOS { have.clone() } else { vec![have[have.len() - 1].clone()] }));
        let (a, cut) = some(l.to_vec()); assert_eq!((a[0].0.id.as_str(), cut), ("ja", false)); assert!(a[0].1 > 0.95);
        // Without it neither of the others passes for the song.
        assert!(some(l[..2].to_vec()).0.iter().all(|x| x.1 < SURE), "{:?}", some(l[..2].to_vec()).0.iter().map(|x| x.1).collect::<Vec<_>>());
        // A song of the same name alone is offered, never put in. When the line names the singer it counts.
        assert!(some(vec![l[1].clone()]).0[0].1 < GUESS); assert!(some(vec![l[1].clone()]).0[0].1 >= 0.5); let mut rep = Report::default(); note(&mut rep, raw.into(), &some(vec![l[1].clone()]).0); assert_eq!((rep.added, rep.unsure.len(), rep.unsure[0].2, rep.missed.len()), (0, 1, false, 0));
        let r = |raw: &str, x: &Track| { let p = titles::parse(raw); assert_eq!(p.artist, ""); rate(raw, "", &p.title, x, 0) }; assert!(r("《凝眸》永夜星河影視劇片尾曲 王心凌演唱 高音質完整版", &t("n", "凝眸", "王心凌", false)) >= GUESS);
        use titles::tongues as g; assert_eq!((g("光年之外 (中文版)"), g("起風了 (英文版)"), g("Song【中日歌詞】"), g("Song 中文字幕"), g("Lemon (Japanese lyrics)")), (1, 4, 0, 0, 0)); assert_eq!((g("光年之外 (電影 《Passengers》 中文主題曲)"), g("日語歌")), (0, 0));
    }
    #[test]
    fn an_unanswered_search_is_told() {
        let t = |id: &str, title: &str| Track { id: id.into(), title: title.into(), artist: "somebody".into(), dur: 200, video: true, ..Default::default() }; let raw = "Vicetone - Nevada (feat. Cozi)【動態歌詞】"; let n = std::cell::Cell::new(0);
        // The first of three is refused: the slower copy the others know must not be taken as final.
        let (a, cut) = find_by(raw, "", &|_, _| { n.set(n.get() + 1); if n.get() == 1 { bail!("busy") } Ok(vec![t("slow", "Vicetone - Nevada (slowed)")]) }); assert!(cut); assert_eq!((a[0].0.id.as_str(), n.get()), ("slow", 3));
        // A sure find settles it, whatever failed before.
        n.set(0); let (a, cut) = find_by(raw, "", &|_, _| { n.set(n.get() + 1); if n.get() == 1 { bail!("busy") } Ok(vec![t("same", raw)]) }); assert_eq!((a[0].0.id.as_str(), cut), ("same", false));
    }
    #[test]
    fn the_right_recording() {
        let t = |title: &str, artist: &str, video: bool| Track { title: title.into(), artist: artist.into(), video, ..Default::default() }; let r = |raw: &str, who: &str, x: &Track, i: usize| rate(raw, who, &titles::parse(raw).title, x, i);
        let real = r("Shape of You", "Ed Sheeran", &t("Shape of You", "紅髮艾德", false), 0); assert!(real >= SURE); assert!(real > r("Shape of You", "Ed Sheeran", &t("Shape of You", "J.Fla", true), 0));
        assert!(r("告白氣球", "周杰倫", &t("告白氣球 (伴奏版)", "周杰倫", true), 0) < r("告白氣球", "周杰倫", &t("告白氣球", "周杰倫", false), 3)); assert!(r("告白氣球", "周杰倫", &t("告白氣球 (伴奏版)", "周杰倫", true), 0) < SURE);
        assert!(r("Dynamite", "BTS", &t("Dynamite", "Tyla & Wizkid", false), 0) < SURE); assert!(r("Blinding Lights", "The Weeknd", &t("Blinding Lights", "The Weeknd", false), 0) > 0.95);
        let up = "周杰倫 - 晴天【動態歌詞】女版 cover"; assert!(r(up, "", &t(up, "某頻道", true), 0) > 0.95);
    }
    #[test]
    fn covers_are_not_swapped_for_the_original() {
        let t = |id: &str, title: &str, by: &str, dur: u32, video: bool| Track { id: id.into(), title: title.into(), artist: by.into(), dur, video, ..Default::default() };
        let raw = "en - 河邊的燈『這是上傳者寫的一句話。』【高音質|動態歌詞Lyrics】♫ · 翻唱歌曲 (原唱:林小樹)"; let p = titles::parse(raw); assert_eq!((p.artist.as_str(), p.title.as_str()), ("en", "河邊的燈"));
        let best = |raw: &str, l: &[Track]| { let p = titles::parse(raw); let mut a: Vec<_> = l.iter().enumerate().map(|(i, t)| (t.clone(), rate(raw, &p.artist, &p.title, t, i))).collect(); settle(&p.artist, &p.title, &mut a); a };
        let l = [t("orig", "河邊的燈", "林小樹", 240, false), t("mine", "河邊的燈", "en王小明", 245, false), t("other", "河邊的燈 (R&B新版)", "陳大文", 230, false)]; assert_eq!(best(raw, &l)[0].0.id, "mine");
        // Without the singer's own recording the original is at most a guess.
        assert!(best(raw, &[l[0].clone(), l[2].clone()])[0].1 < SURE);
        // The other script still counts when nobody claims the asked name.
        assert_eq!(best("Lin Xiaoshu - 河邊的燈", &[l[0].clone()])[0].0.id, "orig"); assert!(best("Lin Xiaoshu - 河邊的燈", &[l[0].clone()])[0].1 >= SURE);
        let live = "【纯享版】张三带着新歌回来了！唱响《河边的灯》"; let a = best(live, &[t("loop", "1h 单曲循环 张三《河边的灯》", "台", 3600, true), t("once", "【独家】张三《河边的灯》", "台", 240, true)]); assert_eq!(a[0].0.id, "once");
    }
    #[test]
    fn lists_of_names() {
        let l = listing("a.m3u8", "#EXTM3U\n#EXTINF:215,Adele - Hello\nC:\\m\\01.mp3\nD:/x/02 - Queen - Innuendo.flac").unwrap(); assert_eq!(l, vec![("Hello".into(), "Adele".into()), ("Innuendo".into(), "Queen".into())]);
        assert_eq!(listing("b.txt", "Adele - Hello\n\n晴天").unwrap().len(), 2); assert!(listing("c.txt", "Name\tArtist\nHello\tAdele").is_none()); assert!(listing("d.csv", "title\nHello").is_none());
    }
    #[test]
    fn addresses() {
        let l = links("看這個 https://www.youtube.com/watch?v=E52qnW59iEE&list=RDE52qnW59iEE&t=3s https://youtu.be/4P8NKi2W32M?si=abc\nhttps://music.youtube.com/playlist?list=PLabcdefghij https://m.youtube.com/shorts/_XeE2aEiPHk https://evil.com/watch?v=E52qnW59iEE");
        assert_eq!(l, [Link::Song("E52qnW59iEE".into()), Link::Song("4P8NKi2W32M".into()), Link::List("PLabcdefghij".into()), Link::Song("_XeE2aEiPHk".into())]); assert!(links("https://youtube.com/@someone youtube").is_empty());
    }
    #[test]
    fn takeout_history() {
        assert_eq!(epoch("2026-12-24T01:02:03.456Z"), Some(1798074123000));
        let db = Db::memory().unwrap();
        let j = r#"[{"header":"YouTube Music","title":"Watched Song","titleUrl":"https://music.youtube.com/watch?v=E52qnW59iEE","subtitles":[{"name":"Band - Topic"}],"time":"2026-12-24T01:02:03.456Z"},{"header":"YouTube","title":"Watched Cat","titleUrl":"https://www.youtube.com/watch?v=E52qnW59iEF","time":"2026-12-24T01:02:03Z"}]"#;
        assert_eq!(history(&db, j).unwrap().plays, 1); assert_eq!(history(&db, j).unwrap().plays, 0);
        let t = &db.recent(5).unwrap()[0]; assert_eq!((t.title.as_str(), t.artist.as_str()), ("Song", "Band"));
    }
}
