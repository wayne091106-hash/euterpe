//! Several ways of finding songs, and a mixture that leans towards the ways that worked for this person.
use crate::{db::Signal, model::Track, taste::{artist_key, recommend, song_key, Cluster, Near, Options, Pick}};
use std::collections::{HashMap, HashSet};

/// How much each way is trusted before anything is known, as songs that went well and songs that did not.
pub const WAYS: [(&str, f32, f32); 5] = [("close", 4.0, 2.0), ("singer", 2.0, 2.5), ("deep", 2.0, 2.5), ("side", 1.5, 2.5), ("bold", 1.0, 2.5)];

/// `close`: what lies around most of their songs. `singer`: more by singers they keep. `deep`: right beside one of their songs and near few others.
/// `side`: around their smaller tastes. `bold`: singers they do not have at all.
pub fn lists(near: &Near, sig: &HashMap<String, Signal>, tracks: &HashMap<String, Track>, groups: &[Cluster], exclude: &HashSet<String>, explore: f32, salt: u64, n: usize) -> Vec<(&'static str, Vec<Pick>)> {
    let o = |explore: f32, limit: usize, cluster: Option<usize>| recommend(near, sig, tracks, groups, &Options { explore, limit, exclude, now: 0, salt, cluster, tune: Default::default() });
    let mut kept: HashMap<String, u32> = HashMap::new(); for (id, s) in sig { if s.liked.is_some() { if let Some(t) = tracks.get(id) { *kept.entry(artist_key(t)).or_default() += 1; } } } kept.remove("");
    let mut at: HashMap<&str, (u32, u32)> = HashMap::new(); for (seed, l) in near { if sig.get(seed).is_some_and(|s| s.liked.is_some()) { for (i, r) in l { let e = at.entry(i).or_insert((0, 999)); e.0 += 1; e.1 = e.1.min(*r); } } }
    let wide = o(explore, n * 8, None); let by = |p: &Pick| kept.get(&artist_key(&p.track)).copied().unwrap_or(0);
    let close = wide.iter().take(n).cloned().collect(); let singer = wide.iter().filter(|p| by(p) >= 2).take(n).cloned().collect(); let bold = wide.iter().filter(|p| by(p) == 0).take(n).cloned().collect();
    let mut deep: Vec<Pick> = wide.iter().filter(|p| at.get(p.track.id.as_str()).is_some_and(|x| x.0 <= 3 && x.1 <= 8)).cloned().collect(); deep.truncate(n);
    // The smaller half of the tastes, in turn.
    let small: Vec<Vec<Pick>> = (groups.len().div_ceil(2)..groups.len()).map(|g| o(explore, n, Some(g))).collect(); let side = (0..n).flat_map(|i| small.iter().filter_map(move |l| l.get(i).cloned())).take(n).collect();
    vec![("close", close), ("singer", singer), ("deep", deep), ("side", side), ("bold", bold)]
}
/// What became of the songs each way brought: kept or heard to the end, or skipped.
pub fn record(led: &HashMap<String, String>, sig: &HashMap<String, Signal>) -> HashMap<String, (f32, f32)> {
    let mut m: HashMap<String, (f32, f32)> = HashMap::new();
    for (id, k) in led { let Some(s) = sig.get(id) else { continue }; let e = m.entry(k.clone()).or_default(); if s.liked.is_some() { e.0 += 2.0; } e.0 += s.finished.min(2.0) * 0.6; e.1 += s.skipped.min(2.0); if s.blocked { e.1 += 2.0; } } m
}
/// One list from all of them. Ways that went well come up more often, and none falls silent.
pub fn blend(lists: Vec<(&'static str, Vec<Pick>)>, record: &HashMap<String, (f32, f32)>, n: usize) -> Vec<(Pick, &'static str)> {
    let w: Vec<f32> = lists.iter().map(|(k, _)| { let (_, g, b) = WAYS.iter().find(|x| x.0 == *k).copied().unwrap_or(("", 1.0, 1.0)); let (x, y) = record.get(*k).copied().unwrap_or_default(); let p = (g + x) / (g + b + x + y); (p * p).max(0.03) }).collect();
    let mut q: Vec<std::vec::IntoIter<Pick>> = Vec::new(); let names: Vec<&str> = lists.iter().map(|l| l.0).collect(); for (_, l) in lists { q.push(l.into_iter()); }
    let (mut credit, mut open) = (vec![0f32; q.len()], vec![true; q.len()]); let (mut out, mut songs, mut by): (Vec<(Pick, &'static str)>, HashSet<String>, HashMap<String, u32>) = Default::default();
    while out.len() < n && open.iter().any(|x| *x) {
        let all: f32 = w.iter().zip(&open).filter(|x| *x.1).map(|x| x.0).sum(); for i in 0..q.len() { if open[i] { credit[i] += w[i] / all; } }
        let i = (0..q.len()).filter(|i| open[*i]).max_by(|a, b| credit[*a].total_cmp(&credit[*b]).then(b.cmp(a))).unwrap();
        match q[i].by_ref().find(|p| !songs.contains(&song_key(&p.track)) && by.get(&artist_key(&p.track)).copied().unwrap_or(0) < 3) { Some(p) => { songs.insert(song_key(&p.track)); *by.entry(artist_key(&p.track)).or_default() += 1; credit[i] -= 1.0; out.push((p, names[i])); } None => open[i] = false }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pick(id: &str) -> Pick { Pick { track: Track { id: id.into(), title: format!("song {id}"), artist: format!("by {id}"), dur: 200, ..Default::default() }, score: 1.0, because: None, cluster: 0 } }
    fn world() -> Vec<(&'static str, Vec<Pick>)> { WAYS.iter().map(|w| (w.0, (0..30).map(|i| pick(&format!("{}{i}", w.0))).collect())).collect() }
    #[test]
    fn every_way_has_its_share() {
        let l = blend(world(), &HashMap::new(), 30); assert_eq!(l.len(), 30); let n = |k: &str| l.iter().filter(|x| x.1 == k).count(); assert!(WAYS.iter().all(|w| n(w.0) >= 1)); assert!(n("close") > n("bold") * 2, "{} {}", n("close"), n("bold"));
        let liked = HashMap::from([("bold".to_string(), (30.0, 0.0)), ("close".to_string(), (0.0, 30.0))]); let l = blend(world(), &liked, 30); let n = |k: &str| l.iter().filter(|x| x.1 == k).count(); assert!(n("bold") > n("close") * 2, "{} {}", n("bold"), n("close")); assert!(n("close") >= 1);
    }
    #[test]
    fn a_song_comes_once() { let mut w = world(); w[1].1 = w[0].1.clone(); let l = blend(w, &HashMap::new(), 100); let k: HashSet<&str> = l.iter().map(|x| x.0.track.id.as_str()).collect(); assert_eq!(k.len(), l.len()); assert!(l.len() >= 100); }
    #[test]
    fn outcomes_are_counted() {
        let led = HashMap::from([("a".to_string(), "deep".to_string()), ("b".to_string(), "deep".to_string()), ("c".to_string(), "bold".to_string())]);
        let sig = HashMap::from([("a".to_string(), Signal { liked: Some(1), finished: 1.0, ..Default::default() }), ("c".to_string(), Signal { skipped: 1.0, ..Default::default() })]);
        let r = record(&led, &sig); assert!(r["deep"].0 > 2.0 && r["deep"].1 == 0.0); assert_eq!(r["bold"], (0.0, 1.0));
    }
}
