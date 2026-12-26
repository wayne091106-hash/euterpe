//! What a Google export says about listening: every play with the time until the next one, and playlists with the day each
//! song was added. The interface reads the archive and hands over only what is about music.
use crate::{db::Db, import::{favourite, Report}, innertube::Client, model::Track, now_ms, sane, taste::{artist_key, song_key}, titles};
use anyhow::Result;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Pack { /// Song, title, channel, moment, seconds until something else was started.
    pub plays: Vec<(String, String, String, i64, Option<i64>)>, /// The same for everything else that was watched, without a name.
    pub other: Vec<(String, i64, Option<i64>)>, pub lists: Vec<(String, Vec<(String, i64)>)>, /// Song, title, album, singer.
    pub saved: Vec<(String, String, String, String)> }

/// How much of a song was probably heard, 0 to 1, from the time until the next one. The last song before a long silence says nothing either way.
pub fn heard(gap: Option<i64>, dur: u32) -> f32 {
    let d = if dur == 0 { 220.0 } else { dur as f32 }; let Some(g) = gap.map(|g| g.max(0) as f32) else { return 0.55 };
    if g > d * 3.0 + 300.0 { return 0.55; } let f = g / d; if f >= 0.85 { return 1.0; }
    // Eight minutes of an hour of piano is listening, not skipping.
    if d > 600.0 { f.max((g / 480.0).min(0.9)) } else { f }
}

