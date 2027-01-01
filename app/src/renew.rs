//! New versions: looked for in the background, fetched, and put in place at a press, or on a computer when nothing plays and nobody is looking.
//! A copy that was built without a release address and a key never asks.
use crate::App;
use anyhow::{bail, Result};
use euterpe_core::log;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, OnceLock}, time::Duration};
use tauri::{AppHandle, Manager};

static APP: OnceLock<AppHandle> = OnceLock::new();
static HERE: OnceLock<String> = OnceLock::new();
/// The version that runs, as the package says it.
fn here() -> &'static str { HERE.get().map_or(env!("CARGO_PKG_VERSION"), |v| v.as_str()) }
/// What is known: `step` is none, asking, latest, found, loading, ready or failed; `at` is how much has arrived.
static NOW: Mutex<(&str, String, f32)> = Mutex::new(("none", String::new(), 0.0));
static BUSY: AtomicBool = AtomicBool::new(false);
#[cfg(desktop)]
static GOT: Mutex<Option<(tauri_plugin_updater::Update, Vec<u8>)>> = Mutex::new(None);
#[cfg(target_os = "android")]
static GOT: Mutex<Option<phone::News>> = Mutex::new(None);

/// The part of the configuration that names the release address and the key.
fn source(h: &AppHandle) -> Option<Value> { h.config().plugins.0.get("updater").filter(|v| v["pubkey"].as_str().is_some_and(|k| !k.is_empty())).cloned() }
#[cfg(any(target_os = "android", test))]
fn newer(a: &str, b: &str) -> bool { let n = |s: &str| -> Vec<u32> { s.trim_start_matches('v').split(['.', '-', '+']).take(3).map(|x| x.parse().unwrap_or(0)).collect() }; n(a) > n(b) }

