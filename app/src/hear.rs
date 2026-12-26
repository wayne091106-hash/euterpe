//! Finding out what is playing: by asking, by comparing with songs already heard, and from humming.
//! What could not be named is kept and asked about again later.
use crate::{player::view, App};
use anyhow::{anyhow, bail, Result};
use euterpe_core::{ear, import, model::Track, now_ms, recognize::{self, Plan, Take}, score, stream::Buffer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::{atomic::Ordering::Relaxed, Arc}, time::Duration};

/// One recording nobody could name yet.
#[derive(Clone, Serialize, Deserialize)]
struct Open { at: i64, secs: f32, system: bool, /// How often the whole recording has been asked about, and when last.
    tries: u32, last: i64 }
const KEEP: usize = 40;
const HOUR: i64 = 3_600_000;

impl App {
    fn takes(&self) -> Vec<Open> { self.db.kv("takes").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
    fn set_takes(&self, l: &[Open]) { if let Ok(s) = serde_json::to_string(l) { let _ = self.db.set_kv("takes", &s); } }
    fn take_file(&self, at: i64) -> PathBuf { self.dir.join("takes").join(format!("{at}.wav")) }
    fn keep_take(&self, pcm: &[f32], system: bool, asked: bool) -> Option<i64> {
        let secs = pcm.len() as f32 / 16000.0; if secs < 3.5 || recognize::silent(pcm) { return None; } let at = now_ms(); let f = self.take_file(at);
        std::fs::create_dir_all(f.parent()?).ok()?; std::fs::write(&f, recognize::wav(pcm)).ok()?;
        let _one = self.keeping.lock(); let mut l = self.takes(); l.insert(0, Open { at, secs, system, tries: asked as u32, last: if asked { at } else { 0 } }); for o in l.drain(l.len().min(KEEP)..) { let _ = std::fs::remove_file(self.take_file(o.at)); } self.set_takes(&l); Some(at)
    }
    fn drop_take(&self, at: i64) { let _one = self.keeping.lock(); let mut l = self.takes(); l.retain(|o| o.at != at); self.set_takes(&l); let _ = std::fs::remove_file(self.take_file(at)); }
    /// Write down that a song was recognised.
    fn note_heard(&self, t: &Track, at: i64) -> Result<()> { self.db.put(std::slice::from_ref(t))?; let mut h: Vec<(i64, String)> = self.db.kv("heard").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); h.retain(|x| x.1 != t.id); h.push((at, t.id.clone())); h.sort_by_key(|x| -x.0); h.truncate(100); self.db.set_kv("heard", &serde_json::to_string(&h)?) }
    fn named(&self, m: &recognize::Match, at: i64) -> Result<Value> {
        let t = import::resolve(&self.client, &m.title, &m.artist).filter(|b| b.1 > 0.5).map(|b| b.0); if let Some(t) = &t { self.note_heard(t, at)?; }
        Ok(json!({"title": m.title, "artist": m.artist, "album": m.album, "track": t.as_ref().map(view)}))
    }
    fn known_song(&self, id: &str, at: i64) -> Result<Option<Value>> { let Some(t) = self.db.get(&[id.to_string()])?.remove(id) else { return Ok(None) }; self.note_heard(&t, at)?; Ok(Some(json!({"title": t.title, "artist": t.artist, "track": view(&t), "own": true}))) }

