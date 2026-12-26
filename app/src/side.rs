//! Things beside the main window: lyrics on the desktop, and a page on the home network where guests ask for songs.
use crate::App;
use euterpe_core::{innertube::{F_SONGS, F_VIDEOS}, model::Track, taste, titles};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{collections::HashMap, io::{BufRead, BufReader, Read, Write}, net::{IpAddr, TcpListener, TcpStream, UdpSocket}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc}, time::{Duration, Instant}};

struct Ask { key: u64, id: String, guest: String, who: String, round: usize }
struct Guest { name: String, asked: usize, from: IpAddr, seen: Instant, since: Instant, calls: u32 }
/// Everything the evening remembers, behind one lock that is never held while something else is waited for.
#[derive(Default)]
struct Room { asks: Vec<Ask>, guests: HashMap<String, Guest>, found: HashMap<String, Track>, calls: Option<(Instant, u32)> }
pub struct Party { token: String, host: String, sign: std::hash::RandomState, stop: AtomicBool, open: Mutex<HashMap<IpAddr, usize>>, room: Mutex<Room>, /// One wish is placed at a time, so turns stay fair.
    turn: Mutex<()> }
/// A connection that has to be done by a certain moment, however slowly the other side sends.
struct Due { s: TcpStream, end: Instant }
impl Read for Due { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { let left = self.end.saturating_duration_since(Instant::now()); if left.is_zero() { return Err(std::io::ErrorKind::TimedOut.into()); } self.s.set_read_timeout(Some(left))?; self.s.read(b) } }
const PHONES: usize = 40;
const EACH: usize = 6;
const WAITING: usize = 5;

/// The address this computer has on the home network. Nothing is sent: a UDP socket only picks its route.
fn lan() -> Option<IpAddr> {
    #[cfg(debug_assertions)]
    if let Some(ip) = std::env::var("EUTERPE_PARTY").ok().and_then(|s| s.parse().ok()) { return Some(ip); }
    let s = UdpSocket::bind("0.0.0.0:0").ok()?; s.connect("192.0.2.1:9").ok()?; let ip = s.local_addr().ok()?.ip(); near(ip).then_some(ip)
}
fn near(ip: IpAddr) -> bool { match ip { IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(), IpAddr::V6(v) => v.is_loopback() } }
fn clean(s: &str, n: usize) -> String { s.chars().filter(|c| !c.is_control()).take(n).collect::<String>().trim().to_string() }
fn unescape(s: &str) -> String { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { match b[i] { b'%' => if let Some(x) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(x); i += 2; } else { o.push(b'%') }, b'+' => o.push(b' '), c => o.push(c) } i += 1; } String::from_utf8_lossy(&o).into_owned() }

static PARTY: Mutex<Option<Arc<Party>>> = Mutex::new(None);
/// Opens, closes or shows the evening. Closing answers no phone any more.
pub fn party(app: &Arc<App>, on: Option<bool>) -> anyhow::Result<Value> {
    let mut p = PARTY.lock(); match on { Some(false) => { if let Some(p) = p.take() { p.close(); } } Some(true) if p.is_none() => *p = Some(Party::start(app)?), _ => {} }
    Ok(p.as_ref().map(|p| p.view()).unwrap_or(Value::Null))
}

