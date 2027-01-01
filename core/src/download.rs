//! Songs saved for listening without a connection: one at a time, in the background, resumable.
//! The service hands out one signed address per song and answers quick repeated part requests with 403, so a song is
//! fetched in one request and, when interrupted, goes on from where it stopped with a fresh address.
use crate::db::Db;
use crate::files::own;
use crate::innertube::{Audio, Client, Quality, UA};
use crate::model::Track;
use anyhow::Result;
use parking_lot::{Condvar, Mutex};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type Notify = Arc<dyn Fn(&str, Value) + Send + Sync>;

const CHUNK: usize = 64 << 10;
const PROGRESS_EVERY: Duration = Duration::from_millis(350);
/// How often a refusal, a short body or a broken connection is tried before the song is given up.
const MAX_ERRORS: u32 = 5;
const MAX_REFUSALS: u32 = 4;
const MAX_BUSY: u32 = 6;
const KEEP_FINISHED: Duration = Duration::from_secs(25);
/// Songs longer than this (15 minutes) are not downloaded: they are mixes or videos and take too much room.
pub const MAX_SECONDS: u32 = 900;

/// Where the audio comes from. The real one asks the catalogue client; tests hand out their own addresses.
pub trait Source: Send + Sync { fn best(&self, id: &str, quality: Quality) -> Result<Audio>; }
impl Source for Client { fn best(&self, id: &str, quality: Quality) -> Result<Audio> { self.audio_best(id, quality) } }

#[derive(Clone, Debug, PartialEq)]
enum Step { Queued, Working, Waiting(u64), Done, Failed(String) }
impl Step {
    fn tag(&self) -> &'static str { match self { Step::Queued => "queued", Step::Working => "working", Step::Waiting(_) => "waiting", Step::Done => "done", Step::Failed(_) => "failed" } }
}

#[derive(Clone, Debug)]
struct Job { track: Track, quality: Quality, step: Step, got: u64, total: u64, finished: Option<Instant> }

struct Shared { jobs: Vec<Job>, /// Songs the worker should let go of.
    stop: HashSet<String>, /// Every song saved in the download folder.
    done: HashSet<String> }

pub struct Downloader {
    src: Arc<dyn Source>,
    db: Arc<Db>,
    dir: PathBuf,
    agent: ureq::Agent,
    emit: Notify,
    saved: Arc<dyn Fn() + Send + Sync>,
    shared: Mutex<Shared>,
    cv: Condvar,
    /// Between two tries of the same song, doubled each time up to `backoff_max`.
    backoff: Duration,
    /// The floor and ceiling of a pause the service asked for.
    wait_min: Duration,
    wait_max: Duration,
    /// A small rest between two songs so successive asks do not look like a burst.
    gap: Duration,
}

impl Downloader {
    /// One worker for the whole program. Songs that were already saved in this folder are known from the library.
    pub fn new(src: Arc<Client>, db: Arc<Db>, dir: PathBuf, emit: Notify, saved: Arc<dyn Fn() + Send + Sync>) -> Arc<Self> {
        Self::start(src, db, dir, emit, saved, Duration::from_millis(400), Duration::from_secs(1), Duration::from_secs(5), Duration::from_secs(120))
    }
    #[allow(clippy::too_many_arguments)]
    fn start(src: Arc<dyn Source>, db: Arc<Db>, dir: PathBuf, emit: Notify, saved: Arc<dyn Fn() + Send + Sync>, gap: Duration, backoff: Duration, wait_min: Duration, wait_max: Duration) -> Arc<Self> {
        let _ = fs::create_dir_all(&dir);
        let done = db.saved_ids(&dir).unwrap_or_default().into_iter().collect();
        let me = Arc::new(Self { src, db, dir, agent: crate::innertube::agent(), emit, saved, shared: Mutex::new(Shared { jobs: vec![], stop: HashSet::new(), done }), cv: Condvar::new(), backoff, wait_min, wait_max, gap });
        let worker = me.clone();
        std::thread::Builder::new().name("download".into()).stack_size(512 << 10).spawn(move || worker.run()).expect("download thread");
        me
    }

    /// What is saved, what is under way and what went wrong, as the interface shows it.
    pub fn state(&self) -> Value { self.view(&self.shared.lock()) }

