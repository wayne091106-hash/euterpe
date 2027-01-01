//! Recommendation model. A graph of "what plays near what" is grown around the
//! person's own songs, then walked from the songs they value. Runs on the device.
use crate::{db::Signal, model::Track, titles};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub type Near = HashMap<String, Vec<(String, u32)>>;

#[derive(Clone, Debug, Serialize)]
pub struct Pick { pub track: Track, pub score: f32, /// The liked song that led here, if one stands out.
    pub because: Option<String>, pub cluster: usize }
#[derive(Clone, Debug, Serialize)]
pub struct Cluster { pub seeds: Vec<String>, pub artists: Vec<String>, pub weight: f32 }

pub struct Options<'a> { /// 0 familiar, 1 adventurous.
    pub explore: f32, pub limit: usize, pub exclude: &'a HashSet<String>, pub now: i64, pub salt: u64, pub cluster: Option<usize>, pub tune: Tune }
#[derive(Clone, Copy, Debug)]
pub struct Tune { /// Rank at which a neighbour counts half.
    pub half: f32, /// How strongly omnipresent songs are damped.
    pub damp: f32, pub artist: f32, pub spread: f32 }
impl Default for Tune { fn default() -> Self { Self { half: 30.0, damp: 0.0, artist: 0.75, spread: 0.3 } } }

fn closeness(rank: u32) -> f32 { 1.0 / (1.0 + rank as f32 / 10.0) }