impl Party {
    pub fn start(app: &Arc<App>) -> anyhow::Result<Arc<Party>> {
        let ip = lan().ok_or_else(|| anyhow::anyhow!("no_lan"))?; let l = TcpListener::bind((ip, 0))?; let port = l.local_addr()?.port(); l.set_nonblocking(true)?;
        let token: String = { use rand::Rng; let mut r = rand::rng(); (0..20).map(|_| b"abcdefghijkmnpqrstuvwxyz23456789"[r.random_range(0..32)] as char).collect() };
        let p = Arc::new(Party { token, host: format!("{ip}:{port}"), sign: Default::default(), stop: AtomicBool::new(false), open: Default::default(), room: Default::default(), turn: Default::default() });
        let (me, app) = (p.clone(), app.clone());
        std::thread::Builder::new().name("party".into()).stack_size(256 << 10).spawn(move || while !me.stop.load(Relaxed) {
            match l.accept() {
                Ok((mut s, from)) => {
                    let ip = from.ip(); if !near(ip) { continue; }
                    let ok = { let mut o = me.open.lock(); let all: usize = o.values().sum(); let n = o.entry(ip).or_default(); let ok = (*n < EACH || (cfg!(debug_assertions) && ip.is_loopback())) && all < 60; if ok { *n += 1; } ok };
                    if !ok { let _ = s.write_all(b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); continue; }
                    let (m, app) = (me.clone(), app.clone()); let done = move |p: &Party| { let mut o = p.open.lock(); if let Some(n) = o.get_mut(&ip) { *n -= 1; if *n == 0 { o.remove(&ip); } } };
                    if std::thread::Builder::new().stack_size(1 << 20).spawn(move || { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| m.serve(&app, s, ip))); done(&m); }).is_err() { done(&me); }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(60)),
            }
        })?;
        Ok(p)
    }
    pub fn close(&self) { self.stop.store(true, Relaxed); }
    pub fn url(&self) -> String { format!("http://{}/{}/", self.host, self.token) }
    pub fn view(&self) -> Value {
        let qr = qrcode::QrCode::new(self.url()).ok(); let r = self.room.lock();
        json!({"url": self.url(), "qr": qr.map(|q| json!({"n": q.width(), "bits": q.to_colors().iter().map(|c| if *c == qrcode::Color::Dark { '1' } else { '0' }).collect::<String>()})), "guests": r.guests.values().filter(|x| !x.name.is_empty()).map(|x| x.name.clone()).collect::<Vec<_>>(), "asks": r.asks.iter().map(|a| json!({"key": a.key, "id": a.id, "who": a.who})).collect::<Vec<_>>()})
    }
    /// A phone's number is made here and signed, so it cannot invent others.
    fn seal(&self, n: &str) -> String { use std::hash::BuildHasher; format!("{:016x}", self.sign.hash_one(n)) }
    fn number(&self) -> String { use rand::Rng; let n = format!("{:016x}", rand::rng().random::<u64>()); let s = self.seal(&n); n + &s }
    fn ours(&self, g: &str) -> bool { g.len() == 32 && g.is_char_boundary(16) && self.seal(&g[..16]) == g[16..] }
    fn serve(&self, app: &Arc<App>, s: TcpStream, ip: IpAddr) -> anyhow::Result<()> {
        s.set_nonblocking(false)?; s.set_write_timeout(Some(Duration::from_secs(5)))?; let mut out = s.try_clone()?; let mut r = BufReader::new(Due { s, end: Instant::now() + Duration::from_secs(5) }.take(12 << 10));
        let mut line = String::new(); r.read_line(&mut line)?; let mut w = line.split_whitespace(); let (method, path) = (w.next().unwrap_or("").to_string(), w.next().unwrap_or("").to_string()); let (mut len, mut host) = (0usize, String::new());
        loop { let mut h = String::new(); if r.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" { break; } if let Some((k, v)) = h.split_once(':') { match k.to_ascii_lowercase().as_str() { "content-length" => len = v.trim().parse().unwrap_or(0), "host" => host = v.trim().to_string(), _ => {} } } }
        // A page elsewhere on the web cannot reach this one through a renamed address, nor guess the path.
        let (path, query) = path.split_once('?').unwrap_or((&path, "")); let rest = path.strip_prefix('/').and_then(|p| p.strip_prefix(self.token.as_str())).and_then(|p| p.strip_prefix('/'));
        let Some(rest) = rest.filter(|_| host == self.host && !self.stop.load(Relaxed)) else { return Ok(write!(out, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?); };
        let q: HashMap<String, String> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), unescape(v))).collect();
        if method == "GET" && rest.is_empty() { let b = include_str!("party.html").replace("{{lang}}", &app.player.settings.lock().ui["lang"].as_str().unwrap_or("zh-TW").chars().filter(|c| c.is_alphanumeric() || *c == '-').collect::<String>()).replace("{{id}}", &self.number()); return Ok(write!(out, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; img-src https://i.ytimg.com https://*.googleusercontent.com https://*.ggpht.com\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len())?); }
        let body: Value = if method == "POST" && len > 0 && len <= 2048 { let mut b = vec![0; len]; r.read_exact(&mut b)?; serde_json::from_slice(&b).unwrap_or(Value::Null) } else { Value::Null };
        let v = match (method.as_str(), rest) { ("GET", "now") => self.now(app, q.get("g").map(String::as_str).unwrap_or("")), ("GET", "find") => self.find(app, ip, q.get("g").map(String::as_str).unwrap_or(""), &clean(q.get("q").map(String::as_str).unwrap_or(""), 60)), ("POST", "ask") => self.ask(app, ip, &body), ("POST", "drop") => self.take_back(app, &body), _ => json!({"no": "path"}) }.to_string();
        Ok(write!(out, "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len())?)
    }
    fn short(t: &Track) -> Value { let c = titles::clean(&t.title, &t.artist, t.video); json!({"id": t.id, "name": c.name, "by": c.by, "cover": t.cover}) }
    fn now(&self, app: &Arc<App>, guest: &str) -> Value {
        let l = app.player.ahead_of(12); let r = self.room.lock();
        json!({"list": l.iter().map(|(k, t)| { let a = r.asks.iter().find(|a| a.key == *k); let mut v = Self::short(t); v["key"] = json!(k); v["who"] = json!(a.map(|a| &a.who)); v["mine"] = json!(a.is_some_and(|a| a.guest == guest)); v }).collect::<Vec<_>>()})
    }
    fn find(&self, app: &Arc<App>, ip: IpAddr, guest: &str, q: &str) -> Value {
        if q.is_empty() { return json!([]); } if !self.may(guest, ip) { return json!({"no": "slow"}); }
        let own: Vec<Track> = app.sound(q).ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default(); let mut l: Vec<Track> = own.into_iter().take(4).collect(); if self.budget() { if let Ok(f) = app.client.search_tracks(q, F_SONGS) { for t in f { if l.len() < 14 && taste::is_song(&t) && !l.iter().any(|x| x.id == t.id) { l.push(t); } } } }
        let mut r = self.room.lock(); if r.found.len() > 2000 { r.found.clear(); } for t in &l { r.found.insert(t.id.clone(), t.clone()); } json!(l.iter().map(Self::short).collect::<Vec<_>>())
    }
    /// Searches in the catalogue for the whole evening: too many a minute and the service would pause this computer.
    fn budget(&self) -> bool { let mut r = self.room.lock(); let c = r.calls.get_or_insert((Instant::now(), 0)); if c.0.elapsed() > Duration::from_secs(60) { *c = (Instant::now(), 0); } c.1 += 1; c.1 <= 90 }
    /// At most forty questions a minute from one phone and a few phones per address. Places of phones that went quiet are given away.
    fn may(&self, guest: &str, ip: IpAddr) -> bool {
        if !self.ours(guest) { return false; } let mut r = self.room.lock(); let Room { asks, guests, .. } = &mut *r;
        if !guests.contains_key(guest) {
            guests.retain(|k, g| g.seen.elapsed() < Duration::from_secs(600) || asks.iter().any(|a| a.guest == *k)); let near = guests.values().filter(|g| g.from == ip).count(); if guests.len() >= PHONES || (near >= 4 && !(cfg!(debug_assertions) && ip.is_loopback())) { return false; }
        }
        let now = Instant::now(); let x = guests.entry(guest.into()).or_insert_with(|| Guest { name: String::new(), asked: 0, from: ip, seen: now, since: now, calls: 0 }); x.seen = now; if x.since.elapsed() > Duration::from_secs(60) { x.since = now; x.calls = 0; } x.calls += 1; x.calls <= 40
    }
    fn ask(&self, app: &Arc<App>, ip: IpAddr, b: &Value) -> Value {
        let (guest, name) = (b["g"].as_str().unwrap_or(""), clean(b["who"].as_str().unwrap_or(""), 16)); if name.is_empty() || !self.may(guest, ip) { return json!({"no": "slow"}); }
        let Some(mut t) = b["id"].as_str().and_then(|i| self.room.lock().found.get(i).cloned()) else { return json!({"no": "gone"}) };
        let backing = b["backing"].as_bool() == Some(true); let mut plain = false;
        if backing { let c = titles::clean(&t.title, &t.artist, t.video); let word = if titles::norm(&c.name).iter().any(|c| ('\u{3040}'..'\u{3100}').contains(c)) { "カラオケ" } else if c.name.is_ascii() { "karaoke instrumental" } else { "伴奏" };
            let hit = if self.budget() { app.client.search_tracks(&format!("{} {} {word}", c.name, c.by), F_VIDEOS).ok() } else { None }.and_then(|l| l.into_iter().take(8).find(|x| { let s = x.title.to_lowercase(); ["伴奏", "karaoke", "カラオケ", "instrumental", "off vocal", "ktv"].iter().any(|w| s.contains(w)) && titles::similar(&titles::clean(&x.title, &x.artist, true).name, &c.name) > 0.5 })); match hit { Some(x) => t = x, None => plain = true } }
        let _turn = self.turn.lock(); let ahead = app.player.ahead_of(usize::MAX);
        // Turns go round by person: a new wish stands behind the last one of the same round.
        let (round, after) = { let mut r = self.room.lock(); let Room { asks, guests, .. } = &mut *r;
            if let Some(a) = asks.iter().find(|a| a.id == t.id && ahead.iter().any(|x| x.0 == a.key)) { return json!({"no": "twice", "who": a.who}); }
            let wait: Vec<&Ask> = ahead.iter().skip(1).filter_map(|(k, _)| asks.iter().find(|a| a.key == *k)).collect(); if wait.iter().filter(|a| a.guest == guest).count() >= WAITING { return json!({"no": "many"}); }
            let Some(x) = guests.get_mut(guest) else { return json!({"no": "slow"}) }; x.name = name.clone(); x.asked += 1; let mine = x.asked - 1;
            let round = mine.max(wait.iter().map(|a| a.round).min().unwrap_or(0)); (round, wait.iter().rfind(|a| a.round <= round).map(|a| a.key)) };
        let _ = app.db.put(std::slice::from_ref(&t)); let Some(key) = app.player.enqueue(vec![t.clone()], after.is_none(), after, 2).first().copied() else { return json!({"no": "gone"}) };
        { let mut r = self.room.lock(); r.asks.push(Ask { key, id: t.id.clone(), guest: guest.into(), who: name, round }); if r.asks.len() > 400 { r.asks.remove(0); } }
        (app.emit)("party", self.view()); json!({"ok": true, "plain": plain, "name": Self::short(&t)["name"]})
    }
    fn take_back(&self, app: &Arc<App>, b: &Value) -> Value {
        let (guest, key) = (b["g"].as_str().unwrap_or(""), b["key"].as_u64().unwrap_or(0)); { let mut r = self.room.lock(); let Some(i) = r.asks.iter().position(|x| x.key == key && x.guest == guest) else { return json!({"no": "gone"}) }; r.asks.remove(i); } app.player.remove(&[key]); (app.emit)("party", self.view()); json!({"ok": true})
    }
}

/// Lyrics on the desktop: a window without a frame that lets clicks through once it is locked.
#[cfg(desktop)]
pub mod words {
    use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    const KEYS: &str = "Ctrl+Alt+L";
    pub fn set(h: &AppHandle, on: Option<bool>, lock: Option<bool>) -> tauri::Result<bool> {
        use tauri::Emitter; let w = h.get_webview_window("words");
        if on == Some(false) { let _ = h.global_shortcut().unregister(KEYS); if let Some(w) = w { w.destroy()?; } let _ = h.emit("words", serde_json::json!({"on": false})); return Ok(false); }
        let Some(w) = w else {
            if on != Some(true) { return Ok(false); }
            let b = WebviewWindowBuilder::new(h, "words", WebviewUrl::App("index.html#words".into())).title("Euterpe").inner_size(920.0, 150.0).min_inner_size(360.0, 90.0).decorations(false).transparent(true).shadow(false).always_on_top(true).skip_taskbar(true).focused(false);
            #[cfg(target_os = "windows")]
            let b = crate::shared(b);
            let w = b.build()?;
            if let Some(m) = w.primary_monitor()? { let (a, k) = (m.work_area(), m.scale_factor()); let s = LogicalSize::new(920.0, 150.0).to_physical::<i32>(k); let _ = w.set_position(PhysicalPosition::new(a.position.x + (a.size.width as i32 - s.width) / 2, a.position.y + a.size.height as i32 - s.height - (24.0 * k) as i32)); }
            let _ = h.global_shortcut().on_shortcut(KEYS, |h, _, e| if e.state == ShortcutState::Pressed { let h = h.clone(); let _ = h.clone().run_on_main_thread(move || { let _ = set(&h, None, None); }); });
            let _ = h.emit("words", serde_json::json!({"on": true, "lock": false})); return Ok(true);
        };
        // Without a word about the lock it changes over.
        static LOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); use std::sync::atomic::Ordering::Relaxed;
        let l = lock.unwrap_or(!LOCK.load(Relaxed)); LOCK.store(l, Relaxed); w.set_ignore_cursor_events(l)?; let _ = h.emit("words", serde_json::json!({"on": true, "lock": l})); Ok(true)
    }
}
