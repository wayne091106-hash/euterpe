//! Progressive track buffer: downloads in the background, readable at once, cached on disk.
use parking_lot::{Condvar, Mutex};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const FIRST: u64 = 128 << 10;
const CHUNK: u64 = 768 << 10;

/// Why the rest of a file will not come. A dropped connection is not among them: the download waits until it is back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Loss { /// The service answered and declined, or keeps answering without sending anything.
    Refused, /// The address has passed its own end date.
    Expired, /// Nobody reads this any more.
    Unwanted }

/// Where the bytes are: in memory, or in a file once the sound is longer than about fifty minutes.
enum Store { Mem(Vec<u8>), Disk { file: std::fs::File, len: u64, at: Option<PathBuf> } }
const BIG: u64 = 48 << 20;
impl Store {
    fn len(&self) -> u64 { match self { Store::Mem(d) => d.len() as u64, Store::Disk { len, .. } => *len } }
    fn push(&mut self, b: &[u8]) -> io::Result<()> { match self { Store::Mem(d) => { d.extend_from_slice(b); Ok(()) } Store::Disk { file, len, .. } => { file.seek(SeekFrom::Start(*len))?; io::Write::write_all(file, b)?; *len += b.len() as u64; Ok(()) } } }
    fn read(&mut self, at: u64, out: &mut [u8]) -> io::Result<usize> { match self { Store::Mem(d) => { let from = &d[at as usize..]; let n = from.len().min(out.len()); out[..n].copy_from_slice(&from[..n]); Ok(n) } Store::Disk { file, len, .. } => { let n = ((*len - at) as usize).min(out.len()); file.seek(SeekFrom::Start(at))?; file.read(&mut out[..n]) } } }
}
impl Drop for Store { fn drop(&mut self) { if let Store::Disk { at: Some(p), .. } = self { let _ = std::fs::remove_file(p); } } }
struct State { data: Store, loss: Option<Loss> }
pub struct Buffer { state: Mutex<State>, more: Condvar, pub len: u64, away: AtomicBool, /// A file of the person's own, which is only read.
    pub own: bool }