/// How much one song says about the person. Likes are moderate; listening decides.
pub fn worth(s: &Signal) -> f32 {
    if s.blocked { return -2.0; }
    if let Some(w) = s.worth { return w; }
    let like = if s.liked.is_some() { s.weight.max(0.3) } else { 0.0 };
    like + (s.finished + 1.0).ln() * 0.9 - s.skipped * 0.45
}
/// Songs in the list of favourites count as kept, whether or not they were liked.
pub fn keep(sig: &mut HashMap<String, Signal>, best: &HashSet<String>, now: i64) { for id in best { let s = sig.entry(id.clone()).or_default(); if s.liked.is_none() { s.liked = Some(now - 90 * 86_400_000); s.weight = 1.0; } } }
/// How much the favourites weigh against songs that were only liked. `how`: 0 all alike, 1 the favourites more, 2 the favourites alone.
pub fn tier(sig: &mut HashMap<String, Signal>, best: &HashSet<String>, how: u8) {
    if best.is_empty() || how == 0 { return; }
    for (id, s) in sig.iter_mut().filter(|x| !x.1.blocked) { let w = worth(s); if w > 0.0 { s.worth = Some(w * if best.contains(id) { 1.25 } else if how == 1 { 0.45 } else { 0.0 }); } }
}
/// Names are read from titles with many patterns, and the same few thousand titles come up again and again.
struct Names { song: String, by: String, talk: bool }
static NAMES: std::sync::LazyLock<parking_lot::RwLock<HashMap<u64, std::sync::Arc<Names>>>> = std::sync::LazyLock::new(Default::default);
fn names(t: &Track) -> std::sync::Arc<Names> {
    use std::hash::{Hash, Hasher}; let mut h = std::hash::DefaultHasher::new(); (&t.title, &t.artist, t.video).hash(&mut h); let k = h.finish();
    if let Some(n) = NAMES.read().get(&k) { return n.clone(); }
    let n = std::sync::Arc::new(Names { song: read_song(t), by: read_artist(t), talk: t.video && WORDS.is_match(&t.title) }); let mut m = NAMES.write(); if m.len() > 24_000 { m.clear(); } m.insert(k, n.clone()); n
}
/// Reads many names at once. The first look at a library would otherwise wait a second for this.
pub fn warm<'a>(l: impl Iterator<Item = &'a Track>) {
    let l: Vec<&Track> = l.collect(); if l.len() < 64 { return; } let n = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    std::thread::scope(|s| for c in l.chunks(l.len().div_ceil(n)) { s.spawn(move || for t in c { names(t); }); });
}
pub fn artist_key(t: &Track) -> String { names(t).by.clone() }
pub fn song_key(t: &Track) -> String { names(t).song.clone() }
fn read_artist(t: &Track) -> String {
    let who = if t.video { titles::clean(&t.title, &t.artist, true).by } else { t.artist.clone() };
    titles::norm(who.split(['、', '/', '&', ',']).next().unwrap_or("")).into_iter().collect()
}
/// The person asked not to be offered this singer.
fn shunned(sig: &HashMap<String, Signal>, key: &str) -> bool { !key.is_empty() && sig.get(&format!("by:{key}")).is_some_and(|s| s.blocked) }
/// Long mixes, clips and spoken videos are not songs. The words only count for uploads: a release may be called "Chain Reaction".
static WORDS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| crate::titles::pattern(r"(?i)\b\d+\s*hours?\b|一小時|\d+\s*小時|\bplaylist\b|播放清單|合輯|作業用|\bbgm\b|\breactions?\s*(to\b|video|[|｜!！:：]|$)|\breacts?\s+to\b|教學|\btutorial\b|\btrailer\b|預告"));
pub fn is_song(t: &Track) -> bool {
    if !t.video { return t.dur == 0 || (45..=1200).contains(&t.dur); } (t.dur == 0 || (75..=540).contains(&t.dur)) && !names(t).talk
}
/// Same song in another upload should not appear twice.
fn read_song(t: &Track) -> String {
    // A release is called "Song - Remastered 2011": the song stands in front, unlike in an upload.
    let raw = match t.title.split_once(" - ") { Some((a, b)) if !t.video && !a.trim().is_empty() => if titles::norm(a) == titles::norm(&t.artist) { b } else { a }, _ => &t.title };
    let k: String = titles::norm(&titles::parse_in(raw, &t.artist).title).into_iter().collect(); if k.is_empty() { format!("{}#{}", t.title.trim(), t.artist) } else { k }
}
fn hash(s: &str, salt: u64) -> f32 {
    let mut h = 0xcbf29ce484222325u64 ^ salt;
    for b in s.bytes() { h = (h ^ b as u64).wrapping_mul(0x100000001b3); }
    h ^= h >> 33; h = h.wrapping_mul(0xff51afd7ed558ccd); h ^= h >> 33;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// A way from one song to another through songs that play near each other.
pub fn route(near: &Near, from: &str, to: &str, tracks: &HashMap<String, Track>, want: usize) -> Vec<String> {
    let mut adj: HashMap<&str, HashMap<&str, f32>> = HashMap::new();
    let mut degree: HashMap<&str, f32> = HashMap::new(); for l in near.values() { for (n, _) in l { *degree.entry(n).or_default() += 1.0; } }
    for (s, l) in near { for (n, r) in l { let c = 1.0 + *r as f32 / 12.0 + (degree[n.as_str()].ln() * 0.35).max(0.0); for (a, b) in [(s, n), (n, s)] { let e = adj.entry(a).or_default().entry(b).or_insert(c); if c < *e { *e = c; } } } }
    let ok = |id: &str| id == from || id == to || tracks.get(id).is_some_and(is_song);
    let mut dist: HashMap<&str, (f32, &str)> = HashMap::new(); let mut heap = std::collections::BinaryHeap::new();
    let Some((&start, _)) = adj.get_key_value(from) else { return vec![] }; dist.insert(start, (0.0, "")); heap.push((std::cmp::Reverse(0u32), start));
    while let Some((std::cmp::Reverse(d), x)) = heap.pop() { if x == to { break; } if d as f32 / 1000.0 > dist[x].0 + 0.01 { continue; }
        for (&n, c) in &adj[x] { if !ok(n) { continue; } let v = dist[x].0 + c; if dist.get(n).map_or(true, |o| v < o.0) { dist.insert(n, (v, x)); heap.push((std::cmp::Reverse((v * 1000.0) as u32), n)); } } }
    if !dist.contains_key(to) { return vec![]; }
    let mut path = vec![to]; while let Some(&(_, p)) = dist.get(path.last().unwrap()) { if p.is_empty() { break; } path.push(p); } path.reverse();
    // Fill long steps with songs that sit near both ends of the step.
    let key = |id: &str| tracks.get(id).map(song_key).unwrap_or_default(); let mut seen: HashSet<String> = path.iter().map(|p| key(p)).collect(); let mut stuck = HashSet::new();
    while path.len() < want {
        let Some((i, _)) = path.windows(2).enumerate().filter(|(_, w)| !stuck.contains(&(w[0], w[1]))).map(|(i, w)| (i, adj[w[0]].get(w[1]).copied().unwrap_or(9.0))).max_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        let (a, b) = (path[i], path[i + 1]);
        let mid = adj[a].iter().filter_map(|(n, x)| Some((*n, x + adj[b].get(n)?))).filter(|(n, _)| ok(n) && !path.contains(n) && !seen.contains(&key(n))).min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(y.0)));
        match mid { Some((n, _)) => { seen.insert(key(n)); path.insert(i + 1, n); } None => { stuck.insert((a, b)); } }
    }
    path.into_iter().map(String::from).collect()
}

