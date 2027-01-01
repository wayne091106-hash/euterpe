//! The home page: stations, each a list that starts with one press. A station is told by its kind and the facts behind it, so the page can say in plain words what it holds.
use crate::{player::view, App};
use anyhow::Result;
use euterpe_core::{blend, db::Signal, files, model::Track, now_ms, taste};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const DAY: i64 = 86_400_000;
/// Everything a recommendation starts from: what lies near what, what is known about the person, and the songs themselves.
struct Known { near: taste::Near, sig: HashMap<String, Signal>, tracks: HashMap<String, Track>, best: HashSet<String> }
type Line = Vec<(Track, Value)>;

/// A number between 0 and 1 that stays the same for a song as long as `salt` does.
pub fn chance(s: &str, salt: u64) -> f32 { let mut h = salt ^ 0x9e3779b97f4a7c15; for b in s.bytes() { h = (h ^ b as u64).wrapping_mul(0x100000001b3); } (h >> 44) as f32 / (1u64 << 20) as f32 }
/// Every song once, and no singer more than `most` times or twice in a row.
fn spread(l: Line, n: usize, most: u32) -> Line {
    let (mut songs, mut by, mut out, mut wait): (HashSet<String>, HashMap<String, u32>, Line, Vec<(Track, Value)>) = Default::default();
    for x in l {
        if out.len() >= n { break; } if !taste::is_song(&x.0) || !songs.insert(taste::song_key(&x.0)) { continue; }
        let k = taste::artist_key(&x.0); let c = by.entry(k.clone()).or_default(); if !k.is_empty() && *c >= most { continue; } *c += 1;
        if !k.is_empty() && out.last().is_some_and(|p| taste::artist_key(&p.0) == k) { wait.push(x); continue; }
        out.push(x); if let Some(i) = wait.iter().position(|w| out.last().is_none_or(|p| taste::artist_key(&p.0) != taste::artist_key(&w.0))) { out.push(wait.remove(i)); }
    }
    out.extend(wait); out.truncate(n); out
}
/// How much a song belongs to this time of day: 1 within an hour and a quarter, less up to two hours away.
fn hour_fits(at: i64, now: i64, tz: i64) -> f32 { let m = |t: i64| (t / 60_000 + tz).rem_euclid(1440); let d = (m(at) - m(now)).abs(); match d.min(1440 - d) { 0..=75 => 1.0, 76..=120 => 0.5, _ => 0.0 } }

