//! The same song in another upload: same name, same singer, same version, about the same length.
use crate::{innertube::{Client, F_SONGS, F_VIDEOS}, model::Track, taste, titles::{clean, norm, similar}};

/// Words that make a recording a different one. Each line is one kind.
const KINDS: [&[&str]; 13] = [
    &["cover", "翻唱", "翻自", "歌ってみた", "カバー", "made popular by", "originally performed by", "in the style of", "tribute"],
    &["karaoke", "ktv", "伴奏", "instrumental", "純音樂", "纯音乐", "off vocal", "カラオケ", "inst.", "消音"],
    &["sped up", "speed up", "加速"], &["slowed", "降速", "慢速", "reverb"], &["nightcore"], &["remix", "混音", "dj版", "dj 版", "電音版", "电音版", "mashup"],
    &["live", "現場", "现场", "演唱會", "演唱会"], &["acoustic", "不插電", "不插电", "piano ver", "鋼琴版", "钢琴版", "吉他版"], &["8d audio", "8d音"],
    &["女聲", "女声", "女版", "female ver"], &["男聲", "男声", "男版", "male ver"],
    &["behind the scenes", "making of", "teaser", "幕後", "花絮", "just dance", "dance practice", "choreography", "gameplay", "tutorial", "guitar tab"], &["symphonic", "orchestral", "orchestra", "交響", "demo", "medley", "串燒"]];
/// "Version" and its like, unless it only says that this is the ordinary one.
const PLAIN: [&str; 15] = ["完整版", "歌詞版", "歌词版", "正式版", "官方版", "高清版", "原版", "原唱版", "mv版", "字幕版", "official version", "original version", "album version", "full version", "lyric version"];
fn other(s: &str) -> bool { let s = PLAIN.iter().fold(s.to_lowercase(), |s, w| s.replace(w, " ")); s.contains('版') || at(&s, "version").is_some() || at(&s, "ver").is_some() }
/// Where a word stands on its own; "live" is not in "alive".
fn at(s: &str, w: &str) -> Option<usize> { s.match_indices(w).map(|m| m.0).find(|i| !w.is_ascii() || (!s[..*i].ends_with(|c: char| c.is_ascii_alphanumeric()) && !s[i + w.len()..].starts_with(|c: char| c.is_ascii_alphanumeric()))) }
fn kinds(t: &Track) -> u32 { let s = format!("{} / {}", t.title, t.artist).to_lowercase(); KINDS.iter().enumerate().filter(|(_, k)| k.iter().any(|w| at(&s, w).is_some())).fold(0, |a, (i, _)| a | 1 << i) }
/// The name without the words that only say which version it is.
fn bare(name: &str) -> String { let mut s = name.to_lowercase(); for w in KINDS.iter().flat_map(|k| k.iter()) { while let Some(i) = at(&s, w) { s.replace_range(i..i + w.len(), " "); } } if norm(&s).is_empty() { name.into() } else { s } }
fn wide(s: &str) -> String { norm(s).into_iter().filter(|c| !c.is_ascii()).collect() }
fn thin(s: &str) -> String { norm(s).into_iter().filter(|c| c.is_ascii()).collect() }
/// Names in two scripts are often written with only one of them.
fn named(a: &str, b: &str) -> bool { similar(a, b) > 0.85 || { let (x, y) = (wide(a), wide(b)); !x.is_empty() && !y.is_empty() && (thin(a).is_empty() || thin(b).is_empty()) && similar(&x, &y) > 0.85 } }
fn within(long: &str, short: &str) -> bool { let (l, s): (String, String) = (norm(long).into_iter().collect(), norm(short).into_iter().collect()); s.chars().count() >= if s.is_ascii() { 4 } else { 2 } && l.contains(&s) }