    /// Ask for songs to be kept in the quality asked for. Songs that are here already are left alone; a song that failed is tried again.
    pub fn enqueue(&self, tracks: &[Track], quality: Quality) -> Value {
        let mut sh = self.shared.lock();
        self.prune(&mut sh);
        let mut woke = false;
        for t in tracks {
            if own(&t.id) || sh.done.contains(&t.id) || t.dur > MAX_SECONDS { continue; }
            if let Some(j) = sh.jobs.iter_mut().find(|j| j.track.id == t.id) {
                if matches!(j.step, Step::Failed(_)) { j.step = Step::Queued; j.quality = quality; j.finished = None; j.got = 0; woke = true; }
                continue;
            }
            sh.jobs.push(Job { track: t.clone(), quality, step: Step::Queued, got: 0, total: 0, finished: None });
            woke = true;
        }
        let v = self.view(&sh);
        drop(sh);
        if woke { self.cv.notify_all(); }
        (self.emit)("download", v.clone());
        v
    }

    /// Let go of queued and running downloads; a finished or failed entry is simply taken out of the list.
    /// The part of a cancelled song is removed as soon as the worker lets go of it.
    pub fn cancel(&self, ids: Option<&[String]>) -> Value {
        let mut sh = self.shared.lock();
        let hit = |id: &str| ids.is_none_or(|l| l.iter().any(|x| x == id));
        let mut active = vec![];
        sh.jobs.retain(|j| {
            if !hit(&j.track.id) { return true; }
            if matches!(j.step, Step::Working | Step::Waiting(_)) { active.push(j.track.id.clone()); }
            false
        });
        for id in active { sh.stop.insert(id); }
        let v = self.view(&sh);
        drop(sh);
        (self.emit)("download", v.clone());
        v
    }