/// Grouping compares every song with every other, so only this many, the best loved, decide the groups. The rest join the nearest one.
const CORE: usize = 1200;
/// Group the person's songs into tastes by shared neighbourhoods.
pub fn clusters(near: &Near, worth_of: &HashMap<String, f32>, tracks: &HashMap<String, Track>, max: usize) -> Vec<Cluster> {
    let mut seeds: Vec<&String> = near.keys().filter(|s| worth_of.get(*s).copied().unwrap_or(0.0) > 0.0).collect();
    if seeds.is_empty() { return vec![]; } let n = seeds.len().min(CORE);
    if seeds.len() > CORE { seeds.sort_by(|a, b| worth_of[*b].total_cmp(&worth_of[*a]).then(a.cmp(b))); } seeds[..n].sort();
    let mut df: HashMap<&str, f32> = HashMap::new();
    for s in &seeds { for (n, _) in &near[*s] { *df.entry(n).or_default() += 1.0; } }
    let all = seeds.len() as f32;
    let vecs: Vec<Vec<(&str, f32)>> = seeds.iter().map(|s| {
        let mut v: Vec<(&str, f32)> = near[*s].iter().filter(|(t, _)| t != *s).map(|(t, r)| (t.as_str(), closeness(*r) * (1.0 + all / df[t.as_str()]).ln())).collect();
        v.push((s, 3.0)); v.sort_by(|a, b| a.0.cmp(b.0)); v.dedup_by(|a, b| a.0 == b.0);
        let l = v.iter().map(|x| x.1 * x.1).sum::<f32>().sqrt(); v.iter_mut().for_each(|x| x.1 /= l); v
    }).collect();
    let keys: Vec<String> = seeds.iter().map(|s| tracks.get(*s).map(artist_key).unwrap_or_default()).collect();
    // Only songs that share a neighbour have anything in common, so go from neighbour to song and not from pair to pair.
    let mut at: HashMap<&str, Vec<(usize, f32)>> = HashMap::new(); for (i, v) in vecs[..n].iter().enumerate() { for (k, x) in v { at.entry(k).or_default().push((i, *x)); } }
    let mut by: HashMap<&str, Vec<usize>> = HashMap::new(); for (i, k) in keys[..n].iter().enumerate().filter(|k| !k.1.is_empty()) { by.entry(k).or_default().push(i); }
    let row = |i: usize| { let mut r = vec![0f32; n]; for (k, x) in &vecs[i] { for (j, y) in at.get(k).into_iter().flatten() { r[*j] += x * y; } } for j in by.get(keys[i].as_str()).into_iter().flatten() { r[*j] += 0.25; } r };
    let mut groups = merge(&mut (0..n).map(row).collect::<Vec<_>>(), max);
    let size: Vec<f32> = groups.iter().map(|g| g.len() as f32).collect();
    for i in n..seeds.len() { let r = row(i); let fit = |(g, l): (&Vec<usize>, &f32)| g.iter().filter(|j| **j < n).map(|j| r[*j]).sum::<f32>() / l / (l / n as f32 * 3.0 + 1.0);
        if let Some((k, s)) = groups.iter().zip(&size).map(fit).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) { if s >= 0.004 { groups[k].push(i); } } }
    let mut out: Vec<Cluster> = groups.into_iter().filter(|g| g.len() >= 3.min(n)).map(|g| {
        let mut by: HashMap<&str, (f32, String)> = HashMap::new();
        for &i in &g { if let Some(t) = tracks.get(seeds[i]).filter(|_| !keys[i].is_empty()) { let e = by.entry(&keys[i]).or_insert_with(|| (0.0, titles::clean(&t.title, &t.artist, t.video).by)); e.0 += worth_of[seeds[i]]; } }
        let mut a: Vec<_> = by.into_values().collect(); a.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        let mut s: Vec<String> = g.iter().map(|&i| seeds[i].clone()).collect();
        s.sort_by(|x, y| worth_of[y].total_cmp(&worth_of[x]).then(x.cmp(y)));
        Cluster { weight: s.iter().map(|x| worth_of[x]).sum(), seeds: s, artists: a.into_iter().take(4).map(|x| x.1).collect() }
    }).collect();
    out.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    out.truncate(max);
    out
}