impl App {
    pub fn renewal(&self) -> Value { let (step, version, at) = NOW.lock().clone(); json!({"able": APP.get().is_some(), "now": here(), "step": step, "version": version, "at": at}) }
    fn renews(&self, step: &'static str, version: Option<String>, at: f32) { { let mut n = NOW.lock(); n.0 = step; n.2 = at; if let Some(v) = version { n.1 = v; } } (self.emit)("renew", self.renewal()); }
    /// The version that ran here last, when it was another one: told once.
    pub fn renewed(&self) -> Option<String> { let old = self.db.kv("version"); let now = here(); if old.as_deref() == Some(now) { return None; } let _ = self.db.set_kv("version", now); old }
    pub fn renew_start(self: &Arc<Self>, h: &AppHandle) {
        let _ = HERE.set(h.package_info().version.to_string()); if source(h).is_none() || APP.set(h.clone()).is_err() { return; } let me = self.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(12)); loop { let ok = !me.player.settings.lock().renew || me.renew_look(false).is_ok_and(|v| v["step"] != "none"); std::thread::sleep(Duration::from_secs(if ok { 6 * 3600 } else { 20 * 60 })); } });
    }
    /// Look for a new version. A computer fetches it at once; a phone waits for the press, it may be on the road.
    pub fn renew_look(self: &Arc<Self>, asked: bool) -> Result<Value> {
        if APP.get().is_none() { bail!("no_renew"); } if BUSY.swap(true, Relaxed) { return Ok(self.renewal()); } if GOT.lock().is_some() && !asked { BUSY.store(false, Relaxed); return Ok(self.renewal()); }
        self.renews("asking", None, 0.0); let r = self.look_now(); BUSY.store(false, Relaxed);
        match r { Ok(()) => {} Err(e) => { log(&format!("update: {e}")); self.renews(if asked { "failed" } else { "none" }, None, 0.0); } } Ok(self.renewal())
    }
    #[cfg(desktop)]
    fn look_now(self: &Arc<Self>) -> Result<()> {
        use tauri_plugin_updater::UpdaterExt; let h = APP.get().cloned().ok_or_else(|| anyhow::anyhow!("gone"))?;
        let Some(up) = tauri::async_runtime::block_on(async { h.updater()?.check().await })? else { self.renews("latest", None, 1.0); return Ok(()) };
        self.renews("loading", Some(up.version.clone()), 0.0); let (me, mut n, mut told) = (self.clone(), 0usize, std::time::Instant::now());
        let b = tauri::async_runtime::block_on(up.download(|c, of| { n += c; if told.elapsed().as_millis() > 200 { told = std::time::Instant::now(); me.renews("loading", None, of.map_or(0.0, |o| n as f32 / o.max(1) as f32)); } }, || {}))?;
        *GOT.lock() = Some((up, b)); self.renews("ready", None, 1.0); static WAITS: AtomicBool = AtomicBool::new(false); if WAITS.swap(true, Relaxed) { return Ok(()); }
        // Putting it in place ends the program for a moment: that happens by itself only when nothing plays and no window is open.
        let me = self.clone(); std::thread::spawn(move || { let mut calm = 0; loop { std::thread::sleep(Duration::from_secs(20)); if !me.player.settings.lock().renew { calm = 0; continue; } let seen = h.get_webview_window("main").is_some() || h.get_webview_window("words").is_some(); calm = if seen || me.player.is_playing() { 0 } else { calm + 1 }; if calm >= 6 { let _ = me.renew_now(true); calm = 0; } } });
        Ok(())
    }
    /// Put the new version in place. `still`: nobody asked, so no window opens afterwards.
    #[cfg(desktop)]
    pub fn renew_now(self: &Arc<Self>, still: bool) -> Result<Value> {
        let Some((up, b)) = GOT.lock().take() else { return self.renew_look(true) }; self.player.persist(); if still { let _ = self.db.set_kv("still", "1"); } log(&format!("update to {}", up.version)); self.share_part(true);
        if let Err(e) = up.install(&b) { let _ = self.db.set_kv("still", ""); log(&format!("update: {e}")); *GOT.lock() = Some((up, b)); self.renews("failed", None, 0.0); bail!("renew_failed"); }
        // Windows ends the program itself; elsewhere the new files are there and the program starts again.
        if let Some(h) = APP.get() { h.restart(); } Ok(Value::Null)
    }
    /// The program was started by its own update while nobody was looking.
    #[cfg(desktop)]
    pub fn stays_still(&self) -> bool { let s = self.db.kv("still").is_some_and(|s| !s.is_empty()); if s { let _ = self.db.set_kv("still", ""); } s }
    #[cfg(target_os = "android")]
    fn look_now(self: &Arc<Self>) -> Result<()> {
        let c = APP.get().and_then(source).unwrap_or_default(); let v: Value = self.agent.get(c["endpoints"][0].as_str().unwrap_or("")).call()?.into_json()?; let version = v["version"].as_str().unwrap_or("").trim_start_matches('v').to_string(); let p = &v["platforms"]["android-aarch64"];
        let (Some(url), Some(sign)) = (p["url"].as_str(), p["signature"].as_str()) else { self.renews("latest", None, 1.0); return Ok(()) };
        if !newer(&version, here()) { self.renews("latest", None, 1.0); return Ok(()); }
        *GOT.lock() = Some(phone::News { version: version.clone(), url: url.into(), sign: sign.into(), key: c["pubkey"].as_str().unwrap_or("").into() }); self.renews("found", Some(version), 0.0); Ok(())
    }
    #[cfg(target_os = "android")]
    pub fn renew_now(self: &Arc<Self>, _: bool) -> Result<Value> {
        let Some(n) = GOT.lock().clone() else { return self.renew_look(true) }; if BUSY.swap(true, Relaxed) { return Ok(self.renewal()); } let me = self.clone();
        std::thread::spawn(move || { me.renews("loading", None, 0.0); let r = phone::fetch(&me, &n); BUSY.store(false, Relaxed); match r { Ok(()) => me.renews("ready", None, 1.0), Err(e) => { log(&format!("update: {e}")); me.renews("failed", None, 0.0); } } }); Ok(self.renewal())
    }
    #[cfg(target_os = "ios")]
    fn look_now(self: &Arc<Self>) -> Result<()> { bail!("no_renew") }
    #[cfg(target_os = "ios")]
    pub fn renew_now(self: &Arc<Self>, _: bool) -> Result<Value> { bail!("no_renew") }
}
/// Fetch a file whole. A connection that breaks on the road is taken up where it ended, a few times.
#[cfg(any(target_os = "android", test))]
fn pull(net: &ureq::Agent, url: &str, rest: Duration, mut told: impl FnMut(f32)) -> Result<Vec<u8>> {
    use std::io::Read; let (mut b, mut part, mut tries) = (Vec::<u8>::new(), vec![0u8; 64 << 10], 0);
    loop {
        let mut go = || -> Result<()> {
            let mut q = net.get(url).timeout(Duration::from_secs(900)); if !b.is_empty() { q = q.set("Range", &format!("bytes={}-", b.len())); } let r = q.call()?; if r.status() != 206 { b.clear(); }
            let len = b.len() + r.header("content-length").and_then(|x| x.parse::<usize>().ok()).unwrap_or(0); let mut from = r.into_reader();
            loop { let k = from.read(&mut part)?; if k == 0 { break; } b.extend_from_slice(&part[..k]); if b.len() > 200 << 20 { bail!("size"); } told(b.len() as f32 / len.max(b.len()) as f32); }
            if b.len() < len { bail!("cut short"); } Ok(())
        };
        match go() { Ok(()) => return Ok(b), Err(e) if tries == 5 => return Err(e), Err(e) => { log(&format!("update: {e}")); tries += 1; std::thread::sleep(rest * tries); } }
    }
}
#[cfg(target_os = "android")]
mod phone {
    use super::*; use base64::{engine::general_purpose::STANDARD, Engine};
    #[derive(Clone)]
    pub struct News { pub version: String, pub url: String, pub sign: String, pub key: String }
    /// Fetch the package, check who signed it, and hand it to the system, which asks the person where it has to.
    pub fn fetch(a: &Arc<App>, n: &News) -> Result<()> {
        let mut told = std::time::Instant::now(); let b = pull(&a.agent, &n.url, Duration::from_secs(2), |at| if told.elapsed().as_millis() > 200 { told = std::time::Instant::now(); a.renews("loading", None, at); })?;
        let text = |s: &str| -> Result<String> { Ok(String::from_utf8(STANDARD.decode(s.trim())?)?) }; let e = |e: minisign_verify::Error| anyhow::anyhow!("signature: {e}");
        minisign_verify::PublicKey::decode(&text(&n.key)?).map_err(e)?.verify(&b, &minisign_verify::Signature::decode(&text(&n.sign)?).map_err(e)?, true).map_err(e)?;
        let f = a.dir.join("renew.apk"); crate::settle(&f, &b)?; a.player.persist(); crate::phone::install(&f.to_string_lossy()).ok_or_else(|| anyhow::anyhow!("installer"))
    }
}
/// What the system said about the package: nothing when the person is being asked, otherwise why it did not go in.
#[cfg(target_os = "android")]
pub fn answered(a: &Arc<App>, error: &str) { let _ = std::fs::remove_file(a.dir.join("renew.apk")); if !error.is_empty() { log(&format!("update: {error}")); a.renews("found", None, 0.0); } }
#[cfg(test)]
mod tests { #[test] fn versions_are_numbers() { assert!(super::newer("0.10.0", "0.9.3")); assert!(super::newer("v1.0.0", "0.9.3")); assert!(!super::newer("0.6.0", "0.6.0")); assert!(!super::newer("0.5.9", "0.6.0")); assert!(!super::newer("", "0.6.0")); }
    /// A server that hangs up after each third of the file, once with and once without knowing where to go on.
    #[test] fn a_broken_download_goes_on() {
        use std::{io::{Read, Write}, net::TcpListener, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Arc}, time::Duration}; let file: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        for ranged in [true, false] {
            let l = TcpListener::bind("127.0.0.1:0").unwrap(); let url = format!("http://{}/a", l.local_addr().unwrap()); let (f, asks) = (file.clone(), Arc::new(AtomicUsize::new(0))); let n = asks.clone();
            std::thread::spawn(move || for c in l.incoming() { let mut c = c.unwrap(); let mut q = [0u8; 4096]; let k = c.read(&mut q).unwrap(); let q = String::from_utf8_lossy(&q[..k]).to_lowercase(); let i = n.fetch_add(1, Relaxed);
                let from = if ranged { q.split("range: bytes=").nth(1).and_then(|x| x.split('-').next()?.parse().ok()).unwrap_or(0) } else { 0usize }; let end = if ranged || i < 2 { (from + 100_000).min(f.len()) } else { f.len() };
                let _ = write!(c, "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if from > 0 { "206 Partial Content" } else { "200 OK" }, f.len() - from); let _ = c.write_all(&f[from..end]); });
            let mut last = 0.0; let got = super::pull(&ureq::agent(), &url, Duration::from_millis(1), |at| last = at).unwrap(); assert!(got == file); assert_eq!(last, 1.0); assert_eq!(asks.load(Relaxed), 3);
        }
    } }