/// The uploads among `found` that can stand in for `t`, best first.
pub fn twins(t: &Track, found: &[Track]) -> Vec<Track> {
    let c = clean(&t.title, &t.artist, t.video); if norm(&c.name).is_empty() || norm(&c.by).is_empty() { return vec![]; } let l = same(t, &bare(&c.name), &c.by, found); if !l.is_empty() { return l; }
    // The catalogue may write the singer in another script than everybody else. Two uploads of the very same length that agree on a name settle it.
    let latin = |s: &str| norm(s).iter().all(|c| c.is_ascii()); let mut seen: Vec<(String, &str)> = vec![];
    for x in found.iter().filter(|x| x.dur > 0 && x.dur.abs_diff(t.dur) <= 3) { let q = clean(&x.title, &x.artist, x.video); for (n, by) in [(&q.name, &q.by), (&q.by, &q.name)] {
        if norm(by).is_empty() || latin(by) == latin(&c.by) || !named(&bare(&c.name), &bare(n)) || kinds(x) & !kinds(t) != 0 { continue; }
        if seen.iter().any(|s| s.1 != x.artist && similar(&s.0, by) > 0.9) { return same(t, &bare(&c.name), by, found); } seen.push((by.clone(), &x.artist)); } }
    vec![]
}
fn same(t: &Track, name: &str, by: &str, found: &[Track]) -> Vec<Track> {
    let k = kinds(t); let sings = |s: &str| similar(by, s) > 0.8 || within(s, by) || within(by, s); let mut out: Vec<(u32, usize, &Track)> = vec![];
    for (i, x) in found.iter().enumerate() {
        if x.id == t.id || out.iter().any(|o| o.2.id == x.id) || !taste::is_song(x) { continue; } let (q, l) = (clean(&x.title, &x.artist, x.video), kinds(x));
        let same = named(name, &bare(&q.name)) && (sings(&q.by) || (!t.video && !x.video && t.artist_id.is_some() && t.artist_id == x.artist_id))
            // "One - Two" does not always tell which of them sings.
            || ((t.video || x.video) && named(name, &bare(&q.by)) && sings(&bare(&q.name))); if !same { continue; }
        // Nothing may be added. A song that says it is a cover may stand beside the same singer's upload that does not say so.
        if l & !k != 0 || k & !l & !1 != 0 || (l == 0 && other(&x.title) && !other(&t.title)) { continue; }
        // A music video may have an opening of its own; anything else of another length is another recording.
        let off = if t.dur == 0 || x.dur == 0 { 12 } else { t.dur.abs_diff(x.dur) }; let s = x.title.to_lowercase(); let film = x.dur > t.dur && (sings(&x.artist) || ["official", "music video", "官方"].iter().any(|w| s.contains(w)) || at(&s, "mv").is_some());
        if off > 12 && (!film || off > 60 || off * 4 > t.dur) { continue; } out.push((off, i, x));
    }
    if out.iter().any(|o| o.0 <= 12) { out.retain(|o| o.0 <= 12); } out.sort_by_key(|o| (o.0 / 4, o.1)); out.into_iter().map(|o| o.2.clone()).collect()
}

