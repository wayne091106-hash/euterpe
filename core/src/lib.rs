//! Euterpe core: catalogue, audio engine, recognition, library and taste model.
//! It has no UI dependency, so music keeps playing with the interface closed.
pub mod blend;
pub mod cloud;
pub mod db;
pub mod download;
pub mod dsp;
pub mod ear;
pub mod engine;
pub mod files;
pub mod fit;
pub mod habit;
pub mod import;
pub mod innertube;
pub mod keep;
pub mod love;
pub mod mesh;
pub mod lyrics;
pub mod model;
pub mod mp4;
pub mod names;
pub mod recognize;
pub mod score;
pub mod sound;
pub mod stream;
pub mod stretch;
pub mod takeout;
pub mod taste;
pub mod titles;
pub mod twin;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A moment that can have happened: after 1970 and not later than tomorrow.
pub fn sane(at: i64) -> bool { at > 0 && at <= now_ms() + 86_400_000 }
static LOG: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
/// From now on `log` also writes to `log.txt` in this folder.
pub fn log_to(dir: &std::path::Path) { let _ = LOG.set(dir.join("log.txt")); }
/// One line for finding out later what went wrong. It never leaves the computer and never names a search or a session.
pub fn log(s: &str) {
    eprintln!("{s}"); static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(()); let Some(p) = LOG.get() else { return }; let _one = ONE.lock();
    if std::fs::metadata(p).is_ok_and(|m| m.len() > 256 << 10) { let _ = std::fs::rename(p, p.with_extension("old.txt")); }
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(p) { let _ = std::io::Write::write_all(&mut f, format!("{} {s}\n", now_ms() / 1000).as_bytes()); }
}