/// Average-link agglomeration. Every row remembers its best partner, so a step looks at rows and not at all pairs.
fn merge(sim: &mut [Vec<f32>], max: usize) -> Vec<Vec<usize>> {
    let n = sim.len(); let mut groups: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect(); let mut alive = n;
    // Penalise lopsided growth so one taste does not swallow the rest.
    let score = |sim: &[Vec<f32>], g: &[Vec<usize>], i: usize, j: usize| sim[i][j] / ((g[i].len().max(g[j].len()) as f32 / n as f32) * 3.0 + 1.0);
    let find = |sim: &[Vec<f32>], g: &[Vec<usize>], i: usize| { let mut b = (-1.0f32, usize::MAX); for j in (0..i).filter(|j| !g[*j].is_empty()) { let s = score(sim, g, i, j); if s > b.0 { b = (s, j); } } b };
    let mut best: Vec<(f32, usize)> = (0..n).map(|i| find(sim, &groups, i)).collect();
    while alive > 1 {
        let mut bi = 0; let mut bs = -1.0; for i in 0..n { if !groups[i].is_empty() && best[i].0 > bs { bs = best[i].0; bi = i; } }
        if bs < 0.004 || (alive <= max && bs < 0.05) { break; } let bj = best[bi].1;
        let gi = std::mem::take(&mut groups[bi]); let (a, b) = (gi.len() as f32, groups[bj].len() as f32);
        for k in 0..n { let s = (sim[bi][k] * a + sim[bj][k] * b) / (a + b); sim[bj][k] = s; sim[k][bj] = s; }
        groups[bj].extend(gi); alive -= 1;
        for i in 0..n { if groups[i].is_empty() { continue; }
            if i == bj || best[i].1 == bi || best[i].1 == bj { best[i] = find(sim, &groups, i); }
            else if i > bj { let s = score(sim, &groups, i, bj); if s > best[i].0 || (s == best[i].0 && bj < best[i].1) { best[i] = (s, bj); } } }
    }
    groups.retain(|g| !g.is_empty()); groups
}

