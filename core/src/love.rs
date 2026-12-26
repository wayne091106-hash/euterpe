//! Which of the person's own songs they probably love most. Every like looks the same,
//! so other traces decide: the same song kept in several versions, how many of their
//! songs lie around it, how much they keep by its singer, what they finished, and the
//! answers they gave when two songs were held against each other.
use crate::{db::{Db, Signal}, habit::{habits, Habit}, model::Track, taste::{artist_key, is_song, song_key, Near}};
use std::collections::{HashMap, HashSet};

/// One answer: the song that was chosen, the other one, and whether that had been expected.
pub type Duel = (String, String, bool);
#[derive(Clone, Debug)]
pub struct Love { pub key: String, pub track: Track, pub score: f32, /// Uploads of this song kept in one place.
    pub versions: u32, /// The person's own songs that lead to it.
    pub near: u32, /// Songs they keep by its singer.
    pub by: u32, pub heard: f32, pub won: u32, pub lost: u32, /// How they listen to it, when enough is known.
    pub habit: Option<Habit>, x: [f32; N], /// What the answers say beyond the traces.
    pub told: f32 }

const N: usize = 8;
/// Versions, surroundings, singer, how new, heard out lately, more than its age explains, heard to the end, listening starts with it.
const PRIOR: [f32; N] = [1.1, 0.55, 0.4, 0.2, 0.9, 0.0, 0.0, 0.0];
/// Once it is known how somebody listens, the rest hardly adds anything. Chosen on two dates of a real history and confirmed on two later ones.
const KNOWN: [f32; N] = [0.13, 0.07, 0.05, 0.02, 0.0, 0.35, 3.0, 0.25];