    /// Delete a saved song from this device, and forget it.
    pub fn remove(&self, id: &str) -> Value {
        {
            let mut sh = self.shared.lock();
            if sh.jobs.iter().any(|j| j.track.id == id && matches!(j.step, Step::Working | Step::Waiting(_))) { sh.stop.insert(id.into()); }
            sh.jobs.retain(|j| j.track.id != id);
        }
        let mut sh = self.shared.lock();
        let paths = self.db.drop_downloads(&self.dir, id).unwrap_or_default();
        sh.done.remove(id);
        if let Ok(rd) = fs::read_dir(&self.dir) {
            let lead = format!("{id}.");
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n == id || n.starts_with(&lead) { let _ = fs::remove_file(e.path()); }
            }
        }
        for p in paths { let _ = fs::remove_file(p); }
        let v = self.view(&sh);
        drop(sh);
        (self.emit)("download", v.clone());
        (self.saved)();
        v
    }

    /// Delete every song saved for listening without a connection, and forget them. Downloads under way are cancelled too.
    pub fn clear(&self) -> Value {
        {
            let mut sh = self.shared.lock();
            let live: Vec<String> = sh.jobs.iter().filter(|j| matches!(j.step, Step::Working | Step::Waiting(_))).map(|j| j.track.id.clone()).collect();
            for id in live { sh.stop.insert(id); }
            sh.jobs.clear();
            sh.done.clear();
        }
        for id in self.db.saved_ids(&self.dir).unwrap_or_default() {
            for p in self.db.drop_downloads(&self.dir, &id).unwrap_or_default() { let _ = fs::remove_file(p); }
        }
        // Partial files and any other leftover in the download folder go as well.
        if let Ok(rd) = fs::read_dir(&self.dir) {
            for e in rd.flatten() { if e.file_type().is_ok_and(|t| t.is_file()) { let _ = fs::remove_file(e.path()); } }
        }
        let v = self.view(&self.shared.lock());
        (self.emit)("download", v.clone());
        (self.saved)();
        v
    }

    fn run(self: Arc<Self>) {
        loop {
            let (track, quality) = 'pick: loop {
                let mut sh = self.shared.lock();
                loop {
                    self.prune(&mut sh);
                    let Shared { jobs, stop, .. } = &mut *sh;
                    if let Some(i) = jobs.iter().position(|j| j.step == Step::Queued && !stop.contains(&j.track.id)) {
                        jobs[i].step = Step::Working;
                        let t = jobs[i].track.clone();
                        let q = jobs[i].quality;
                        drop(sh);
                        self.tell();
                        break 'pick (t, q);
                    }
                    self.cv.wait_for(&mut sh, Duration::from_millis(500));
                }
            };
            self.work(track, quality);
            if !self.gap.is_zero() { std::thread::sleep(self.gap); }
        }
    }

    fn work(&self, track: Track, quality: Quality) {
        let id = track.id.clone();
        let mut audio: Option<Audio> = None;
        let mut total: u64 = 0;
        let mut final_path: Option<PathBuf> = None;
        let mut part: Option<PathBuf> = None;
        let (mut errors, mut refusals, mut busys) = (0u32, 0u32, 0u32);

        loop {
            if self.stopping(&id) { self.stopped(&id, part.as_deref()); return; }

            // A fresh address for every try: the last one either worked or was used up.
            if audio.is_none() {
                match self.src.best(&id, quality) {
                    Ok(a) => {
                        let ext = if a.mime.contains("webm") { "webm" } else if a.mime.contains("mp4") { "m4a" } else { "audio" };
                        final_path = Some(self.dir.join(format!("{id}.{ext}")));
                        part = Some(self.dir.join(format!("{id}.{ext}.part")));
                        total = a.len;
                        audio = Some(a);
                    }
                    Err(e) => {
                        let tag = failure_tag(&e);
                        if tag == "unplayable" { return self.fail(&id, "unplayable"); }
                        errors += 1;
                        crate::log(&format!("download {id}: no address yet ({e})"));
                        if errors > MAX_ERRORS { return self.fail(&id, tag); }
                        if !self.pause_for(&id, self.backoff_for(errors)) { self.stopped(&id, part.as_deref()); return; }
                        continue;
                    }
                }
            }
            let a = audio.as_ref().unwrap().clone();
            let p = part.as_ref().unwrap().clone();
            let f = final_path.as_ref().unwrap().clone();

            // What an earlier try left behind is kept: the rest is asked for from there.
            let mut have = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if total > 0 && have > total { let _ = fs::remove_file(&p); have = 0; }
            if total > 0 && have == total {
                if self.stopping(&id) { self.stopped(&id, Some(&p)); return; }
                match self.finish(&id, &p, &f, &a) { Ok(()) => return, Err(e) => { crate::log(&format!("download {id}: save {e}")); return self.fail(&id, "failed"); } }
            }

            let range = if total > 0 { format!("bytes={}-{}", have, total - 1) } else { format!("bytes={}-", have) };
            let res = self.agent.get(&a.url).set("User-Agent", UA).set("Origin", "https://www.youtube.com").set("Range", &range).call();
            match res {
                Ok(r) => {
                    let status = r.status();
                    let cr = r.header("content-range").and_then(content_range);
                    if status == 206 {
                        match cr {
                            Some((start, _, t)) if start == have => { if let Some(t) = t { if t > 0 { total = t; } } }
                            // Another part than the one asked for: begin again rather than write it in the wrong place.
                            _ => { let _ = fs::remove_file(&p); audio = None; errors += 1; if errors > MAX_ERRORS { return self.fail(&id, "refused"); } if !self.pause_for(&id, self.backoff_for(errors)) { self.stopped(&id, None); return; } continue; }
                        }
                    } else if status == 200 && have > 0 {
                        // Range was not honoured. Take the whole song from the beginning.
                        let _ = fs::remove_file(&p);
                        have = 0;
                    }
                    let mut file = match OpenOptions::new().create(true).write(true).open(&p) {
                        Ok(f) => f,
                        Err(e) => { crate::log(&format!("download {id}: {e}")); return self.fail(&id, "failed"); }
                    };
                    if file.set_len(have).is_err() || file.seek(SeekFrom::Start(have)).is_err() { return self.fail(&id, "failed"); }
                    let mut reader = r.into_reader();
                    let mut buf = vec![0u8; CHUNK];
                    let mut got = have;
                    let mut last = Instant::now();
                    let mut broken: Option<std::io::Error> = None;
                    loop {
                        if self.stopping(&id) { drop(file); self.stopped(&id, Some(&p)); return; }
                        match reader.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                if let Err(e) = file.write_all(&buf[..n]) { broken = Some(e); break; }
                                got += n as u64;
                                if last.elapsed() >= PROGRESS_EVERY { last = Instant::now(); self.progress(&id, got, total); }
                            }
                            Err(e) => { broken = Some(e); break; }
                        }
                    }
                    let _ = file.flush();
                    drop(file);
                    self.progress(&id, got, total);
                    if broken.is_none() && (got == total || total == 0) {
                        if self.stopping(&id) { self.stopped(&id, Some(&p)); return; }
                        match self.finish(&id, &p, &f, &a) { Ok(()) => return, Err(e) => { crate::log(&format!("download {id}: save {e}")); return self.fail(&id, "failed"); } }
                    }
                    // The connection broke or the body ended early: what arrived is kept for the next try.
                    if got > have { errors = 0; refusals = 0; }
                    errors += 1;
                    audio = None;
                    if errors > MAX_ERRORS { return self.fail(&id, if broken.is_some() || got < total { "offline" } else { "refused" }); }
                    if !self.pause_for(&id, self.backoff_for(errors)) { self.stopped(&id, Some(&p)); return; }
                }
                Err(ureq::Error::Status(code, resp)) => {
                    audio = None;
                    match code {
                        401 | 403 | 410 => {
                            refusals += 1;
                            crate::log(&format!("download {id}: refused ({code})"));
                            if refusals > MAX_REFUSALS { return self.fail(&id, "refused"); }
                            if !self.pause_for(&id, self.backoff_for(refusals)) { self.stopped(&id, part.as_deref()); return; }
                        }
                        429 => {
                            busys += 1;
                            let asked = resp.header("retry-after").and_then(retry_after).map(Duration::from_secs);
                            let wait = asked.unwrap_or_else(|| self.wait_min * 3 * (1 << (busys.min(4) - 1))).clamp(self.wait_min, self.wait_max);
                            crate::log(&format!("download {id}: busy, waiting {}", wait.as_secs()));
                            if busys > MAX_BUSY { return self.fail(&id, "busy"); }
                            if !self.pause_for(&id, wait) { self.stopped(&id, part.as_deref()); return; }
                        }
                        416 => {
                            // Nothing left to ask for: either it is all here, or the part belongs to something else.
                            let have = fs::metadata(part.as_ref().unwrap()).map(|m| m.len()).unwrap_or(0);
                            if total > 0 && have >= total {
                                if self.stopping(&id) { self.stopped(&id, part.as_deref()); return; }
                                match self.finish(&id, part.as_ref().unwrap(), final_path.as_ref().unwrap(), &a) { Ok(()) => return, Err(e) => { crate::log(&format!("download {id}: save {e}")); return self.fail(&id, "failed"); } }
                            }
                            let _ = part.as_ref().map(fs::remove_file);
                            errors += 1;
                            if errors > MAX_ERRORS { return self.fail(&id, "refused"); }
                            if !self.pause_for(&id, self.backoff_for(errors)) { self.stopped(&id, part.as_deref()); return; }
                        }
                        _ => {
                            errors += 1;
                            crate::log(&format!("download {id}: answer {code}"));
                            if errors > MAX_ERRORS { return self.fail(&id, if code >= 500 || code == 408 { "offline" } else { "refused" }); }
                            if !self.pause_for(&id, self.backoff_for(errors)) { self.stopped(&id, part.as_deref()); return; }
                        }
                    }
                }
                Err(ureq::Error::Transport(t)) => {
                    audio = None;
                    errors += 1;
                    crate::log(&format!("download {id}: {t}"));
                    if errors > MAX_ERRORS { return self.fail(&id, "offline"); }
                    if !self.pause_for(&id, self.backoff_for(errors)) { self.stopped(&id, part.as_deref()); return; }
                }
            }
        }
    }

    /// Put the finished part in place and write it into the library, so it plays like any file on this device.
    fn finish(&self, id: &str, part: &Path, final_path: &Path, a: &Audio) -> Result<()> {
        if final_path.exists() { let _ = fs::remove_file(final_path); }
        fs::rename(part, final_path)?;
        let meta = fs::metadata(final_path)?;
        let at = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or_else(crate::now_ms);
        let mut sh = self.shared.lock();
        if sh.stop.contains(id) { sh.stop.remove(id); drop(sh); let _ = fs::remove_file(final_path); return Ok(()); }
        let wrote = self.db.add_download(id, final_path, meta.len() as i64, at, a.dur_ms as i64, Some(a.loudness_db));
        // Registered and announced while the list is held, so a removal cannot slip in between.
        match wrote {
            Ok(()) => {
                let mut sh = sh;
                sh.done.insert(id.into());
                if let Some(j) = sh.jobs.iter_mut().find(|j| j.track.id == id) {
                    j.step = Step::Done; j.got = meta.len(); j.total = j.total.max(meta.len()); j.finished = Some(Instant::now());
                }
                let v = self.view(&sh);
                drop(sh);
                crate::log(&format!("download {id}: saved {} bytes", meta.len()));
                (self.emit)("download", v);
                (self.saved)();
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn backoff_for(&self, n: u32) -> Duration {
        let d = self.backoff.saturating_mul(1u32 << n.saturating_sub(1).min(6));
        d.min(self.wait_max).max(self.wait_min.min(d))
    }
    fn stopping(&self, id: &str) -> bool { self.shared.lock().stop.contains(id) }
    fn tell(&self) { let v = self.view(&self.shared.lock()); (self.emit)("download", v); }
    fn progress(&self, id: &str, got: u64, total: u64) {
        let v = {
            let mut sh = self.shared.lock();
            let Some(j) = sh.jobs.iter_mut().find(|j| j.track.id == id) else { return };
            j.got = got; if total > 0 { j.total = total; }
            self.view(&sh)
        };
        (self.emit)("download", v);
    }
    fn mark_wait(&self, id: &str, secs: u64) {
        let v = {
            let mut sh = self.shared.lock();
            let Some(j) = sh.jobs.iter_mut().find(|j| j.track.id == id) else { return };
            if matches!(j.step, Step::Queued | Step::Working | Step::Waiting(_)) { j.step = Step::Waiting(secs); }
            self.view(&sh)
        };
        (self.emit)("download", v);
    }
    /// Rest a while, stopping soon when the song is cancelled. Answers whether it should go on.
    fn pause_for(&self, id: &str, d: Duration) -> bool {
        let secs = d.as_secs().max(1);
        self.mark_wait(id, secs);
        let until = Instant::now() + d;
        let step = Duration::from_millis((d.as_millis() as u64).clamp(5, 100));
        while Instant::now() < until {
            if self.stopping(id) { return false; }
            std::thread::sleep(step);
        }
        !self.stopping(id)
    }
    fn fail(&self, id: &str, code: &str) {
        let v = {
            let mut sh = self.shared.lock();
            if let Some(j) = sh.jobs.iter_mut().find(|j| j.track.id == id) {
                j.step = Step::Failed(code.into()); j.finished = Some(Instant::now());
            }
            self.view(&sh)
        };
        crate::log(&format!("download {id}: failed ({code})"));
        (self.emit)("download", v);
    }
    fn stopped(&self, id: &str, part: Option<&Path>) {
        if let Some(p) = part { let _ = fs::remove_file(p); }
        let v = {
            let mut sh = self.shared.lock();
            sh.stop.remove(id);
            self.view(&sh)
        };
        (self.emit)("download", v);
    }
    /// The jobs as the interface sees them, with what is saved on this device.
    fn view(&self, sh: &Shared) -> Value {
        let mut v = snapshot(sh);
        let saved = self.db.downloads(&self.dir).unwrap_or_default();
        let bytes: u64 = saved.iter().map(|k| k.size).sum();
        v["saved"] = json!(saved);
        v["bytes"] = json!(bytes);
        v
    }
    /// Finished entries are only kept for a little while, to be shown once; the saved songs live in the library.
    fn prune(&self, sh: &mut Shared) {
        if sh.jobs.iter().any(|j| j.finished.is_some_and(|t| t.elapsed() > KEEP_FINISHED)) {
            sh.jobs.retain(|j| j.finished.is_none_or(|t| t.elapsed() <= KEEP_FINISHED));
        }
        let finished = sh.jobs.iter().filter(|j| j.finished.is_some()).count();
        if finished > 40 {
            let mut drop = finished - 40;
            sh.jobs.retain(|j| if drop > 0 && j.finished.is_some() { drop -= 1; false } else { true });
        }
    }
}

fn snapshot(sh: &Shared) -> Value {
    let jobs: Vec<Value> = sh.jobs.iter().map(|j| json!({
        "id": j.track.id, "name": j.track.title, "by": j.track.artist,
        "state": j.step.tag(), "got": j.got, "total": j.total,
        "error": match &j.step { Step::Failed(e) => json!(e), _ => Value::Null },
        "wait": match j.step { Step::Waiting(s) => json!(s), _ => Value::Null },
    })).collect();
    let mut done: Vec<&str> = sh.done.iter().map(String::as_str).collect();
    done.sort_unstable();
    json!({ "jobs": jobs, "done": done })
}

fn failure_tag(e: &anyhow::Error) -> &'static str {
    match e.to_string().as_str() {
        "refused" => "refused",
        "unplayable" | "local" => "unplayable",
        "offline" => "offline",
        _ => "failed",
    }
}

/// What a 206 answer says about the part it carries: `bytes from-to/whole`.
fn content_range(h: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = h.trim().strip_prefix("bytes ")?;
    let (span, whole) = rest.split_once('/')?;
    let total = if whole.trim() == "*" { None } else { Some(whole.trim().parse().ok()?) };
    let (a, b) = span.split_once('-')?;
    let start = a.trim().parse().ok()?;
    let end = b.trim().parse().ok()?;
    (end >= start).then_some((start, end, total))
}

/// Seconds the service asked to wait, when it says so in seconds. Dates fall back to our own rest.
fn retry_after(h: &str) -> Option<u64> {
    let s = h.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) { return None; }
    s.parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use std::collections::HashMap;
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("euterpe-dl-{name}-{}-{}", std::process::id(), crate::now_ms()));
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn track(id: &str) -> Track { Track { id: id.into(), title: format!("Song {id}"), artist: "Singer".into(), dur: 3, ..Default::default() } }
    fn bytes(len: u32) -> Vec<u8> { (0..len).map(|i| (i * 13 % 251) as u8).collect() }

    struct Fake { base: String, len: u64, mime: String, calls: AtomicUsize, vary: bool }
    impl Source for Fake {
        fn best(&self, _id: &str, _quality: Quality) -> Result<Audio> {
            let n = self.calls.fetch_add(1, SeqCst) + 1;
            let url = if self.vary { format!("{}?try={n}", self.base) } else { self.base.clone() };
            Ok(Audio { url, len: self.len, mime: self.mime.clone(), bitrate: 136_000, dur_ms: 2500, loudness_db: 1.5 })
        }
    }
    struct QualitySpy { seen: Arc<Mutex<Vec<Quality>>> }
    impl Source for QualitySpy {
        fn best(&self, _id: &str, quality: Quality) -> Result<Audio> {
            self.seen.lock().push(quality);
            Err(anyhow::anyhow!("unplayable"))
        }
    }
    fn read_req(c: &mut TcpStream) -> (String, HashMap<String, String>) {
        let mut b = vec![];
        let mut q = [0u8; 1024];
        loop {
            let n = c.read(&mut q).unwrap_or(0);
            if n == 0 { break; }
            b.extend_from_slice(&q[..n]);
            if b.windows(4).any(|w| w == b"\r\n\r\n") { break; }
        }
        let text = String::from_utf8_lossy(&b).into_owned();
        let mut lines = text.split("\r\n");
        let first = lines.next().unwrap_or("").to_string();
        let mut h = HashMap::new();
        for l in lines { if let Some((k, v)) = l.split_once(':') { h.insert(k.trim().to_ascii_lowercase(), v.trim().to_string()); } }
        (first, h)
    }
    fn start(fake: Arc<Fake>, db: Arc<Db>, dir: &Path) -> Arc<Downloader> {
        Downloader::start(fake, db, dir.to_path_buf(), Arc::new(|_, _| {}), Arc::new(|| {}), Duration::ZERO, Duration::from_millis(10), Duration::from_millis(10), Duration::from_millis(50))
    }
    fn wait_settled(d: &Downloader, id: &str) -> Value {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let st = d.state();
            if let Some(j) = st["jobs"].as_array().unwrap().iter().find(|j| j["id"] == id) {
                if j["state"] == "done" || j["state"] == "failed" { return j.clone(); }
            }
            if Instant::now() > until { panic!("download did not settle: {st}"); }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    #[test]
    fn a_song_is_saved_in_one_request_and_plays_like_a_file() {
        let data = bytes(120_000);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (d2, seen) = (data.clone(), Arc::new(Mutex::new(vec![])));
        let s2 = seen.clone();
        std::thread::spawn(move || for c in l.incoming() {
            let mut c = c.unwrap(); let (_, h) = read_req(&mut c); s2.lock().push(h.get("range").cloned().unwrap_or_default());
            let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len() - 1, d2.len(), d2.len());
            let _ = c.write_all(&d2);
        });
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("one");
        let fake = Arc::new(Fake { base, len: data.len() as u64, mime: "audio/webm; codecs=\"opus\"".into(), calls: AtomicUsize::new(0), vary: false });
        let d = start(fake, db.clone(), &dir);
        d.enqueue(&[track("vid00000001")], Quality::High);
        let j = wait_settled(&d, "vid00000001");
        assert_eq!(j["state"], "done", "{j}");
        assert_eq!(j["got"], data.len() as u64);
        assert_eq!(d.state()["done"], json!(["vid00000001"]));
        let path = dir.join("vid00000001.webm");
        assert_eq!(fs::read(&path).unwrap(), data);
        assert!(!dir.join("vid00000001.webm.part").exists());
        assert_eq!(*seen.lock(), vec![format!("bytes=0-{}", data.len() - 1)]);
        let places = db.places().unwrap();
        let p = places.get("vid00000001").expect("saved file is in the library");
        assert_eq!(p.path, path); assert_eq!(p.dur_ms, 2500); assert_eq!(p.gain, Some(1.5));
        // A copy that starts later already knows what is saved in this folder.
        let again = start(Arc::new(Fake { base: dir.to_string_lossy().into(), len: 0, mime: String::new(), calls: AtomicUsize::new(0), vary: false }), db.clone(), &dir);
        assert_eq!(again.state()["done"], json!(["vid00000001"]));
    }

    #[test]
    fn a_refusal_is_asked_again_with_another_address() {
        let data = bytes(50_000);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (d2, hits, seen) = (data.clone(), Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(vec![])));
        let (h2, s2) = (hits.clone(), seen.clone());
        std::thread::spawn(move || for c in l.incoming() {
            let mut c = c.unwrap(); let (first, _) = read_req(&mut c); s2.lock().push(first);
            if h2.fetch_add(1, SeqCst) == 0 { let _ = write!(c, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); }
            else {
                let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len() - 1, d2.len(), d2.len());
                let _ = c.write_all(&d2);
            }
        });
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("refused");
        let fake = Arc::new(Fake { base, len: data.len() as u64, mime: "audio/webm".into(), calls: AtomicUsize::new(0), vary: true });
        let d = start(fake.clone(), db, &dir);
        d.enqueue(&[track("vid00000002")], Quality::High);
        assert_eq!(wait_settled(&d, "vid00000002")["state"], "done");
        assert_eq!(fake.calls.load(SeqCst), 2, "a refused address is replaced by a fresh one");
        let lines = seen.lock();
        assert!(lines[0].contains("try=1") && lines[1].contains("try=2"), "{lines:?}");
        assert_eq!(fs::read(dir.join("vid00000002.webm")).unwrap(), data);
    }

    #[test]
    fn an_interrupted_song_goes_on_from_where_it_stopped() {
        let data = bytes(60_000);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (d2, seen) = (data.clone(), Arc::new(Mutex::new(vec![])));
        let s2 = seen.clone();
        std::thread::spawn(move || for c in l.incoming() {
            let mut c = c.unwrap(); let (_, h) = read_req(&mut c);
            let range = h.get("range").cloned().unwrap_or_default(); s2.lock().push(range.clone());
            let start: usize = range.strip_prefix("bytes=").and_then(|r| r.split('-').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
            if start == 0 {
                let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len() - 1, d2.len(), d2.len());
                let _ = c.write_all(&d2[..30_000]);
            } else {
                let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", start, d2.len() - 1, d2.len(), d2.len() - start);
                let _ = c.write_all(&d2[start..]);
            }
        });
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("resume");
        let fake = Arc::new(Fake { base, len: data.len() as u64, mime: "audio/webm".into(), calls: AtomicUsize::new(0), vary: true });
        let d = start(fake.clone(), db, &dir);
        d.enqueue(&[track("vid00000003")], Quality::High);
        assert_eq!(wait_settled(&d, "vid00000003")["state"], "done");
        let lines = seen.lock();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[1], format!("bytes=30000-{}", data.len() - 1));
        assert_eq!(fs::read(dir.join("vid00000003.webm")).unwrap(), data);
        assert_eq!(d.state()["done"], json!(["vid00000003"]));
    }

    #[test]
    fn a_server_that_ignores_range_starts_over() {
        let data = bytes(50_000);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (d2, seen, n) = (data.clone(), Arc::new(Mutex::new(vec![])), Arc::new(AtomicUsize::new(0)));
        let (s2, n2) = (seen.clone(), n.clone());
        std::thread::spawn(move || for c in l.incoming() {
            let mut c = c.unwrap(); let (_, h) = read_req(&mut c); s2.lock().push(h.get("range").cloned().unwrap_or_default());
            if n2.fetch_add(1, SeqCst) == 0 {
                let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len() - 1, d2.len(), d2.len());
                let _ = c.write_all(&d2[..20_000]);
            } else {
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len());
                let _ = c.write_all(&d2);
            }
        });
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("restart");
        let fake = Arc::new(Fake { base, len: data.len() as u64, mime: "audio/webm".into(), calls: AtomicUsize::new(0), vary: false });
        let d = start(fake, db, &dir);
        d.enqueue(&[track("vid00000004")], Quality::High);
        assert_eq!(wait_settled(&d, "vid00000004")["state"], "done");
        assert_eq!(fs::read(dir.join("vid00000004.webm")).unwrap(), data);
        assert_eq!(seen.lock().len(), 2);
    }

    #[test]
    fn a_busy_answer_rests_and_tries_again() {
        let data = bytes(40_000);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (d2, hits) = (data.clone(), Arc::new(AtomicUsize::new(0)));
        let h2 = hits.clone();
        std::thread::spawn(move || for c in l.incoming() {
            let mut c = c.unwrap(); let _ = read_req(&mut c);
            if h2.fetch_add(1, SeqCst) == 0 { let _ = write!(c, "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); }
            else {
                let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len() - 1, d2.len(), d2.len());
                let _ = c.write_all(&d2);
            }
        });
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("busy");
        let fake = Arc::new(Fake { base, len: data.len() as u64, mime: "audio/webm".into(), calls: AtomicUsize::new(0), vary: true });
        let d = start(fake, db, &dir);
        d.enqueue(&[track("vid00000005")], Quality::High);
        assert_eq!(wait_settled(&d, "vid00000005")["state"], "done");
        assert_eq!(hits.load(SeqCst), 2);
        assert_eq!(fs::read(dir.join("vid00000005.webm")).unwrap(), data);
    }

    #[test]
    fn a_saved_song_can_be_removed_again() {
        let data = bytes(30_000);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let d2 = data.clone();
        std::thread::spawn(move || for c in l.incoming() {
            let mut c = c.unwrap(); let _ = read_req(&mut c);
            let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len() - 1, d2.len(), d2.len());
            let _ = c.write_all(&d2);
        });
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("remove");
        let fake = Arc::new(Fake { base, len: data.len() as u64, mime: "audio/webm".into(), calls: AtomicUsize::new(0), vary: false });
        let d = start(fake, db.clone(), &dir);
        d.enqueue(&[track("vid00000006")], Quality::High);
        assert_eq!(wait_settled(&d, "vid00000006")["state"], "done");
        assert!(dir.join("vid00000006.webm").exists());
        let st = d.remove("vid00000006");
        assert_eq!(st["done"], json!([]));
        assert_eq!(st["jobs"], json!([]));
        assert!(!dir.join("vid00000006.webm").exists());
        assert!(db.places().unwrap().get("vid00000006").is_none());
    }

    #[test]
    fn ranges_and_waits_are_read_as_the_service_says() {
        assert_eq!(content_range("bytes 0-3433754/3433755"), Some((0, 3_433_754, Some(3_433_755))));
        assert_eq!(content_range("bytes 100-199/*"), Some((100, 199, None)));
        assert_eq!(content_range("bytes */100"), None);
        assert_eq!(content_range("nonsense"), None);
        assert_eq!(retry_after(" 12 "), Some(12));
        assert_eq!(retry_after("Wed, 21 Oct 2015 07:28:00 GMT"), None);
        assert_eq!(retry_after(""), None);
    }
    #[test]
    fn a_song_longer_than_fifteen_minutes_is_not_queued() {
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("long");
        let seen = Arc::new(Mutex::new(vec![]));
        let spy = Arc::new(QualitySpy { seen: seen.clone() });
        let d = Downloader::start(spy, db, dir, Arc::new(|_, _| {}), Arc::new(|| {}), Duration::ZERO, Duration::from_millis(5), Duration::from_millis(5), Duration::from_millis(20));
        let long = Track { dur: MAX_SECONDS + 1, ..track("vid00000020") };
        let edge = Track { dur: MAX_SECONDS, ..track("vid00000021") };
        d.enqueue(&[long], Quality::High);
        assert!(d.state()["jobs"].as_array().unwrap().is_empty());
        d.enqueue(&[edge], Quality::High);
        assert_eq!(d.state()["jobs"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn the_quality_asked_for_reaches_the_source_and_a_failed_song_can_be_retried_in_another() {
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("quality");
        let seen = Arc::new(Mutex::new(vec![]));
        let spy = Arc::new(QualitySpy { seen: seen.clone() });
        let d = Downloader::start(spy, db, dir, Arc::new(|_, _| {}), Arc::new(|| {}), Duration::ZERO, Duration::from_millis(5), Duration::from_millis(5), Duration::from_millis(20));
        d.enqueue(&[track("vid00000010")], Quality::Small);
        assert_eq!(wait_settled(&d, "vid00000010")["state"], "failed");
        assert_eq!(*seen.lock(), vec![Quality::Small]);
        // Asking again for a song that failed tries it once more, in the quality now asked for.
        d.enqueue(&[track("vid00000010")], Quality::Aac);
        let until = Instant::now() + Duration::from_secs(5);
        while seen.lock().len() < 2 && Instant::now() < until { std::thread::sleep(Duration::from_millis(10)); }
        assert_eq!(*seen.lock(), vec![Quality::Small, Quality::Aac]);
    }
    #[test]
    fn saved_songs_are_listed_with_their_size_and_can_all_be_cleared() {
        let data = bytes(25_000);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let d2 = data.clone();
        std::thread::spawn(move || for c in l.incoming() {
            let mut c = c.unwrap(); let _ = read_req(&mut c);
            let _ = write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", d2.len() - 1, d2.len(), d2.len());
            let _ = c.write_all(&d2);
        });
        let db = Arc::new(Db::memory().unwrap());
        let dir = temp_dir("list");
        let t = track("vid00000011");
        db.put(std::slice::from_ref(&t)).unwrap();
        let fake = Arc::new(Fake { base, len: data.len() as u64, mime: "audio/mp4".into(), calls: AtomicUsize::new(0), vary: false });
        let d = start(fake, db.clone(), &dir);
        d.enqueue(&[t], Quality::Aac);
        assert_eq!(wait_settled(&d, "vid00000011")["state"], "done");
        let st = d.state();
        assert_eq!(st["bytes"], data.len() as u64);
        let saved = st["saved"].as_array().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0]["id"], "vid00000011");
        assert_eq!(saved[0]["name"], "Song vid00000011");
        assert_eq!(saved[0]["by"], "Singer");
        assert_eq!(saved[0]["size"], data.len() as u64);
        assert!(dir.join("vid00000011.m4a").exists());
        let st = d.clear();
        assert_eq!(st["bytes"], 0);
        assert_eq!(st["saved"], json!([]));
        assert_eq!(st["done"], json!([]));
        assert_eq!(st["jobs"], json!([]));
        assert!(!dir.join("vid00000011.m4a").exists());
        assert!(db.places().unwrap().get("vid00000011").is_none());
    }
}