impl Buffer {
    pub fn loss(&self) -> Option<Loss> { self.state.lock().loss }
    pub fn lost(&self) -> bool { self.loss().is_some() }
    /// The connection is down and the download is waiting for it.
    pub fn away(&self) -> bool { self.away.load(Relaxed) }
    pub fn loaded(&self) -> f32 { if self.len == 0 { 0.0 } else { self.state.lock().data.len() as f32 / self.len as f32 } }
    pub fn from_bytes(data: Vec<u8>) -> Arc<Self> { Self::of(Store::Mem(data)) }
    fn of(data: Store) -> Arc<Self> { let len = data.len(); Arc::new(Self { state: Mutex::new(State { data, loss: None }), more: Condvar::new(), len, away: AtomicBool::new(false), own: false }) }
    /// A file of the person's own. It stays where it is and is read from there.
    pub fn file(p: &Path) -> io::Result<Arc<Self>> { let file = std::fs::File::open(p)?; let len = file.metadata()?.len(); Ok(Arc::new(Self { state: Mutex::new(State { data: Store::Disk { file, len, at: None }, loss: None }), more: Condvar::new(), len, away: AtomicBool::new(false), own: true })) }
    /// Runs as long as someone else holds the buffer; when the last reader is gone, so is the download.
    pub fn fetch(agent: ureq::Agent, url: String, len: u64, cache: Option<PathBuf>) -> Arc<Self> {
        static N: AtomicU32 = AtomicU32::new(0);
        let disk = || { let p = cache.as_ref().filter(|_| len > BIG)?.with_extension(format!("long{}.part", N.fetch_add(1, Relaxed))); let file = std::fs::File::options().read(true).write(true).create(true).truncate(true).open(&p).ok()?; Some(Store::Disk { file, len: 0, at: Some(p) }) };
        let b = Arc::new(Self { state: Mutex::new(State { data: disk().unwrap_or_else(|| Store::Mem(Vec::with_capacity(len.min(BIG) as usize))), loss: None }), more: Condvar::new(), len, away: AtomicBool::new(false), own: false });
        let me = b.clone();
        std::thread::Builder::new().name("fetch".into()).stack_size(512 << 10).spawn(move || {
            match me.download(&agent, &url) { Err(l) => me.state.lock().loss = Some(l), Ok(()) => if let Some(p) = cache { let _ = me.save(&p); } }
            me.more.notify_all();
        }).expect("thread");
        b
    }
    fn download(self: &Arc<Self>, agent: &ureq::Agent, url: &str) -> Result<(), Loss> {
        let (mut tries, mut mute, mut torn, mut part) = (0u32, 0, 0, vec![0u8; 32 << 10]);
        loop {
            let at = self.state.lock().data.len(); if at >= self.len { return Ok(()); }
            if Arc::strong_count(self) == 1 { return Err(Loss::Unwanted); }
            let end = (at + if at < FIRST { FIRST } else { CHUNK }).min(self.len); let mut got = 0;
            match agent.get(url).set("Range", &format!("bytes={at}-{}", end - 1)).call() {
                Ok(r) if r.status() == 206 || at == 0 => {
                    self.away.store(false, Relaxed); let mut r = r.into_reader().take(end - at);
                    // What arrived before a break is kept, so the next try starts behind it.
                    while let Ok(n @ 1..) = r.read(&mut part) { if self.state.lock().data.push(&part[..n]).is_err() { return Err(Loss::Unwanted); } self.more.notify_all(); got += n as u64; if Arc::strong_count(self) == 1 { return Err(Loss::Unwanted); } }
                    torn = 0; if got == end - at { tries = 0; mute = 0; continue; }
                    if got > 0 { tries = 0; mute = 0; } else { mute += 1; }
                }
        // A refusal from the address itself (401/403/410) is taken as an address that ran out, so the caller asks for a
        // fresh one first. Only a rate limit or an answer that keeps saying no is a refusal of the service.
        Err(ureq::Error::Status(c, _)) if c < 500 && c != 408 => return Err(if expired(url) || matches!(c, 401 | 403 | 410) { Loss::Expired } else { Loss::Refused }),
                Err(ureq::Error::Transport(t)) => { self.away.store(true, Relaxed); mute = 0; if t.kind() == ureq::ErrorKind::Io { torn += 1; } }
                _ => mute += 1,
            }
            // The other side can be reached and still sends nothing: that is an answer too.
            if mute > 5 { return Err(Loss::Refused); }
            // Connections torn down on the way say nothing about the service. A new address is asked for instead.
            if torn > 5 { return Err(Loss::Expired); }
            tries = (tries + 1).min(5); std::thread::sleep(Duration::from_millis((250 << tries).min(5000)));
        }
    }
    fn save(&self, p: &Path) -> io::Result<()> {
        static N: AtomicU32 = AtomicU32::new(0);
        let tmp = p.with_extension(format!("{}.part", N.fetch_add(1, Relaxed)));
        let mut g = self.state.lock(); let r = match &mut g.data { Store::Mem(d) => std::fs::write(&tmp, d), Store::Disk { at: Some(from), .. } => std::fs::copy(from, &tmp).map(|_| ()), Store::Disk { .. } => return Ok(()) }.and_then(|_| std::fs::rename(&tmp, p)); if r.is_err() { let _ = std::fs::remove_file(tmp); } r
    }
}
/// Addresses carry the second they stop working.
fn expired(url: &str) -> bool { url.split(['?', '&']).find_map(|p| p.strip_prefix("expire=")).and_then(|s| s.parse::<i64>().ok()).is_some_and(|t| t * 1000 <= crate::now_ms()) }