pub fn recommend(near: &Near, sig: &HashMap<String, Signal>, tracks: &HashMap<String, Track>, groups: &[Cluster], o: &Options) -> Vec<Pick> {
    let w: HashMap<&str, f32> = near.keys().map(|k| (k.as_str(), sig.get(k).map(worth).unwrap_or(0.0))).collect();
    let mut degree: HashMap<&str, f32> = HashMap::new();
    for l in near.values() { for (n, _) in l { *degree.entry(n).or_default() += 1.0; } }
    let mut artist: HashMap<String, f32> = HashMap::new();
    for (id, s) in sig { if let Some(t) = tracks.get(id) { *artist.entry(artist_key(t)).or_default() += worth(s); } }
    artist.remove("");
    let top_artist = artist.values().cloned().fold(1.0f32, f32::max).ln_1p();
    let in_group: HashMap<&str, usize> = groups.iter().enumerate().flat_map(|(i, g)| g.seeds.iter().map(move |s| (s.as_str(), i))).collect();
    struct Cand<'a> { s: f32, best: (f32, &'a str), per: HashMap<usize, f32> }
    let mut pool: HashMap<&str, Cand> = HashMap::new();
    for (seed, list) in near {
        let v = w[seed.as_str()]; if v == 0.0 { continue; }
        let g = in_group.get(seed.as_str()).copied().unwrap_or(usize::MAX);
        if o.cluster.is_some_and(|c| c != g) { continue; }
        for (n, r) in list {
            let x = v / (1.0 + *r as f32 / o.tune.half);
            let c = pool.entry(n).or_insert(Cand { s: 0.0, best: (0.0, seed), per: HashMap::new() });
            c.s += x; if x > c.best.0 { c.best = (x, seed); }
            *c.per.entry(g).or_default() += x;
        }
    }
    let known: HashSet<String> = sig.keys().filter_map(|k| tracks.get(k)).map(song_key).collect();
    // Songs whose own surroundings are known tell more: how far they lead back to what the person keeps.
    let mine: HashMap<String, f32> = sig.iter().filter(|(_, s)| worth(s) > 0.0).filter_map(|(k, s)| Some((song_key(tracks.get(k)?), worth(s).min(1.5)))).collect();
    let back = |id: &str| near.get(id).filter(|_| !sig.contains_key(id)).map(|l| { let mut seen = HashSet::new(); l.iter().filter_map(|(n, r)| { let k = song_key(tracks.get(n)?); let v = mine.get(&k)?; seen.insert(k).then(|| v / (1.0 + *r as f32 / o.tune.half)) }).sum::<f32>() }).unwrap_or(0.0);
    let mut cands: Vec<(f32, String, usize, &str, &Track)> = pool.iter().filter_map(|(id, c)| {
        let t = tracks.get(*id)?;
        if o.exclude.contains(*id) || sig.contains_key(*id) || !is_song(t) || known.contains(&song_key(t)) { return None; }
        if c.s <= 0.0 { return None; }
        let key = artist_key(t); if shunned(sig, &key) { return None; }
        // Damp songs that sit next to everything.
        let near_s = (c.s / degree[*id].powf(o.tune.damp)).max(0.0).ln_1p();
        let fam = artist.get(&key).copied().unwrap_or(0.0);
        let a = fam.signum() * fam.abs().ln_1p() / top_artist;
        let fresh = if fam <= 0.0 { 1.0 } else { 0.0 };
        let day = hash(id, o.salt) - 0.5;
        let s = near_s + a * o.tune.artist * (1.0 - o.explore) + fresh * 0.55 * (o.explore - 0.3) + day * (0.12 + 0.35 * o.explore) + a.min(0.0) * 0.6 + back(id).ln_1p();
        let g = c.per.iter().max_by(|x, y| x.1.total_cmp(y.1)).map(|x| *x.0).unwrap_or(usize::MAX);
        Some((s, key, g, c.best.1, t))
    }).collect();
    cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.4.id.cmp(&b.4.id)));
    cands.truncate(o.limit * 12 + 60);
    // Greedy pick with diminishing returns per artist and per taste.
    let (mut out, mut by_a, mut by_g, mut songs): (Vec<Pick>, HashMap<String, f32>, HashMap<usize, f32>, HashSet<String>) = Default::default();
    while out.len() < o.limit && !cands.is_empty() {
        let total = out.len() as f32 + 1.0;
        let (i, _) = cands.iter().enumerate().map(|(i, c)| {
            let share = by_g.get(&c.2).copied().unwrap_or(0.0) / total;
            (i, c.0 - 0.35 * by_a.get(&c.1).copied().unwrap_or(0.0) - if o.cluster.is_none() { o.tune.spread * share } else { 0.0 })
        }).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let (s, key, g, seed, t) = cands.remove(i);
        if !songs.insert(song_key(t)) { continue; }
        *by_a.entry(key).or_default() += 1.0; *by_g.entry(g).or_default() += 1.0;
        out.push(Pick { track: t.clone(), score: s, because: tracks.get(seed).map(|t| t.id.clone()), cluster: g });
    }
    out
}

/// Order what plays next: stay close to the current song, lean on taste, react to this session.
pub fn queue(radio: &[Track], near: &Near, sig: &HashMap<String, Signal>, session: &[(Track, f32)], explore: f32, exclude: &HashSet<String>) -> Vec<Track> {
    let mut artist: HashMap<String, f32> = HashMap::new();
    for (t, f) in session { *artist.entry(artist_key(t)).or_default() += if *f >= 0.6 { 0.35 } else if *f < 0.2 { -0.7 } else { 0.0 }; }
    let mut support: HashMap<&str, f32> = HashMap::new();
    for (seed, l) in near { let v = sig.get(seed).map(worth).unwrap_or(0.0); if v != 0.0 { for (n, r) in l { *support.entry(n).or_default() += v * closeness(*r); } } }
    let mut c: Vec<(f32, String, &Track)> = radio.iter().enumerate().filter(|(_, t)| !exclude.contains(&t.id) && is_song(t) && !sig.get(&t.id).is_some_and(|s| s.blocked) && (crate::titles::kind(&t.title) & crate::titles::BACKING == 0 || sig.get(&t.id).is_some_and(|s| s.liked.is_some())) && (sig.get(&t.id).is_some_and(|s| s.liked.is_some()) || !shunned(sig, &artist_key(t)))).map(|(i, t)| {
        let own = sig.get(&t.id).map(worth).unwrap_or(0.0).clamp(-1.0, 1.5);
        let k = artist_key(t);
        (closeness(i as u32) + support.get(t.id.as_str()).copied().unwrap_or(0.0).max(0.0).ln_1p() * 0.4 + own * 0.45 * (1.0 - explore) + artist.get(&k).copied().unwrap_or(0.0).clamp(-1.5, 0.7), k, t)
    }).collect();
    let (mut out, mut seen, mut songs): (Vec<Track>, Vec<String>, HashSet<String>) = Default::default();
    while !c.is_empty() {
        let i = c.iter().enumerate().map(|(i, x)| (i, x.0 - seen.iter().rev().take(4).filter(|k| **k == x.1).count() as f32 * 0.5)).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
        let (_, k, t) = c.remove(i);
        if songs.insert(song_key(t)) { seen.push(k); out.push(t.clone()); }
    }
    out
}