pub fn bring(c: &Client, db: &Db, p: Pack, tick: &(dyn Fn(usize, usize, Option<&Track>) + Sync)) -> Result<Report> {
    let mut rep = Report::default(); let own: HashSet<String> = db.own_tracks()?.into_iter().map(|t| t.id).collect();
    // What the history calls each song spares asking for it.
    let mut named: HashMap<String, Track> = HashMap::new();
    for (id, title, by, _, _) in &p.plays { if title.is_empty() || title.starts_with("http") { continue; } let topic = by.ends_with(" - Topic"); named.entry(id.clone()).or_insert_with(|| Track { id: id.clone(), title: title.clone(), artist: by.trim_end_matches(" - Topic").into(), cover: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"), video: !topic, ..Default::default() }); }
    for (id, title, album, by) in &p.saved { named.entry(id.clone()).or_insert_with(|| Track { id: id.clone(), title: title.clone(), artist: by.clone(), album: (!album.is_empty()).then(|| album.clone()), cover: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"), ..Default::default() }); }
    let ids: Vec<String> = p.plays.iter().map(|x| x.0.clone()).chain(p.lists.iter().flat_map(|l| l.1.iter().map(|x| x.0.clone()))).chain(own.iter().cloned()).collect::<HashSet<_>>().into_iter().collect(); let mut known = db.get(&ids)?;

    // Playlists first: they say what belongs to the person and since when.
    let lists: Vec<&(String, Vec<(String, i64)>)> = p.lists.iter().filter(|l| !later(&l.0)).collect();
    let miss: Vec<&String> = lists.iter().flat_map(|l| l.1.iter().map(|x| &x.0)).filter(|i| !known.contains_key(*i) && !named.contains_key(*i)).collect::<HashSet<_>>().into_iter().collect(); let of = miss.len();
    for (n, i) in miss.into_iter().enumerate() { c.turn_soon("next"); match c.track(i) { Ok(t) => { tick(n + 1, of, Some(&t)); known.insert(i.clone(), t); } Err(_) => { tick(n + 1, of, None); rep.missed.push(format!("https://youtu.be/{i}")); } } }
    let find = |i: &String| known.get(i).filter(|t| !t.title.is_empty()).or_else(|| named.get(i)).cloned();
    let listed: HashSet<&str> = p.lists.iter().flat_map(|l| l.1.iter().map(|x| x.0.as_str())).chain(p.saved.iter().map(|x| x.0.as_str())).chain(p.plays.iter().map(|x| x.0.as_str())).collect();
    let (mut fits, mut meant): (HashSet<String>, HashMap<String, Track>) = Default::default(); let mut favourites = 0;
    let mut liked: HashMap<String, Vec<Track>> = HashMap::new(); for t in db.liked()? { liked.entry(song_key(&t)).or_default().push(t); }
    let saved = (String::new(), p.saved.iter().map(|x| (x.0.clone(), 0)).collect::<Vec<_>>());
    for (name, songs) in lists.into_iter().chain(std::iter::once(&saved)) {
        if !name.is_empty() && !favourite(name) { let ts: Vec<Track> = songs.iter().filter_map(|x| find(&x.0)).collect(); if ts.is_empty() { continue; } let id = match db.playlists()?.into_iter().find(|l| l.name == *name) { Some(l) => l.id, None => db.new_playlist(name)? }; db.add_to(id, &ts)?; rep.lists += 1; rep.added += ts.len(); continue; }
        let base = now_ms(); if !name.is_empty() { favourites += songs.len(); }
        for (n, (id, at)) in songs.iter().enumerate() {
            let Some(t) = find(id) else { continue }; let at = if sane(*at) { *at } else { base - n as i64 }; let (k, by) = (song_key(&t), artist_key(&t)); let same = liked.entry(k).or_default();
            // The day it was really added. The song may be here already as another upload by the same singer.
            if let Some(x) = same.iter().find(|x| x.id == *id).or_else(|| same.iter().find(|x| kin(&artist_key(x), &by) && titles::alike(&x.title, &t.title))) { db.since(&x.id, at)?; fits.insert(x.id.clone()); continue; }
            if !db.bring(&t, 0.6, at)? { continue; } rep.added += 1;
            // An earlier import may have put the same song by somebody else in its place.
            for x in same.iter() { meant.insert(x.id.clone(), t.clone()); }
            same.push(t);
        }
    }

    // Then what was heard. A song that is saved here also counts when it was watched on YouTube itself.
    let mut l: Vec<(Track, i64, f32)> = vec![]; let old: HashMap<String, Vec<i64>> = { let mut m: HashMap<String, Vec<i64>> = HashMap::new(); for (i, at, _) in db.plays()? { m.entry(i).or_default().push(at); } m };
    let mine: HashSet<String> = db.own_tracks()?.into_iter().map(|t| t.id).chain(p.plays.iter().map(|x| x.0.clone())).collect(); let other = p.other.iter().filter(|x| mine.contains(&x.0)).map(|x| (&x.0, x.1, x.2)); let mut last: HashMap<&str, i64> = HashMap::new();
    let mut all: Vec<(&String, i64, Option<i64>)> = p.plays.iter().map(|x| (&x.0, x.3, x.4)).chain(other).collect(); all.sort_by_key(|x| x.1);
    for (id, at, gap) in all {
        if !sane(at) { continue; } let Some(t) = find(id) else { continue };
        // Heard in this program as well, or written down twice when it was resumed.
        if old.get(id).is_some_and(|l| l.iter().any(|o| o.abs_diff(at) > 1000 && o.abs_diff(at) < 600_000)) || last.get(id.as_str()).is_some_and(|o| at - o < 45_000) { continue; } last.insert(id, at);
        let f = heard(gap, t.dur); l.push((t, at, f));
    }
    rep.plays = db.played_many(&l)?;
    // Titles used to be all an import had to go by. With the real list at hand, what it brought in and nobody ever listed, liked in the account or played was a wrong guess.
    if favourites >= 20 {
        let sure = db.seen("r:likes").unwrap_or_default(); let mut used: HashSet<String> = db.plays()?.into_iter().map(|x| x.0).collect(); for l in db.playlists()? { used.extend(db.playlist(l.id)?.into_iter().map(|t| t.id)); }
        for t in db.liked()? { if listed.contains(t.id.as_str()) || fits.contains(&t.id) || sure.contains(&t.id) || used.contains(&t.id) || db.like_of(&t.id)?.is_none_or(|l| l.1 > 0.6) { continue; } let m = meant.remove(&t.id); rep.strays.push((t, m)); }
    }
    Ok(rep)
}
fn later(name: &str) -> bool { ["watch later", "稍後觀看", "稍后观看", "後で見る"].contains(&name.trim().to_lowercase().as_str()) }
/// The same singer, also when one of the names carries an addition: "en" and "en王小明".
fn kin(a: &str, b: &str) -> bool { a == b || (!a.is_empty() && !b.is_empty() && (a.starts_with(b) || b.starts_with(a))) }

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: &str, title: &str, by: &str) -> Track { Track { id: id.into(), title: title.into(), artist: by.into(), dur: 200, ..Default::default() } }
    #[test]
    fn another_version_is_not_the_song() {
        use titles::alike; assert!(alike("Nevada", "Vicetone - Nevada (feat. Cozi) 【動態歌詞】")); assert!(alike("空心 (Live)", "黄霄雲 - 空心 (Live)"));
        for (a, b) in [("Someone You Loved", "Someone You Loved (Acapella - Vocals Only)"), ("懸溺", "懸溺（練唱版）"), ("谪仙", "谪仙 (抖音DJ版)"), ("Cover Me", "Cover Me (Slowed)"), ("我会等", "我会等 (英文版)")] { assert!(!alike(a, b), "{a} {b}"); }
        // The list holds the song, an earlier import brought the voice alone: the song comes in and the other is offered for removal.
        let (c, db) = (Client::default(), Db::memory().unwrap()); let now = now_ms(); db.like(&t("voicevoicev", "Alpha (Acapella)", "One"), true, 0.6, now).unwrap();
        let more: Vec<(String, i64)> = (0..20).map(|i| (format!("filler{i:05}"), now)).collect(); db.put(&more.iter().map(|x| t(&x.0, &format!("Filler {}", x.0), "Six")).chain([t("songsongson", "Alpha", "One")]).collect::<Vec<_>>()).unwrap();
        let p = Pack { plays: vec![], other: vec![], lists: vec![("喜歡".into(), more.into_iter().chain([("songsongson".into(), now)]).collect())], saved: vec![] };
        let r = bring(&c, &db, p, &|_, _, _| {}).unwrap(); assert_eq!(r.strays.iter().map(|x| (x.0.id.as_str(), x.1.as_ref().map(|t| t.id.as_str()))).collect::<Vec<_>>(), [("voicevoicev", Some("songsongson"))]);
    }
    #[test]
    fn time_until_the_next_song() {
        assert_eq!(heard(Some(205), 200), 1.0); assert!(heard(Some(12), 200) < 0.1); assert!((heard(Some(100), 200) - 0.5).abs() < 0.01); assert_eq!(heard(Some(9000), 200), 0.55); assert_eq!(heard(None, 200), 0.55); assert_eq!(heard(Some(200), 0), 1.0);
        assert!(heard(Some(400), 3600) > 0.6 && heard(Some(20), 3600) < 0.2);
    }
    #[test]
    fn days_plays_and_wrong_covers() {
        let (c, db) = (Client::default(), Db::memory().unwrap()); let day = 86_400_000i64; let now = now_ms();
        for x in [t("aaaaaaaaaaa", "Alpha", "One"), t("wrongwrongw", "河邊的燈", "林小樹"), t("ccccccccccc", "Gamma", "Three")] { db.like(&x, true, 0.6, now - 1000).unwrap(); } db.like(&t("handhandhan", "Delta", "Four"), true, 1.0, now).unwrap();
        let play = |id: &str, title: &str, by: &str, ago: i64, gap: i64| (id.to_string(), title.to_string(), by.to_string(), now - ago * day, Some(gap));
        let more: Vec<(String, i64)> = (0..20).map(|i| (format!("filler{i:05}"), now - 60 * day)).collect(); db.put(&more.iter().map(|x| t(&x.0, &format!("Filler {}", x.0), "Six")).collect::<Vec<_>>()).unwrap(); db.like(&t("strangerstr", "Unknown Dance", "Seven"), true, 0.6, now).unwrap();
        let p = || Pack { plays: vec![play("rightrightr", "en - 河邊的燈『上傳者寫的一句話在這裡』【動態歌詞Lyrics】", "Some Lyrics", 5, 230), play("aaaaaaaaaaa", "Alpha", "One - Topic", 4, 10), play("zzzzzzzzzzz", "https://music.youtube.com/watch?v=zzzzzzzzzzz", "", 3, 200), play("nnnnnnnnnnn", "New", "Five - Topic", 2, 200)],
            other: vec![("ccccccccccc".into(), now - 6 * day, Some(300)), ("not-a-song-".into(), now - 6 * day, Some(300))], lists: vec![("喜歡".into(), more.iter().cloned().chain([("rightrightr".into(), now - 50 * day), ("aaaaaaaaaaa".into(), now - 90 * day)]).collect()), ("Watch later".into(), vec![("qqqqqqqqqqq".into(), now)])], saved: vec![] };
        let r = bring(&c, &db, p(), &|_, _, _| {}).unwrap(); assert_eq!((r.added, r.plays, r.missed.len()), (21, 4, 0)); let mut w: Vec<_> = r.strays.iter().map(|x| (x.0.id.as_str(), x.1.as_ref().map(|t| t.id.as_str()))).collect(); w.sort(); assert_eq!(w, [("strangerstr", None), ("wrongwrongw", Some("rightrightr"))]);
        assert_eq!(db.like_of("aaaaaaaaaaa").unwrap().unwrap().0, now - 90 * day); let s = db.signals().unwrap(); assert!(s["aaaaaaaaaaa"].skipped > 0.9 && s["rightrightr"].finished > 0.9 && s["ccccccccccc"].finished > 0.9 && !s.contains_key("not-a-song-")); assert!(!s["nnnnnnnnnnn"].liked.is_some());
        // The same file again changes nothing.
        let r = bring(&c, &db, p(), &|_, _, _| {}).unwrap(); assert_eq!((r.added, r.plays, r.strays.len()), (0, 0, 2));
    }
}