impl Love {
    /// The traces that count for this song, the strongest first.
    pub fn reasons(&self) -> Vec<(&'static str, u32)> {
        let x = &self.x; let mut l = if let Some(h) = self.habit.filter(|h| h.plays > 2) {
            // Said only when it stands out.
            let whole = h.plays >= 6 && h.done * 20 >= h.plays * 17; let mut l = vec![(if h.first > 2 { KNOWN[7] * x[7] } else { 0.0 }, "first", h.first), (0.35 * x[5], "often", h.plays), (if whole { 0.5 + 3.0 * x[6].max(0.0) } else { 0.0 }, "whole", h.done)]; if l.iter().all(|r| r.0 <= 0.35) { l.push((0.4, "heard", h.done)); } l
        } else { vec![(PRIOR[0] * x[0], "ver", self.versions), (PRIOR[1] * x[1], "near", self.near), (PRIOR[2] * x[2], "by", self.by), (PRIOR[4] * x[4], "heard", self.heard.round() as u32)] };
        l.push((if self.won > self.lost { 0.9 } else { 0.0 }, "won", self.won)); l.retain(|x| x.0 > 0.35 && x.2 > 0); l.sort_by(|a, b| b.0.total_cmp(&a.0)); l.into_iter().map(|x| (x.1, x.2)).collect()
    }
}
/// `places` are the collections songs were put in by hand, the saved songs first and newest first. Each counts by itself: a library that was brought in twice is not loved twice.
pub fn rank(tracks: &HashMap<String, Track>, places: &[Vec<String>], near: &Near, sig: &HashMap<String, Signal>, past: &Past, duels: &[Duel]) -> Vec<Love> { rank_by(tracks, places, near, sig, past, duels, None) }
/// Every play, oldest first, and the day each song was saved.
#[derive(Default)]
pub struct Past { pub plays: Vec<(String, i64, f32)>, pub since: HashMap<String, i64> }
pub fn rank_by(tracks: &HashMap<String, Track>, places: &[Vec<String>], near: &Near, sig: &HashMap<String, Signal>, past: &Past, duels: &[Duel], prior: Option<[f32; N]>) -> Vec<Love> {
    let keys: HashMap<&str, String> = places.iter().flatten().filter_map(|i| tracks.get(i).filter(|t| is_song(t)).map(|t| (i.as_str(), song_key(t)))).collect();
    let mut at: HashMap<&str, usize> = HashMap::new(); let mut l: Vec<Love> = vec![]; let first = places.first().map_or(0, Vec::len).max(1);
    for (p, place) in places.iter().enumerate() {
        let mut here: HashMap<usize, HashSet<&str>> = HashMap::new();
        for (n, id) in place.iter().enumerate() { let Some(k) = keys.get(id.as_str()) else { continue };
            let i = *at.entry(k).or_insert_with(|| { let recent = if p == 0 { 1.0 - n as f32 / first as f32 } else { 0.0 }; l.push(Love { key: k.clone(), track: tracks[id].clone(), score: 0.0, versions: 1, near: 0, by: 0, heard: 0.0, won: 0, lost: 0, habit: None, x: std::array::from_fn(|k| if k == 3 { recent } else { 0.0 }), told: 0.0 }); l.len() - 1 });
            here.entry(i).or_default().insert(id); }
        for (i, u) in here { l[i].versions = l[i].versions.max(u.len() as u32); }
    }
    let mut singers: HashMap<String, HashSet<usize>> = HashMap::new(); for (id, k) in &keys { let a = artist_key(&tracks[*id]); if !a.is_empty() { singers.entry(a).or_default().insert(at[k.as_str()]); } }
    for s in singers.values() { for i in s { l[*i].by = l[*i].by.max(s.len() as u32); } }
    let mut lead = vec![0f32; l.len()]; let mut known: HashMap<&str, Option<usize>> = HashMap::new();
    for (seed, list) in near { let Some(me) = keys.get(seed.as_str()).map(|k| at[k.as_str()]) else { continue }; let mut seen = HashSet::from([me]);
        for (n, r) in list { let i = *known.entry(n).or_insert_with(|| tracks.get(n).and_then(|t| at.get(song_key(t).as_str()).copied())); if let Some(i) = i.filter(|i| seen.insert(*i)) { l[i].near += 1; lead[i] += 1.0 / (1.0 + *r as f32 / 30.0); } } }
    // Another upload of a saved song counts for the song.
    let mut whose: HashMap<&str, Option<usize>> = keys.iter().map(|(i, k)| (*i, at.get(k.as_str()).copied())).collect(); for i in sig.keys().chain(past.plays.iter().map(|p| &p.0)) { whose.entry(i).or_insert_with(|| tracks.get(i).filter(|t| is_song(t)).and_then(|t| at.get(song_key(t).as_str()).copied())); }
    for (id, s) in sig { if let Some(i) = whose[id.as_str()] { l[i].heard += s.finished - s.skipped * 0.5; } }
    let names: Vec<String> = l.iter().map(|o| o.key.clone()).collect(); let plays: Vec<(&str, i64, f32)> = past.plays.iter().filter_map(|p| Some((names[whose[p.0.as_str()]?].as_str(), p.1, p.2))).collect();
    let mut since: Vec<(&str, i64)> = past.since.iter().filter_map(|(id, t)| Some((names[at[keys.get(id.as_str())?.as_str()]].as_str(), *t))).collect(); { let mut there: HashSet<&str> = since.iter().map(|x| x.0).collect(); for p in &plays { if there.insert(p.0) { since.push((p.0, p.1)); } } }
    let ways = habits(&plays, &since); let prior = prior.unwrap_or(if ways.is_empty() { PRIOR } else { KNOWN }); for o in &mut l { o.habit = ways.get(&o.key).copied(); }
    // It is shown as the upload they really listen to.
    let mut most: HashMap<usize, HashMap<&str, u32>> = HashMap::new(); for p in &past.plays { if let Some(i) = whose[p.0.as_str()].filter(|_| p.2 >= 0.5) { *most.entry(i).or_default().entry(&p.0).or_default() += 1; } }
    for (i, m) in most { if let Some((id, _)) = m.into_iter().filter(|x| x.1 > 1).max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))) { l[i].track = tracks[id].clone(); } }
    for (i, o) in l.iter_mut().enumerate() { o.x[0] = (o.versions as f32).log2(); o.x[1] = lead[i].ln_1p(); o.x[2] = (o.by.max(1) as f32).log2(); o.x[4] = o.heard.max(-0.9).ln_1p(); if let Some(h) = o.habit { o.x[5] = h.more(); o.x[6] = h.keeps(); o.x[7] = h.starts(); } }
    let d: Vec<(usize, usize)> = duels.iter().filter_map(|(a, b, _)| Some((*at.get(a.as_str())?, *at.get(b.as_str())?))).filter(|(a, b)| a != b).collect();
    for (a, b) in &d { l[*a].won += 1; l[*b].lost += 1; }
    // The answers move the songs themselves and, more slowly, how much each trace is worth.
    let mut w = prior; let mut e = vec![0f32; l.len()]; let dot = |w: &[f32; N], x: &[f32; N]| w.iter().zip(x).map(|(a, b)| a * b).sum::<f32>();
    for _ in 0..if d.is_empty() { 0 } else { 160 } {
        let mut gw = [0f32; N]; let mut ge = vec![0f32; l.len()];
        for (a, b) in &d { let g = 1.0 / (1.0 + (dot(&w, &l[*a].x) + e[*a] - dot(&w, &l[*b].x) - e[*b]).exp()); ge[*a] += g; ge[*b] -= g; for k in 0..N { gw[k] += g * (l[*a].x[k] - l[*b].x[k]); } }
        for k in 0..N { w[k] = (w[k] + 0.02 * (gw[k] - (w[k] - prior[k]) * 8.0)).max(0.0); } for i in 0..l.len() { e[i] += 0.12 * (ge[i] - e[i] * 0.6); }
    }
    for (i, o) in l.iter_mut().enumerate() { o.told = e[i]; o.score = dot(&w, &o.x) + e[i]; }
    l.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.key.cmp(&b.key))); l
}
/// The answers given so far.
pub fn duels(db: &Db) -> Vec<Duel> { db.kv("duels").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
/// The own songs of a library, the best loved first.
pub fn of(db: &Db, tracks: &HashMap<String, Track>, near: &Near, sig: &HashMap<String, Signal>, d: &[Duel]) -> anyhow::Result<Vec<Love>> {
    let ids = |l: Vec<Track>| l.into_iter().map(|t| t.id).collect::<Vec<_>>(); let mut places = vec![ids(db.liked()?)]; for p in db.playlists()? { places.push(ids(db.playlist(p.id)?)); }
    Ok(rank(tracks, &places, near, sig, &Past { plays: db.plays()?, since: db.liked_days()? }, d))
}
/// How to turn what is known about the own songs into what is looked for around them.
#[derive(Clone, Copy, Debug)]
pub struct Lean { /// Days until a save counts half as recent.
    pub half: f32, /// What an old save keeps, and what a new one has on top.
    pub old: f32, pub new: f32, /// The share that songs heard but not saved keep.
    pub heard: f32 }
impl Default for Lean { fn default() -> Self { Self { half: 60.0, old: 0.4, new: 1.2, heard: 0.0 } } }
/// The answers always count. Once the listening is known, it takes the place of bare play counts, which mostly say how long a
/// song has been there, and songs saved lately say more about what is wanted next. Tested by guessing later saves from earlier ones.
pub fn lean(sig: &mut HashMap<String, Signal>, tracks: &HashMap<String, Track>, l: &[Love], now: i64, how: Lean) {
    let known = l.iter().any(|x| x.habit.is_some()); let v: HashMap<&str, f32> = l.iter().map(|x| (x.key.as_str(), if known { x.score } else { x.told })).collect();
    for (id, s) in sig.iter_mut().filter(|x| !x.1.blocked) {
        let Some(at) = s.liked else { if known { s.worth = Some(((s.finished + 1.0).ln() * 0.9 - s.skipped * 0.45) * how.heard); } continue }; let v = tracks.get(id).and_then(|t| v.get(song_key(t).as_str())).copied().unwrap_or(0.0);
        s.weight = (s.weight * (1.0 + 0.6 * v.tanh())).max(if known { 0.1 } else { 0.3 }); if known { s.worth = Some(s.weight * (how.old + how.new * 0.5f32.powf((now - at).max(0) as f32 / (how.half * 86_400_000.0)))); }
    }
}
/// Two songs that are hard to tell apart and have not met yet. Songs asked about less often come first.
pub fn pair(l: &[Love], duels: &[Duel], salt: u64) -> Option<(usize, usize)> {
    let n = l.len().min(120); if n < 2 { return None; } let met: HashSet<(&str, &str)> = duels.iter().flat_map(|(a, b, _)| [(a.as_str(), b.as_str()), (b.as_str(), a.as_str())]).collect();
    let mut x = salt | 1; let mut r = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 40) as f32 / (1u64 << 24) as f32 }; let mut best: Option<(f32, usize, usize)> = None;
    for _ in 0..240 { let (a, b) = ((r() * r() * n as f32) as usize, (r() * r() * n as f32) as usize); if a == b || met.contains(&(l[a].key.as_str(), l[b].key.as_str())) { continue; }
        let s = (l[a].score - l[b].score).abs() + 0.5 * (l[a].won + l[a].lost + l[b].won + l[b].lost) as f32 + 0.6 * r(); if best.is_none_or(|x| s < x.0) { best = Some((s, a, b)); } }
    best.map(|(_, a, b)| (a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn world() -> (HashMap<String, Track>, Vec<Vec<String>>, Near) {
        let t = |id: &str, title: &str, by: &str| (id.to_string(), Track { id: id.into(), title: title.into(), artist: by.into(), dur: 200, ..Default::default() });
        let tr = HashMap::from([t("a1", "alpha", "x"), t("a2", "alpha", "y"), t("b", "beta", "z"), t("b2", "beta", "zz"), t("c", "gamma", "w"), t("d", "delta", "w"), t("e", "epsilon", "v")]);
        (tr, vec![["a1", "a2", "b", "c", "d", "e"].map(String::from).to_vec(), vec!["b2".into()]], Near::from([("c".into(), vec![("e".into(), 0)]), ("d".into(), vec![("e".into(), 2)])]))
    }
    fn of<'a>(l: &'a [Love], k: &str) -> &'a Love { l.iter().find(|x| x.track.title == k).unwrap() }
    #[test]
    fn traces_count_once_each() {
        let (t, p, n) = world(); let l = rank(&t, &p, &n, &HashMap::new(), &Past::default(), &[]); assert_eq!(l.len(), 5); assert_eq!(l[0].track.title, "alpha"); assert_eq!(of(&l, "alpha").versions, 2);
        // The same song in the saved songs and in a list is one version in each.
        assert_eq!(of(&l, "beta").versions, 1); assert_eq!(of(&l, "epsilon").near, 2); assert_eq!(of(&l, "gamma").by, 2); assert!(of(&l, "epsilon").score > of(&l, "beta").score);
    }
    #[test]
    fn answers_outweigh_the_traces() {
        let (t, p, n) = world(); let k = |s: &str| { let (t, p, n) = world(); of(&rank(&t, &p, &n, &HashMap::new(), &Past::default(), &[]), s).key.clone() };
        let d: Vec<Duel> = ["alpha", "epsilon", "gamma", "delta"].iter().map(|o| (k("beta"), k(o), false)).collect(); let l = rank(&t, &p, &n, &HashMap::new(), &Past::default(), &d);
        assert_eq!(l[0].track.title, "beta", "{:?}", l.iter().map(|x| (&x.track.title, x.score)).collect::<Vec<_>>()); assert_eq!((l[0].won, l[0].lost), (4, 0));
    }
    #[test]
    fn a_pair_is_not_asked_twice() {
        let (t, p, n) = world(); let mut d: Vec<Duel> = vec![]; for s in 1..=10u64 { let l = rank(&t, &p, &n, &HashMap::new(), &Past::default(), &d); let (a, b) = pair(&l, &d, s * 7919).unwrap(); assert!(!d.iter().any(|x| (x.0 == l[a].key && x.1 == l[b].key) || (x.1 == l[a].key && x.0 == l[b].key))); d.push((l[a].key.clone(), l[b].key.clone(), true)); }
        let l = rank(&t, &p, &n, &HashMap::new(), &Past::default(), &d); assert!(pair(&l, &d, 5).is_none());
    }
}