/// Uploads of this song whose owner allows the official player on other pages, at most two. An error means that nobody could be asked.
pub fn seek(c: &Client, t: &Track) -> anyhow::Result<Vec<Track>> {
    let q = clean(&t.title, &t.artist, t.video); let q = format!("{} {}", q.name, q.by); let (mut found, mut asked, mut out) = (vec![], vec![], vec![]);
    for kind in [F_SONGS, F_VIDEOS] {
        if c.rests("search").is_some() { anyhow::bail!("busy"); } c.turn(); found.extend(c.search_tracks(&q, kind)?);
        for x in twins(t, &found) {
            if asked.contains(&x.id) { continue; } if asked.len() == 6 { return Ok(out); } asked.push(x.id.clone()); c.turn();
            match c.embeddable(&x.id) { Ok(true) => { out.push(x); if out.len() == 2 { return Ok(out); } } Ok(false) => {} Err(e) => return if out.is_empty() { Err(e) } else { Ok(out) } }
        }
        if !out.is_empty() { break; }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: &str, title: &str, artist: &str, dur: u32, video: bool) -> Track { Track { id: id.into(), title: title.into(), artist: artist.into(), dur, video, ..Default::default() } }
    fn pick(a: &Track, l: &[Track]) -> String { twins(a, l).into_iter().map(|t| t.id).collect::<Vec<_>>().join(" ") }
    #[test]
    fn same_song_same_singer() {
        let a = t("0", "河邊的燈", "林小樹", 240, false);
        assert_eq!(pick(&a, &[
            t("0", "河邊的燈", "林小樹", 240, false), t("mv", "林小樹 Lin Xiaoshu《河邊的燈 River Lamp》Official Music Video", "Some Label", 262, true), t("ly", "林小樹 - 河邊的燈【動態歌詞】", "Lyrics House", 243, true), t("cv", "河邊的燈 (cover 林小樹)", "阿明", 239, true), t("k", "林小樹 - 河邊的燈 KTV 伴奏", "KTV Box", 240, true),
            t("lv", "林小樹 - 河邊的燈 (Live)", "Lin", 244, true), t("su", "林小樹 - 河邊的燈 (sped up)", "fast", 238, true), t("ot", "河邊的燈", "王大海", 240, false), t("no", "河邊的燈塔下", "林小樹", 240, false), t("hr", "林小樹 - 河邊的燈 1 hour", "loop", 3600, true), t("tp", "河边的灯", "林小树", 240, false)]), "ly tp");
        // Only the video with its long opening is left.
        assert_eq!(pick(&a, &[t("mv", "林小樹 Lin Xiaoshu《河邊的燈 River Lamp》Official Music Video", "Some Label", 275, true), t("far", "林小樹 - 河邊的燈", "x", 320, true)]), "mv");
    }
    #[test]
    fn versions_stay_versions() {
        let a = t("0", "Nightcore - Paper Moon (Lyrics)", "NightHouse", 170, true); assert_eq!(pick(&a, &[t("1", "Paper Moon", "The Lanterns", 210, false), t("2", "Nightcore - Paper Moon", "NightHouse", 171, true), t("3", "Nightcore - Paper Moon", "Other", 171, true)]), "2");
        let a = t("0", "小葉 - 遠方的信 (女聲版)", "4Leaf", 200, true); assert_eq!(pick(&a, &[t("1", "小葉 - 遠方的信", "x", 200, true), t("2", "小葉 - 遠方的信 (男聲版)", "x", 200, true), t("3", "小葉 - 遠方的信（女声版）【歌詞】", "y", 203, true)]), "3");
        let a = t("0", "小葉 - 遠方的信 (翻唱)", "4Leaf", 200, true); assert_eq!(pick(&a, &[t("1", "遠方的信", "小葉", 200, false), t("2", "小葉 - 遠方的信 翻唱", "z", 201, true)]), "1 2");
        let a = t("0", "Alive", "The Lanterns", 200, false); assert_eq!(pick(&a, &[t("1", "The Lanterns - Alive (Official Video)", "Label", 205, true), t("2", "The Lanterns - Alive (Live at Home)", "Label", 200, true)]), "1");
    }
    #[test]
    fn made_for_something_else() {
        let a = t("0", "Paper Moon", "The Lanterns", 210, false);
        assert_eq!(pick(&a, &[t("1", "Paper Moon (Made Popular By The Lanterns) [Vocal Version]", "Party Box", 210, false), t("2", "Paper Moon (Behind The Scenes)", "The Lanterns", 211, true), t("3", "Paper Moon (Symphonic Version)", "The Lanterns", 214, true), t("4", "The Lanterns - Paper Moon", "Sing Karaoke", 210, true), t("5", "Paper Moon (Radio Version)", "The Lanterns", 208, false), t("6", "The Lanterns - Paper Moon (Official Version)", "Label", 212, true)]), "6");
    }
    #[test]
    fn singers_in_another_script() {
        let a = t("0", "Paper Moon", "燈籠合唱團", 210, false); let l = [t("1", "The Lanterns - Paper Moon (Lyrics)", "LyricZone", 211, true), t("2", "Paper Moon (Violin Cover)", "Robert", 210, false), t("3", "Paper Moon", "Some Choir", 212, false), t("4", "Paper Moon - The Lanterns", "Top Hits", 210, true), t("5", "The Lanterns - Paper Moon (Somewhere 2025)", "phone", 250, true)];
        let mut p = twins(&a, &l).into_iter().map(|t| t.id).collect::<Vec<_>>(); p.sort(); assert_eq!(p, ["1", "4"]); assert_eq!(pick(&a, &l[..3]), "");
    }
    #[test]
    fn unknown_singers_and_lengths() { assert_eq!(pick(&t("0", "河邊的燈", "", 200, false), &[t("1", "河邊的燈", "", 200, false)]), ""); assert_eq!(pick(&t("0", "Alive", "The Lanterns", 0, false), &[t("1", "Alive", "The Lanterns", 230, false)]), "1"); assert_eq!(pick(&t("0", "愛", "Eason Chen", 200, false), &[t("1", "愛", "en", 200, false), t("2", "愛人", "Eason Chen", 200, false)]), ""); }
}
