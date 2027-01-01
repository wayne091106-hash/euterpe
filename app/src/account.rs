//! Sign-in happens on Google's own page. The session cookies are kept in the system's credential store; the page's own copy stays in the web view until signing out.
#[cfg(desktop)]
mod imp {
    use crate::App; use std::{sync::{Arc, OnceLock}, time::Duration}; use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
    const KEEP: [&str; 14] = ["SID", "HSID", "SSID", "APISID", "SAPISID", "__Secure-1PSID", "__Secure-3PSID", "__Secure-1PAPISID", "__Secure-3PAPISID", "LOGIN_INFO", "__Secure-1PSIDTS", "__Secure-3PSIDTS", "SIDCC", "__Secure-3PSIDCC"];
    /// A run with its own data folder has its own session, and so has a build under another identifier.
    static NAME: OnceLock<String> = OnceLock::new();
    pub fn place(dir: &std::path::Path) { let _ = NAME.set(if std::env::var_os("EUTERPE_DATA").is_some() || !dir.ends_with("app.euterpe.player") { use sha1::Digest; format!("Euterpe {}", sha1::Sha1::digest(dir.to_string_lossy().as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect::<String>()) } else { "Euterpe".into() }); }
    fn slot(i: usize) -> Option<keyring::Entry> { keyring::Entry::new(NAME.get().map_or("Euterpe", |s| s), &format!("session-{i}")).ok() }
    /// Credential stores cap entry size, so the value is split.
    fn write(s: &str) { let n = s.len().div_ceil(1000); for (i, c) in s.as_bytes().chunks(1000).enumerate() { if let (Some(e), Ok(c)) = (slot(i), std::str::from_utf8(c)) { let _ = e.set_password(c); } } for i in n..12 { if let Some(e) = slot(i) { let _ = e.delete_credential(); } } }
    /// The old session is only given up once the new one can be read back.
    fn store(s: &str) { let old = load(); write(s); if load().as_deref() != Some(s) { euterpe_core::log("session could not be kept"); match old { Some(o) => write(&o), None => wipe() } } }
    pub fn load() -> Option<String> { let s: String = (0..12).map_while(|i| slot(i)?.get_password().ok()).collect(); (!s.is_empty()).then_some(s) }
    fn wipe() { for i in 0..12 { if let Some(e) = slot(i) { let _ = e.delete_credential(); } } }
    fn shelf() -> Option<keyring::Entry> { keyring::Entry::new(NAME.get().map_or("Euterpe", |s| s), "cloud").ok() }
    /// The permission for the shared folder, kept apart from the session.
    pub fn cloud(_: &std::path::Path) -> Option<String> { shelf()?.get_password().ok().filter(|s| !s.is_empty()) }
    pub fn keep_cloud(_: &std::path::Path, t: Option<&str>) { if let Some(e) = shelf() { match t { Some(t) => if e.set_password(t).is_err() { euterpe_core::log("the permission could not be kept"); }, None => { let _ = e.delete_credential(); } } } }
    pub fn own_device(_: &euterpe_core::db::Db, _: &std::path::Path) {}
    static APP: OnceLock<AppHandle> = OnceLock::new();
    pub fn attach(h: &AppHandle) { let _ = APP.set(h.clone()); }
    /// Back from the browser.
    pub fn front() { if cfg!(feature = "fake") { return; } if let Some(w) = APP.get().and_then(|h| h.get_webview_window("main")) { let _ = w.unminimize(); let _ = w.show(); let _ = w.set_focus(); } }
    /// Google's cookies cover its other sites too, so the official player in the window is signed out as well.
    fn ours(domain: &str) -> bool { let d = domain.trim_start_matches('.'); ["google.com", "youtube.com", "youtube-nocookie.com"].iter().any(|s| d == *s || d.strip_suffix(s).is_some_and(|r| r.ends_with('.'))) || d.starts_with("google.") || d.contains(".google.") }
    /// Sign out here and in the web view.
    pub fn forget() {
        wipe(); let Some(h) = APP.get() else { return }; if let Some(w) = h.get_webview_window("login") { let _ = w.close(); }
        // Reading cookies waits for the main thread, so it must not happen on it.
        if let Some(w) = h.get_webview_window("main") { std::thread::spawn(move || for c in w.cookies().unwrap_or_default() { if c.domain().is_some_and(ours) { let _ = w.delete_cookie(c); } }); }
    }
    pub fn open(h: &AppHandle, app: Arc<App>, title: String) -> tauri::Result<()> {
        if let Some(w) = h.get_webview_window("login") { return w.set_focus(); }
        let w = WebviewWindowBuilder::new(h, "login", WebviewUrl::External("https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F".parse().unwrap())).title(title).inner_size(480.0, 720.0).center();
        #[cfg(target_os = "windows")]
        let w = crate::shared(w);
        let w = w.build()?;
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(1200));
            let Ok(u) = w.url() else { return }; if w.is_visible().is_err() { return; }
            if u.host_str() != Some("music.youtube.com") { continue; }
            let Ok(c) = w.cookies_for_url("https://music.youtube.com/".parse().unwrap()) else { continue };
            let c: Vec<String> = c.iter().filter(|c| KEEP.contains(&c.name())).map(|c| format!("{}={}", c.name(), c.value())).collect();
            if !c.iter().any(|c| c.starts_with("SAPISID=")) { continue; }
            let c = c.join("; "); store(&c); app.client.set_cookie(Some(c)); let _ = w.close();
            (app.emit)("account", serde_json::json!({"signedIn": true}));
            let r = app.sync(); (app.emit)("account", match r { Ok(v) => serde_json::json!({"signedIn": true, "synced": v}), Err(e) => serde_json::json!({"signedIn": app.client.signed_in(), "error": e.to_string()}) });
            return;
        });
        Ok(())
    }
}
#[cfg(not(desktop))]
mod imp {
    use std::path::{Path, PathBuf};
    /// The system leaves this folder out of its backups, so neither the permission nor the device's number moves to a new phone.
    fn apart(dir: &Path, f: &str) -> PathBuf { let d = dir.join("no_backup"); let _ = std::fs::create_dir_all(&d); d.join(f) }
    pub fn cloud(dir: &Path) -> Option<String> { std::fs::read_to_string(apart(dir, "cloud")).ok().filter(|s| !s.is_empty()) }
    pub fn keep_cloud(dir: &Path, t: Option<&str>) { let f = apart(dir, "cloud"); match t { Some(t) => if std::fs::write(f, t).is_err() { euterpe_core::log("the permission could not be kept"); }, None => { let _ = std::fs::remove_file(f); } } }
    pub fn own_device(db: &euterpe_core::db::Db, dir: &Path) { let f = apart(dir, "device"); if std::fs::read_to_string(&f).ok() != db.kv("device") || !f.exists() { let _ = db.drop_kv("device"); if let Ok(d) = db.device() { let _ = std::fs::write(f, d); } } }
    pub fn load() -> Option<String> { None } pub fn forget() {} pub fn attach(_: &tauri::AppHandle) {} pub fn place(_: &std::path::Path) {} }
pub use imp::*;