/// Open a kept file and mark it as used. A file whose parts do not add up is removed, so it is fetched again.
pub fn cached(p: &Path) -> Option<Arc<Buffer>> {
    if std::fs::metadata(p).ok()?.len() > BIG { let mut file = std::fs::File::options().read(true).write(true).open(p).ok()?; if !spans(&mut file) { drop(file); let _ = std::fs::remove_file(p); return None; } let len = file.metadata().ok()?.len(); let _ = file.set_modified(SystemTime::now()); return Some(Buffer::of(Store::Disk { file, len, at: None })); }
    let b = std::fs::read(p).ok()?; if !whole(&b) { let _ = std::fs::remove_file(p); return None; }
    if let Ok(f) = std::fs::File::options().append(true).open(p) { let _ = f.set_modified(SystemTime::now()); } Some(Buffer::from_bytes(b))
}
/// `whole` for a file that is not read into memory.
fn spans(f: &mut std::fs::File) -> bool {
    let Ok(len) = f.metadata().map(|m| m.len()) else { return false }; let (mut at, mut first) = (0u64, true);
    while at < len { let mut h = [0u8; 16]; if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut h[..8]).is_err() { return false; } if std::mem::take(&mut first) && &h[4..8] != b"ftyp" { return false; } let n = match u32::from_be_bytes([h[0], h[1], h[2], h[3]]) { 0 => return true, 1 => { if f.read_exact(&mut h[8..]).is_err() { return false; } u64::from_be_bytes(h[8..].try_into().unwrap()) } n => n as u64 }; if n < 8 { return false; } at = at.saturating_add(n); }
    at == len
}
/// The top-level boxes of an mp4 file have to end exactly where the file does.
fn whole(b: &[u8]) -> bool {
    if b.get(4..8) != Some(b"ftyp") { return false; } let mut at = 0usize;
    while at < b.len() { let Some(h) = b.get(at..at + 8) else { return false }; let n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
        let n = match n { 0 => return true, 1 => match b.get(at + 8..at + 16) { Some(x) => u64::from_be_bytes(x.try_into().unwrap()) as usize, None => return false }, n => n }; if n < 8 { return false; } let Some(x) = at.checked_add(n) else { return false }; at = x; }
    at == b.len()
}

/// Keep the files in a folder under `max` bytes, dropping those not used for longest.
pub fn trim_cache(dir: &Path, max: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = rd.flatten().filter_map(|e| { let m = e.metadata().ok().filter(|m| m.is_file())?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    // Left behind when the program ended while writing.
    files.retain(|f| { let old = f.2.extension().is_some_and(|x| x == "part") && f.0.elapsed().is_ok_and(|t| t.as_secs() > 3600); if old { let _ = std::fs::remove_file(&f.2); } !old });
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, n, p) in files { if total <= max { break; } if std::fs::remove_file(p).is_ok() { total -= n; } }
}

/// What the owner of a cursor can still tell it after handing it over.
#[derive(Default)]
pub struct Gate { /// Let the reader jump. Off while the header is read: a reader that may jump looks at every segment up to the end first.
    pub jump: AtomicBool, /// Give up waiting for data.
    pub stop: Arc<AtomicBool>, /// Give up as well, but only until `open`.
    pub drop: Arc<AtomicBool>, pub open: AtomicBool }
pub struct Cursor { buf: Arc<Buffer>, at: u64, gate: Arc<Gate> }
impl Cursor {
    pub fn new(buf: Arc<Buffer>) -> Self { Self::gated(buf, Arc::new(Gate { jump: AtomicBool::new(true), ..Default::default() })) }
    pub fn gated(buf: Arc<Buffer>, gate: Arc<Gate>) -> Self { Self { buf, at: 0, gate } }
}
impl Read for Cursor {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.buf.len { return Ok(0); }
        let mut s = self.buf.state.lock();
        while s.data.len() <= self.at {
            if s.loss.is_some() || self.gate.stop.load(Relaxed) || (!self.gate.open.load(Relaxed) && self.gate.drop.load(Relaxed)) { return Err(io::Error::other("stream lost")); }
            self.buf.more.wait_for(&mut s, Duration::from_millis(250));
        }
        let n = s.data.read(self.at, out)?;
        self.at += n as u64;
        Ok(n)
    }
}
impl Seek for Cursor {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        let to = match p { SeekFrom::Start(n) => n as i64, SeekFrom::End(n) => self.buf.len as i64 + n, SeekFrom::Current(n) => self.at as i64 + n };
        if to < 0 { return Err(io::ErrorKind::InvalidInput.into()); }
        self.at = to as u64;
        Ok(self.at)
    }
}
impl symphonia::core::io::MediaSource for Cursor {
    fn is_seekable(&self) -> bool { self.gate.jump.load(Relaxed) }
    fn byte_len(&self) -> Option<u64> { Some(self.buf.len) }
}