impl App {
    fn known_songs(&self) -> Result<Known> {
        let near = self.db.near()?; let mut sig = self.db.signals()?; let (best, heed) = self.player.best(); taste::keep(&mut sig, &best, now_ms());
        let ids: HashSet<String> = near.values().flatten().map(|x| x.0.clone()).chain(sig.keys().cloned()).collect(); let tracks = self.db.get(&ids.into_iter().collect::<Vec<_>>())?; taste::warm(tracks.values());
        self.lean(&mut sig, &tracks, &near); taste::tier(&mut sig, &best, heed);
        // A song that was only a file and is not there any more cannot be offered.
        sig.retain(|k, _| !files::own(k) || self.player.file_of(k).is_some()); Ok(Known { near, sig, tracks, best })
    }
    /// The stations of today. They stay as they are until the day turns, the person asks for others, or the measure of new songs is changed.
    pub fn stations(&self, a: &Value) -> Result<Value> {
        let k = self.known_songs()?; let now = now_ms(); let tz = a["tz"].as_i64().unwrap_or(0).clamp(-900, 900); let salt = a["salt"].as_u64().unwrap_or(0).wrapping_mul(0x9e37) ^ ((now / 60_000 + tz - 240) / 1440) as u64;
        let explore = a["explore"].as_f64().map(|x| x as f32).unwrap_or(self.player.settings.lock().explore).clamp(0.0, 1.0);
        let song = |id: &str| k.tracks.get(id).filter(|t| taste::is_song(t)); let yours = json!({"k": "yours"});
        let mut own: Vec<(&String, &Signal, f32)> = k.sig.iter().filter(|(id, s)| !s.blocked && s.liked.is_some() && song(id).is_some()).map(|(id, s)| (id, s, taste::worth(s))).filter(|x| x.2 > 0.0).collect(); own.sort_by(|a, b| a.0.cmp(b.0));
        let order = |f: &dyn Fn(&(&String, &Signal, f32)) -> Option<f32>, why: &dyn Fn(&Signal) -> Value| -> Line { let mut l: Vec<(f32, &String, &Signal)> = own.iter().filter_map(|x| Some((f(x)?, x.0, x.1))).collect(); l.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1))); l.into_iter().map(|(_, id, s)| (k.tracks[id].clone(), why(s))).collect() };
        // New songs, found in several ways. Which way brought a song is remembered, so its fate can be counted later.
        let w: HashMap<String, f32> = k.sig.iter().map(|(id, s)| (id.clone(), taste::worth(s))).collect(); let groups = taste::clusters(&k.near, &w, &k.tracks, 6); let none = HashSet::new();
        let mut led: Vec<(String, String)> = self.db.kv("led").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); let went = blend::record(&led.iter().cloned().collect(), &k.sig);
        let found = blend::blend(blend::lists(&k.near, &k.sig, &k.tracks, &groups, &none, explore.max(0.4), salt, 40), &went, 70);
        let way: HashMap<String, &str> = found.iter().map(|x| (x.0.track.id.clone(), x.1)).collect();
        let fresh: Line = found.into_iter().filter(|p| !k.sig.contains_key(&p.0.track.id)).map(|(p, way)| { let b = p.because.as_ref().and_then(|b| k.tracks.get(b)).map(view); let w = match way { "singer" => json!({"k": "more_by"}), "bold" if b.is_none() => json!({"k": "bold"}), _ => json!({"k": "because", "from": b}) }; (p.track, w) }).collect();
        // The first covers of a station are not those of another one, as far as there are enough songs.
        let mut shown: HashSet<String> = HashSet::new(); let mut out: Vec<Value> = vec![];
        let mut put = |kind: &str, l: Line, more: Value| { if l.len() < 5 { return vec![]; } let (mut a, b): (Line, Line) = l.into_iter().partition(|x| !shown.contains(&taste::song_key(&x.0))); a.extend(b); for x in a.iter().take(8) { shown.insert(taste::song_key(&x.0)); }
            let ids = a.iter().map(|x| x.0.id.clone()).collect(); let mut v = json!({"k": kind, "tracks": a.into_iter().map(|(t, w)| { let mut v = view(&t); v["why"] = w; v }).collect::<Vec<_>>()}); if let Some(m) = more.as_object() { for (k, x) in m { v[k] = x.clone(); } } out.push(v); ids };
        let rest = |s: &Signal| if now - s.last < 2 * DAY { 1.4 } else { 0.0 };
        // Their own songs and new ones in the measure they chose.
        let (mut mine, mut news) = (order(&|x| Some(x.2 + chance(x.0, salt) * 1.6 - rest(x.1)), &|_| yours.clone()).into_iter(), fresh.iter().cloned()); let (mut mix, mut due): (Line, f32) = (vec![], 0.5);
        while mix.len() < 80 { due += 0.1 + 0.8 * explore; let x = if due >= 1.0 { due -= 1.0; news.next().or_else(|| mine.next()) } else { mine.next().or_else(|| news.next()) }; let Some(x) = x else { break }; mix.push(x); }
        let mut offered: Vec<String> = put("you", spread(mix, 40, 4), Value::Null);
        // The favourites, or without such a list the songs that count most.
        let chosen = self.player.settings.lock().best.clone(); let list = self.db.best_list(&chosen)?.filter(|_| k.best.len() >= 5).and_then(|i| self.db.playlists().ok()?.into_iter().find(|p| p.id == i));
        match &list { Some(p) => put("best", spread(order(&|x| k.best.contains(x.0).then(|| chance(x.0, salt ^ 11) * 2.0 + x.2 * 0.4 - rest(x.1)), &|_| yours.clone()), 50, 5), json!({"name": p.name, "list": p.id, "of": k.best.len()})), None => put("top", spread(order(&|x| Some(x.2 * 2.0 + chance(x.0, salt ^ 11) - rest(x.1)), &|_| yours.clone()), 40, 4), Value::Null) };
        offered.extend(put("new", spread(fresh, 30, 3), Value::Null));
        // Kept, but not heard for three weeks. Without a past in this program there is nothing "long ago": then these are the ones never heard here.
        let old = |x: &(&String, &Signal, f32)| now - x.1.last > 21 * DAY; let past = own.iter().filter(|x| x.1.last > 0 && old(x)).count() >= 8;
        put(if past { "old" } else { "unheard" }, spread(order(&|x| (old(x) && (x.1.last > 0) == past).then(|| x.2 + chance(x.0, salt ^ 5) * 1.5), &|s| if s.last > 0 { json!({"k": "last", "at": s.last}) } else { json!({"k": "never"}) }), 30, 3), Value::Null);
        // What they usually play at this time of day, and what they play again and again these weeks.
        let mut times: HashMap<&str, (f32, f32, u32)> = HashMap::new(); let plays = self.db.heard_times()?;
        for (id, at) in &plays { let f = 0.5f32.powf((now - at).max(0) as f32 / (60 * DAY) as f32); let e = times.entry(id).or_default(); e.0 += f * hour_fits(*at, now, tz); e.1 += f; if now - at < 21 * DAY { e.2 += 1; } }
        let free = |id: &str| !k.sig.get(id).is_some_and(|s| s.blocked); let line = |f: &dyn Fn(&(f32, f32, u32)) -> f32, why: &dyn Fn(&(f32, f32, u32)) -> Value| -> Line { let mut l: Vec<(f32, &str, Value)> = times.iter().filter(|x| free(x.0)).map(|(id, x)| (f(x), *id, why(x))).filter(|x| x.0 > 0.0).collect(); l.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1))); l.into_iter().filter_map(|(_, id, w)| Some((song(id)?.clone(), w))).collect() };
        let hour = spread(line(&|x| if x.0 > 0.4 { x.0 * (x.0 / x.1).sqrt() } else { 0.0 }, &|_| yours.clone()), 30, 4); if hour.len() >= 10 { put("hour", hour, Value::Null); }
        let lately = spread(line(&|x| if x.2 >= 3 { x.2 as f32 } else { 0.0 }, &|x| json!({"k": "plays", "n": x.2})), 30, 5); if lately.len() >= 8 { put("lately", lately, Value::Null); }
        // One station for every taste: two familiar songs, then a new one.
        for (i, g) in groups.iter().enumerate() {
            let o = taste::Options { explore, limit: 20, exclude: &none, now, salt, cluster: Some(i), tune: Default::default() }; let new = taste::recommend(&k.near, &k.sig, &k.tracks, &groups, &o); if new.len() < 5 || g.artists.is_empty() { continue; }
            let mut old: Vec<&String> = g.seeds.iter().filter(|s| song(s).is_some() && w.get(*s).copied().unwrap_or(0.0) > 0.0).take(40).collect(); old.sort_by(|a, b| (w[*b] + chance(b, salt)).total_cmp(&(w[*a] + chance(a, salt)))); let (mut o, mut n, mut l) = (old.into_iter(), new.into_iter(), vec![]);
            while l.len() < 45 { let c = [o.next(), o.next()].into_iter().flatten().map(|i| (k.tracks[i].clone(), yours.clone())).chain(n.next().map(|p| { let b = p.because.as_ref().and_then(|b| k.tracks.get(b)).map(view); (p.track, json!({"k": "because", "from": b})) })).collect::<Vec<_>>(); if c.is_empty() { break; } l.extend(c); }
            put("taste", spread(l, 36, 6), json!({"id": i, "artists": g.artists}));
        }
        let had: HashSet<String> = led.iter().map(|x| x.0.clone()).collect(); let mut add: Vec<(String, String)> = offered.into_iter().filter(|i| !had.contains(i)).filter_map(|i| { let w = way.get(&i)?.to_string(); Some((i, w)) }).collect();
        if !add.is_empty() { let mut seen = HashSet::new(); add.retain(|x| seen.insert(x.0.clone())); add.append(&mut led); add.truncate(1500); let _ = self.db.set_kv("led", &serde_json::to_string(&add)?); }
        Ok(json!({"list": out, "learning": {"done": k.near.keys().filter(|i| k.sig.get(*i).is_some_and(|s| s.liked.is_some())).count(), "of": own.len()}}))
    }
    /// Where the song that is playing leads. What is lined up already is the honest answer.
    pub fn along(&self) -> Result<Value> {
        let Some(c) = self.player.current() else { return Ok(Value::Null) }; if !self.db.near()?.contains_key(&c.id) { if let Ok(r) = self.client.radio(&c.id) { let _ = self.db.set_near(&c.id, &r); } }
        let k = self.known_songs()?; let who = taste::artist_key(&c); let ready = self.player.lined_up();
        let l = if ready.is_empty() { let r: Vec<Track> = k.near.get(&c.id).into_iter().flatten().filter_map(|x| k.tracks.get(&x.0).cloned()).collect(); taste::queue(&r, &k.near, &k.sig, &[(c.clone(), 1.0)], 0.1, &HashSet::from([c.id.clone()])) } else { ready };
        let name = taste::song_key(&c); let l = l.into_iter().filter(|t| taste::song_key(t) != name).map(|t| { let w = if taste::artist_key(&t) == who { "singer" } else if k.sig.get(&t.id).is_some_and(|s| s.liked.is_some()) { "yours" } else { "close" }; (t, json!({"k": w})) }).collect();
        Ok(json!({"k": "like", "id": c.id, "tracks": spread(l, 25, 3).into_iter().map(|(t, w)| { let mut v = view(&t); v["why"] = w; v }).collect::<Vec<_>>()}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stations_keep_singers_apart() {
        let t = |id: &str, by: &str| (Track { id: id.into(), title: format!("song {id}"), artist: by.into(), dur: 200, ..Default::default() }, Value::Null);
        let l = spread(vec![t("a", "x"), t("b", "x"), t("c", "y"), t("d", "x"), t("e", "x"), t("a", "x")], 10, 3); let ids: Vec<&str> = l.iter().map(|x| x.0.id.as_str()).collect(); assert_eq!(ids, ["a", "c", "b", "d"]);
    }
    #[test]
    fn the_hour_goes_round_midnight() { let h = |h: i64, m: i64| (h * 60 + m) * 60_000; assert_eq!(hour_fits(h(23, 30), h(24, 20), 0), 1.0); assert_eq!(hour_fits(h(1, 0), h(23, 10), 0), 0.5); assert_eq!(hour_fits(h(12, 0), h(23, 0), 0), 0.0); assert_eq!(hour_fits(h(16, 0), h(40, 0), 480), 1.0); }
}
