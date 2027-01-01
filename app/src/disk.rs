//! Sound files on this device: folders the person has added, and files handed over by the system or dropped on the window.
use crate::App;
use anyhow::{bail, Result};
use euterpe_core::files;
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::{atomic::Ordering::Relaxed, Arc}};

/// Folders and opened files need plain paths. Android gives them for sound files once the person allows it, iOS does not.
pub const ABLE: bool = cfg!(any(desktop, target_os = "android"));
fn text(p: &Path) -> String { p.to_string_lossy().into_owned() }
fn below(p: &Path, root: &Path) -> bool { let n = |p: &Path| PathBuf::from(if cfg!(any(windows, target_os = "macos")) { text(p).to_lowercase() } else { text(p) }); n(p).starts_with(n(root)) }
/// What stands behind the program's name when it is started: paths, relative ones to `cwd`, or file addresses.
pub fn named(l: impl IntoIterator<Item = String>, cwd: &Path) -> Vec<PathBuf> {
    l.into_iter().filter(|a| !a.starts_with('-') && !a.is_empty()).filter_map(|a| if a.starts_with("file:") { tauri::Url::parse(&a).ok()?.to_file_path().ok() } else { Some(cwd.join(a)) }).filter(|p| p.exists()).collect()
}
impl App {
    fn roots(&self) -> Vec<PathBuf> { self.db.kv("folders").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
    fn keep_roots(&self, l: &[PathBuf]) -> Result<()> { self.db.set_kv("folders", &serde_json::to_string(l)?) }
    pub fn folders(&self) -> Value {
        let n = self.db.file_counts().unwrap_or_default(); let (at, of) = *self.reading.lock();
        json!({"able": ABLE, "busy": self.scanning.load(Relaxed), "at": at, "of": of, "list": self.roots().iter().map(|p| json!({"path": text(p), "name": p.file_name().map_or_else(|| text(p), |n| n.to_string_lossy().into_owned()), "count": n.get(&text(p)).copied().unwrap_or(0), "gone": !p.is_dir()})).collect::<Vec<_>>()})
    }
    pub fn add_folder(self: &Arc<Self>, p: PathBuf) -> Result<Value> {
        let p: PathBuf = p.components().collect(); if !p.is_dir() { bail!("no_folder"); } let mut l = self.roots();
        // A folder inside one that is there already adds nothing; one around others takes their place.
        if !l.iter().any(|r| below(&p, r)) { for r in l.extract_if(.., |r| below(r, &p)) { self.db.drop_root(&r)?; } l.push(p); self.keep_roots(&l)?; }
        self.scan(); Ok(self.folders())
    }
    pub fn drop_folder(self: &Arc<Self>, p: &Path) -> Result<Value> {
        let mut l = self.roots(); l.retain(|r| r != p); self.keep_roots(&l)?; self.db.drop_root(p)?; self.player.replaced(); let v = self.folders(); (self.emit)("folders", v.clone()); Ok(v)
    }
    /// On a phone: where the system knows music to lie, and which of these folders are taken in. Nobody has to look for a path there.
    #[cfg(target_os = "android")]
    pub fn found(&self) -> Value {
        let v = crate::phone::sounds(); let roots = self.roots(); let mut l: Vec<(PathBuf, u64)> = v["list"].as_array().into_iter().flatten().filter_map(|x| Some((PathBuf::from(x["path"].as_str()?), x["n"].as_u64()?))).collect(); l.sort();
        // A folder inside another one belongs to it.
        let mut top: Vec<(PathBuf, u64)> = vec![]; for (p, n) in l { match top.iter_mut().find(|t| below(&p, &t.0)) { Some(t) => t.1 += n, None => top.push((p, n)) } } top.sort_by(|a, b| b.1.cmp(&a.1));
        json!({"allowed": v["allowed"] == true, "list": top.into_iter().map(|(p, n)| json!({"path": text(&p), "name": p.file_name().map(|n| n.to_string_lossy()), "n": n, "on": roots.iter().any(|r| below(&p, r))})).collect::<Vec<_>>()})
    }
    #[cfg(not(target_os = "android"))]
    pub fn found(&self) -> Value { json!({"allowed": true, "list": []}) }
    /// The person has answered the system's question. The first time everything it knows is taken in.
    #[cfg(target_os = "android")]
    pub fn sounds_allowed(self: &Arc<Self>, yes: bool) {
        if yes && self.roots().is_empty() { let l: Vec<PathBuf> = self.found()["list"].as_array().into_iter().flatten().filter_map(|x| x["path"].as_str().map(PathBuf::from)).collect(); for p in l { let _ = self.add_folder(p); } }
        let mut v = self.found(); v["asked"] = json!(true); (self.emit)("found", v); (self.emit)("folders", self.folders());
    }
    /// Read the folders again, in the background. Asked for while it is going on, it goes round once more.
    pub fn scan(self: &Arc<Self>) {
        // Without the permission every folder looks empty, and the songs in it would be forgotten.
        #[cfg(target_os = "android")]
        if self.roots().is_empty() || crate::phone::sounds()["allowed"] != true { return; }
        self.rescan.store(true, Relaxed); if self.scanning.swap(true, Relaxed) { return; } let me = self.clone();
        std::thread::spawn(move || {
            while me.rescan.swap(false, Relaxed) { for r in me.roots() {
                let told = parking_lot::Mutex::new(std::time::Instant::now()); let tick = |n: usize, of: usize| { *me.reading.lock() = (n, of); let mut t = told.lock(); if t.elapsed().as_millis() > 400 { *t = std::time::Instant::now(); me.player.replaced(); (me.emit)("folders", me.folders()); } };
                match me.db.scan(&r, &tick) { Ok(f) => if f.bad > 0 && f.fresh > 0 { euterpe_core::log(&format!("folder: {} files, {} could not be read", f.files, f.bad)); }, Err(e) => euterpe_core::log(&format!("folder: {e}")) }
            } }
            *me.reading.lock() = (0, 0); me.player.replaced(); me.scanning.store(false, Relaxed); if me.rescan.load(Relaxed) { return me.scan(); } (me.emit)("folders", me.folders());
        });
    }
    /// Play files and folders. A single file brings the rest of its folder along behind it.
    pub fn open_files(self: &Arc<Self>, l: Vec<PathBuf>) -> Result<Value> {
        let l: Vec<PathBuf> = l.into_iter().map(|p| p.components().collect()).collect();
        let files = files::spread(&l); if files.is_empty() { bail!("no_sound"); }
        // The first ones start at once; reading the names of a large folder takes a moment.
        let (first, rest) = files.split_at(files.len().min(24)); let mut t = self.db.take_files(first)?; let mut rest = rest.to_vec(); while t.is_empty() && !rest.is_empty() { let n = rest.len().min(24); t = self.db.take_files(&rest.drain(..n).collect::<Vec<_>>())?; }
        let Some(lead) = t.first().cloned() else { bail!("no_sound") }; let shown = if l.len() == 1 && l[0].is_dir() { Some(l[0].clone()) } else { None };
        self.player.replaced(); self.player.play(t.clone(), 0, false, Some(false), json!({"k": "files", "name": l[0].parent().filter(|_| !l[0].is_dir()).unwrap_or(&l[0]).file_name().map(|n| n.to_string_lossy())})); let n = files.len();
        let alone = n == 1 && l.len() == 1; let me = self.clone(); std::thread::spawn(move || {
            let more = if alone { files::neighbours(&l[0]) } else { rest }; if more.is_empty() { return; } let Ok(more) = me.db.take_files(&more) else { return }; me.player.replaced();
            // Something else may have been chosen meanwhile.
            if me.player.current().is_some_and(|c| c.id == lead.id) { let mut seen: std::collections::HashSet<String> = t.iter().map(|x| x.id.clone()).collect(); let mut all: Vec<_> = t[1..].to_vec(); all.extend(more.into_iter().filter(|x| seen.insert(x.id.clone()))); me.player.follow(all, Some(false)); }
        });
        Ok(json!({"n": n, "folder": shown.filter(|p| !self.roots().iter().any(|r| below(p, r))).map(|p| text(&p))}))
    }
    /// Files were handed over: sound is played, anything else is left for the page to read.
    pub fn take_in(self: &Arc<Self>, l: Vec<PathBuf>) {
        let other = !l.is_empty() && l.iter().all(|p| p.is_file() && !files::plays(p));
        if other { let v: Vec<Value> = l.iter().take(20).map(|p| json!({"name": p.file_name().map(|n| n.to_string_lossy()), "size": p.metadata().map_or(0, |m| m.len())})).collect(); *self.dropped.lock() = l; return (self.emit)("dropped", json!(v)); }
        let v = self.open_files(l).unwrap_or_else(|e| json!({"error": e.to_string()})); (self.emit)("opened", v);
    }
    /// A piece of a file that was dropped on the window, and of no other.
    pub fn piece(&self, i: usize, from: u64, to: u64) -> Result<Vec<u8>> {
        use std::io::{Read, Seek}; let p = self.dropped.lock().get(i).cloned().ok_or_else(|| anyhow::anyhow!("gone"))?; let n = to.saturating_sub(from).min(64 << 20);
        let mut f = std::fs::File::open(p)?; f.seek(std::io::SeekFrom::Start(from))?; let mut b = Vec::with_capacity(n as usize); f.take(n).read_to_end(&mut b)?; Ok(b)
    }
    /// Show the file of a song in the system's own file manager.
    pub fn show_file(&self, id: &str) -> Result<()> {
        let Some(p) = self.player.file_of(id).map(|p| p.path).filter(|p| p.is_file()) else { bail!("gone") }; let _ = &p;
        #[cfg(windows)] { use std::os::windows::process::CommandExt; std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", text(&p))).spawn()?; }
        #[cfg(target_os = "macos")] std::process::Command::new("open").arg("-R").arg(&p).spawn()?;
        #[cfg(target_os = "linux")] std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(&p)).spawn()?;
        Ok(())
    }
    /// The picture of a song that is a file, made small once and kept with the other covers.
    pub fn sleeve(&self, id: &str, size: u32) -> Option<PathBuf> {
        let at = self.player.file_of(id)?.path; let m = at.metadata().ok()?; let size = if size <= 180 { 180 } else if size <= 480 { 480 } else { 1200 };
        let name: String = { use sha1::Digest; sha1::Sha1::digest(format!("{}|{}|{:?}|{size}", text(&at), m.len(), m.modified().ok()).as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }; let f = self.dir.join("covers").join(name + ".jpg");
        if f.metadata().is_ok_and(|m| m.len() > 64) { return Some(f); } let b = files::picture(&at, size)?;
        let tmp = f.with_extension(format!("{:?}.part", std::thread::current().id())); if crate::settle(&tmp, &b).and_then(|_| std::fs::rename(&tmp, &f)).is_err() { let _ = std::fs::remove_file(tmp); return None; } Some(f)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_behind_the_program() {
        let d = std::env::temp_dir().join(format!("eu-named-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let f = d.join("a b.mp3"); std::fs::write(&f, "x").unwrap(); let url = tauri::Url::from_file_path(&f).unwrap().to_string();
        assert_eq!(named(["a b.mp3".into(), "--flag".into(), url, "missing.mp3".into(), String::new()], &d), vec![f.clone(), f]); assert!(below(&d.join("x"), &d)); assert!(!below(&d, &d.join("x"))); std::fs::remove_dir_all(d).unwrap();
    }
}
