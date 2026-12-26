//! Everything the interface can ask for.
use crate::{account, player::*, App};
use anyhow::{anyhow, bail, Result};
use euterpe_core::{blend, import, innertube::*, love, lyrics, model::*, names, now_ms, taste, titles};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, sync::{atomic::Ordering::Relaxed, Arc}};

fn arg<T: serde::de::DeserializeOwned>(a: &Value, k: &str) -> Result<T> { serde_json::from_value(a[k].clone()).map_err(|_| anyhow!("bad {k}")) }
fn views(t: &[Track]) -> Value { json!(t.iter().map(view).collect::<Vec<_>>()) }
fn item(i: &Item) -> Value { match i { Item::Track(t) => { let mut v = view(t); v["kind"] = json!("track"); v } i => serde_json::to_value(i).unwrap_or_default() } }
fn section(s: &Section) -> Value { json!({"title": s.title, "items": s.items.iter().map(item).collect::<Vec<_>>()}) }

impl App {
    /// Serve a saved copy at once when the network or the service is unavailable.
    fn kept(&self, key: &str, fresh_ms: i64, get: impl FnOnce() -> Result<Value>) -> Result<Value> {
        let k = if key.starts_with("l:") || key.starts_with("v:") { format!("k:{key}") } else { format!("k:{}:{key}", self.client.language()) }; let old = self.db.kv(&k).and_then(|s| serde_json::from_str::<(i64, Value)>(&s).ok());
        if let Some((t, v)) = &old { if now_ms() - t < fresh_ms { return Ok(v.clone()); } }
        match get() { Ok(v) => { let _ = self.db.set_kv(&k, &serde_json::to_string(&(now_ms(), &v))?); Ok(v) } Err(e) => match old { Some((t, mut v)) => { if v.is_object() { v["stale"] = json!(t); } Ok(v) } None => Err(e) } }
    }
    fn home(&self, a: &Value) -> Result<Value> {
        let (near, mut sig) = (self.db.near()?, self.db.signals()?);
        let ids: HashSet<String> = near.values().flatten().map(|x| x.0.clone()).chain(sig.keys().cloned()).collect();
        let tracks = self.db.get(&ids.into_iter().collect::<Vec<_>>())?; self.lean(&mut sig, &tracks, &near); // A song that was only a file and is not there any more cannot be offered.
        sig.retain(|k, _| !euterpe_core::files::own(k) || self.player.file_of(k).is_some()); let sig = sig;
        let w: HashMap<String, f32> = sig.iter().map(|(k, v)| (k.clone(), taste::worth(v))).collect();
        let groups = taste::clusters(&near, &w, &tracks, 6);
        let explore = a["explore"].as_f64().map(|x| x as f32).unwrap_or(self.player.settings.lock().explore);
        let salt = a["salt"].as_u64().unwrap_or(0) ^ (now_ms() / 86_400_000) as u64;
        let mut skip: HashSet<String> = HashSet::new();
        let opt = |cluster, limit, skip: &HashSet<String>| { let o = taste::Options { explore, limit, exclude: skip, now: now_ms(), salt, cluster, tune: Default::default() }; taste::recommend(&near, &sig, &tracks, &groups, &o) };
        let picks = opt(None, 25, &skip); skip.extend(picks.iter().map(|p| p.track.id.clone()));
        let mixes: Vec<Value> = groups.iter().enumerate().filter_map(|(i, g)| {
            let new = opt(Some(i), 24, &skip); if new.len() < 5 { return None; }
            // Two familiar songs, then one new: easy to leave running.
            let mut old: Vec<&Track> = g.seeds.iter().filter_map(|s| tracks.get(s)).filter(|t| taste::is_song(t)).take(24).collect(); let k = old.len().max(1); old.rotate_left((salt as usize * 7) % k);
            let (mut o, mut n, mut list) = (old.into_iter(), new.iter(), vec![]);
            while list.len() < 36 { let c = [o.next(), n.next().map(|p| &p.track)]; if c.iter().all(|x| x.is_none()) { break; } list.extend(c.into_iter().flatten()); }
            Some(json!({"id": i, "artists": g.artists, "tracks": list.into_iter().map(view).collect::<Vec<_>>()}))
        }).collect();
        // Songs they value but have not heard for a while.
        let mut again: Vec<(&String, f32)> = sig.iter().filter(|(_, s)| !s.blocked && s.liked.is_some() && now_ms() - s.last > 21 * 86_400_000).map(|(k, s)| (k, taste::worth(s) + shuffle(k, salt))).collect();
        again.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        let again: Vec<Track> = again.into_iter().filter_map(|(k, _)| tracks.get(k)).filter(|t| taste::is_song(t)).take(18).cloned().collect();
        let start = if sig.len() < 4 { self.kept("home", 6 * 3_600_000, || Ok(json!({"sections": self.client.browse("FEmusic_home")?.sections.iter().map(section).collect::<Vec<_>>()}))).unwrap_or(json!({"sections": []})) } else { json!({"sections": []}) };
        Ok(json!({"picks": picks.iter().map(|p| { let mut v = view(&p.track); if let Some(b) = p.because.as_ref().and_then(|b| tracks.get(b)) { v["because"] = view(b); } v }).collect::<Vec<_>>(),
            "mixes": mixes, "again": views(&again), "recent": views(&self.db.recent(18)?), "start": start["sections"], "learning": {"done": near.keys().filter(|k| sig.get(*k).is_some_and(|s| s.liked.is_some())).count(), "of": sig.values().filter(|s| s.liked.is_some()).count()}, "resting": self.client.resting()}))
    }
    /// Three ways to go on from the song that is playing. Every reason is a fact: a kind and, where needed, the song or date behind it.
    /// Reads the names of the library while the window is still opening.
    pub fn warm(&self) -> Result<()> { let near = self.db.near()?; let ids: HashSet<String> = near.into_values().flatten().map(|x| x.0).chain(self.db.signals()?.into_keys()).collect(); taste::warm(self.db.get(&ids.into_iter().collect::<Vec<_>>())?.values()); Ok(()) }
    fn ways(&self, a: &Value) -> Result<Value> {
        // Every song leads somewhere else, and the same song leads elsewhere tomorrow.
        let cur = self.player.current(); let salt = a["salt"].as_u64().unwrap_or(0) ^ (now_ms() / 86_400_000) as u64 ^ cur.iter().flat_map(|c| c.id.bytes()).fold(0u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64)); let mut near = self.db.near()?;
        if let Some(c) = &cur { if !near.contains_key(&c.id) { if let Ok(r) = self.client.radio(&c.id) { let _ = self.db.set_near(&c.id, &r); near = self.db.near()?; } } }
        let mut sig = self.db.signals()?; let ids: HashSet<String> = near.values().flatten().map(|x| x.0.clone()).chain(sig.keys().cloned()).collect(); let tracks = self.db.get(&ids.into_iter().collect::<Vec<_>>())?; taste::warm(tracks.values()); self.lean(&mut sig, &tracks, &near); let sig = sig;
        let mut used: HashSet<String> = cur.iter().map(taste::song_key).collect(); let mut take = |l: Vec<(Track, Value)>, n: usize| -> Vec<Value> { let mut by: HashMap<String, u32> = HashMap::new(); l.into_iter().filter(|(t, _)| taste::is_song(t) && used.insert(taste::song_key(t)) && { let c = by.entry(taste::artist_key(t)).or_default(); *c += 1; *c <= 3 }).take(n).map(|(t, w)| { let mut v = view(&t); v["why"] = w; v }).collect() };
        let like = cur.as_ref().map(|c| { let r: Vec<Track> = near.get(&c.id).into_iter().flatten().filter_map(|x| tracks.get(&x.0).cloned()).collect(); let who = taste::artist_key(c);
            // Songs already waiting are the honest answer to what comes next.
            let ready = self.player.lined_up(); if ready.is_empty() { taste::queue(&r, &near, &sig, &[(c.clone(), 1.0)], 0.1, &HashSet::from([c.id.clone()])) } else { ready }.into_iter().map(|t| { let w = if taste::artist_key(&t) == who { json!({"k": "singer"}) } else if sig.get(&t.id).is_some_and(|s| s.liked.is_some()) { json!({"k": "yours"}) } else { json!({"k": "close"}) }; (t, w) }).collect::<Vec<_>>() }).unwrap_or_default();
        let like = take(like, 20);
        let mut old: Vec<(&String, f32)> = sig.iter().filter(|(_, s)| !s.blocked && s.liked.is_some() && now_ms() - s.last > 21 * 86_400_000).map(|(k, s)| (k, taste::worth(s) + shuffle(k, salt) * 1.5)).collect(); old.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        // Without a past in this program there is nothing "long ago": then these are the ones never heard here.
        let heard = |k: &String| sig[k].finished > 0.0; let known = old.iter().filter(|x| heard(x.0)).count() >= 8; old.retain(|x| heard(x.0) == known);
        let old = take(old.into_iter().filter_map(|(k, _)| Some((tracks.get(k)?.clone(), if sig[k].finished > 0.0 { json!({"k": "last", "at": sig[k].last}) } else { json!({"k": "never"}) }))).collect(), 20);
        let w: HashMap<String, f32> = sig.iter().map(|(k, v)| (k.clone(), taste::worth(v))).collect(); let groups = taste::clusters(&near, &w, &tracks, 6); let none = HashSet::new();
        let bold = self.player.settings.lock().explore.max(0.4);
        let mut led: Vec<(String, String)> = self.db.kv("led").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); let went = blend::record(&led.iter().cloned().collect(), &sig);
        let new = blend::blend(blend::lists(&near, &sig, &tracks, &groups, &none, bold, salt, 30), &went, 40);
        let from: HashMap<String, &str> = new.iter().map(|x| (x.0.track.id.clone(), x.1)).collect();
        let new = take(new.into_iter().filter(|p| !sig.contains_key(&p.0.track.id)).map(|(p, way)| { let b = p.because.as_ref().and_then(|b| tracks.get(b)).map(view); let w = match way { "singer" => json!({"k": "more_by"}), "bold" if b.is_none() => json!({"k": "bold"}), _ => json!({"k": "because", "from": b}) }; (p.track, w) }).collect(), 20);
        // Which way brought a song is remembered, so its fate can be counted later.
        let had: HashSet<String> = led.iter().map(|x| x.0.clone()).collect(); let mut add: Vec<(String, String)> = new.iter().filter_map(|v| { let i = v["id"].as_str()?; (!had.contains(i)).then(|| (i.to_string(), from.get(i).copied().unwrap_or("close").to_string())) }).collect();
        if !add.is_empty() { add.append(&mut led); add.truncate(1500); let _ = self.db.set_kv("led", &serde_json::to_string(&add)?); }
        Ok(json!({"id": cur.map(|c| c.id), "ways": [{"k": "like", "tracks": like}, {"k": if known { "old" } else { "unheard" }, "tracks": old}, {"k": "new", "tracks": new}]}))
    }
    /// This year's records by the artists heard and saved most. Asked for once a day, one artist after the other.
    fn releases(&self) -> Result<Value> {
        self.kept("releases2", 86_400_000, || {
            let plays = self.db.play_counts()?; let mut by: HashMap<String, (f32, String)> = HashMap::new();
            for t in self.db.liked()? { if let Some(id) = t.artist_id.clone().filter(|x| x.starts_with("UC")) { let e = by.entry(id).or_insert_with(|| (0.0, String::new())); e.0 += 1.0 + plays.get(&t.id).copied().unwrap_or(0).min(5) as f32; } }
            let mut l: Vec<_> = by.into_iter().collect(); l.sort_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.0.cmp(&b.0)));
            // In the first weeks of a year last year's records are still new.
            let days = now_ms() / 86_400_000; let year = 1970 + (days as f64 / 365.2425) as i64; let from = if (days as f64) - ((year - 1970) as f64 * 365.2425) < 60.0 { year - 1 } else { year };
            let (mut out, mut seen, mut fails) = (vec![], HashSet::new(), 0);
            for (id, _) in l.into_iter().take(16) {
                let page = match self.client.browse(&id) { Ok(p) => p, Err(e) => { fails += 1; if fails > 2 { return Err(e); } continue } };
                let mut n = 0; for x in page.sections.iter().flat_map(|s| &s.items) { let Item::Album(k) = x else { continue }; let v = item(x); let when = v["sub"].as_str().and_then(|s| s.split(|c: char| !c.is_ascii_digit()).filter(|d| d.len() == 4).filter_map(|d| d.parse::<i64>().ok()).max()); if when.is_some_and(|y| y >= from) && n < 2 && seen.insert(k.id.clone()) { let mut v = v; v["by"] = json!(page.title); v["year"] = json!(when); out.push((n, v)); n += 1; } }
                if out.len() >= 12 { break; }
            }
            // One record from everyone first, then the second ones.
            out.sort_by_key(|x| x.0); Ok(json!(out.into_iter().map(|x| x.1).collect::<Vec<_>>()))
        })
    }
    fn versions(&self, t: &Track) -> Result<Value> {
        let c = titles::clean(&t.title, &t.artist, t.video);
        self.kept(&format!("v:{}", t.id), 30 * 86_400_000, || {
            let mut l = self.client.search_tracks(&c.name, F_SONGS)?; l.extend(self.client.search_tracks(&format!("{} cover", c.name), F_VIDEOS)?);
            let (mut seen, mut out) = (HashSet::from([titles::norm(&c.by)]), vec![]);
            for x in l { let q = titles::clean(&x.title, &x.artist, x.video); if x.id != t.id && titles::similar(&q.name, &c.name) > 0.8 && taste::is_song(&x) && (t.dur == 0 || x.dur == 0 || (0.6..1.6).contains(&(x.dur as f32 / t.dur as f32))) && seen.insert(titles::norm(&q.by)) { out.push(x); } }
            self.db.put(&out)?; Ok(views(&out))
        })
    }
    /// Songs already known here whose name or singer sounds like what was typed so far.
    pub fn sound(&self, q: &str) -> Result<Value> {
        let q = names::typed(q); if q.is_empty() { return Ok(json!([])); } let stamp = self.db.known_count()?;
        { let mut k = self.known.lock(); if k.0 != stamp {
            let liked: HashSet<String> = self.db.liked_ids()?.into_iter().collect(); let plays = self.db.play_counts()?; let mut l: Vec<(Value, names::Key, names::Key, f32)> = vec![];
            for t in self.db.own_tracks()? { let v = view(&t); let (n, b) = (names::key(v["name"].as_str().unwrap_or("")), names::key(v["by"].as_str().unwrap_or(""))); let w = if liked.contains(&t.id) { 0.0 } else { 6.0 } - (plays.get(&t.id).copied().unwrap_or(0) as f32).ln_1p(); l.push((v, n, b, w)); }
            *k = (stamp, l); } }
        let k = self.known.lock(); let mut out: Vec<(f32, &Value, &str)> = k.1.iter().filter_map(|(v, n, b, w)| { let (a, c) = (n.find(&q).map(|x| x as f32), b.find(&q).map(|x| x as f32 + 8.0)); let (s, at) = match (a, c) { (Some(a), Some(c)) if c < a => (c, "by"), (Some(a), _) => (a, "name"), (_, Some(c)) => (c, "by"), _ => return None }; Some((s + w, v, at)) }).collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0)); let mut seen = HashSet::new(); out.retain(|x| seen.insert((x.1["name"].as_str(), x.1["by"].as_str())));
        Ok(json!(out.into_iter().take(12).map(|(_, v, at)| { let mut v = v.clone(); v["hit"] = json!(at); v }).collect::<Vec<_>>()))
    }
    /// The title game: the next name starts on the sound the last one ended with. Without `say` the app takes its own turn.
    fn chain(&self, a: &Value) -> Result<Value> {
        let liked: HashSet<String> = self.db.liked_ids()?.into_iter().collect(); let used: HashSet<String> = arg::<Vec<String>>(a, "used").unwrap_or_default().into_iter().collect(); let (last, say) = (a["last"].as_str().unwrap_or(""), a["say"].as_str().map(str::trim).filter(|x| !x.is_empty()));
        let nk = |s: &str| titles::norm(s).into_iter().collect::<String>();
        let plain = |t: &Track| { let n = titles::clean(&t.title, &t.artist, t.video).name; (!n.contains(['·', '「', '【', '/', '|', '#']) && (2..=14).contains(&n.chars().count())).then_some(n) };
        let mut seen = HashSet::new(); let mut all: Vec<(Track, String, (Vec<String>, Vec<String>))> = self.db.all_tracks()?.into_iter().filter(taste::is_song).filter_map(|t| { let n = plain(&t)?; let e = names::ends(&n)?; Some((t, n, e)) }).collect();
        all.sort_by_key(|x| !liked.contains(&x.0.id)); all.retain(|x| seen.insert(nk(&x.1)));
        let mut first: HashMap<&str, usize> = HashMap::new(); for x in &all { if !used.contains(&nk(&x.1)) { for s in &x.2.0 { *first.entry(s).or_default() += 1; } } }
        let left = |e: &(Vec<String>, Vec<String>)| e.1.iter().map(|s| first.get(s.as_str()).copied().unwrap_or(0)).sum::<usize>(); let want = names::ends(last); let joins = |e: &(Vec<String>, Vec<String>)| want.as_ref().is_none_or(|w| w.1.iter().any(|s| e.0.contains(s)));
        let turn = |t: &Track, n: &str| { let e = names::ends(n); let c = n.chars().rev().find(|c| c.is_alphanumeric()); let mut v = view(t); v["name"] = json!(n); json!({"track": v, "key": nk(n), "left": e.as_ref().map(left).unwrap_or(0), "ch": c, "sound": e.filter(|_| c.is_some_and(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))).map(|e| e.1.iter().map(|p| names::zhuyin(p)).collect::<Vec<_>>())}) };
        if let Some(q) = say {
            let k = nk(q); let mut found = all.iter().find(|x| nk(&x.1) == k).map(|x| (x.0.clone(), x.1.clone()));
            if found.is_none() { found = self.client.search_tracks(q, F_SONGS)?.into_iter().filter(taste::is_song).filter_map(|t| { let n = titles::clean(&t.title, &t.artist, t.video).name; Some((t, n)) }).find(|x| titles::similar(&x.1, q) > 0.8); }
            let Some((t, n)) = found else { return Ok(json!({"no": "none"})) }; let Some(e) = names::ends(&n) else { return Ok(json!({"no": "none"})) }; let mut v = turn(&t, &n); if used.contains(&nk(&n)) { v["no"] = json!("used"); } else if !joins(&e) { v["no"] = json!("sound"); } else { self.db.put(&[t])?; } return Ok(v);
        }
        let mut l: Vec<_> = all.iter().filter(|x| !used.contains(&nk(&x.1)) && joins(&x.2) && (!last.is_empty() || liked.contains(&x.0.id))).collect(); if l.is_empty() { return Ok(json!({"no": "stuck"})); }
        if a["hint"].as_bool().unwrap_or(false) { let x = l[0]; return Ok(json!({"len": x.1.chars().count(), "by": titles::clean(&x.0.title, &x.0.artist, x.0.video).by})); }
        { use rand::seq::SliceRandom; l.shuffle(&mut rand::rng()); } let hard = a["hard"].as_bool().unwrap_or(false); l.sort_by_key(|x| { let n = left(&x.2); if hard { (n == 0) as usize * 1000 + n } else { 9usize.saturating_sub(n) + !liked.contains(&x.0.id) as usize } }); let x = l[0]; Ok(turn(&x.0, &x.1))
    }
    fn calendar(&self, from: i64) -> Result<Vec<Value>> { let l = self.db.calendar(from)?; let m = self.db.get(&l.iter().map(|x| x.2.clone()).collect::<Vec<_>>())?; Ok(l.into_iter().filter_map(|(d, n, i)| Some(json!({"day": d, "n": n, "top": view(m.get(&i)?)}))).collect()) }
    fn like(self: &Arc<Self>, t: &Track, on: bool, weight: f32, at: i64) -> Result<()> {
        self.db.like(t, on, weight, at)?;
        if self.player.settings.lock().push_likes && self.client.signed_in() && !euterpe_core::files::own(&t.id) { let (c, id) = (self.client.clone(), t.id.clone()); std::thread::spawn(move || { let _ = c.like(&id, on); }); }
        (self.emit)("library", json!({"liked": t.id, "on": on})); (self.emit)("state", self.player.state()); self.grow(); Ok(())
    }
    fn duels(&self) -> Vec<love::Duel> { love::duels(&self.db) }
    fn loves(&self, tracks: &HashMap<String, Track>, near: &taste::Near, sig: &HashMap<String, euterpe_core::db::Signal>, d: &[love::Duel]) -> Result<Vec<love::Love>> {
        love::of(&self.db, tracks, near, sig, d)
    }
    /// What is known about the own songs, as the answers and the listening show it.
    fn lean(&self, sig: &mut HashMap<String, euterpe_core::db::Signal>, tracks: &HashMap<String, Track>, near: &taste::Near) { if let Ok(l) = self.loves(tracks, near, sig, &self.duels()) { love::lean(sig, tracks, &l, now_ms(), Default::default()); } }
    /// The songs they probably love most, what speaks for each, and two to choose between.
    fn taste(&self, a: &Value) -> Result<Value> {
        let mut d = self.duels();
        let mut tracks: HashMap<String, Track> = self.db.own_tracks()?.into_iter().map(|t| (t.id.clone(), t)).collect(); let (near, sig) = (self.db.near()?, self.db.signals()?); let more: Vec<String> = near.values().flatten().map(|x| x.0.clone()).filter(|i| !tracks.contains_key(i)).collect::<HashSet<_>>().into_iter().collect(); tracks.extend(self.db.get(&more)?);
        let mut l = self.loves(&tracks, &near, &sig, &d)?; let mut last = Value::Null;
        if a["undo"].as_bool() == Some(true) { if let Some(x) = d.pop() { last = json!([x.0, x.1]); } }
        if let (Some(win), Some(lose)) = (a["win"].as_str(), a["lose"].as_str()) { let of = |k: &str| l.iter().position(|x| x.key == k); if let (Some(w), Some(o)) = (of(win), of(lose)) { d.push((win.into(), lose.into(), w < o)); } }
        if a["undo"].as_bool() == Some(true) || a["win"].is_string() { self.db.set_kv("duels", &serde_json::to_string(&d)?)?; l = self.loves(&tracks, &near, &sig, &d)?; }
        let one = |x: &love::Love| { let mut v = view(&x.track); v["key"] = json!(x.key); v["why"] = json!(x.reasons()); v };
        let pair = if let Some(p) = last.as_array() { p.iter().filter_map(|k| l.iter().find(|x| Some(x.key.as_str()) == k.as_str())).map(one).collect() } else { love::pair(&l, &d, a["salt"].as_u64().unwrap_or(now_ms() as u64) | 1).map(|(a, b)| vec![one(&l[a]), one(&l[b])]).unwrap_or_default() };
        let mut sig = sig; love::lean(&mut sig, &tracks, &l, now_ms(), Default::default()); let w: HashMap<String, f32> = sig.iter().map(|(k, v)| (k.clone(), taste::worth(v))).collect(); let place: HashMap<&str, usize> = l.iter().enumerate().map(|(i, x)| (x.key.as_str(), i)).collect();
        let kinds: Vec<Value> = if a["win"].is_string() { vec![] } else { taste::clusters(&near, &w, &tracks, 6).iter().filter_map(|g| { let mut s = HashSet::new(); let mut t: Vec<&Track> = g.seeds.iter().filter_map(|i| tracks.get(i)).filter(|t| taste::is_song(t) && s.insert(taste::song_key(t))).collect(); t.sort_by_key(|t| place.get(taste::song_key(t).as_str()).copied().unwrap_or(usize::MAX)); (t.len() >= 4).then(|| json!({"artists": g.artists, "tracks": t.into_iter().map(view).collect::<Vec<_>>()})) }).collect() };
        Ok(json!({"of": l.len(), "top": l.iter().take(50).map(one).collect::<Vec<_>>(), "pair": pair, "kinds": kinds, "asked": d.len(), "right": d.iter().filter(|x| x.2).count()}))
    }
    /// Look around the songs that are likely to be offered next: those that lead back to the person's own songs come forward.
    fn deepen(&self) {
        let day = (now_ms() / 86_400_000).to_string(); if self.db.kv("deep").is_some_and(|d| d == day) { return; }
        let go = || -> Result<Vec<String>> { let (near, mut sig) = (self.db.near()?, self.db.signals()?); if sig.values().filter(|s| s.liked.is_some()).count() < 12 { return Ok(vec![]); }
            let tracks = self.db.get(&near.values().flatten().map(|x| x.0.clone()).chain(sig.keys().cloned()).collect::<HashSet<_>>().into_iter().collect::<Vec<_>>())?; self.lean(&mut sig, &tracks, &near); let w: HashMap<String, f32> = sig.iter().map(|(k, v)| (k.clone(), taste::worth(v))).collect(); let groups = taste::clusters(&near, &w, &tracks, 6);
            Ok(blend::blend(blend::lists(&near, &sig, &tracks, &groups, &HashSet::new(), self.player.settings.lock().explore.max(0.4), 1, 60), &HashMap::new(), 160).into_iter().map(|x| x.0.track.id).filter(|i| !near.contains_key(i)).take(60).collect()) };
        let Ok(l) = go() else { return }; if l.is_empty() { return; } let mut bad = 0;
        for i in l { if self.importing.load(Relaxed) { return; } while self.player.busy() || self.client.resting().is_some() { std::thread::sleep(std::time::Duration::from_secs(5)); } std::thread::sleep(std::time::Duration::from_millis(1500)); self.client.turn(); match self.client.radio(&i) { Ok(r) if !r.is_empty() => { let _ = self.db.set_near(&i, &r); } Ok(_) => {} Err(_) => { bad += 1; if bad > 3 { return; } } } }
        let _ = self.db.thin_near(400); let _ = self.db.set_kv("deep", &day); (self.emit)("grown", json!({"left": 0}));
    }
    /// Learn what sits near each liked song, slowly, in the background.
    pub fn grow(self: &Arc<Self>) {
        if self.growing.swap(true, Relaxed) { return; }
        let me = self.clone();
        std::thread::Builder::new().name("grow".into()).stack_size(512 << 10).spawn(move || {
            let mut fails = 0;
            loop {
                let have = me.db.near().unwrap_or_default(); let todo: Vec<Track> = me.db.liked().unwrap_or_default().into_iter().filter(|t| !euterpe_core::files::own(&t.id) && !have.contains_key(&t.id) && !me.tried.lock().contains(&t.id)).collect(); drop(have);
                if todo.is_empty() || fails > 6 { break; }
                let n = todo.len();
                for (k, t) in todo.into_iter().enumerate() {
                    me.client.turn();
                    match me.client.radio(&t.id) { Ok(r) if !r.is_empty() => { let _ = me.db.set_near(&t.id, &r); fails = 0; } Ok(_) => { me.tried.lock().insert(t.id); } Err(_) => { fails += 1; if fails > 6 { break; } std::thread::sleep(std::time::Duration::from_secs(5)); } }
                    if k % 40 == 39 || k + 1 == n { (me.emit)("grown", json!({"left": n - k - 1})); }
                }
            }
            if fails <= 6 { me.deepen(); }
            me.growing.store(false, Relaxed);
        }).ok();
    }
    pub fn sync(self: &Arc<Self>) -> Result<Value> {
        let base = now_ms(); let n = self.db.merge_likes(&self.client.playlist("VLLM", true)?.tracks())?; let mut lists = 0;
        for l in self.client.browse_as("FEmusic_liked_playlists", true)?.sections.into_iter().flat_map(|s| s.items) { if let Item::Playlist(l) = l {
            if l.id == "VLLM" || !l.id.starts_with("VL") { continue; } self.client.turn();
            let Ok(p) = self.client.playlist(&l.id, true) else { continue }; let ts = p.tracks(); if ts.is_empty() { continue; }
            // One list that cannot be saved does not hold up the others.
            if let Ok(Some(_)) = self.db.merge_list(&l.id, &l.title, &ts) { lists += 1; }
        } }
        self.db.set_kv("synced", &base.to_string())?;
        (self.emit)("library", json!({})); self.grow(); Ok(json!({"liked": n, "lists": lists}))
    }

    pub fn call(self: &Arc<Self>, name: &str, a: Value) -> Result<Value> {
        let p = &self.player; let ok = Ok(Value::Null);
        match name {
            "state" => Ok(p.state()), "pos" => Ok(p.position()), "queue" => Ok(p.queue()),
            "home" => self.home(&a),
            "search" => { let q: String = arg(&a, "q")?; let f = match a["filter"].as_str() { Some("songs") => Some(F_SONGS), Some("videos") => Some(F_VIDEOS), Some("albums") => Some(F_ALBUMS), Some("artists") => Some(F_ARTISTS), Some("playlists") => Some(F_PLAYLISTS), _ => None }; let s = self.client.search(&q, f)?; Ok(json!(s.iter().map(section).collect::<Vec<_>>())) }
            "suggest" => Ok(json!(self.client.suggest(a["q"].as_str().unwrap_or(""))?)),
            "browse" => { let id: String = arg(&a, "id")?; self.kept(&format!("b:{id}"), 3_600_000, || { let p = if id.starts_with("VL") { self.client.playlist(&id, false)? } else { self.client.browse(&id)? }; Ok(json!({"title": p.title, "sub": p.sub, "about": p.about, "cover": p.cover, "sections": p.sections.iter().map(section).collect::<Vec<_>>()})) }) }
            "charts" => self.kept("charts", 6 * 3_600_000, || Ok(json!({"sections": self.client.charts()?.iter().map(section).collect::<Vec<_>>()}))),
            "releases" => { let mut v = self.releases()?; let no: HashSet<String> = self.db.blocked()?.into_iter().collect(); if let Some(l) = v.as_array_mut() { l.retain(|x| !no.contains(&format!("by:{}", titles::norm(x["by"].as_str().unwrap_or("")).into_iter().collect::<String>()))); } Ok(v) } "ways" => self.ways(&a), "follow" => { let t: Vec<Track> = arg(&a, "tracks")?; let _ = self.db.put(&t); p.follow(t, a["own"].as_bool()); ok }
            "versions" => self.versions(&arg(&a, "track")?),
            "play" => { let t: Vec<Track> = arg(&a, "tracks")?; let _ = self.db.put(&t); p.play(t, a["at"].as_u64().unwrap_or(0) as usize, a["shuffle"].as_bool().unwrap_or(false), a["own"].as_bool()); p.measure(); ok }
            "score" => Ok(p.score(&arg::<String>(&a, "id")?)),
            "swap" => { p.swap(arg(&a, "track")?, arg(&a, "lines").unwrap_or_default()); ok }
            "words" => { let t: Track = arg(&a, "track")?; let l = serde_json::to_value(p.words(&t)?)?; let _ = self.db.set_kv(&format!("k:l:{}", t.id), &serde_json::to_string(&(now_ms(), &l))?); Ok(l) }
            "preview" => { p.preview(arg(&a, "track").ok()); ok }
            "route" => { let (f, t): (Track, Track) = (arg(&a, "from")?, arg(&a, "to")?); let mut near = self.db.near()?;
                for x in [&f, &t] { if !near.contains_key(&x.id) { let r = self.client.radio(&x.id)?; self.db.set_near(&x.id, &r)?; near = self.db.near()?; } }
                let ids: Vec<String> = near.values().flatten().map(|x| x.0.clone()).chain(near.keys().cloned()).collect::<HashSet<_>>().into_iter().collect(); let tr = self.db.get(&ids)?;
                Ok(views(&taste::route(&near, &f.id, &t.id, &tr, 12).iter().filter_map(|i| tr.get(i).cloned()).collect::<Vec<_>>())) }
            "covers" => { // one song, several singers, starting from what is liked
                let near = self.db.near()?; let liked: HashSet<String> = self.db.liked_ids()?.into_iter().collect(); let ids: Vec<String> = near.values().flatten().map(|x| x.0.clone()).chain(liked.iter().cloned()).collect::<HashSet<_>>().into_iter().collect();
                let mut g: HashMap<String, Vec<Track>> = HashMap::new(); for t in self.db.get(&ids)?.into_values().filter(taste::is_song) { let k = taste::song_key(&t); if k.chars().count() >= 2 { g.entry(k).or_default().push(t); } }
                let mut l: Vec<Vec<Track>> = g.into_values().filter_map(|mut v| { v.sort_by_key(|t| (!liked.contains(&t.id), t.id.clone())); let mut s = HashSet::new(); v.retain(|t| s.insert(taste::artist_key(t))); (v.len() >= 2 && liked.contains(&v[0].id)).then_some(v) }).collect();
                l.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].id.cmp(&b[0].id))); l.truncate(12); Ok(json!(l.iter().map(|v| views(v)).collect::<Vec<_>>())) }
            "prime" => { let t: Vec<Track> = arg(&a, "tracks")?; p.prime(t); ok }
            "radio" => { let t: Track = arg(&a, "track")?; p.play(vec![t], 0, false, Some(false)); ok }
            "enqueue" => { let t: Vec<Track> = arg(&a, "tracks")?; let _ = self.db.put(&t); let keys = p.enqueue(t, a["next"].as_bool().unwrap_or(false), a["after"].as_u64(), 1); p.measure(); Ok(json!(keys)) }
            "remove" => { p.remove(&arg::<Vec<u64>>(&a, "keys").or_else(|_| arg(&a, "key").map(|k| vec![k]))?); ok } "undo" => Ok(json!(p.undo())),
            "own" => { p.set_own(a["id"].as_str().unwrap_or(""), &a["set"])?; ok } "own_of" => Ok(serde_json::to_value(p.own(a["id"].as_str().unwrap_or("")))?),
            "medley" => { p.medley(a["on"].as_bool().unwrap_or(true)); ok }
            "aside" => Ok(views(&p.aside())), "set_aside" => { let t: Vec<Track> = arg(&a, "tracks")?; let _ = self.db.put(&t); p.set_aside(&t)?; ok }
            "until" => { let Some(end) = a["end"].as_i64() else { p.whenever(); return ok }; let mut pool: Vec<Track> = arg(&a, "tracks").unwrap_or_default(); if pool.is_empty() { pool = self.db.liked()?; } { use rand::seq::SliceRandom; pool.shuffle(&mut rand::rng()); }
                let last = match arg::<Track>(&a, "last") { Ok(t) => { let Some(m) = p.spot(&t, a["to"].as_str().unwrap_or("end")) else { bail!("no_hook") }; let _ = self.db.put(std::slice::from_ref(&t)); Some((t, m)) } Err(_) => None }; let off = p.until(end, pool, last); Ok(json!({"off": off, "queue": p.queue()})) }
            "chain" => self.chain(&a), "party" => crate::side::party(self, a["on"].as_bool()),
            "sound" => self.sound(a["q"].as_str().unwrap_or("")),
            "calendar" => Ok(json!(self.calendar(a["from"].as_i64().unwrap_or(0))?)),
            "day" => Ok(json!(self.db.heard_between(arg(&a, "from")?, arg(&a, "to")?)?.iter().map(|(at, f, t)| { let mut v = view(t); v["at"] = json!(at); v["heard"] = json!(f); v }).collect::<Vec<_>>())),
            "story" => { let (first, last, n, months) = self.db.story(a["id"].as_str().unwrap_or(""))?; Ok(json!({"first": first, "last": last, "count": n, "months": months, "own": p.own(a["id"].as_str().unwrap_or("")), "score": p.score(a["id"].as_str().unwrap_or(""))})) }
            "set_lyrics" => { let id: String = arg(&a, "id")?; let k = format!("ol:{id}"); if a["lyrics"].is_null() { self.db.drop_kv(&k)?; } else { let l: lyrics::Lyrics = arg(&a, "lyrics")?; self.db.set_kv(&k, &serde_json::to_string(&l)?)?; } ok } "move" => { p.shift(arg(&a, "key")?, arg(&a, "to")?); ok } "clear" => { p.clear(); ok }
            "jump" => { p.jump(arg(&a, "key")?); ok } "skip" => { p.skip(arg(&a, "by")?); ok } "toggle" => { p.toggle(); ok } "pause" => { p.pause(); ok } "resume" => { if !p.is_playing() { p.toggle(); } ok }
            "seek" => { p.seek(arg(&a, "ms")?); ok } "repeat" => { p.repeat(arg(&a, "mode")?); ok } "shuffle" => { p.shuffle(arg(&a, "on")?); ok } "sleep" => { p.sleep(&a["v"]); Ok(p.state()) }
            "embed" => { p.embed(&a); ok }
            "settings" => { let s = p.settings.lock(); let mut v = serde_json::to_value(&*s)?; v["signedIn"] = json!(self.client.signed_in()); v["version"] = json!(env!("CARGO_PKG_VERSION")); v["synced"] = json!(self.db.kv("synced")); Ok(v) }
            "set" => { { let mut s = p.settings.lock(); let mut v = serde_json::to_value(&*s)?; if let Some(o) = a.as_object() { for (k, x) in o { v[k] = x.clone(); } } *s = serde_json::from_value(v)?; if let Some(l) = s.ui["lang"].as_str() { self.client.set_language(l); } } p.apply(); p.save_settings(); if a.get("weave").is_some() { p.reweave(); } if a.get("speed").is_some() || a.get("volume").is_some() { (self.emit)("state", p.state()); } ok }
            "like" => { let t: Track = arg(&a, "track")?; let was = self.db.like_of(&t.id)?; let (at, w) = arg::<(i64, f32)>(&a, "was").unwrap_or((now_ms(), 1.0)); self.like(&t, a["on"].as_bool().unwrap_or(true), w, at)?; Ok(json!(was)) }
            "block" => { let t: Track = arg(&a, "track")?; let on = a["on"].as_bool().unwrap_or(true); let mut mark = 0; self.db.put(&[t.clone()])?;
                let who = taste::artist_key(&t); if a["singer"].as_bool() == Some(true) { if who.is_empty() { bail!("none"); } let k = format!("by:{who}"); self.db.set_kv(&k, view(&t)["by"].as_str().unwrap_or(""))?; self.db.block(&k, on)?; if on { mark = p.shun(&|x| taste::artist_key(x) == who && !self.db.is_liked(&x.id).unwrap_or(false)); } }
                else { self.db.block(&t.id, on)?; if on { mark = p.shun(&|x| x.id == t.id); } } Ok(json!(mark)) }
            "unblock" => { self.db.block(a["id"].as_str().unwrap_or(""), false)?; ok }
            "blocked" => { let l = self.db.blocked()?; let m = self.db.get(&l)?; Ok(json!({"songs": l.iter().filter_map(|i| m.get(i)).map(view).collect::<Vec<_>>(), "singers": l.iter().filter(|i| i.starts_with("by:")).map(|i| json!({"id": i, "name": self.db.kv(i).filter(|n| !n.is_empty()).unwrap_or_else(|| i[3..].into())})).collect::<Vec<_>>()})) }
            "local" => Ok(views(&p.local())),
            // Every song heard to the half since `from`: the songs once, then moment and number.
            "sky" => { let l = self.db.heard_between(arg(&a, "from")?, now_ms() + 60_000)?; let l = &l[l.len().saturating_sub(4000)..]; let (mut at, mut ts) = (HashMap::new(), vec![]); let marks: Vec<(i64, usize)> = l.iter().map(|(w, _, t)| (*w, *at.entry(t.id.clone()).or_insert_with(|| { ts.push(view(t)); ts.len() - 1 }))).collect(); Ok(json!({"songs": ts, "marks": marks})) }
            "liked" => { let c = self.db.play_counts()?; let bpm = self.db.tempos()?; Ok(json!(self.db.liked()?.iter().map(|t| { let mut v = view(t); v["plays"] = json!(c.get(&t.id).copied().unwrap_or(0)); if let Some(b) = bpm.get(&t.id) { v["bpm"] = json!(b.round()); } v }).collect::<Vec<_>>())) }
            "liked_ids" => Ok(json!(self.db.liked_ids()?)),
            "recent" => Ok(views(&self.db.recent(100)?)),
            "taste" => self.taste(&a),
            "stats" => { let since = now_ms() - a["days"].as_i64().unwrap_or(30) * 86_400_000; let by = self.db.top_artists(since, 10)?; Ok(json!({"top": views(&self.db.most_played(since, 50)?), "artists": by.into_iter().map(|(n, c, v)| json!({"name": n, "plays": c, "cover": v})).collect::<Vec<_>>(), "days": self.db.daily(30)?})) }
            "playlists" => Ok(json!(self.db.playlists()?)), "playlist" => { let bpm = self.db.tempos()?; Ok(json!(self.db.playlist(arg(&a, "id")?)?.iter().map(|t| { let mut v = view(t); if let Some(b) = bpm.get(&t.id) { v["bpm"] = json!(b.round()); } v }).collect::<Vec<_>>())) } "lists_of" => Ok(json!(self.db.lists_of(a["id"].as_str().unwrap_or(""))?)),
            "new_playlist" => { let id = self.db.new_playlist(a["name"].as_str().unwrap_or(""))?; if let Ok(t) = arg::<Vec<Track>>(&a, "tracks") { self.db.add_to(id, &t)?; } Ok(json!(id)) }
            "rename_playlist" => { self.db.rename_playlist(arg(&a, "id")?, a["name"].as_str().unwrap_or(""))?; ok } "reorder" => { self.db.reorder(arg(&a, "id")?, a["track"].as_str().unwrap_or(""), arg(&a, "to")?)?; ok } "gone" => Ok(json!(self.db.gone()?.into_iter().map(|(id, name, n, at)| json!({"id": id, "name": name, "count": n, "at": at})).collect::<Vec<_>>())), "regain" => Ok(json!(self.db.regain(arg(&a, "id")?)?)),
            "delete_playlist" => { self.db.delete_playlist(arg(&a, "id")?)?; ok }
            "set_cover" => { let d = a["data"].as_str().unwrap_or(""); if !d.starts_with("data:image/") || d.len() > 400_000 { bail!("cover"); } self.db.set_kv(&format!("pc:{}", arg::<i64>(&a, "id")?), d)?; ok }
            "add_to" => { self.db.add_to(arg(&a, "id")?, &arg::<Vec<Track>>(&a, "tracks")?)?; ok } "remove_from" => { self.db.remove_from(arg(&a, "id")?, a["track"].as_str().unwrap_or(""))?; ok }
            "lyrics" => { let t: Track = arg(&a, "track")?; if let Some(l) = self.db.kv(&format!("ol:{}", t.id)).and_then(|s| serde_json::from_str::<Value>(&s).ok()) { return Ok(l); }
                // Words that lie beside the file, or in it, were put there on purpose. Without times they only serve when nothing better is found.
                let here = p.file_of(&t.id).and_then(|f| euterpe_core::files::words(&f.path)); if let Some(l) = here.as_ref().filter(|l| l.synced) { return Ok(serde_json::to_value(l)?); }
                self.kept(&format!("l:{}", t.id), 90 * 86_400_000, || Ok(serde_json::to_value(lyrics::find(&self.client, &self.agent, &t)?)?)).or_else(|e| here.map(|l| serde_json::to_value(l).map_err(Into::into)).unwrap_or(Err(e))).map(|v| { if !p.settings.lock().script { return v; } let Ok(mut l) = serde_json::from_value::<lyrics::Lyrics>(v.clone()) else { return v }; lyrics::written(&mut l.lines, &self.client.language()); serde_json::to_value(l).unwrap_or(v) }) }
            "listen" => self.listen(&a),
            "hush" => { self.away.store(a["away"].as_bool().unwrap_or(false), Relaxed); self.hush.store(true, Relaxed); ok }
            "takes" => Ok(self.open_takes()), "take_sound" => self.take_sound(arg(&a, "at")?), "take_ask" => self.ask_take(arg(&a, "at")?), "take_drop" => { self.forget_take(arg(&a, "at")?); ok }
            "ears" => self.ear_state(), "teach" => { if a["on"].as_bool().unwrap_or(true) { self.db.set_kv("teach", "1")?; self.learn(); } else { self.db.drop_kv("teach")?; } self.ear_state() }
            "heard" => { let h: Vec<(i64, String)> = self.db.kv("heard").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); let m = self.db.get(&h.iter().map(|x| x.1.clone()).collect::<Vec<_>>())?; Ok(json!(h.iter().filter_map(|x| m.get(&x.1)).map(view).collect::<Vec<_>>())) }
            "import_file" => {
                if self.importing.swap(true, Relaxed) { bail!("importing"); }
                let (e, c, db) = (self.emit.clone(), &self.client, &self.db);
                // While the service wants a pause nothing arrives, so the pause itself is reported.
                { let me = self.clone(); std::thread::spawn(move || { let mut was = None; while me.importing.load(Relaxed) { let r = me.client.rests("search"); if r != was { (me.emit)("import", json!({"resting": r})); was = r; } std::thread::sleep(std::time::Duration::from_millis(1000)); } }); }
                let r = import::file(c, db, a["name"].as_str().unwrap_or(""), a["text"].as_str().unwrap_or(""), &|n, of, t| e("import", json!({"n": n, "of": of, "track": t.map(view), "resting": c.rests("search")})));
                self.importing.store(false, Relaxed); let r = r?; self.grow(); (self.emit)("library", json!({})); let unsure: Vec<Value> = r.unsure.iter().map(|(q, l, taken)| json!({"raw": q, "picks": views(l), "taken": taken})).collect(); let mut v = serde_json::to_value(r)?; v["unsure"] = json!(unsure); Ok(v)
            }
            // What the interface read out of a Google export. Songs that an earlier import took for others are handed back for the person to decide.
            "import_takeout" => {
                let pack: euterpe_core::takeout::Pack = arg(&a, "pack")?; if self.importing.swap(true, Relaxed) { bail!("importing"); } let e = self.emit.clone();
                let r = euterpe_core::takeout::bring(&self.client, &self.db, pack, &|n, of, t| e("import", json!({"n": n, "of": of, "track": t.map(view)}))); self.importing.store(false, Relaxed); let r = r?; self.grow(); (self.emit)("library", json!({}));
                Ok(json!({"added": r.added, "plays": r.plays, "lists": r.lists, "missed": r.missed, "strays": r.strays.iter().map(|(t, m)| { let mut v = view(t); v["meant"] = m.as_ref().map(view).unwrap_or(Value::Null); v }).collect::<Vec<_>>()}))
            }
            // Several likes taken back at once, and given back as they were.
            "unlike_all" => { let ids: Vec<String> = arg(&a, "ids")?; let mut was = vec![]; let m = self.db.get(&ids)?; for i in &ids { if let (Some(l), Some(t)) = (self.db.like_of(i)?, m.get(i)) { was.push(json!([i, l.0, l.1])); self.db.like(t, false, 0.0, 0)?; } } (self.emit)("library", json!({})); Ok(json!(was)) }
            "relike_all" => { let l: Vec<(String, i64, f32)> = arg(&a, "was")?; let m = self.db.get(&l.iter().map(|x| x.0.clone()).collect::<Vec<_>>())?; for (i, at, w) in l { if let Some(t) = m.get(&i) { self.db.like(t, true, w, at)?; } } (self.emit)("library", json!({})); ok }
            // Songs and lists behind pasted addresses. Lists are saved, songs are handed back for the person to decide.
            "import_link" => {
                let l = import::links(a["url"].as_str().unwrap_or("")); if l.is_empty() { bail!("link"); } let (mut songs, mut lists) = (vec![], vec![]); let mut bad = None;
                for x in l.into_iter().take(60) { match x {
                    import::Link::Song(i) => { self.client.turn_soon("next"); match self.client.track(&i) { Ok(t) => songs.push(t), Err(e) => bad = Some(e) } }
                    import::Link::List(i) => match self.client.playlist(&format!("VL{i}"), false) { Ok(pg) => { let t = pg.tracks(); if t.is_empty() { bad = Some(anyhow!("empty")); continue; } let l = self.db.new_playlist(&pg.title)?; self.db.add_to(l, &t)?; lists.push(json!({"id": l, "name": pg.title, "added": t.len()})); } Err(e) => bad = Some(e) },
                } }
                if songs.is_empty() && lists.is_empty() { return Err(bad.unwrap_or_else(|| anyhow!("empty"))); } let _ = self.db.put(&songs); if !lists.is_empty() { (self.emit)("library", json!({})); }
                Ok(json!({"songs": views(&songs), "lists": lists}))
            }
            "copied" => Ok(views(&self.copied.lock())), "copied_drop" => { let mut l = self.copied.lock(); match a["id"].as_str() { Some(i) => l.retain(|t| t.id != i), None => l.clear() } ok }
            // What the account has played on YouTube Music, by day, without the songs that are already liked.
            "yt_history" => {
                let pg = self.client.browse_as("FEmusic_history", true)?; let mut seen = HashSet::new();
                let l: Vec<Value> = pg.sections.iter().filter_map(|s| { let t: Vec<Track> = s.items.iter().filter_map(|i| if let Item::Track(t) = i { seen.insert(t.id.clone()).then(|| t.clone()) } else { None }).collect(); (!t.is_empty()).then(|| { let _ = self.db.put(&t); json!({"title": s.title, "items": views(&t)}) }) }).collect(); if l.is_empty() { bail!("empty"); } Ok(json!(l))
            }
            "tape_save" => {
                let html = a["html"].as_str().unwrap_or(""); if html.is_empty() || html.len() > 28 << 20 { bail!("format"); }
                let name: String = a["name"].as_str().unwrap_or("").chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*.".contains(*c)).take(40).collect::<String>().trim().to_string(); let name = if name.is_empty() { "tape".to_string() } else { name };
                let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| std::path::PathBuf::from(h).join("Downloads")).filter(|d| d.is_dir()).unwrap_or_else(|| self.dir.clone());
                use std::io::Write; for n in 1..100 { let f = home.join(if n == 1 { format!("{name}.html") } else { format!("{name} {n}.html") }); if let Ok(mut o) = std::fs::File::options().write(true).create_new(true).open(&f) { o.write_all(html.as_bytes())?; return Ok(json!(f.to_string_lossy())); } } bail!("denied")
            }
            "export" => { let v = self.db.dump()?; let f = self.dir.join(format!("euterpe-{}.json", now_ms() / 1000)); let tmp = f.with_extension("part"); std::fs::write(&tmp, serde_json::to_vec_pretty(&v)?)?; std::fs::rename(&tmp, &f)?; Ok(json!(f.to_string_lossy())) }
            "folders" => Ok(self.folders()), "add_folder" => self.add_folder(arg(&a, "path")?), "drop_folder" => self.drop_folder(&arg::<std::path::PathBuf>(&a, "path")?), "scan" => { self.scan(); Ok(self.folders()) }
            "take_in" => { self.take_in(arg(&a, "paths")?); ok } "open_files" => self.open_files(arg(&a, "paths")?), "show_file" => { self.show_file(a["id"].as_str().unwrap_or(""))?; ok }
            "file_of" => Ok(p.file_of(a["id"].as_str().unwrap_or("")).map_or(Value::Null, |f| json!({"path": f.path, "name": f.path.file_name().map(|n| n.to_string_lossy().into_owned())}))),
            "files" => { let c = self.db.play_counts()?; let bpm = self.db.tempos()?; Ok(json!(self.db.filed()?.iter().map(|(t, r)| { let mut v = view(t); v["plays"] = json!(c.get(&t.id).copied().unwrap_or(0)); if let Some(b) = bpm.get(&t.id) { v["bpm"] = json!(b.round()); } v["root"] = json!(r); v }).collect::<Vec<_>>())) }
            "cache" => { let n: u64 = std::fs::read_dir(self.dir.join("audio"))?.flatten().filter_map(|e| Some(e.metadata().ok()?.len())).sum(); Ok(json!(n)) }
            "clear_cache" => { for e in std::fs::read_dir(self.dir.join("audio"))?.flatten() { if e.path().extension().is_some_and(|x| x == "m4a") { let _ = std::fs::remove_file(e.path()); } } ok }
            "cloud" => self.share_call(a["do"].as_str().unwrap_or("state"), &a), "sync" => self.sync(),
            "signout" => { account::forget(); self.client.set_cookie(None); ok }
            _ => bail!("unknown {name}"),
        }
    }
}
fn shuffle(s: &str, salt: u64) -> f32 { let mut h = salt ^ 0x9e3779b97f4a7c15; for b in s.bytes() { h = (h ^ b as u64).wrapping_mul(0x100000001b3); } (h >> 44) as f32 / (1u64 << 20) as f32 }