    pub fn listen(self: &Arc<Self>, a: &Value) -> Result<Value> {
        self.hush.store(false, Relaxed); let (e, mut n) = (self.emit.clone(), 0u32); let mode = a["mode"].as_str().unwrap_or("mic"); let hum = mode == "hum"; let (ids, songs) = self.db.ears()?;
        if hum && songs.is_empty() { bail!("no_songs"); }
        let plan = Plan { system: mode == "pc", secs: if hum { 18.0 } else { 30.0 }, ask: !hum };
        let take = recognize::listen(&self.agent, &plan, &self.hush, |l| { n += 1; if n % 3 == 0 { e("level", json!(l)); } }, &|x| ear::same(&ear::Heard::new(&recognize::slower(x)), &songs).map(|r| r.0))?;
        // Called off by leaving the page: nothing is wanted any more.
        if self.away.swap(false, Relaxed) { if !hum && take.found.is_none() { self.keep_take(&take.pcm, plan.system, false); } return Ok(Value::Null); }
        if hum { return self.hummed(&take, &ids, &songs); }
        if let Some(v) = take.own.map(|i| self.known_song(&ids[i], now_ms())).transpose()?.flatten() { return Ok(v); }
        if let Some(m) = &take.found { return self.named(m, now_ms()); }
        if recognize::silent(&take.pcm) { return Ok(json!({"no": if plan.system { "quiet_pc" } else { "quiet" }})); }
        // Short tries are asked about in full at once, everything else after a while.
        let kept = self.keep_take(&take.pcm, plan.system, !take.unasked); self.recheck(); Ok(json!({"no": if take.unasked { "unasked" } else { "unknown" }, "kept": kept}))
    }
    fn hummed(&self, take: &Take, ids: &[String], songs: &[ear::Trace]) -> Result<Value> {
        if recognize::silent(&take.pcm) { return Ok(json!({"no": "quiet"})); } let r = ear::hummed(&recognize::slower(&take.pcm), songs, 8); if r.is_empty() { return Ok(json!({"no": "short"})); }
        let m = self.db.get(&r.iter().map(|x| ids[x.0].clone()).collect::<Vec<_>>())?; let base = r[0].1; let lead = r.get(1).map_or(1.0, |x| x.1 - base);
        // Several uploads of one song answer the same question once.
        let mut seen = std::collections::HashSet::new(); let l: Vec<Value> = r.iter().filter_map(|(i, d, at)| { let t = m.get(&ids[*i])?; if !seen.insert(euterpe_core::taste::song_key(t)) { return None; } let mut v = view(t); v["at"] = json!((at * 1000.0) as u64); v["off"] = json!(d - base); Some(v) }).take(5).collect();
        Ok(json!({"hum": l, "sure": lead > 0.025, "of": songs.len()}))
    }
    /// The recordings still waiting for a name.
    pub fn open_takes(&self) -> Value { json!(self.takes().iter().filter(|o| self.take_file(o.at).exists()).map(|o| json!({"at": o.at, "secs": o.secs, "system": o.system, "tries": o.tries})).collect::<Vec<_>>()) }
    pub fn take_sound(&self, at: i64) -> Result<Value> { use base64::Engine as _; Ok(json!(format!("data:audio/wav;base64,{}", base64::engine::general_purpose::STANDARD.encode(std::fs::read(self.take_file(at)).map_err(|_| anyhow!("gone"))?)))) }
    pub fn forget_take(&self, at: i64) { self.drop_take(at); }
    /// Ask about one recording again, in several portions.
    pub fn ask_take(&self, at: i64) -> Result<Value> {
        let pcm = recognize::unwav(&std::fs::read(self.take_file(at)).map_err(|_| anyhow!("gone"))?);
        let (ids, songs) = self.db.ears()?; let h = pcm.chunks(160_000).filter(|c| c.len() > 48_000).find_map(|c| ear::same(&ear::Heard::new(&recognize::slower(c)), &songs)); drop(songs);
        if let Some(v) = h.map(|r| self.known_song(&ids[r.0], at)).transpose()?.flatten() { self.drop_take(at); return Ok(v); }
        let m = recognize::search(&self.agent, &pcm, &|| false)?;
        if let Some(m) = m { let v = self.named(&m, at)?; self.drop_take(at); return Ok(v); }
        let _one = self.keeping.lock(); let mut l = self.takes(); for o in &mut l { if o.at == at { o.tries += 1; o.last = now_ms(); } } self.set_takes(&l); Ok(Value::Null)
    }
    /// Go through the unnamed recordings in the background: soon after they were made, then ever more rarely.
    pub fn recheck(self: &Arc<Self>) {
        if self.asking.swap(true, Relaxed) { return; } let me = self.clone();
        let r = std::thread::Builder::new().name("recheck".into()).stack_size(1 << 20).spawn(move || {
            std::thread::sleep(Duration::from_secs(6));
            for o in me.takes() { let wait = match o.tries { 0 => 0, 1 => 60_000, 2 => HOUR, 3 => 24 * HOUR, 4..=8 => 7 * 24 * HOUR, _ => continue }; if now_ms() - o.last < wait { continue; }
                match me.ask_take(o.at) { Ok(Value::Null) => (me.emit)("takes", Value::Null), Ok(mut v) => { v["at"] = json!(o.at); (me.emit)("takes", v); } Err(e) if e.to_string() == "gone" => me.drop_take(o.at), Err(_) => break }
                std::thread::sleep(Duration::from_secs(20)); }
            me.asking.store(false, Relaxed);
        }); if r.is_err() { self.asking.store(false, Relaxed); }
    }
    /// How many songs can be recognised by ear, out of those liked.
    pub fn ear_state(&self) -> Result<Value> { let h = self.db.ear_ids()?; let l = self.db.liked()?; Ok(json!({"known": h.len(), "liked": l.len(), "of_liked": l.iter().filter(|t| h.contains(&t.id)).count(), "on": self.db.kv("teach").is_some()})) }
    /// Remember the sound of every song that is on this device. With `teach` set the liked songs are listened to as well, one at a time.
    pub fn learn(self: &Arc<Self>) {
        if self.learning.swap(true, Relaxed) { return; } let me = self.clone();
        let r = std::thread::Builder::new().name("learn".into()).stack_size(1 << 20).spawn(move || {
            #[cfg(windows)] unsafe { use windows_sys::Win32::System::Threading::*; SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); }
            let mut have = me.db.ear_ids().unwrap_or_default(); let dir = me.player.folder();
            let store = |id: &str, b: Arc<Buffer>| score::analyse(b).map(|(s, t)| { let _ = me.db.set_score(id, &s); let _ = me.db.set_ear(id, &t); }).is_ok();
            for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() { let p = f.path(); let Some(id) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".m4a")).filter(|i| i.len() == 11).map(String::from) else { continue }; if have.contains(&id) || f.metadata().map_or(true, |m| m.len() > 24 << 20) { continue; }
                if let Ok(b) = std::fs::read(&p) { store(&id, Buffer::from_bytes(b)); have.insert(id); std::thread::sleep(Duration::from_millis(1200)); } }
            let mut fails = 0; for t in me.db.liked().unwrap_or_default() { if me.db.kv("teach").is_none() || fails > 4 { break; } if have.contains(&t.id) || t.dur > 900 { continue; }
                // A file of the person's own is listened to right here.
                if let Some(b) = me.player.file_of(&t.id).and_then(|p| Buffer::file(&p.path).ok()) { if store(&t.id, b) { (me.emit)("ears", me.ear_state().unwrap_or_default()); } std::thread::sleep(Duration::from_millis(1200)); continue; } if euterpe_core::files::own(&t.id) { continue; }
                // Songs that are asked for come first, and the service is left alone when it wants to be.
                while me.player.busy() || me.client.resting().is_some() { std::thread::sleep(Duration::from_secs(5)); } me.client.turn();
                match me.client.audio(&t.id) { Ok(u) => { let b = Buffer::fetch(me.agent.clone(), u.url, u.len, None); for _ in 0..600 { if b.loaded() >= 1.0 || b.lost() { break; } std::thread::sleep(Duration::from_millis(200)); } if b.loaded() >= 1.0 && store(&t.id, b) { fails = 0; (me.emit)("ears", me.ear_state().unwrap_or_default()); } else { fails += 1; } } Err(e) => { if e.to_string() == "refused" { break; } if e.to_string() != "unplayable" { fails += 1; } } }
                std::thread::sleep(Duration::from_secs(12)); }
            me.learning.store(false, Relaxed); (me.emit)("ears", me.ear_state().unwrap_or_default());
        }); if r.is_err() { self.learning.store(false, Relaxed); }
    }
}