/// Where songs are to be woven into a list the person chose: after every `every` of their own songs, counted from `from` or from the last one woven in.
/// `had`: how many of their own were heard since the last one woven in before `from`, so that choosing another song does not start the count again.
/// `own` tells for each place whether the song there is the person's. Only places behind `at` and within `ahead` songs are looked at; the end of the list is left to what follows it.
pub fn gaps(own: &[bool], from: usize, at: usize, every: usize, ahead: usize, had: usize) -> Vec<usize> {
    // Two of their own songs come first in any case.
    let (mut n, mut out) = (had.min(every.saturating_sub(2)), vec![]); if every == 0 { return out; }
    for k in from..own.len().saturating_sub(1).min(at + ahead) { if !own[k] { n = 0; continue; } n += 1; if n >= every && k > at && own[k + 1] { out.push(k + 1); n = 0; } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn favourites_weigh_more() {
        let mut sig: HashMap<String, Signal> = ["a", "b"].iter().map(|k| (k.to_string(), Signal { liked: Some(1), weight: 1.0, ..Default::default() })).collect(); let best = HashSet::from(["a".to_string(), "c".to_string()]);
        keep(&mut sig, &best, 100 * 86_400_000); assert!(sig["c"].liked.is_some()); let plain = worth(&sig["b"]);
        let mut one = sig.clone(); tier(&mut one, &best, 1); assert!(worth(&one["a"]) > worth(&one["b"]) && worth(&one["b"]) > 0.0 && worth(&one["c"]) == worth(&one["a"]));
        let mut two = sig.clone(); tier(&mut two, &best, 2); assert_eq!(worth(&two["b"]), 0.0); tier(&mut sig, &best, 0); assert_eq!(worth(&sig["b"]), plain);
    }
    #[test]
    fn woven_songs_keep_their_distance() {
        let l = vec![true; 20]; assert_eq!(gaps(&l, 0, 0, 4, 12, 0), vec![4, 8, 12]); assert_eq!(gaps(&l, 0, 0, 0, 12, 0), Vec::<usize>::new());
        // Starting in the middle of a list counts from there.
        assert_eq!(gaps(&l, 10, 10, 4, 12, 0), vec![14, 18]);
        // What is already woven in starts the count again, and the end is left alone.
        let mut w = l.clone(); w[4] = false; assert_eq!(gaps(&w, 0, 1, 4, 9, 0), vec![9]); assert_eq!(gaps(&l[..4], 0, 0, 4, 12, 0), Vec::<usize>::new());
        // A place that was missed is made up for, but never right behind the song that plays.
        assert_eq!(gaps(&l, 0, 7, 4, 6, 0)[0], 9);
        // What was heard before another song was chosen still counts, and two of the person's own come first.
        assert_eq!(gaps(&l, 10, 10, 6, 12, 1), vec![15]); assert_eq!(gaps(&l, 10, 10, 6, 12, 3), vec![13, 19]); assert_eq!(gaps(&l, 10, 10, 6, 12, 90), vec![12, 18]);
    }
    fn world() -> (Near, HashMap<String, Signal>, HashMap<String, Track>) {
        let (mut near, mut sig, mut tr) = (Near::new(), HashMap::new(), HashMap::new());
        let mut add = |id: &str, a: &str| { tr.insert(id.to_string(), Track { id: id.into(), title: format!("song {id}"), artist: a.into(), dur: 200, ..Default::default() }); };
        for g in ["x", "y"] { for i in 0..4 { let s = format!("{g}{i}"); add(&s, &format!("{g}artist{i}"));
            near.insert(s.clone(), (0..6).map(|k| (format!("{g}n{k}"), k)).collect()); sig.insert(s, Signal { liked: Some(0), weight: 0.6, ..Default::default() }); }
            for k in 0..6 { add(&format!("{g}n{k}"), &format!("{g}new{}", k / 3)); } }
        (near, sig, tr)
    }
    fn opt<'a>(e: &'a HashSet<String>) -> Options<'a> { Options { explore: 0.3, limit: 6, exclude: e, now: 0, salt: 1, cluster: None, tune: Tune::default() } }
    #[test]
    fn releases_keep_their_own_names() {
        let t = |title: &str, artist: &str| Track { id: title.into(), title: title.into(), artist: artist.into(), dur: 200, ..Default::default() }; let k = |a: &str| song_key(&t(a, "Queen"));
        assert_ne!(k("Bohemian Rhapsody - Remastered 2011"), k("Killer Queen - Remastered 2011")); assert_eq!(k("Killer Queen - Remastered 2011"), k("Killer Queen")); assert_eq!(k("Queen - Killer Queen"), k("Killer Queen")); assert_ne!(k("???"), k("!!!"));
    }
    #[test]
    fn one_artist_does_not_fill_the_queue() {
        let l: Vec<Track> = (0..40).map(|i| Track { id: format!("s{i}"), title: format!("song {i}"), artist: if i % 3 == 0 { "x".into() } else { format!("a{i}") }, dur: 200, ..Default::default() }).collect();
        let heard: Vec<(Track, f32)> = (0..8).map(|i| (l[i * 3].clone(), 1.0)).collect();
        let o = queue(&l, &Near::new(), &HashMap::new(), &heard, 0.3, &HashSet::new()); let run = o.windows(4).filter(|w| w.iter().all(|t| t.artist == "x")).count(); assert_eq!(run, 0, "{:?}", o.iter().map(|t| t.artist.as_str()).collect::<Vec<_>>());
    }
    #[test]
    fn route_connects() {
        let t: HashMap<String, Track> = (0..30).map(|i| (format!("s{i}"), Track { id: format!("s{i}"), title: format!("song {i}"), artist: "x".into(), dur: 200, ..Default::default() })).collect();
        let near: Near = (0..10).map(|i| (format!("s{}", i * 2), (0..5).map(|k| (format!("s{}", (i * 2 + k) % 30), k)).collect())).collect();
        let r = route(&near, "s0", "s18", &t, 12); assert_eq!((r.first().unwrap().as_str(), r.last().unwrap().as_str()), ("s0", "s18")); assert!(r.len() >= 6, "{r:?}");
        let mut u = r.clone(); u.sort(); u.dedup(); assert_eq!(u.len(), r.len()); assert!(route(&near, "s0", "nowhere", &t, 12).is_empty());
    }
    /// The plain form of `merge`, looking at every pair each time.
    fn slowly(sim: &mut [Vec<f32>], max: usize) -> Vec<Vec<usize>> {
        let n = sim.len(); let mut groups: Vec<Option<Vec<usize>>> = (0..n).map(|i| Some(vec![i])).collect(); let mut alive = n;
        while alive > 1 {
            let (mut bi, mut bj, mut bs) = (0, 0, -1.0);
            for i in 0..n { if let Some(gi) = &groups[i] { for j in 0..i { if let Some(gj) = &groups[j] { let s = sim[i][j] / ((gi.len().max(gj.len()) as f32 / n as f32) * 3.0 + 1.0); if s > bs { bs = s; bi = i; bj = j; } } } } }
            if bs < 0.004 || (alive <= max && bs < 0.05) { break; }
            let (gi, gj) = (groups[bi].take().unwrap(), groups[bj].take().unwrap()); let (a, b) = (gi.len() as f32, gj.len() as f32);
            for k in 0..n { let s = (sim[bi][k] * a + sim[bj][k] * b) / (a + b); sim[bj][k] = s; sim[k][bj] = s; }
            groups[bj] = Some([gj, gi].concat()); alive -= 1;
        }
        groups.into_iter().flatten().collect()
    }
    #[test]
    fn the_quick_way_groups_like_the_plain_one() {
        let mut x = 5u64; let mut r = move || { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 40) as f32 / (1u64 << 24) as f32 };
        for round in 0..60 { let n = 5 + round * 3; let mut s = vec![vec![0f32; n]; n]; for i in 0..n { for j in 0..i { let near = i % 5 == j % 5; let v = if r() < 0.3 { 0.0 } else if round % 3 == 0 { (r() * 4.0).floor() / 8.0 } else { r() * if near { 0.6 } else { 0.1 } }; s[i][j] = v; s[j][i] = v; } } let mut t = s.clone(); assert_eq!(merge(&mut s, 6), slowly(&mut t, 6), "{n}"); }
    }
    #[test]
    fn a_large_library_is_grouped_quickly() {
        let mut x = 9u64; let mut r = |n: u64| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 33) % n };
        let (mut near, mut w, mut t) = (Near::new(), HashMap::new(), HashMap::new()); for i in 0..5000u64 { let g = i % 4; let id = format!("s{i}"); near.insert(id.clone(), (0..50).map(|k| (format!("n{g}-{}", r(1500)), k)).collect()); w.insert(id.clone(), 0.5 + (i % 7) as f32 * 0.1); t.insert(id.clone(), Track { id, title: "t".into(), artist: format!("a{g}-{}", r(200)), ..Default::default() }); }
        let c = std::time::Instant::now(); let g = clusters(&near, &w, &t, 6); println!("5000 songs in {:?}: {:?}", c.elapsed(), g.iter().map(|g| g.seeds.len()).collect::<Vec<_>>()); assert!(c.elapsed().as_secs_f32() < 4.0); assert!((4..=6).contains(&g.len())); assert!(g.iter().map(|g| g.seeds.len()).sum::<usize>() > 4900);
        for c in &g { let k = |s: &String| s[1..].parse::<u64>().unwrap() % 4; assert!(c.seeds.iter().filter(|s| k(s) == k(&c.seeds[0])).count() * 100 > c.seeds.len() * 98); }
    }
    #[test]
    fn finds_both_tastes() {
        let (n, s, t) = world(); let w = s.iter().map(|(k, v)| (k.clone(), worth(v))).collect();
        let g = clusters(&n, &w, &t, 6); assert_eq!(g.len(), 2);
        let p = recommend(&n, &s, &t, &g, &opt(&HashSet::new()));
        assert_eq!(p.len(), 6); let x = p.iter().filter(|p| p.track.id.starts_with('x')).count(); assert!((2..=4).contains(&x), "{x}");
    }
    #[test]
    fn leading_back_counts() {
        let (mut n, s, t) = world(); let w = s.iter().map(|(k, v)| (k.clone(), worth(v))).collect(); let g = clusters(&n, &w, &t, 6);
        let last = recommend(&n, &s, &t, &g, &Options { limit: 12, ..opt(&HashSet::new()) }).pop().unwrap().track.id; n.insert(last.clone(), s.keys().enumerate().map(|(i, k)| (k.clone(), i as u32)).collect());
        assert_eq!(recommend(&n, &s, &t, &g, &Options { limit: 12, ..opt(&HashSet::new()) })[0].track.id, last);
    }
    #[test]
    fn blocked_and_skipped_sink() {
        let (n, mut s, t) = world();
        for i in 0..4 { s.insert(format!("y{i}"), Signal { skipped: 3.0, ..Default::default() }); }
        s.insert("xn0".into(), Signal { blocked: true, ..Default::default() });
        let p = recommend(&n, &s, &t, &[], &opt(&HashSet::new()));
        assert!(p.iter().all(|p| p.track.id != "xn0")); assert!(p.len() >= 3 && p.iter().all(|p| p.track.id.starts_with('x')));
    }
    #[test]
    fn a_singer_can_be_left_out() {
        let (n, mut s, t) = world(); let who = artist_key(&t["xn0"]); s.insert(format!("by:{who}"), Signal { blocked: true, ..Default::default() });
        let p = recommend(&n, &s, &t, &[], &opt(&HashSet::new())); assert!(!p.is_empty() && p.iter().all(|p| artist_key(&p.track) != who));
        let radio: Vec<Track> = (0..6).map(|k| t[&format!("xn{k}")].clone()).collect(); let q = queue(&radio, &n, &s, &[], 0.3, &HashSet::new()); assert!(!q.is_empty() && q.iter().all(|t| artist_key(t) != who));
        // What the person likes by that singer stays theirs.
        s.insert("xn1".into(), Signal { liked: Some(0), weight: 1.0, ..Default::default() }); let q = queue(&radio, &n, &s, &[], 0.3, &HashSet::new()); assert!(q.iter().any(|t| t.id == "xn1") && q.iter().all(|t| t.id != "xn0"));
    }
    #[test]
    fn mixes_are_not_songs() { let v = |s: &str| Track { title: s.into(), video: true, ..Default::default() };
        for s in ["2 Hour Piano BGM", "First Reaction to Faded", "Rainy Playlist"] { assert!(!is_song(&v(s)), "{s}"); } for s in ["Artist - Chain Reaction (Lyrics)", "24 Hour"] { assert!(is_song(&v(s)) || s == "24 Hour", "{s}"); }
        assert!(is_song(&Track { title: "Chain Reaction".into(), dur: 200, ..Default::default() })); assert!(!is_song(&Track { title: "x".into(), dur: 3600, ..Default::default() })); }
}
