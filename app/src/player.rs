//! Queue and playback. Runs without a window, so music continues when the interface is closed.
use euterpe_core::{db::Db, engine::*, files::{self, Place}, innertube::Client, model::Track, now_ms, stream::*, taste, titles, twin};
use parking_lot::{Mutex, ReentrantMutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Arc}, time::Duration};

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;
/// Tells whether the window that can hold the official player exists.
pub type Seen = Arc<dyn Fn() -> bool + Send + Sync>;
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry { pub key: u64, pub track: Track, /// Added by the player rather than the person.
    #[serde(default)] pub auto: bool, /// Asked for one by one: 1 by the person, 2 by a guest. 0 came along with a list.
    #[serde(default)] pub asked: u8 }
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat { #[default] Off, All, One }

#[derive(Default)]
struct Inner {
    list: Vec<Entry>, at: usize, repeat: Repeat, shuffle: bool, /// Numbers of the songs in the order they had before shuffling.
    order: Vec<u64>, key: u64, rev: u64,
    /// The load we are waiting for; older ones are ignored when they finish.
    want: u64, /// Counts how often the queue was replaced, so an answer meant for the old one is dropped.
    born: u64, /// What had been heard of the current song when the program ended.
    kept: Option<(u64, u64)>, /// How often the current song's address had to be renewed.
    renewed: (u64, u8), loading: bool, embed: bool, error: Option<String>,
    /// While loading: whether to play once it is there, where from, and the flag that calls it off.
    on: bool, from: u64, quit: Arc<AtomicBool>,
    /// A place being sought whose sound has not arrived yet.
    aim: Option<(u64, Arc<AtomicBool>)>,
    cur: Option<Arc<Source>>, next: Option<Next>, getting: Option<(u64, bool)>, paused_at: Option<u64>,
    session: Vec<(Track, f32)>, misses: u32, sleep: Option<Sleep>, embed_pos: (u64, u64, bool), /// When the official player last reported, and how much of it has been heard.
    told: i64, heard: u64, /// Heard of this song before it had to be opened again.
    carry: u64, /// The load whose listening has been written down.
    noted: u64, extending: bool, /// The queue ran out while more songs were being looked up, during this load.
    eager: Option<u64>, /// The entry that was already opened a second time.
    mended: Option<u64>, swap: u64, /// Plays in place of the current song.
    stand: Option<Track>,
    /// Where the current song should end, when only part of it is wanted.
    stop: Option<u64>, soft: bool, medley: bool, /// The queue is one of the person's own lists and may have songs woven in, counted from the entry with this number.
    woven: Option<u64>, /// Songs of the person's own heard since the last one from outside, before the queue was replaced.
    since: usize, weaving: bool, /// Rises when songs are to be woven in anew, so that a round begun before stops.
    weft: u64, until: Option<Until>, undo: Vec<Mark>, marks: u64, /// Where these songs come from, as the interface named it: a playlist, a station, a search.
    src: Value,
}
/// The queue as it was before a change.
struct Mark { list: Vec<Entry>, at: usize, pos: u64, shuffle: bool, order: Vec<u64>, until: Option<Until>, repeat: Repeat, src: Value }
/// What the official player may play for a song: the song itself, or uploads of it whose owner allows that. `looked`: the search for those has been done.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Stand { at: i64, looked: bool, list: Vec<Track> }
/// The following song, opened ahead of time.
struct Next { key: u64, id: String, token: u64, src: Arc<Source>, stop: Option<u64> }
/// The moment the music should end, and what may fill the time before it.
#[derive(Clone)]
struct Until { end: i64, pool: Vec<Track>, /// A song that has to reach this place at that moment.
    last: Option<(u64, u64)> }
/// What a person set for one song.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
/// `gain` in dB, above zero is louder.
pub struct Own { pub from: u64, pub to: u64, pub gain: f32, pub speed: f64, pub late: i64, pub note: String }
#[derive(Clone, Copy)]
enum Sleep { At(i64), Track, /// After the queue entry with this number.
    After(u64) }

pub struct Player {
    pub engine: Engine, client: Arc<Client>, db: Arc<Db>, cache: PathBuf, emit: Emit, seen: Seen, i: Mutex<Inner>, token: AtomicU64, trying: AtomicU64, side: Mutex<Option<Engine>>, agent: ureq::Agent, seeing: AtomicBool, timing: AtomicBool, /// Held while a command changes what plays, so two of them never mix. Taken before `i`, never while waiting for the network.
    turn: ReentrantMutex<()>,
    pub settings: Mutex<Settings>, /// Songs whose sound lies on this device as a file of the person's own.
    places: RwLock<HashMap<String, Place>>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings { pub volume: f32, pub speed: f64, /// Let the pitch follow the speed.
    pub tape_speed: bool, pub crossfade: u32, pub eq: [f32; 10], pub normalise: bool, pub autoplay: bool, pub explore: f32, /// After how many songs of an own list one from outside is woven in; 0 is never.
    pub weave: u8, pub tray: bool, pub cache_mb: u64, pub push_likes: bool, /// Offer songs whose YouTube address was copied.
    pub copied: bool, pub official: bool, /// Lyrics in the reader's own Chinese writing.
    pub script: bool, /// The list of favourites by the name it has on every device; empty finds it by what it is called, `-` is none.
    pub best: String, /// How the favourites weigh against songs that were only liked: 0 alike, 1 more, 2 alone.
    pub heed: u8, /// Fetch new versions by itself.
    pub renew: bool, /// Quality of the copy saved for listening without a connection.
    pub download_quality: euterpe_core::innertube::Quality, pub ui: Value }
impl Default for Settings { fn default() -> Self { Self { volume: 0.8, speed: 1.0, tape_speed: false, crossfade: 0, eq: [0.0; 10], normalise: true, autoplay: true, explore: 0.3, weave: 6, tray: true, cache_mb: 1024, push_likes: false, copied: true, /* Published installers start with YouTube's own player. */ official: option_env!("EUTERPE_OFFICIAL").is_some(), script: true, best: String::new(), heed: 1, renew: true, download_quality: euterpe_core::innertube::Quality::High, ui: json!({}) } } }

/// A track with display fields worked out.
pub fn view(t: &Track) -> Value {
    let c = titles::shown_as(t);
    let mut v = serde_json::to_value(t).unwrap_or_default();
    v["name"] = json!(c.name); v["by"] = json!(c.by); v["note"] = json!(if titles::norm(&c.note) == titles::norm(&c.name) { "" } else { &c.note }); v["verse"] = json!(c.verse); v
}

fn score_view(id: &str, s: &euterpe_core::score::Score) -> Value { json!({"id": id, "bpm": s.bpm, "beat": s.beat_ms, "sure": s.sure, "hook": s.hook_ms, "hook_len": s.hook_len, "loud": s.loud, "tone": s.tone}) }

impl Player {
    pub fn new(client: Arc<Client>, db: Arc<Db>, cache: PathBuf, emit: Emit, seen: Seen) -> Arc<Self> {
        let settings: Settings = db.kv("settings").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut i = Inner::default();
        if let Some((list, at, repeat, pos)) = db.kv("queue").and_then(|s| serde_json::from_str::<(Vec<Entry>, usize, Repeat, u64)>(&s).ok()) {
            i.key = list.iter().map(|e| e.key).max().unwrap_or(0); i.at = at.min(list.len().saturating_sub(1)); i.list = list; i.repeat = repeat; i.paused_at = Some(pos); i.kept = db.kv("part").and_then(|s| serde_json::from_str(&s).ok()); if let Some((on, order)) = db.kv("mixed").and_then(|s| serde_json::from_str::<(bool, Vec<u64>)>(&s).ok()) { i.shuffle = on; i.key = order.iter().copied().max().unwrap_or(0).max(i.key); i.order = order; } if let Some(s) = db.kv("woven") { let mut p = s.split(' '); i.woven = p.next().and_then(|x| x.parse().ok()); i.since = p.next().and_then(|x| x.parse().ok()).unwrap_or(0); }
        }
        i.src = db.kv("from").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let places = db.places().unwrap_or_default(); let p = Arc::new(Self { places: RwLock::new(places), engine: Engine::start(), client, db, cache, emit, seen, i: Mutex::new(i), token: AtomicU64::new(1), trying: AtomicU64::new(0), side: Mutex::new(None), agent: euterpe_core::innertube::agent(), seeing: AtomicBool::new(false), timing: AtomicBool::new(false), turn: ReentrantMutex::new(()), settings: Mutex::new(settings) });
        p.apply();
        let me = p.clone(); std::thread::Builder::new().name("player".into()).stack_size(512 << 10).spawn(move || me.run()).expect("thread");
        p
    }
    pub fn apply(&self) { let s = self.settings.lock().clone(); self.engine.volume(s.volume); self.engine.tape(s.tape_speed); self.engine.speed(self.pace()); self.engine.crossfade(s.crossfade); self.engine.eq(s.eq); }
    /// Speed of the current song: its own, or the general one.
    fn pace(&self) -> f64 { let s = self.settings.lock().speed; self.current().map(|t| self.own(&t.id).speed).filter(|x| *x > 0.0).unwrap_or(s) }
    pub fn save_settings(&self) { let s = serde_json::to_string(&*self.settings.lock()).unwrap_or_default(); let _ = self.db.set_kv("settings", &s); }
    fn save(&self) { let i = self.i.lock(); let from = i.at.saturating_sub(30); let mixed = serde_json::to_string(&(i.shuffle, &i.order)).unwrap_or_default(); let woven = i.woven.map(|k| format!("{k} {}", i.since)).unwrap_or_default(); let src = i.src.to_string(); let pos = self.place(&i); let s = serde_json::to_string(&(&i.list[from.min(i.list.len())..], i.at - from, i.repeat, pos)).unwrap_or_default();
        let part = if i.paused_at.is_some() { i.kept } else if i.noted == i.want { None } else { i.list.get(i.at).map(|e| (e.key, i.carry + if i.embed { i.heard } else if i.loading { 0 } else { self.engine.heard() })) }; drop(i); let _ = self.db.set_kv("queue", &s); let _ = self.db.set_kv("mixed", &mixed); let _ = self.db.set_kv("woven", &woven); let _ = self.db.set_kv("from", &src); let _ = self.db.set_kv("part", &serde_json::to_string(&part).unwrap_or_default()); }
    pub fn persist(&self) { self.save(); }
    /// Whether somebody can be looking.
    pub fn watched(&self) -> bool { (self.seen)() }

    fn run(self: Arc<Self>) {
        let mut n = 0u32;
        loop {
            let ev = self.engine.events.recv_timeout(Duration::from_millis(250));
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.step(ev.ok(), &mut n)));
        }
    }
    fn step(self: &Arc<Self>, ev: Option<Event>, n: &mut u32) {
            match ev {
                Some(Event::Started(t)) => self.started(t),
                Some(Event::Finished(t)) => { let now = self.i.lock().want == t; if now { self.leave(true); self.rest(); } }
                Some(Event::Failed(t)) => self.failed(t),
                Some(Event::Idle) => self.idle(),
                Some(Event::Unplugged) => { self.tell(); self.save(); }
                Some(Event::Mute) => { self.i.lock().error = Some("output".into()); self.tell(); }
                None => {
                    *n += 1; let n = *n; self.sleep_tick();
                    let over = { let mut i = self.i.lock(); let o = !i.loading && !i.embed && i.aim.is_none() && self.engine.token() == i.want && i.stop.is_some_and(|b| b > 0 && self.engine.is_playing() && self.engine.position() + 120 >= b); if o { i.stop = None; i.soft = true; } o };
                    if over { self.leave(false); self.idle(); }
                    // The official player reports every second. Silence means that nobody holds it.
                    let gone = { let mut i = self.i.lock(); let g = i.embed && i.embed_pos.2 && now_ms() - i.told > 12_000; if g { i.embed_pos.2 = false; } g }; if gone { self.tell(); }
                    if n % 4 == 0 && self.engine.is_playing() { (self.emit)("pos", self.position()); }
                    if n % 60 == 0 && (self.engine.is_playing() || { let i = self.i.lock(); i.embed && i.embed_pos.2 }) { self.save(); }
                }
            }
    }
    /// Where the current song is, whoever plays it.
    fn place(&self, i: &Inner) -> u64 { i.paused_at.or(i.embed.then_some(i.embed_pos.0)).or((i.loading || self.engine.token() < i.want).then_some(i.from)).or(i.aim.as_ref().map(|a| a.0)).unwrap_or_else(|| self.engine.position()) }
    pub fn position(&self) -> Value {
        let i = self.i.lock(); let (pos, known) = (self.place(&i), i.list.get(i.at).map(|e| e.track.dur as u64 * 1000).unwrap_or(0));
        if i.embed { return json!({"pos": pos, "dur": i.embed_pos.1, "playing": i.embed_pos.2, "waiting": false, "loaded": 1.0, "away": false}); }
        if i.paused_at.is_some() { return json!({"pos": pos, "dur": known, "playing": false, "waiting": false, "loaded": 0.0, "away": false}); }
        if !i.loading && self.engine.token() < i.want { let on = self.engine.is_playing(); return json!({"pos": pos, "dur": known, "playing": on, "waiting": on, "loaded": 0.0, "away": false}); }
        if i.loading { return json!({"pos": pos, "dur": known, "playing": i.on, "waiting": i.on, "loaded": 0.0, "away": i.error.as_deref() == Some("offline")}); }
        // `away`: the connection is gone and the song goes on by itself when it is back.
        json!({"pos": pos, "dur": self.engine.duration(), "playing": self.engine.is_playing(), "waiting": i.aim.is_some() || self.engine.is_waiting(), "loaded": i.cur.as_ref().map(|c| c.buf.loaded()).unwrap_or(0.0), "away": i.cur.as_ref().is_some_and(|c| c.buf.away())})
    }
    pub fn state(&self) -> Value {
        let pos = self.position(); let speed = self.pace(); let s = self.settings.lock().clone();
        // Everything is copied first: the library is not asked while the queue is held.
        let (e, stand, next, mut v) = { let i = self.i.lock(); (i.list.get(i.at).cloned(), i.stand.clone(), self.next_index(&i).and_then(|n| i.list.get(n)).cloned(),
            json!({"at": i.at, "count": i.list.len(), "rev": i.rev, "repeat": i.repeat, "shuffle": i.shuffle, "loading": i.loading, "embed": i.embed, "error": i.error, "until": i.until.as_ref().map(|u| u.end), "medley": i.medley, "mixes": i.woven.is_some(), "from": i.src, "undo": i.undo.len(), "marks": i.marks,
                "sleep": match i.sleep { Some(Sleep::At(t)) => json!(t), Some(Sleep::Track) => json!("track"), Some(Sleep::After(k)) => json!({"after": k}), None => Value::Null }})) }; let e = e.as_ref();
        let sig = e.and_then(|e| self.db.is_liked(&e.track.id).ok()).unwrap_or(false);
        let shown = e.map(|e| { let mut v = view(&e.track); if let Some(x) = &stand { let c = view(x); v["stand_in"] = json!({"id": x.id, "name": c["name"], "by": c["by"], "dur": x.dur, "video": x.video}); } v });
        v["track"] = json!(shown); v["key"] = json!(e.map(|e| e.key)); v["liked"] = json!(sig); v["speed"] = json!(speed); v["volume"] = json!(s.volume); v["time"] = pos; v["own"] = json!(e.map(|e| self.own(&e.track.id)));
        v["direct_off"] = json!(self.db.kv("direct_off").and_then(|s| s.parse::<i64>().ok()).filter(|t| !s.official && now_ms() < *t)); v["next"] = json!(next.map(|e| view(&e.track))); v
    }
    fn tell(&self) { (self.emit)("state", self.state()); }
    /// The current song and the `n - 1` behind it.
    pub fn ahead_of(&self, n: usize) -> Vec<(u64, Track)> { let i = self.i.lock(); i.list.iter().skip(i.at).take(n).map(|e| (e.key, e.track.clone())).collect() }
    /// What the player itself has lined up, when nothing ahead was chosen by the person.
    pub fn lined_up(&self) -> Vec<Track> { let i = self.i.lock(); let l = i.list.get(i.at + 1..).unwrap_or(&[]); if l.len() >= 5 && l.iter().all(|e| e.auto) { l.iter().map(|e| e.track.clone()).collect() } else { vec![] } }
    pub fn queue(&self) -> Value { let (rev, at, list, medley) = { let i = self.i.lock(); (i.rev, i.at, i.list.clone(), i.medley) }; json!({"rev": rev, "at": at, "list": list.iter().map(|e| { let mut v = view(&e.track); v["key"] = json!(e.key); v["auto"] = json!(e.auto); v["asked"] = json!(e.asked); v["ms"] = json!(self.length(&e.track, medley)); v }).collect::<Vec<_>>()}) }
    pub fn current(&self) -> Option<Track> { let i = self.i.lock(); i.list.get(i.at).map(|e| e.track.clone()) }
    pub fn is_playing(&self) -> bool { let i = self.i.lock(); if i.embed { i.embed_pos.2 } else if i.loading { i.on } else { self.engine.is_playing() } }

    pub fn own(&self, id: &str) -> Own { self.db.kv(&format!("me:{id}")).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
    pub fn set_own(self: &Arc<Self>, id: &str, v: &Value) -> anyhow::Result<()> {
        let mut o = serde_json::to_value(self.own(id))?; if let Some(m) = v.as_object() { for (k, x) in m { o[k] = x.clone(); } } let o: Own = serde_json::from_value(o)?;
        let was = self.own(id).gain; self.db.set_kv(&format!("me:{id}"), &serde_json::to_string(&o)?)?;
        if let Some(t) = self.current().filter(|t| t.id == id) {
            self.engine.speed(self.pace()); let b = self.part(&t, false).1; let w = self.whole(&t); let mut i = self.i.lock(); if !i.medley { i.stop = (b < w && b > self.place(&i)).then_some(b); }
            if o.gain != was { if let Some(c) = i.cur.clone() { let g = c.gain_db + was - o.gain; i.cur = Some(Arc::new(Source { token: c.token, buf: c.buf.clone(), dur_ms: c.dur_ms, gain_db: g })); self.engine.gain(g); } }
        }
        // The following song was opened with its old marks.
        let stale = { let mut i = self.i.lock(); i.getting = None; let s = i.next.as_ref().is_some_and(|n| i.list.iter().any(|e| e.key == n.key && e.track.id == id)); if s { i.next = None; } s }; if stale { self.engine.set_next(None); self.prepare(); }
        self.tell(); Ok(())
    }
    /// True length in ms: from the opened file when there was one, otherwise as listed.
    fn whole(&self, t: &Track) -> u64 { if let Some(d) = self.places.read().get(&t.id).map(|p| p.dur_ms).filter(|d| *d > 0) { return d; } self.db.kv(&format!("a:{}", t.id)).and_then(|s| serde_json::from_str::<(u64, f32)>(&s).ok()).map(|x| x.0).filter(|d| *d > 0).unwrap_or(t.dur as u64 * 1000) }
    /// The part of a song that will be heard. A run of refrains uses the refrain, everything else the person's own marks.
    fn part(&self, t: &Track, medley: bool) -> (u64, u64) {
        let d = self.whole(t); if medley { if let Some(s) = self.db.score(&t.id).filter(|s| s.hook_len > 4000) { let to = (s.hook_ms as u64 + s.hook_len.min(32_000) as u64).min(d); return ((s.hook_ms as u64).min(to), to); } return ((d / 3).min(d), (d / 3 + 25_000).min(d)); }
        let o = self.own(&t.id); let to = if o.to > o.from && o.to < d { o.to } else { d }; (o.from.min(to), to)
    }
    fn length(&self, t: &Track, medley: bool) -> u64 { let (a, b) = self.part(t, medley); b - a }
    /// Keep the queue as it is now, so the next change can be taken back.
    fn mark(&self, i: &mut Inner) { if i.list.is_empty() { return; } let pos = self.place(i); let x = Mark { list: i.list.clone(), at: i.at, pos, shuffle: i.shuffle, order: i.order.clone(), until: i.until.clone(), repeat: i.repeat, src: i.src.clone() }; i.marks += 1; i.undo.push(x);
        // Each step holds a whole queue, so long queues keep fewer steps.
        while i.undo.len() > 30 || (i.undo.len() > 4 && i.undo.iter().map(|m| m.list.len()).sum::<usize>() > 2000) { i.undo.remove(0); } }
    pub fn undo(self: &Arc<Self>) -> bool {
        let _turn = self.turn.lock();
        let to = { let mut i = self.i.lock(); let Some(Mark { list: l, at, pos, shuffle, order, until, repeat, src }) = i.undo.pop() else { return false }; i.src = src; i.shuffle = shuffle; i.order = order; let now = i.list.get(i.at).map(|e| (e.key, e.track.id.clone())); let same = l.iter().position(|e| now.as_ref() == Some(&(e.key, e.track.id.clone())));
            i.list = l; i.at = same.unwrap_or(at); i.rev += 1; i.born += 1; if i.until.is_some() && until.is_none() { i.repeat = repeat; } i.until = until.filter(|u| u.end > now_ms()); if same.is_some() { None } else { Some(pos) } };
        match to { Some(p) => { let on = self.is_playing(); self.load(p, on) } None => { self.refit(); self.tell(); self.prepare(); } } true
    }
    /// Songs put within reach without a playlist. They never play by themselves.
    pub fn aside(&self) -> Vec<Track> { self.db.kv("aside").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
    pub fn set_aside(&self, l: &[Track]) -> anyhow::Result<()> { self.db.set_kv("aside", &serde_json::to_string(l)?)?; (self.emit)("aside", json!(l.iter().map(view).collect::<Vec<_>>())); Ok(()) }

    /// End at a clock time, or let a song reach a chosen place at that moment. Returns how far off the plan is, in ms.
    pub fn until(self: &Arc<Self>, end: i64, pool: Vec<Track>, last: Option<(Track, u64)>) -> i64 {
        let _turn = self.turn.lock();
        { let mut i = self.i.lock(); self.mark(&mut i); i.born += 1; i.repeat = Repeat::Off; i.medley = false; let at = i.at; if !i.list.is_empty() { i.list.truncate(at + 1); }
          let last = last.map(|(t, m)| { let e = Self::entries(&mut i, vec![t], false).remove(0); let k = e.key; i.list.push(e); (k, m) }); i.until = Some(Until { end, pool, last }); }
        self.refit()
    }
    pub fn whenever(self: &Arc<Self>) { self.i.lock().until = None; self.tell(); self.prepare(); }
    /// Bring the rest of the queue back in line with the clock. The person's own choices stay; the last automatic songs change first.
    fn refit(self: &Arc<Self>) -> i64 {
        let pos = self.position(); let (speed, fade) = { let s = self.settings.lock(); (s.speed, s.crossfade as i64) }; let real = |t: &Track, ms: u64| (ms as f64 / Some(self.own(&t.id).speed).filter(|x| *x > 0.0).unwrap_or(speed).max(0.5)) as i64;
        let (u, list, at, rev, end) = { let i = self.i.lock(); let Some(u) = i.until.clone() else { return 0 }; (u, i.list.clone(), i.at, i.rev, i.stop) };
        let fresh = list.is_empty() || (at == 0 && list.len() == 1 && u.last.is_some_and(|l| l.0 == list[0].key)); let now = now_ms();
        let rest = if fresh { 0 } else { real(&list[at].track, end.unwrap_or(pos["dur"].as_u64().filter(|d| *d > 0).unwrap_or_else(|| self.whole(&list[at].track))).saturating_sub(pos["pos"].as_u64().unwrap_or(0))) };
        let ahead: Vec<Entry> = list.iter().skip(if fresh { 0 } else { at + 1 }).filter(|e| u.last.is_none_or(|l| l.0 != e.key)).cloned().collect(); let tail: Vec<Entry> = list.iter().filter(|e| u.last.is_some_and(|l| l.0 == e.key)).cloned().collect();
        let want = u.end - now - rest - u.last.zip(tail.first()).map(|(l, e)| real(&e.track, l.1.saturating_sub(self.part(&e.track, false).0)) - fade).unwrap_or(0) - if fresh { 900 } else { 0 };
        let cost = |e: &Entry| real(&e.track, self.length(&e.track, false)) - fade; let off = ahead.iter().map(cost).sum::<i64>() - want;
        if !ahead.is_empty() && off.abs() < 400 { return off; }
        let len: Vec<u64> = u.pool.iter().map(|t| real(t, self.length(t, false)) as u64).collect(); let autos: Vec<u64> = ahead.iter().filter(|e| e.auto).map(|e| e.key).collect(); let mut best: Option<(i64, Vec<Entry>, Vec<Track>)> = None;
        for drop in 0..=autos.len() {
            let gone: HashSet<u64> = autos.iter().rev().take(drop).copied().collect(); let keep: Vec<Entry> = ahead.iter().filter(|e| !gone.contains(&e.key)).cloned().collect(); let left = want - keep.iter().map(cost).sum::<i64>();
            let used: HashSet<String> = keep.iter().chain(&tail).chain(list.get(at)).map(|e| taste::song_key(&e.track)).collect(); let mut names = used.clone();
            let ok: Vec<usize> = (0..len.len()).filter(|k| (60_000..900_000).contains(&len[*k]) && names.insert(taste::song_key(&u.pool[*k]))).collect();
            let (pick, e) = if left < 400 { (vec![], -left) } else { euterpe_core::fit::fit((left + fade) as u64, &ok.iter().map(|k| len[*k]).collect::<Vec<_>>(), fade as u64) };
            if best.as_ref().is_none_or(|b| e.abs() < b.0.abs()) { best = Some((e, keep, pick.into_iter().map(|k| u.pool[ok[k]].clone()).collect())); }
            if best.as_ref().is_some_and(|b| b.0.abs() < 400) { break; }
        }
        let Some((off, keep, add)) = best else { return off };
        { let mut i = self.i.lock(); if i.rev != rev || i.at != at || i.until.is_none() { return off; } let mut l: Vec<Entry> = if fresh { vec![] } else { i.list[..=at].to_vec() }; l.extend(keep); l.extend(Self::entries(&mut i, add, true)); l.extend(tail); i.list = l; i.rev += 1; }
        if fresh { self.load(0, true); } else { self.tell(); self.prepare(); } off
    }
    /// Only the refrains, one after another.
    pub fn medley(self: &Arc<Self>, on: bool) {
        let _turn = self.turn.lock();
        self.leave(false); let end = self.current().map(|t| (self.part(&t, false).1, self.whole(&t))).filter(|x| x.0 < x.1).map(|x| x.0);
        { let mut i = self.i.lock(); i.medley = on; i.stop = end.filter(|b| *b > self.place(&i)); i.next = None; i.rev += 1; } self.engine.set_next(None); if on { self.load(0, true); } else { self.tell(); self.prepare(); }
    }

    fn entries(i: &mut Inner, ts: Vec<Track>, auto: bool) -> Vec<Entry> { ts.into_iter().map(|track| { i.key += 1; Entry { key: i.key, track, auto, asked: 0 } }).collect() }
    /// The songs loved most, and how much they weigh against the others.
    pub fn best(&self) -> (HashSet<String>, u8) { let (chosen, heed) = { let s = self.settings.lock(); (s.best.clone(), s.heed) }; (self.db.best_list(&chosen).ok().flatten().and_then(|i| self.db.playlist(i).ok()).unwrap_or_default().into_iter().map(|t| t.id).collect(), heed) }
    /// Most of these songs are liked or filed.
    fn mostly_own(&self, ts: &[Track]) -> bool { ts.len() >= 4 && self.db.kept_ids().is_ok_and(|k| ts.iter().filter(|t| k.contains(&t.id)).count() * 10 >= ts.len() * 7) }
    /// Own songs heard since the last one from outside, the current one included.
    fn since(i: &Inner) -> usize {
        let Some(k) = i.woven else { return i.since }; let to = (i.at + 1).min(i.list.len()); let from = i.list.iter().position(|e| e.key == k).unwrap_or(0).min(to);
        match i.list[from..to].iter().rposition(|e| e.auto) { Some(n) => to - from - n - 1, None => i.since + to - from }
    }
    /// Replace the queue and start at `at`. `own`: whether these songs are a list of the person's; without an answer the songs tell. `src` says where they come from.
    pub fn play(self: &Arc<Self>, ts: Vec<Track>, at: usize, shuffle: bool, own: Option<bool>, src: Value) {
        if ts.is_empty() { return; } let own = own.unwrap_or_else(|| self.mostly_own(&ts)); let _turn = self.turn.lock();
        self.leave(false);
        { let mut i = self.i.lock(); self.mark(&mut i); i.born += 1; i.until = None; i.src = src; let mut l = Self::entries(&mut i, ts, false); let mut at = at.min(l.len() - 1);
          i.order = if shuffle { l.iter().map(|e| e.key).collect() } else { vec![] };
          if shuffle { use rand::seq::SliceRandom; let first = l.remove(at); l.shuffle(&mut rand::rng()); l.insert(0, first); at = 0; }
          // What the guests asked for still gets its turn, right behind the song chosen now.
          let from = i.at + 1; let guests: Vec<Entry> = i.list.iter().skip(from).filter(|e| e.asked == 2).cloned().collect(); l.splice(at + 1..at + 1, guests);
          i.since = Self::since(&i); i.shuffle = shuffle; i.woven = own.then(|| l[at].key); i.list = l; i.at = at; i.rev += 1; i.misses = 0; }
        self.load(0, true);
    }
    /// What plays here and what comes after it, for another device to go on with.
    pub fn share(&self) -> Option<Value> {
        let t = self.position(); let speed = self.pace(); let i = self.i.lock(); if i.list.get(i.at).is_none_or(|e| files::own(&e.track.id)) { return None; }
        let l: Vec<Value> = i.list.iter().skip(i.at).filter(|e| !files::own(&e.track.id)).take(120).map(|e| json!({"track": e.track, "auto": e.auto})).collect(); Some(json!({"list": l, "pos": t["pos"], "dur": t["dur"], "speed": speed, "woven": i.woven.is_some(), "from": i.src}))
    }
    /// Go on with what another device was playing.
    pub fn take_over(self: &Arc<Self>, v: &Value, pos: u64) -> bool {
        let l: Vec<(Track, bool)> = v["list"].as_array().into_iter().flatten().filter_map(|x| Some((serde_json::from_value(x["track"].clone()).ok()?, x["auto"].as_bool().unwrap_or(false)))).collect(); if l.is_empty() { return false; } let _ = self.db.put(&l.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
        let _turn = self.turn.lock(); self.leave(false);
        { let mut i = self.i.lock(); self.mark(&mut i); i.born += 1; i.until = None; i.shuffle = false; i.order = vec![]; i.medley = false; let l: Vec<Entry> = l.into_iter().map(|(track, auto)| { i.key += 1; Entry { key: i.key, track, auto, asked: 0 } }).collect(); i.since = 0; i.src = v["from"].clone(); i.woven = v["woven"].as_bool().unwrap_or(false).then(|| l[0].key); i.list = l; i.at = 0; i.rev += 1; i.misses = 0; }
        self.load(pos, true); true
    }
    /// Lay out a queue without starting it, when there is nothing to resume.
    pub fn prime(&self, ts: Vec<Track>) { { let mut i = self.i.lock(); if !i.list.is_empty() || ts.is_empty() { return; } let l = Self::entries(&mut i, ts, false); i.list = l; i.at = 0; i.woven = None; i.paused_at = Some(0); i.rev += 1; } self.tell(); }
    /// Returns the numbers the songs got in the queue.
    pub fn enqueue(self: &Arc<Self>, ts: Vec<Track>, next: bool, after: Option<u64>, asked: u8) -> Vec<u64> {
        let _turn = self.turn.lock();
        let (empty, keys) = { let mut i = self.i.lock(); self.mark(&mut i); let mut e = Self::entries(&mut i, ts, false); for x in &mut e { x.asked = asked; } let empty = i.list.is_empty(); let keys = e.iter().map(|e| e.key).collect();
            // The person's choices always come before automatic ones.
            let to = if empty { 0 } else if let Some(k) = after.and_then(|k| i.list.iter().position(|e| e.key == k)) { k.max(i.at) + 1 } else if next { i.at + 1 } else { (i.list.iter().rposition(|e| !e.auto).unwrap_or(0).max(i.at) + 1).min(i.list.len()) };
            i.list.splice(to..to, e); i.rev += 1; (empty, keys) };
        if empty { self.load(0, true) } else { self.tell(); self.prepare(); } keys
    }
    /// Everything after the current song becomes this list. `own` as in `play`; an own list that is put in another order stays one.
    pub fn follow(self: &Arc<Self>, ts: Vec<Track>, own: Option<bool>) {
        let mostly = own.unwrap_or_else(|| self.mostly_own(&ts)); let _turn = self.turn.lock(); if self.i.lock().list.is_empty() { return self.play(ts, 0, false, own, Value::Null); }
        { let mut i = self.i.lock(); self.mark(&mut i); i.born += 1; i.until = None; let at = i.at; if !(own.unwrap_or(true) && (mostly || i.woven.is_some())) { i.since = Self::since(&i); i.woven = None; } else if i.woven.is_none() { i.woven = i.list.get(at).map(|e| e.key); } i.list.truncate(at + 1); let e = Self::entries(&mut i, ts, false); i.list.extend(e); i.rev += 1; } self.tell(); self.prepare();
    }
    pub fn remove(self: &Arc<Self>, keys: &[u64]) {
        let _turn = self.turn.lock();
        { let mut i = self.i.lock(); self.mark(&mut i); let Some(now) = i.list.get(i.at).map(|e| e.key) else { return };
            // A woven song that was thrown out is not made up for at once: the count begins again here.
            if i.woven.is_some() && i.list.iter().any(|e| e.auto && keys.contains(&e.key)) { i.woven = Some(now); i.since = 0; } i.list.retain(|e| e.key == now || !keys.contains(&e.key)); i.at = i.list.iter().position(|e| e.key == now).unwrap_or(0); i.rev += 1; }
        self.tell(); self.prepare();
    }
    /// Songs the person does not want to be offered leave the automatic part of the queue. If one of them is playing, the next song starts.
    /// Returns the number of the queue change, or 0 when nothing had to change.
    pub fn shun(self: &Arc<Self>, hit: &dyn Fn(&Track) -> bool) -> u64 {
        let turn = self.turn.lock(); let on = self.is_playing();
        let (gone, now) = { let mut i = self.i.lock(); let at = i.at; let now = i.list.get(at).is_some_and(|e| hit(&e.track)); let gone = i.list.iter().skip(at + 1).any(|e| e.auto && hit(&e.track)); if gone || now { self.mark(&mut i); }
            if gone { let mut k = 0; i.list.retain(|e| { k += 1; k <= at + 1 || !(e.auto && hit(&e.track)) }); i.rev += 1; } (gone, now) };
        if !gone && !now { return 0; } let n = self.i.lock().marks; if now && on { drop(turn); self.skip(1); } else { self.refit(); self.tell(); self.prepare(); } n
    }
    /// A place in a song by name: where it ends, where its refrain begins, or where it starts.
    pub fn spot(&self, t: &Track, to: &str) -> Option<u64> { let (a, b) = self.part(t, false); match to { "start" => Some(a), "hook" => self.db.score(&t.id).map(|s| (s.hook_ms as u64).clamp(a, b)), _ => Some(b) } }
    /// Liked songs whose file is on this device, in no particular order.
    pub fn local(&self) -> Vec<Track> { use rand::seq::SliceRandom; let mut l = self.db.liked().unwrap_or_default(); l.retain(|t| taste::is_song(t) && (self.filed(&t.id) || self.cache.join(format!("{}.m4a", t.id)).exists())); l.shuffle(&mut rand::rng()); l }
    pub fn shift(self: &Arc<Self>, key: u64, to: usize) {
        let _turn = self.turn.lock();
        { let mut i = self.i.lock(); let Some(k) = i.list.iter().position(|e| e.key == key) else { return }; self.mark(&mut i); let now = i.list.get(i.at).map(|e| e.key);
          let mut e = i.list.remove(k); e.auto = false; e.asked = e.asked.max(1); let to = to.min(i.list.len()); i.list.insert(to, e); if let Some(n) = now.and_then(|n| i.list.iter().position(|e| e.key == n)) { i.at = n; } i.rev += 1; }
        self.tell(); self.prepare();
    }
    pub fn clear(self: &Arc<Self>) { let _turn = self.turn.lock(); { let mut i = self.i.lock(); self.mark(&mut i); i.born += 1; i.until = None; let at = i.at; i.list.truncate(at + 1); i.rev += 1; } self.tell(); self.prepare(); }
    /// Mix what is ahead, or put everything back in the order it had, going on from the current song.
    pub fn shuffle(self: &Arc<Self>, on: bool) {
        let _turn = self.turn.lock();
        { let mut i = self.i.lock(); if on == i.shuffle { return; } self.mark(&mut i); i.shuffle = on;
          if on { use rand::seq::SliceRandom; Self::unweave(&mut i); i.order = i.list.iter().map(|e| e.key).collect(); let from = (i.at + 1).min(i.list.len()); i.list[from..].shuffle(&mut rand::rng()); i.rev += 1; }
          else if !i.order.is_empty() { Self::unweave(&mut i);
            let place: std::collections::HashMap<u64, usize> = std::mem::take(&mut i.order).into_iter().enumerate().map(|(n, k)| (k, n)).collect(); let now = i.list.get(i.at).map(|e| e.key); let at = i.at;
            // While a woven song plays, the list goes on from the song before it.
            let before = i.list.get(at).filter(|e| i.woven.is_some() && e.auto).and_then(|_| i.list[..at].iter().rev().find(|e| place.contains_key(&e.key)).map(|e| e.key));
            // Songs added since then stay right behind the current one, the player's own additions at the end.
            let (mut known, mut own, mut auto, mut was) = (vec![], vec![], vec![], vec![]); for (n, e) in std::mem::take(&mut i.list).into_iter().enumerate() { if place.contains_key(&e.key) { known.push(e); } else if e.auto && !(i.woven.is_some() && n <= at) { auto.push(e); } else if n > at || Some(e.key) == now { own.push(e); } else { was.push(e); } }
            known.sort_by_key(|e| place[&e.key]); let k = known.iter().position(|e| Some(e.key) == now.filter(|_| before.is_none()).or(before)); let after = k.map_or(0, |k| k + 1); known.splice(after..after, own); let k = k.unwrap_or(0); known.splice(k..k, was); known.extend(auto); i.at = known.iter().position(|e| Some(e.key) == now).unwrap_or(0); i.list = known; i.rev += 1;
          } }
        self.tell(); self.prepare();
    }
    pub fn repeat(self: &Arc<Self>, r: Repeat) { self.i.lock().repeat = r; self.tell(); self.prepare(); }

    fn next_index(&self, i: &Inner) -> Option<usize> { match i.repeat { Repeat::One => Some(i.at), _ if i.at + 1 < i.list.len() => Some(i.at + 1), Repeat::All if !i.list.is_empty() => Some(0), _ => None } }
    pub fn jump(self: &Arc<Self>, key: u64) { let _turn = self.turn.lock(); let k = self.i.lock().list.iter().position(|e| e.key == key); if let Some(k) = k { self.leave(false); self.to(k); } }
    fn to(self: &Arc<Self>, k: usize) { let _turn = self.turn.lock(); { let mut i = self.i.lock(); i.at = k; i.misses = 0; } self.load(0, true) }
    pub fn skip(self: &Arc<Self>, dir: i32) {
        let turn = self.turn.lock(); let Some(t) = self.current() else { return }; let medley = self.i.lock().medley; let from = self.part(&t, medley).0;
        if dir < 0 && self.position()["pos"].as_u64().unwrap_or(0) > from + 4000 { drop(turn); return self.seek(from); }
        let before: Vec<(usize, String)> = if dir < 0 { let i = self.i.lock(); (0..i.at).rev().take(200).map(|k| (k, i.list[k].track.id.clone())).collect() } else { vec![] }; let back = before.iter().find(|x| !self.dead(&x.1)).or(before.first()).map_or(0, |x| x.0);
        let go = { let i = self.i.lock(); if dir < 0 { Some(back) } else if i.at + 1 < i.list.len() { Some(i.at + 1) } else { (i.repeat == Repeat::All).then_some(0) } };
        match go { Some(k) => { self.leave(false); self.to(k) } None => { drop(turn); self.extend(true) } }
    }
    pub fn toggle(self: &Arc<Self>) {
        let resume = { let mut i = self.i.lock(); if i.embed { i.on = !i.embed_pos.2; drop(i); (self.emit)("embed", json!("toggle")); return; } if i.loading { i.on = !i.on; drop(i); return self.tell(); } if i.error.as_deref() == Some("output") { i.error = None; } i.paused_at.take() };
        if let Some(p) = resume { return self.load(p, true); }
        self.engine.playing(!self.engine.is_playing()); std::thread::sleep(Duration::from_millis(25)); self.tell(); self.save(); if self.engine.is_playing() { let me = self.clone(); std::thread::spawn(move || { me.refit(); }); }
    }
    /// The window is gone and the official player with it: remember the place as paused.
    pub fn parted(self: &Arc<Self>) {
        if self.side.lock().is_some() { self.preview(None); } if !self.i.lock().embed { return; }
        self.leave(false); { let mut i = self.i.lock(); let on = i.embed_pos.2; i.paused_at = Some(i.embed_pos.0); i.embed = false; if on { i.error = Some("window".into()); } } self.tell(); self.save();
    }
    pub fn pause(&self) { { let mut i = self.i.lock(); i.on = false; if i.embed { drop(i); (self.emit)("embed", json!("pause")); } } self.engine.playing(false); std::thread::sleep(Duration::from_millis(25)); self.tell(); self.save(); }
    pub fn seek(self: &Arc<Self>, ms: u64) {
        let Some(t) = self.current() else { return }; let (b, w) = (self.part(&t, false).1, self.whole(&t)); let q = Arc::new(AtomicBool::new(false));
        let s = { let mut i = self.i.lock(); if i.embed { if !i.medley || i.stop.is_some_and(|x| ms >= x) { i.stop = (!i.medley && b < w && ms < b).then_some(b); } drop(i); (self.emit)("embed", json!({"seek": ms})); return; } if i.paused_at.is_some() { i.paused_at = Some(ms); drop(i); return self.tell(); }
            if i.loading { let on = i.on; i.kept = i.list.get(i.at).map(|e| (e.key, i.carry)); drop(i); return self.load(ms.max(1), on); } let Some(s) = i.cur.clone() else { return };
            // A mark set by the person holds only for listening up to it, not for going past it on purpose.
            if !i.medley || i.stop.is_some_and(|b| ms >= b) { i.stop = (!i.medley && b < w && ms < b).then_some(b); }
            if let Some((_, old)) = i.aim.replace((ms, q.clone())) { old.store(true, Relaxed); } s };
        let ms = ms.min(s.dur_ms.saturating_sub(800)); if s.buf.loaded() < 1.0 { self.tell(); }
        let d = s.deck_unless(ms, q.clone());
        { let mut i = self.i.lock(); if !i.aim.as_ref().is_some_and(|a| Arc::ptr_eq(&a.1, &q)) { return; } i.aim = None; if !i.cur.as_ref().is_some_and(|c| c.token == s.token) { return; } if let Ok(d) = d { self.engine.cue(d, 0.0, self.engine.is_playing()); } else { let on = self.engine.is_playing(); drop(i); match s.buf.loss() { Some(Loss::Refused) => return if self.again(&t.id) { self.load(ms, on) } else { self.cut(ms) }, Some(_) => return if self.again(&t.id) { self.load(ms, on) } else { self.frame(ms, Some("cut".into())) }, None => {} } } }
        std::thread::sleep(Duration::from_millis(30)); self.tell(); self.prepare();
    }
    pub fn sleep(&self, v: &Value) { self.i.lock().sleep = match v { Value::String(_) => Some(Sleep::Track), Value::Number(m) => Some(Sleep::At(now_ms() + (m.as_f64().unwrap_or(30.0) * 60_000.0) as i64)), Value::Object(o) => o.get("after").and_then(Value::as_u64).map(Sleep::After), _ => None }; self.last(); self.apply(); self.tell(); }
    /// The current song is the one to stop after.
    fn closing(i: &Inner) -> bool { match i.sleep { Some(Sleep::Track) => true, Some(Sleep::After(k)) => i.list.get(i.at).is_some_and(|e| e.key == k), _ => false } }
    fn last(&self) { let b = Self::closing(&self.i.lock()); self.engine.last(b); }
    fn sleep_tick(&self) {
        // The song to stop after was skipped or taken out.
        let lost = { let mut i = self.i.lock(); let l = matches!(i.sleep, Some(Sleep::After(k)) if !i.list.iter().skip(i.at).any(|e| e.key == k)); if l { i.sleep = None; } l }; if lost { self.last(); self.tell(); }
        let Some(Sleep::At(t)) = self.i.lock().sleep else { return }; let left = t - now_ms(); let v = self.settings.lock().volume;
        if left <= 0 { self.i.lock().sleep = None; self.pause(); std::thread::sleep(Duration::from_millis(120)); self.engine.volume(v); (self.emit)("embed", json!({"volume": v})); self.tell(); }
        else if left < 90_000 { let v = v * (left as f32 / 90_000.0); self.engine.volume(v); if self.i.lock().embed { (self.emit)("embed", json!({"volume": v})); } }
    }

    /// "Stop after this song" was asked for and it has ended: the next one waits at its beginning.
    fn rest(&self) -> bool {
        { let mut i = self.i.lock(); if !Self::closing(&i) { return false; } i.sleep = None; if let Some(n) = self.next_index(&i) { i.at = n; } i.embed = false; i.stop = None; i.soft = false; i.paused_at = Some(0); }
        self.engine.stop(); self.engine.last(false); self.tell(); self.save(); true
    }

    /// Shape, tempo and refrain of a song, worked out once and kept. Given up when nobody `wants` it before the file is complete.
    fn score_of(&self, id: &str, buf: Arc<Buffer>, wants: &dyn Fn(&Arc<Buffer>) -> bool) -> Option<euterpe_core::score::Score> {
        if let Some(s) = self.db.score(id) { return Some(s); }
        while buf.loaded() < 1.0 { if buf.lost() || !wants(&buf) { return None; } std::thread::sleep(Duration::from_millis(60)); }
        let (s, e, g) = euterpe_core::score::weigh(buf.clone()).ok()?; let _ = self.db.set_score(id, &s); let _ = self.db.set_ear(id, &e); if buf.own { self.weighed(id, g); } Some(s)
    }
    /// The level of a file is known now: written down, and followed at once when it is playing.
    fn weighed(&self, id: &str, g: f32) {
        let was = { let mut l = self.places.write(); let Some(p) = l.get_mut(id).filter(|p| p.gain.is_none()) else { return }; p.gain = Some(g); let _ = self.db.set_gain(&p.path, g); 4.0 }; if !self.settings.lock().normalise { return; }
        let mut i = self.i.lock(); if !i.list.get(i.at).is_some_and(|e| e.track.id == id) { return; } if let Some(c) = i.cur.clone().filter(|c| c.buf.own) { let g = c.gain_db + g - was; i.cur = Some(Arc::new(Source { token: c.token, buf: c.buf.clone(), dur_ms: c.dur_ms, gain_db: g })); self.engine.gain(g); }
    }
    pub fn folder(&self) -> PathBuf { self.cache.clone() }
    /// A song is being opened or fetched ahead.
    pub fn busy(&self) -> bool { let i = self.i.lock(); i.loading || i.getting.is_some() }
    pub fn score(&self, id: &str) -> Value { self.db.score(id).map(|s| score_view(id, &s)).unwrap_or(Value::Null) }
    fn study(self: &Arc<Self>) {
        let (t, buf) = { let i = self.i.lock(); let (Some(e), Some(c)) = (i.list.get(i.at), &i.cur) else { return }; (e.track.id.clone(), c.buf.clone()) };
        if self.db.score(&t).is_some() { (self.emit)("score", self.score(&t)); if self.db.has_ear(&t) { return; } let me = self.clone(); let _ = std::thread::Builder::new().name("ear".into()).spawn(move || { while buf.loaded() < 1.0 { if buf.lost() || !held(&buf) { return; } std::thread::sleep(Duration::from_millis(400)); } if let Ok((_, e)) = euterpe_core::score::analyse(buf) { let _ = me.db.set_ear(&t, &e); } }); return; }
        let me = self.clone(); let _ = std::thread::Builder::new().name("score".into()).spawn(move || if let Some(s) = me.score_of(&t, buf, &held) { (me.emit)("score", score_view(&t, &s)); });
    }
    /// Give a song its words by moving the timing from another recording that has them.
    pub fn words(self: &Arc<Self>, t: &Track) -> anyhow::Result<euterpe_core::lyrics::Lyrics> {
        let c = titles::clean(&t.title, &t.artist, t.video); let buf = { let i = self.i.lock(); i.cur.clone().filter(|_| i.list.get(i.at).is_some_and(|e| e.track.id == t.id)).map(|c| c.buf.clone()) }.ok_or_else(|| anyhow::anyhow!("gone"))?;
        let mine = self.score_of(&t.id, buf, &held).ok_or_else(|| anyhow::anyhow!("gone"))?; let mut best: Option<(f32, euterpe_core::lyrics::Lyrics)> = None;
        for (who, dur, l) in euterpe_core::lyrics::others(&self.agent, &c.name).into_iter().take(4) {
            let Some(x) = self.client.search_tracks(&format!("{} {}", c.name, who), euterpe_core::innertube::F_SONGS)?.into_iter().find(|x| (x.dur as f64 - dur).abs() <= 2.5 && titles::similar(&titles::parse(&x.title).title, &c.name) > 0.6) else { continue };
            let their = match self.db.score(&x.id) { Some(s) => s, None => { let a = self.client.audio(&x.id)?; match self.score_of(&x.id, Buffer::fetch(self.agent.clone(), a.url, a.len, None), &|_| true) { Some(s) => s, None => continue } } };
            let Some(m) = euterpe_core::score::align(&their, &mine) else { continue }; if m.alike < 0.82 || best.as_ref().is_some_and(|b| b.0 >= m.alike) { continue; }
            let end = mine.dur_ms as u64; let mut l = l; for k in &mut l.lines { k.at = m.at(k.at as f32) as u64; } l.lines.retain(|k| k.at < end); l.source = format!("LRCLIB / {who}"); let good = m.alike > 0.86; best = Some((m.alike, l)); if good { break; }
        }
        best.map(|b| b.1).ok_or_else(|| anyhow::anyhow!("none"))
    }
    /// Play the refrain of a song on its own output while the current one steps back.
    pub fn preview(self: &Arc<Self>, t: Option<Track>) {
        let n = self.trying.fetch_add(1, Relaxed) + 1; let v = self.settings.lock().volume;
        if let Some(e) = self.side.lock().as_ref() { e.stop(); }
        let Some(t) = t else { self.engine.volume(v); (self.emit)("preview", Value::Null); let me = self.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); let mut s = me.side.lock(); if me.trying.load(Relaxed) == n { *s = None; } }); return };
        let me = self.clone(); std::thread::spawn(move || {
            let r = (|| -> Option<()> { let now = || me.trying.load(Relaxed) == n; (me.emit)("preview", json!({"id": t.id, "on": false}));
                let s = me.open(&t, 1 << 40 | n).ok()?; let k = me.score_of(&t.id, s.buf.clone(), &|_| now())?; if !now() { return None; } let d = s.deck(k.hook_ms as u64).ok()?; let t0 = std::time::Instant::now(); while !d.ready() && t0.elapsed().as_secs() < 3 { std::thread::sleep(Duration::from_millis(5)); }
                if !now() { return None; } let mut g = me.side.lock(); if !now() { return None; } me.engine.volume(v * 0.25); let e = g.get_or_insert_with(Engine::start); e.volume(v); e.blend(d, 260.0); (me.emit)("preview", json!({"id": t.id, "on": true})); Some(()) })();
            if r.is_none() && me.trying.load(Relaxed) == n { me.engine.volume(v); (me.emit)("preview", Value::Null); } });
    }
    /// Hand the song to another singer: load their version while this one plays on, find the same place in it, and blend across.
    pub fn swap(self: &Arc<Self>, t: Track, lines: Vec<u32>) {
        let token = self.token.fetch_add(1, Relaxed) + 1;
        let (old, key, id) = { let mut i = self.i.lock(); let Some(e) = i.list.get(i.at) else { return }; let (key, id) = (e.key, e.track.id.clone()); if id == t.id { return; }
            let Some(c) = i.cur.clone().filter(|_| !i.loading && !i.embed && i.paused_at.is_none()) else { let at = i.at; i.list[at].track = t; i.rev += 1; drop(i); return self.load(0, true); };
            i.swap = token; (c, key, id) };
        let me = self.clone();
        std::thread::spawn(move || {
            let say = |st: &str, how: f32| (me.emit)("swap", json!({"id": t.id, "state": st, "alike": how}));
            say("getting", 0.0);
            let r = (|| -> Option<f32> {
                let s = me.open(&t, token).ok()?;
                let (a, b) = std::thread::scope(|k| { let (me, id, old) = (&me, &id, &old); let on = move |_: &Arc<Buffer>| me.i.lock().swap == token; let x = k.spawn(move || me.score_of(id, old.buf.clone(), &on)); let y = me.score_of(&t.id, s.buf.clone(), &on); (x.join().ok().flatten(), y) });
                let m = a.as_ref().zip(b.as_ref()).and_then(|(a, b)| euterpe_core::score::align(a, b)).filter(|m| m.alike > 0.82);
                let speed = me.pace() as f32; let mut lead = 350.0f32;
                for _ in 0..2 { // the second pass corrects for how long building the deck really took
                    let t0 = std::time::Instant::now(); let now = me.engine.position() as f32; 
                    // Wait for the current line to end, or failing that for the bar.
                    let soon = now + lead * speed; let when = lines.iter().map(|l| *l as f32 - 120.0).find(|l| *l >= soon && *l < soon + 9000.0)
                        .or_else(|| a.as_ref().filter(|a| a.sure > 0.35).map(|a| { let bar = 240_000.0 / a.bpm; a.beat_ms + ((soon - a.beat_ms) / bar).ceil() * bar })).unwrap_or(soon); let hold = (when - now) / speed;
                    let to = m.as_ref().map(|m| m.at(when)).unwrap_or(0.0).clamp(0.0, s.dur_ms as f32 - 3000.0);
                    let to = match b.as_ref().filter(|b| m.is_some() && b.sure > 0.45) { Some(b) => { let k = 60_000.0 / b.bpm; let q = b.beat_ms + ((to - b.beat_ms) / k).round() * k; if (q - to).abs() < 260.0 { q.max(0.0) } else { to } } None => to };
                    let d = s.deck(to as u64).ok()?; while !d.ready() && t0.elapsed().as_millis() < 4000 { std::thread::sleep(Duration::from_millis(3)); }
                    let took = t0.elapsed().as_millis() as f32; if took > lead { lead = took + 120.0; continue; }
                    let turn = (hold - took - 520.0).max(0.0); std::thread::sleep(Duration::from_millis(turn as u64)); if me.i.lock().swap != token { return None; } say("turn", 0.0);
                    std::thread::sleep(Duration::from_millis((hold - t0.elapsed().as_millis() as f32).max(0.0) as u64));
                    let _turn = me.turn.lock(); me.leave(false); let mut i = me.i.lock(); if i.swap != token || i.loading { return None; } let at = i.list.iter().position(|e| e.key == key).filter(|k| *k == i.at)?;
                    i.list[at].track = t.clone(); i.cur = Some(s.clone()); i.want = token; i.rev += 1; i.next = None; i.getting = None; let on = me.engine.is_playing(); drop(i);
                    me.engine.set_next(None); me.engine.blend(d, 420.0); if !on { me.engine.playing(false); } return Some(m.map(|m| m.alike).unwrap_or(0.0));
                }
                None
            })();
            match r { Some(a) => say("done", a), None => if me.i.lock().swap == token { say("failed", 0.0) } }
        });
    }
    /// Note how much of the outgoing track was heard, measured by listening and not by the place reached. `ended`: the engine has already moved on.
    /// A run of refrains says nothing about how a song is liked and is not written down.
    fn leave(&self, ended: bool) {
        // Heard before the last restart and never gone on with.
        let old = { let mut i = self.i.lock(); if i.paused_at.is_some() { i.kept.take().and_then(|(k, h)| i.list.get(i.at).filter(|e| e.key == k).map(|e| (e.track.clone(), h))) } else { None } };
        if let Some((t, h)) = old { let d = self.length(&t, false); let f = if d > 0 { (h as f32 / d as f32).min(1.0) } else { 0.0 }; if h >= 5000 || f >= 0.5 { let _ = self.db.played(&t, now_ms(), f); } return; }
        let (t, h, d) = { let mut i = self.i.lock(); if i.paused_at.is_some() || i.loading || i.noted == i.want { return; } i.noted = i.want; if i.medley { return; } let Some(e) = i.list.get(i.at) else { return };
            (e.track.clone(), i.carry + if i.embed { i.heard } else { if ended { self.engine.done() } else { self.engine.heard() } }, if i.embed { i.embed_pos.1 } else { self.engine.duration() }) };
        let d = Some(self.length(&t, false)).filter(|d| *d > 0).unwrap_or(d); let f = if d > 0 { (h as f32 / d as f32).min(1.0) } else { 0.0 };
        // Going past a song within seconds is not listening to it.
        if h >= 5000 || f >= 0.5 { let _ = self.db.played(&t, now_ms(), f); }
        let mut i = self.i.lock(); i.session.push((t, f)); if i.session.len() > 60 { i.session.remove(0); }
    }
    /// The person's own file of a song.
    pub fn file_of(&self, id: &str) -> Option<Place> { self.places.read().get(id).cloned() }
    fn filed(&self, id: &str) -> bool { self.places.read().contains_key(id) }
    /// The folders were read again, or files were opened.
    pub fn replaced(&self) { if let Ok(p) = self.db.places() { *self.places.write() = p; } }
    fn open(&self, t: &Track, token: u64) -> anyhow::Result<Arc<Source>> {
        let norm = |g: f32| if self.settings.lock().normalise { g } else { 0.0 };
        if let Some(p) = self.file_of(&t.id) { match Buffer::file(&p.path) {
            // As long as a file has not been measured it is taken to be as loud as most releases are.
            Ok(buf) => return Ok(Arc::new(Source { token, buf, dur_ms: if p.dur_ms > 0 { p.dur_ms } else { t.dur as u64 * 1000 }, gain_db: norm(p.gain.unwrap_or(4.0)) - self.own(&t.id).gain })),
            // Moved, or on a drive that is not there. A song of the catalogue still plays from there.
            Err(e) => { euterpe_core::log(&format!("file: {e}")); self.places.write().remove(&t.id); } } }
        if files::own(&t.id) { anyhow::bail!("gone"); }
        let path = self.cache.join(format!("{}.m4a", t.id)); let k = format!("a:{}", t.id);
        if let Some((d, g)) = self.db.kv(&k).and_then(|s| serde_json::from_str::<(u64, f32)>(&s).ok()) { if let Some(buf) = cached(&path) { return Ok(Arc::new(Source { token, buf, dur_ms: d, gain_db: norm(g) - self.own(&t.id).gain })); } }
        let a = self.client.audio(&t.id)?;
        let _ = self.db.set_kv(&k, &serde_json::to_string(&(a.dur_ms, a.loudness_db))?);
        let room = self.settings.lock().cache_mb << 20; trim_cache(&self.cache, room);
        Ok(Arc::new(Source { token, buf: Buffer::fetch(self.agent.clone(), a.url, a.len, Some(path)), dur_ms: a.dur_ms, gain_db: norm(a.loudness_db) - self.own(&t.id).gain }))
    }
    /// The official player is used when asked for, and for a while after the service has cut direct audio short.
    fn official(&self) -> bool { self.settings.lock().official || self.db.kv("direct_off").and_then(|s| s.parse::<i64>().ok()).is_some_and(|t| now_ms() < t) }
    /// This song would go to the official player.
    fn framed(&self, id: &str) -> bool { !files::own(id) && !self.filed(id) && self.official() && (self.settings.lock().official || !self.cache.join(format!("{id}.m4a")).exists()) }
    /// A refusal is forgotten after two days, so one bad answer does not shut a song out for long.
    fn known(&self, id: &str) -> Option<Stand> { self.db.kv(&format!("em:{id}")).and_then(|s| serde_json::from_str::<Stand>(&s).ok()).filter(|s| now_ms() - s.at < if s.list.is_empty() { 2 } else { 30 } * 86_400_000) }
    fn note(&self, id: &str, looked: bool, list: Vec<Track>) { let _ = self.db.set_kv(&format!("em:{id}"), &serde_json::to_string(&Stand { at: now_ms(), looked, list }).unwrap_or_default()); }
    /// Neither direct nor in the official player, not even as another upload.
    fn dead(&self, id: &str) -> bool { self.framed(id) && self.known(id).is_some_and(|s| s.looked && s.list.is_empty()) }
    fn ahead(&self, i: &Inner) -> Vec<usize> { if i.list.is_empty() || i.repeat == Repeat::One { return vec![]; } let wrap = if i.repeat == Repeat::All { 0..i.at } else { 0..0 }; (i.at + 1..i.list.len()).chain(wrap).take(200).collect() }
    fn load(self: &Arc<Self>, from: u64, play: bool) {
        let _turn = self.turn.lock();
        let token = self.token.fetch_add(1, Relaxed) + 1;
        let (t, key, medley) = { let i = self.i.lock(); let Some(e) = i.list.get(i.at) else { return }; (e.track.clone(), e.key, i.medley) };
        let (a, b) = self.part(&t, medley); let from = if from == 0 { a } else { from }; let stop = Some(b).filter(|b| *b > from && *b < self.whole(&t)); let quit = Arc::new(AtomicBool::new(false));
        let next = { let mut i = self.i.lock(); i.quit.store(true, Relaxed); i.quit = quit.clone(); if let Some((_, q)) = i.aim.take() { q.store(true, Relaxed); }
            let n = i.next.take().filter(|n| n.key == key && n.id == t.id && from == a); i.want = n.as_ref().map(|n| n.token).unwrap_or(token);
            i.stop = stop; i.loading = true; i.on = play; i.from = from; i.embed = false; i.stand = None; i.error = None; i.paused_at = None; i.carry = i.kept.take().filter(|k| k.0 == key).map_or(0, |k| k.1); i.heard = 0; n };
        self.last();
        // A song that was opened ahead of time takes over at once; anything else needs a moment of silence.
        if !next.as_ref().is_some_and(|n| n.src.buf.loaded() == 1.0) { self.engine.stop(); }
        self.tell();
        if next.is_none() && self.framed(&t.id) { return self.frame(from, None); }
        if play { self.engine.warm(); } let me = self.clone();
        std::thread::spawn(move || {
            let mut wait = 1;
            let (token, s) = match next { Some(n) => (n.token, n.src), None => loop { match me.open(&t, token) {
                Ok(s) => break (token, s),
                Err(_) if me.i.lock().want != token => return,
                // Without a connection the song stays where it is and starts when there is one.
                Err(e) if e.to_string() == "offline" => { let first = { let mut i = me.i.lock(); i.error.replace("offline".into()).is_none() }; if first { me.tell(); } std::thread::sleep(Duration::from_secs(wait)); wait = (wait * 2).min(5); if me.i.lock().want != token { return; } }
                Err(e) if e.to_string() == "refused" => return me.cut(from),
                Err(e) => return me.frame(from, Some(e.to_string())),
            } } };
            me.start(token, s, from, quit);
        });
    }
    fn start(self: &Arc<Self>, token: u64, s: Arc<Source>, from: u64, quit: Arc<AtomicBool>) {
        let d = s.deck_unless(from, quit); let mut i = self.i.lock(); if i.want != token || !i.loading { return; }
        match d {
            Ok(d) => { i.cur = Some(s); i.loading = false; i.error = None; let (on, soft) = (i.on, std::mem::take(&mut i.soft)); self.engine.set_next(None); self.engine.cue(d, if soft { 700.0 } else { 0.0 }, on); }
            Err(_) => { let on = i.on; let id = i.list.get(i.at).map(|e| e.track.id.clone()); drop(i); match s.buf.loss() { Some(Loss::Refused) => if id.as_deref().is_some_and(|id| self.again(id)) { self.load(from, on) } else { self.cut(from) }, Some(_) => if id.as_deref().is_some_and(|id| self.again(id)) { self.load(from, on) } else { self.frame(from, Some("cut".into())) }, None => if self.mend() { self.load(from, on) } else { self.frame(from, Some("unplayable".into())) } } }
        }
    }
    /// A song that cannot be decoded gets one more try, from a fresh copy.
    fn mend(&self) -> bool {
        let id = { let mut i = self.i.lock(); let Some((k, id)) = i.list.get(i.at).map(|e| (e.key, e.track.id.clone())) else { return false }; if i.mended == Some(k) { return false; } i.mended = Some(k); id };
        // A file of the person's own is left as it is, and the song comes from the catalogue instead, if it is there.
        if self.places.write().remove(&id).is_some() { return !files::own(&id); }
        let _ = std::fs::remove_file(self.cache.join(format!("{id}.m4a"))); true
    }
    /// A song's address may be asked for again twice. After that something on the way does not let it through.
    fn renew(&self) -> bool { let mut i = self.i.lock(); let Some(k) = i.list.get(i.at).map(|e| e.key) else { return false }; if i.renewed.0 != k { i.renewed = (k, 0); } i.renewed.1 += 1; i.renewed.1 <= 2 }
    /// The address in use stopped working: ask for a fresh one, starting with the next client.
    fn again(&self, id: &str) -> bool { if !self.renew() { return false; } self.client.invalidate(id); true }
    /// Hand the current song to the official player. It has to be in sight: without a window the song waits, and the state says so.
    fn frame(self: &Arc<Self>, pos: u64, why: Option<String>) {
        let Some(t) = self.current() else { return }; if files::own(&t.id) { return self.pass(pos, "file"); }
        let shown = if (self.seen)() { match self.known(&t.id) { Some(s) if s.list.is_empty() => return if s.looked { self.pass(pos, "no_embed") } else { self.find(t, pos) }, Some(s) => Some(s.list[0].clone()).filter(|x| x.id != t.id), None => None } }
            else {
                // Nobody can see it. The next song that needs no window takes its turn; this one is not marked and stays where it is.
                let l: Vec<(usize, String)> = { let i = self.i.lock(); self.ahead(&i).into_iter().map(|k| (k, i.list[k].track.id.clone())).collect() }; let go = l.iter().find(|x| !self.framed(&x.1)).map(|x| x.0);
                let go = { let mut i = self.i.lock(); i.misses += 1; go.filter(|_| i.on && i.misses < 6).map(|k| (k, i.want)) };
                if let Some((n, want)) = go { let me = self.clone(); std::thread::spawn(move || { let _turn = me.turn.lock(); { let mut i = me.i.lock(); if n >= i.list.len() || i.want != want { return; } i.noted = i.want; i.at = n; } me.load(0, true) }); return; }
                { let mut i = self.i.lock(); i.misses = 0; i.loading = false; i.heard = 0; i.embed = false; i.paused_at = Some(pos); i.error = Some("window".into()); } self.tell(); return self.save(); };
        { let mut i = self.i.lock(); i.loading = false; i.heard = 0; i.embed = true; i.embed_pos = (pos, 0, i.on); i.told = now_ms(); i.error = why; i.stand = shown; }
        self.tell(); self.save();
    }
    /// The owner does not allow the official player here: look for another upload of the same song whose owner does.
    fn find(self: &Arc<Self>, t: Track, pos: u64) {
        let want = { let mut i = self.i.lock(); i.loading = true; i.embed = false; i.stand = None; i.from = pos; i.error = None; i.want }; self.tell(); let me = self.clone();
        std::thread::spawn(move || {
            // The player's word counts. If the service itself says otherwise, the cause may be this page and not the owner, which is worth knowing.
            if me.client.embeddable(&t.id).is_ok_and(|x| x) { euterpe_core::log(&format!("official player: {} refused, although its owner allows it", t.id)); }
            let r = twin::seek(&me.client, &t); if let Ok(l) = &r { me.note(&t.id, true, l.clone()); }
            { let i = me.i.lock(); if i.want != want || !i.loading { return; } }
            match r { Ok(_) => me.frame(pos, None), Err(e) if e.to_string() == "offline" => { { let mut i = me.i.lock(); i.loading = false; i.paused_at = Some(pos); i.error = Some("offline".into()); } me.tell(); } Err(_) => me.pass(pos, "no_embed") }
        });
    }
    /// Nobody may play this song here: on to the next one that has a chance. Five in a row end it, unless a later song is known to play.
    fn pass(self: &Arc<Self>, pos: u64, why: &str) {
        let l: Vec<(usize, String)> = { let i = self.i.lock(); self.ahead(&i).into_iter().map(|k| (k, i.list[k].track.id.clone())).collect() };
        let sure = l.iter().any(|(_, id)| (!files::own(id) && !self.framed(id)) || (files::own(id) && self.filed(id) && why != "file") || self.known(id).is_some_and(|s| !s.list.is_empty())); let go = l.iter().find(|x| !self.dead(&x.1)).map(|x| x.0);
        let (go, over) = { let mut i = self.i.lock(); i.loading = false; i.embed = false; i.stand = None; i.embed_pos.2 = false; i.noted = i.want; i.paused_at = Some(pos); i.error = Some(why.into());
            let more = l.is_empty() && i.repeat != Repeat::One; if !sure { i.misses += 1; } let stop = !i.on || i.misses > 4 || (go.is_none() && !more); if stop { i.misses = 0; } (go.filter(|_| !stop), stop) };
        if let Some(t) = self.current() { let mut v = view(&t); v["why"] = json!(why); (self.emit)("passed", v); } self.tell();
        if over { return self.save(); } match go { Some(n) => { let _turn = self.turn.lock(); { let mut i = self.i.lock(); if n >= i.list.len() { return; } i.at = n; } self.load(0, true) } None => { let me = self.clone(); std::thread::spawn(move || me.extend(true)); } }
    }
    /// Find out ahead of time what the official player may play next, so there is no wait between songs.
    fn foresee(&self) {
        if !(self.seen)() || self.seeing.swap(true, Relaxed) { return; }
        for _ in 0..6 {
            let l: Vec<Track> = { let i = self.i.lock(); self.ahead(&i).into_iter().map(|k| i.list[k].track.clone()).collect() }; let t = l.into_iter().find(|t| !self.dead(&t.id));
            let Some(t) = t.filter(|t| self.framed(&t.id)) else { break }; let k = self.known(&t.id); if k.as_ref().is_some_and(|k| !k.list.is_empty()) { break; }
            if k.is_none() { self.client.turn(); match self.client.embeddable(&t.id) { Ok(true) => { self.note(&t.id, false, vec![t.clone()]); break; } Ok(false) => {} Err(_) => break } }
            match twin::seek(&self.client, &t) { Ok(l) => self.note(&t.id, true, l), Err(_) => break }
        }
        self.seeing.store(false, Relaxed);
    }
    /// Reported by the interface while the official player is in use. `id` is the video it speaks of, `code` the player's own error number.
    pub fn embed(self: &Arc<Self>, v: &Value) {
        let (t, shown, pos) = { let i = self.i.lock(); if !i.embed { return; } let Some(e) = i.list.get(i.at) else { return }; (e.track.clone(), i.stand.as_ref().map(|s| s.id.clone()).unwrap_or(e.track.id.clone()), i.embed_pos.0) };
        // Word of the video before this one.
        if v["id"].as_str().is_some_and(|x| x != shown) { return; }
        if let Some(e) = v["error"].as_str() {
            if e == "unplayable" && matches!(v["code"].as_u64(), None | Some(100 | 101 | 150)) {
                let mut s = self.known(&t.id).unwrap_or_default(); s.list.retain(|x| x.id != shown); self.note(&t.id, s.looked, s.list); return self.frame(pos, None);
            }
            // Four in a row, or no connection: trying the rest of the queue as well would not help.
            let stop = { let mut i = self.i.lock(); i.misses += 1; i.error = Some(e.into()); i.noted = i.want; i.embed_pos.2 = false; let s = i.misses > 4 || e == "offline"; if s { i.embed = false; i.paused_at = Some(i.embed_pos.0); i.misses = 0; } s };
            return if stop { self.tell() } else { self.idle() };
        }
        if v["ended"].as_bool() == Some(true) { self.leave(false); self.i.lock().embed_pos.2 = false; if !self.rest() { self.idle(); } return; }
        let mut i = self.i.lock(); let was = i.embed_pos; i.embed_pos = (v["pos"].as_u64().unwrap_or(0), v["dur"].as_u64().unwrap_or(0), v["playing"].as_bool().unwrap_or(false)); i.told = now_ms(); let ch = was.2 != i.embed_pos.2; let (stop, now) = (i.stop, i.embed_pos.0);
        // Reports come every second; a larger step is a jump and was not listened to.
        let d = now.saturating_sub(was.0); let h = i.heard; if was.2 && d < 5000 { i.heard += d; } if i.heard > 3000 { i.misses = 0; } let plays = h <= 3000 && i.heard > 3000 && i.stand.is_none(); if i.embed_pos.2 { i.on = true; } let first = h == 0 && i.heard > 0; drop(i); if ch { self.tell(); self.save(); self.refit(); } if first { self.prepare(); }
        if plays && self.known(&t.id).is_none() { self.note(&t.id, false, vec![t.clone()]); }
        if stop.is_some_and(|b| b > 0 && now >= b) { self.i.lock().stop = None; self.leave(false); if !self.rest() { self.idle(); } }
    }
    fn started(self: &Arc<Self>, token: u64) {
        let t = { let mut i = self.i.lock();
            if i.next.as_ref().is_some_and(|n| n.token == token) { if let Some((_, q)) = i.aim.take() { q.store(true, Relaxed); } if let Some(n) = i.next.take() { i.cur = Some(n.src); i.want = token; i.loading = false; i.stop = n.stop; i.carry = 0; i.heard = 0; i.kept = None; i.error = None; if let Some(k) = i.list.iter().position(|e| e.key == n.key) { i.at = k; } } }
            else if i.want != token { return; } i.misses = 0; i.list.get(i.at).map(|e| e.track.clone()) };
        if t.is_some() { self.engine.speed(self.pace()); }
        self.last(); std::thread::sleep(Duration::from_millis(15)); self.tell(); self.save(); self.study(); self.refit(); self.prepare();
    }
    /// The sound broke off early. Refused or past its date: ask for a fresh address from the next client, at the same
    /// place. After two fresh tries a refusal goes over to the official player; a broken file is opened once more.
    fn failed(self: &Arc<Self>, token: u64) {
        let (pos, loss, id) = { let i = self.i.lock(); if i.want != token || i.loading { return; } (self.engine.broke(), i.cur.as_ref().and_then(|c| c.buf.loss()), i.list.get(i.at).map(|e| e.track.id.clone())) };
        match loss {
            Some(Loss::Refused) => { if id.as_deref().is_some_and(|id| self.again(id)) { let _turn = self.turn.lock(); let h = self.i.lock().carry + self.engine.heard(); self.load(pos.max(1), true); self.i.lock().carry = h; } else { self.cut(pos); } }
            Some(_) => { if id.as_deref().is_some_and(|id| self.again(id)) { let _turn = self.turn.lock(); let h = self.i.lock().carry + self.engine.heard(); self.load(pos.max(1), true); self.i.lock().carry = h; } else { self.i.lock().on = true; self.frame(pos, Some("cut".into())); } }
            None => { if self.mend() { let _turn = self.turn.lock(); let h = self.i.lock().carry + self.engine.heard(); self.load(pos.max(1), true); self.i.lock().carry = h; } else { self.i.lock().on = true; self.frame(pos, Some("unplayable".into())); } }
        }
    }
    fn cut(self: &Arc<Self>, pos: u64) { let last = self.db.kv("direct_row").and_then(|s| serde_json::from_str(&s).ok()); let row = euterpe_core::innertube::rest(last, now_ms()); let _ = self.db.set_kv("direct_off", &row.1.to_string()); let _ = self.db.set_kv("direct_row", &serde_json::to_string(&row).unwrap_or_default()); { let mut i = self.i.lock(); if !i.loading { i.carry += self.engine.heard(); i.on = self.engine.is_playing() || i.cur.as_ref().is_some_and(|c| c.buf.lost()); } i.next = None; i.aim = None; } self.engine.stop(); self.frame(pos, Some("cut".into())) }
    fn idle(self: &Arc<Self>) { if self.rest() { return; } let turn = self.turn.lock(); let n = { let i = self.i.lock(); if i.loading || i.paused_at.is_some() { return; } self.next_index(&i) }; match n { Some(n) => { self.i.lock().at = n; self.load(0, true) } None => { drop(turn); let me = self.clone(); std::thread::spawn(move || me.extend(true)); } } }
    pub fn framed_now(&self) -> bool { self.i.lock().embed }
    /// Songs that came without a length get one, so the clock times are right.
    pub fn measure(self: &Arc<Self>) {
        if self.timing.swap(true, Relaxed) { return; } let me = self.clone();
        std::thread::spawn(move || {
            for _ in 0..12 {
                let l: Vec<Track> = { let i = me.i.lock(); i.list.iter().skip(i.at).take(30).map(|e| &e.track).filter(|t| t.dur == 0 && !files::own(&t.id)).cloned().collect() }; let Some(t) = l.into_iter().find(|t| me.whole(t) == 0) else { break }; me.client.turn();
                let Ok(l) = me.client.radio(&t.id) else { break }; let _ = me.db.set_near(&t.id, &l); let Some(d) = l.iter().find(|x| x.id == t.id).map(|x| x.dur).filter(|d| *d > 0) else { break };
                { let mut i = me.i.lock(); for e in &mut i.list { if e.track.id == t.id { e.track.dur = d; } } i.rev += 1; } let _ = me.db.put(&[Track { dur: d, ..t }]); me.tell();
            }
            me.timing.store(false, Relaxed);
        });
    }
    /// Resolve the next track ahead of time so it starts without a gap.
    pub fn prepare(self: &Arc<Self>) {
        // What is lined up but no longer comes next has to go now, not after the service has answered.
        let after = { let i = self.i.lock(); self.next_index(&i).and_then(|n| i.list.get(n)).map(|e| e.track.id.clone()) }; let framed = after.is_some_and(|id| self.framed(&id)); { let mut i = self.i.lock(); let n = self.next_index(&i).and_then(|n| i.list.get(n)).map(|e| (e.key, e.track.id.clone()));
            if i.next.as_ref().is_some_and(|x| (framed || n.as_ref().is_none_or(|n| n.0 != x.key || n.1 != x.id)) && self.engine.token() != x.token) { i.next = None; self.engine.set_next(None); } }
        let me = self.clone();
        std::thread::spawn(move || {
            me.weave(); me.extend(false); if me.official() { me.foresee(); let id = { let i = me.i.lock(); me.next_index(&i).and_then(|n| i.list.get(n)).map(|e| e.track.id.clone()) }; if id.is_none_or(|id| me.framed(&id)) { return; } }
            let (e, medley) = { let mut i = me.i.lock(); if i.loading || i.embed || i.paused_at.is_some() { return; }
                let Some(e) = me.next_index(&i).and_then(|n| i.list.get(n)).cloned() else { i.next = None; me.engine.set_next(None); return };
                // Two quick changes to the queue ask for the same song only once.
                let job = (e.key, i.medley); if i.next.as_ref().is_some_and(|n| n.key == e.key && n.id == e.track.id) || i.getting == Some(job) { return; } i.next = None; i.getting = Some(job); me.engine.set_next(None); (e, job.1) };
            let wanted = || { let i = me.i.lock(); i.getting == Some((e.key, medley)) && i.medley == medley && !i.loading && !i.embed && me.next_index(&i).and_then(|n| i.list.get(n)).is_some_and(|x| x.key == e.key && x.track.id == e.track.id) };
            let token = me.token.fetch_add(1, Relaxed) + 1;
            let got = (|| { let s = me.open(&e.track, token).ok()?; if medley || (s.buf.own && me.file_of(&e.track.id).is_some_and(|p| p.gain.is_none())) { let _ = me.score_of(&e.track.id, s.buf.clone(), &|_| wanted()); } if !wanted() { return None; } let s = if s.buf.own { me.open(&e.track, token).ok()? } else { s }; let (a, b) = me.part(&e.track, medley); let d = s.deck(a).ok()?; Some((s, d, Some(b).filter(|b| *b > a && *b < me.whole(&e.track)))) })();
            let ok = wanted(); let mut i = me.i.lock(); if i.getting == Some((e.key, medley)) { i.getting = None; } else { return; }
            if let Some((src, d, stop)) = got.filter(|_| ok && !i.loading) { i.next = Some(Next { key: e.key, id: e.track.id.clone(), token, src, stop }); me.engine.set_next(Some(d)); }
        });
    }
    /// What sits near a song. One that is only a file here is looked up by its name first.
    fn near(&self, t: &Track) -> anyhow::Result<Vec<Track>> {
        if !files::own(&t.id) { return self.client.radio(&t.id); }
        let k = format!("as:{}", t.id); let id = match self.db.kv(&k) { Some(i) => i, None => { let i = euterpe_core::import::resolve(&self.client, &t.title, &t.artist).filter(|x| x.1 >= 0.72 && !t.artist.is_empty()).map(|x| x.0.id).unwrap_or_default(); if self.client.resting().is_none() { let _ = self.db.set_kv(&k, &i); } i } };
        if id.is_empty() { anyhow::bail!("local"); } self.client.radio(&id)
    }
    /// Woven songs that are still to come leave an own list, so that they can be placed anew.
    fn unweave(i: &mut Inner) { if i.woven.is_none() { return; } let (at, Some(last)) = (i.at, i.list.iter().rposition(|e| !e.auto)) else { return }; let mut k = 0; i.list.retain(|e| { k += 1; k <= at + 1 || k > last || !e.auto }); }
    /// Set songs from outside into an own list, each chosen from what sits near the song before it.
    fn weave(self: &Arc<Self>) {
        let s = self.settings.lock().clone(); let every = s.weave as usize; if every == 0 { return; }
        let (spots, ids, names, sess, born, turn) = { let mut i = self.i.lock(); let Some(k) = i.woven else { return }; if i.weaving || i.until.is_some() || i.medley || i.repeat == Repeat::One { return; }
            let from = i.list.iter().position(|e| e.key == k).unwrap_or(0).min(i.at); let (from, had) = i.list[from..i.at.min(i.list.len())].iter().rposition(|e| e.auto).map_or((from, i.since), |n| (from + n, 0));
            // Songs asked for one by one keep the place they were given.
            let own: Vec<bool> = i.list.iter().map(|e| !e.auto && e.asked == 0).collect(); let l = taste::gaps(&own, from, i.at, every, every * 2 + 1, had); if l.is_empty() { return; } i.weaving = true;
            (l.into_iter().map(|n| (i.list[n - 1].key, i.list[n].key, i.list[n - 1].track.clone())).collect::<Vec<_>>(), i.list.iter().map(|e| e.track.id.clone()).collect::<HashSet<_>>(), i.list.iter().map(|e| taste::song_key(&e.track)).collect::<HashSet<_>>(), i.session.clone(), i.born, i.weft) };
        let (mut ids, mut names, mut any, mut moved) = (ids, names, false, false); let week = now_ms() - 7 * 86_400_000;
        for (a, b, seed) in spots {
            let Ok(r) = self.near(&seed) else { break }; let _ = self.db.set_near(&seed.id, &r); let (Ok(n), Ok(sig)) = (self.db.near(), self.db.signals()) else { break };
            // Something the person has not saved and has not heard lately: the rest of the list is their own already.
            let Some(t) = taste::queue(&r, &n, &sig, &sess, s.explore.max(0.4), &ids).into_iter().find(|t| !names.contains(&taste::song_key(t)) && sig.get(&t.id).is_none_or(|x| x.liked.is_none() && x.last < week)) else { continue };
            let _ = self.db.put(std::slice::from_ref(&t)); ids.insert(t.id.clone()); names.insert(taste::song_key(&t));
            let mut i = self.i.lock(); if i.born != born || i.weft != turn || i.until.is_some() || i.medley { break; } // The list was mixed or rearranged meanwhile: the place is gone, and new ones are looked for afterwards.
            let Some(k) = i.list.iter().position(|e| e.key == a) else { moved = true; continue }; if k < i.at { continue; } if i.list.get(k + 1).is_none_or(|e| e.key != b) { moved = true; continue; }
            let e = Self::entries(&mut i, vec![t], true); i.list.splice(k + 1..k + 1, e); i.rev += 1; any = true;
        }
        let again = { let mut i = self.i.lock(); i.weaving = false; moved || i.weft != turn || i.born != born }; if any { self.tell(); } if again { self.weave(); }
    }
    /// The setting changed: songs still to come are placed by the new measure.
    pub fn reweave(self: &Arc<Self>) { { let mut i = self.i.lock(); if i.woven.is_none() { return; } i.since = Self::since(&i).saturating_sub(1); Self::unweave(&mut i); i.weft += 1; i.woven = i.list.get(i.at).map(|e| e.key); i.rev += 1; } self.tell(); self.prepare(); }
    /// Keep a few songs ahead, chosen from what sits near the current one. With `play` the queue has run out and the first of them starts.
    fn extend(self: &Arc<Self>, play: bool) {
        // The end of the queue: the last song waits at its beginning, so the play button still has something to do.
        let end = || { let live = self.is_playing(); let mut i = self.i.lock(); if live || i.loading { return; } i.embed = false; if i.paused_at.is_none() { i.paused_at = Some(0); } drop(i); self.engine.stop(); self.tell(); };
        let done = { let mut i = self.i.lock(); if i.until.is_some() { if play { i.until = None; } true } else { false } }; if done { if play { end(); } return; }
        let (seed, mine, have, born) = { let mut i = self.i.lock(); if i.extending { if play { i.eager = Some(i.want); } return; } let Some(seed) = i.list.get(i.at).map(|e| e.track.clone()) else { return }; if !play && (i.list.len() - i.at > 6 || i.repeat != Repeat::Off) { return; } i.extending = true; (seed, play.then_some(i.want), i.list.iter().map(|e| e.track.id.clone()).collect::<HashSet<_>>(), i.born) }; let names: HashSet<String> = { let i = self.i.lock(); i.list.iter().rev().take(40).map(|e| taste::song_key(&e.track)).collect() };
        let s = self.settings.lock().clone();
        let more = if s.autoplay { self.near(&seed).ok() } else { None };
        let mut ok = false;
        // Nobody answers and the queue has run out: what is on this device goes on.
        if s.autoplay && play && more.is_none() {
            let l: Vec<Track> = self.local().into_iter().filter(|t| !have.contains(&t.id) && !names.contains(&taste::song_key(t))).take(12).collect();
            if !l.is_empty() { let mut i = self.i.lock(); if i.born == born { let e = Self::entries(&mut i, l, true); i.list.extend(e); i.rev += 1; ok = true; drop(i); (self.emit)("local", Value::Null); } }
        }
        if let Some(r) = more {
            let _ = self.db.set_near(&seed.id, &r);
            // The queue was replaced meanwhile: these songs belong to the old one.
            let stale = { let mut i = self.i.lock(); let s = i.born != born; if s { i.extending = false; i.eager = None; } s }; if stale { return self.extend(false); }
            let sess = self.i.lock().session.clone();
            if let (Ok(n), Ok(mut sig)) = (self.db.near(), self.db.signals()) { let (best, heed) = self.best(); taste::keep(&mut sig, &best, now_ms());
                if let Ok(own) = self.db.own_tracks() { let own: std::collections::HashMap<String, Track> = own.into_iter().map(|t| (t.id.clone(), t)).collect(); if let Ok(l) = euterpe_core::love::of(&self.db, &own, &n, &sig, &euterpe_core::love::duels(&self.db)) { euterpe_core::love::lean(&mut sig, &own, &l, now_ms(), Default::default()); } } taste::tier(&mut sig, &best, heed);
                let q = taste::queue(&r, &n, &sig, &sess, s.explore, &have); let mut i = self.i.lock(); if i.born != born { i.extending = false; i.eager = None; drop(i); return self.extend(false); } let e = Self::entries(&mut i, q.into_iter().filter(|t| !names.contains(&taste::song_key(t))).take(20).collect(), true); ok = !e.is_empty(); i.list.extend(e); i.rev += 1; }
        }
        let _turn = self.turn.lock(); let (play, n) = { let mut i = self.i.lock(); i.extending = false;
            // Somebody chose another song while the service was asked: that choice stands.
            let p = i.eager.take().or(mine) == Some(i.want); (p, (ok && p && i.at + 1 < i.list.len()).then_some(i.at + 1)) };
        if let Some(n) = n { self.leave(false); self.i.lock().at = n; self.load(0, true) } else if play { end() } else if ok { self.tell(); }
    }
}
/// The current song or its decoder still uses this file, besides the download and whoever asks.
fn held(b: &Arc<Buffer>) -> bool { Arc::strong_count(b) > 2 }
