mod account;
mod api;
#[cfg(windows)]
mod clip;
mod disk;
mod hear;
#[cfg(target_os = "android")]
mod phone;
mod player;
mod share;
mod side;
use euterpe_core::{db::Db, dsp::{Analyzer, BANDS, FFT}, innertube::Client, now_ms};
use parking_lot::Mutex;
use player::{Emit, Player};
use serde_json::{json, Value};
use std::{collections::HashSet, path::PathBuf, sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Arc}, time::Duration};
use tauri::{ipc::Channel, AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub struct App { pub client: Arc<Client>, pub db: Arc<Db>, pub player: Arc<Player>, pub agent: ureq::Agent, pub dir: PathBuf, pub emit: Emit, pub hush: AtomicBool, /// The page that asked has been left.
    pub away: AtomicBool, pub asking: AtomicBool, pub learning: AtomicBool, pub keeping: Mutex<()>, /// Songs whose address was copied lately, newest first.
    pub copied: Mutex<Vec<euterpe_core::model::Track>>, pub importing: AtomicBool, pub growing: AtomicBool, pub tried: Mutex<HashSet<String>>, pub share: share::Share, pub known: Mutex<(i64, Vec<(Value, euterpe_core::names::Key, euterpe_core::names::Key, f32)>)>, eyes: AtomicU64, /// Folders of the person's own are being read, and have to be read once more.
    pub scanning: AtomicBool, pub rescan: AtomicBool, pub reading: Mutex<(usize, usize)>, /// Files dropped on the window that the page may read.
    pub dropped: Mutex<Vec<PathBuf>> }
type Shared<'a> = State<'a, Arc<App>>;

#[tauri::command]
async fn api(app: Shared<'_>, name: String, args: Value) -> Result<Value, String> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || app.call(&name, args)).await.map_err(|_| "internal".to_string())?.map_err(|e| e.to_string())
}
/// A part of a dropped file, as bytes.
#[tauri::command]
async fn piece(app: Shared<'_>, i: usize, from: u64, to: u64) -> Result<tauri::ipc::Response, String> { let app = app.inner().clone(); tauri::async_runtime::spawn_blocking(move || app.piece(i, from, to)).await.map_err(|_| "internal".to_string())?.map(tauri::ipc::Response::new).map_err(|e| e.to_string()) }
/// Ask with the system's own window: for a folder to keep, or for files to play. Nothing chosen answers with nothing.
#[cfg(desktop)]
#[tauri::command]
async fn pick(h: AppHandle, title: String, files: bool) -> Result<Value, String> {
    use tauri_plugin_dialog::DialogExt; let app = h.state::<Arc<App>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut d = h.dialog().file().set_title(&title); if let Some(w) = h.get_webview_window("main") { d = d.set_parent(&w); }
        if !files { return match d.blocking_pick_folder().and_then(|p| p.into_path().ok()) { Some(p) => app.add_folder(p), None => Ok(Value::Null) }; }
        let kinds: Vec<&str> = euterpe_core::sound::KINDS.iter().chain(euterpe_core::sound::FILMS).copied().collect(); let l: Vec<PathBuf> = d.add_filter(&title, &kinds).blocking_pick_files().unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).collect(); if l.is_empty() { Ok(Value::Null) } else { app.open_files(l) }
    }).await.map_err(|_| "internal".to_string())?.map_err(|e| e.to_string())
}
/// Stream analysis frames until another stream starts or `off`.
#[tauri::command]
fn look(app: Shared<'_>, to: Channel<Vec<f32>>, on: bool) {
    let id = app.eyes.fetch_add(1, Relaxed) + 1; if !on { return; }
    let app = app.inner().clone();
    std::thread::Builder::new().name("look".into()).stack_size(256 << 10).spawn(move || {
        let (mut a, mut w, mut quiet) = (Analyzer::new(), vec![0f32; FFT], 0);
        while app.eyes.load(Relaxed) == id {
            std::thread::sleep(Duration::from_millis(28));
            if away() { std::thread::sleep(Duration::from_millis(400)); continue; }
            if !app.player.engine.is_playing() { quiet += 1; if quiet > 40 { continue; } } else { quiet = 0; }
            let rate = app.player.engine.window(&mut w); let f: [f32; 5 + BANDS] = a.run(&w, rate, 0.028);
            if to.send(f.iter().map(|x| (x * 1000.0).round() / 1000.0).collect()).is_err() { return; }
        }
    }).ok();
}
/// On a phone the window stays alive behind other apps; on a computer a closed window is gone.
pub(crate) fn away() -> bool { #[cfg(target_os = "android")] { phone::AWAY.load(Relaxed) } #[cfg(not(target_os = "android"))] { false } }
#[cfg(desktop)]
#[tauri::command]
async fn login(h: AppHandle, app: Shared<'_>, title: String) -> Result<(), String> { account::open(&h, app.inner().clone(), title).map_err(|e| e.to_string()) }
/// The window is the small one.
#[cfg(desktop)]
static SMALL: AtomicBool = AtomicBool::new(false);
#[cfg(desktop)]
#[tauri::command]
async fn shape(h: AppHandle, mode: String) -> Result<(), String> {
    use tauri::{LogicalSize, PhysicalPosition, PhysicalSize, Size};
    // Where each of the two forms stood last, and whether the large one filled the screen.
    type Spot = (PhysicalPosition<i32>, PhysicalSize<u32>); static LARGE: Mutex<Option<(Spot, bool)>> = Mutex::new(None); static TINY: Mutex<Option<PhysicalPosition<i32>>> = Mutex::new(None);
    let w = h.get_webview_window("main").ok_or("gone")?; let mini = mode == "mini"; let was = SMALL.swap(mini, Relaxed);
    let e = |e: tauri::Error| e.to_string();
    if mini && !was { let full = w.is_maximized().unwrap_or(false); if full { let _ = w.unmaximize(); } if let (Ok(p), Ok(s)) = (w.outer_position(), w.inner_size()) { *LARGE.lock() = Some(((p, s), full)); } }
    if !mini && was { if let Ok(p) = w.outer_position() { *TINY.lock() = Some(p); } }
    let framed = h.state::<Arc<App>>().player.framed_now();
    w.set_min_size(Some(Size::Logical(if mini && framed { LogicalSize::new(320.0, 320.0) } else if mini { LogicalSize::new(260.0, 84.0) } else { LogicalSize::new(360.0, 560.0) }))).map_err(e)?;
    let back = if mini { None } else { *LARGE.lock() }; let tiny = if framed { LogicalSize::new(360.0, 332.0) } else { LogicalSize::new(360.0, 420.0) };
    w.set_size(match back { Some(((_, s), _)) => Size::Physical(s), None if mini => Size::Logical(tiny), None => Size::Logical(roomy(&h)) }).map_err(e)?;
    w.set_always_on_top(mini).map_err(e)?;
    if mini && !was {
        // It opens where it was left, or in the lower corner of the screen the window is on.
        let m = w.current_monitor().ok().flatten(); let spot = (*TINY.lock()).or_else(|| m.map(|m| { let (a, k) = (m.work_area(), m.scale_factor()); let gap = (18.0 * k) as i32; let t: PhysicalSize<u32> = tiny.to_physical(k); PhysicalPosition::new(a.position.x + a.size.width as i32 - t.width as i32 - gap, a.position.y + a.size.height as i32 - t.height as i32 - gap) }));
        if let Some(p) = spot { w.set_position(p).map_err(e)?; }
    } else if !mini { match back { Some(((p, _), full)) => { w.set_position(p).map_err(e)?; if full { let _ = w.maximize(); } } None => w.center().map_err(e)? } }
    Ok(())
}
/// Lyrics on the desktop. Without `on` it answers whether they are there.
#[cfg(desktop)]
#[tauri::command]
async fn words(h: AppHandle, on: Option<bool>, lock: Option<bool>) -> Result<bool, String> { if on.is_none() && lock.is_none() { return Ok(h.get_webview_window("words").is_some()); } side::words::set(&h, on, lock).map_err(|e| e.to_string()) }
/// The host an https address really leads to, read the way a browser reads it.
fn host(url: &str) -> Option<String> { let u = tauri::Url::parse(url).ok()?; if u.scheme() != "https" || !u.username().is_empty() || u.port().is_some() { return None; } u.host_str().map(String::from) }
#[tauri::command]
async fn open(url: String) -> Result<(), String> {
    if !host(&url).is_some_and(|h| ["music.youtube.com", "www.youtube.com", "takeout.google.com", "lrclib.net", "www.google.com"].contains(&h.as_str())) { return Err("url".into()); } show(&url)
}
/// Hand an address to the person's own browser.
fn show(url: &str) -> Result<(), String> {
    #[cfg(windows)] std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")] std::process::Command::new("open").arg(url).spawn().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")] std::process::Command::new("xdg-open").arg(url).spawn().map_err(|e| e.to_string())?;
    #[cfg(target_os = "android")] phone::browse(url).ok_or("url")?;
    Ok(())
}

/// Every web view that shares the data folder has to be started with the same arguments, or it does not open.
#[cfg(target_os = "windows")]
const ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,OptimizationHints,MediaRouter --disable-extensions --disable-background-networking --renderer-process-limit=2 --js-flags=--max-old-space-size=192 --autoplay-policy=no-user-gesture-required";
/// The graphics chip's video decoder holds about 130 MB for one small video. A processor with room to spare does the same work
/// for a fraction of one core, so it takes over there, except on battery, where the chip needs less energy.
#[cfg(target_os = "windows")]
fn args() -> &'static str {
    static A: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}; let mut p: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        let battery = unsafe { GetSystemPowerStatus(&mut p) } != 0 && p.ACLineStatus == 0; let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        if cores >= 8 && !battery { format!("{ARGS} --disable-accelerated-video-decode") } else { ARGS.into() }
    })
}
/// The heap keeps freed blocks for later, which adds up over hours of songs. This hands the idle ones back to the system.
#[cfg(target_os = "windows")]
fn sweep() {
    use windows_sys::Win32::System::Memory::*;
    let info = [1u32, 0]; // version, flags
    unsafe { HeapSetInformation(std::ptr::null_mut(), HeapOptimizeResources, info.as_ptr().cast(), std::mem::size_of_val(&info)); HeapCompact(GetProcessHeap(), 0); }
}
/// Out of sight the web view gives back what it can spare.
#[cfg(target_os = "windows")]
fn lean(w: &tauri::WebviewWindow, on: bool) {
    static ON: AtomicBool = AtomicBool::new(false); if ON.swap(on, Relaxed) == on { return; }
    let _ = w.emit("away", on);
    let _ = w.with_webview(move |v| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL}; use windows_core::Interface;
        if let Ok(c) = v.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_19>()) { let _ = c.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL(on as i32)); }
    });
}
/// The page runs in a process of its own. When that process ends unexpectedly the page is loaded again; the music goes on meanwhile.
/// At most once in ten seconds, so a page that cannot start does not keep trying.
#[cfg(target_os = "windows")]
fn revive(w: &tauri::WebviewWindow) {
    let _ = w.with_webview(|v| unsafe {
        use webview2_com::{Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED}, ProcessFailedEventHandler};
        let Ok(c) = v.controller().CoreWebView2() else { return }; let mut token = 0; let last = std::sync::Mutex::new(None::<std::time::Instant>);
        let _ = c.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |view, e| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default(); if let Some(e) = &e { e.ProcessFailedKind(&mut kind)?; }
            if kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED { return Ok(()); }
            let mut last = last.lock().unwrap_or_else(|p| p.into_inner()); if last.is_some_and(|t| t.elapsed().as_secs() < 10) { return Ok(()); } *last = Some(std::time::Instant::now());
            if let Some(view) = view { view.Reload()?; } Ok(())
        })), &mut token);
    });
}
/// Arguments and data folder that every window shares.
#[cfg(target_os = "windows")]
pub fn shared<'a, M: Manager<tauri::Wry>>(b: WebviewWindowBuilder<'a, tauri::Wry, M>) -> WebviewWindowBuilder<'a, tauri::Wry, M> {
    let b = b.additional_browser_args(args()); match std::env::var_os("EUTERPE_DATA") { Some(d) => b.data_directory(PathBuf::from(d).join("web")), None => b }
}
fn window(h: &AppHandle) -> tauri::Result<()> { window_on(h, None) }
/// On Android a window belongs to an activity. `_seat` names the one that asks for it.
fn window_on(h: &AppHandle, _seat: Option<i32>) -> tauri::Result<()> {
    #[cfg(desktop)]
    if let Some(w) = h.get_webview_window("main") { let _ = w.unminimize(); w.show()?; return w.set_focus(); }
    #[cfg(desktop)]
    SMALL.store(false, Relaxed);
    let b = WebviewWindowBuilder::new(h, "main", WebviewUrl::default());
    #[cfg(desktop)]
    let size = roomy(h);
    #[cfg(desktop)]
    let b = b.title("Euterpe").inner_size(size.width, size.height).min_inner_size(360.0, 560.0).center().background_color(tauri::window::Color(26, 29, 32, 255));
    #[cfg(target_os = "windows")]
    let b = shared(b.decorations(false).shadow(true));
    #[cfg(target_os = "macos")]
    let b = b.hidden_title(true).title_bar_style(tauri::TitleBarStyle::Transparent);
    #[cfg(target_os = "android")]
    let b = match _seat { Some(i) => b.activity_id(i), None => b };
    let _w = b.build()?;
    #[cfg(target_os = "windows")]
    revive(&_w);
    Ok(())
}

/// Covers go through here: resized at the source, cached on disk, readable for colour work.
fn cover(app: &App, path: &str) -> Option<Vec<u8>> {
    let (size, url) = path.trim_start_matches('/').split_once('/')?; let size: u32 = size.parse().ok()?; let mut url = url.to_string();
    if let Some(id) = url.strip_prefix("file:") { return std::fs::read(app.sleeve(id, size)?).ok(); }
    let host = host(&url)?;
    if !(host.ends_with(".googleusercontent.com") || host.ends_with(".ytimg.com") || host.ends_with(".ggpht.com") || host.ends_with(".mzstatic.com")) { return None; }
    if host.ends_with("ytimg.com") {
        url = url.split('?').next()?.to_string();
        if size <= 180 { url = url.replace("maxresdefault", "mqdefault").replace("hqdefault", "mqdefault").replace("sddefault", "mqdefault").replace("hq720.jpg", "mqdefault.jpg"); }
        // Shown large, a film gets its largest picture. Not every film has one, which is remembered.
        else if size >= 640 && ["hqdefault.jpg", "sddefault.jpg", "mqdefault.jpg"].iter().any(|n| url.ends_with(n)) { if let Some(b) = fetched(app, &format!("{}/maxresdefault.jpg", url.rsplit_once('/')?.0), true) { return Some(b); } }
    }
    else if let Some(i) = url.rfind('=') { url = format!("{}=w{size}-h{size}-l85-rj", &url[..i]); }
    fetched(app, &url, false)
}
/// One picture, from the disk if it was asked for before. With `maybe` a picture that does not exist is written down as an empty note, so nobody asks twice.
fn fetched(app: &App, url: &str, maybe: bool) -> Option<Vec<u8>> {
    let name: String = { use sha1::Digest; sha1::Sha1::digest(url.as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }; let f = app.dir.join("covers").join(name);
    let have = std::fs::read(&f).ok(); if maybe && have.as_deref() == Some(b"none") { return None; }
    // A sudden loss of power can leave an empty file behind; that one is fetched again.
    if let Some(b) = have.filter(|b| b.len() > 64 && b[..4] != [0; 4]) {
        // Used pictures stay when the folder is trimmed; once a day is often enough to note it.
        if std::fs::metadata(&f).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 86_400)) { if let Ok(x) = std::fs::File::options().append(true).open(&f) { let _ = x.set_modified(std::time::SystemTime::now()); } } return Some(b);
    }
    let r = match app.agent.get(url).call() { Ok(r) => r, Err(ureq::Error::Status(404, _)) if maybe => { let _ = std::fs::write(&f, b"none"); return None } Err(_) => return None };
    let mut b = vec![]; std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 6 << 20), &mut b).ok()?; if b.is_empty() { return None; }
    static N: AtomicU64 = AtomicU64::new(0); let tmp = f.with_extension(format!("{}.part", N.fetch_add(1, Relaxed))); if settle(&tmp, &b).and_then(|_| std::fs::rename(&tmp, &f)).is_err() { let _ = std::fs::remove_file(tmp); } Some(b)
}
/// Write a file and wait until it is really on the disk.
fn settle(p: &std::path::Path, b: &[u8]) -> std::io::Result<()> { let mut f = std::fs::File::create(p)?; std::io::Write::write_all(&mut f, b)?; f.sync_all() }
fn percent(s: &str) -> String { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { if b[i] == b'%' { if let Some(x) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(x); i += 3; continue; } } o.push(b[i]); i += 1; } String::from_utf8_lossy(&o).into_owned() }

#[cfg(desktop)]
mod desk {
    use super::*;
    use souvlaki::*; use tauri::{menu::{Menu, MenuItem, PredefinedMenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
    fn words(lang: &str) -> [&'static str; 5] { match lang { "en" => ["Open Euterpe", "Play / Pause", "Next", "Previous", "Quit"], "ja" => ["Euterpe を開く", "再生 / 一時停止", "次の曲", "前の曲", "終了"], "zh-CN" => ["打开 Euterpe", "播放 / 暂停", "下一首", "上一首", "退出"], _ => ["開啟 Euterpe", "播放 / 暫停", "下一首", "上一首", "結束"] } }
    pub fn tray(h: &AppHandle, lang: &str) -> tauri::Result<()> {
        let w = words(lang); let i = |id: &str, t: &str| MenuItem::with_id(h, id, t, true, None::<&str>);
        let m = Menu::with_items(h, &[&i("open", w[0])?, &PredefinedMenuItem::separator(h)?, &i("toggle", w[1])?, &i("next", w[2])?, &i("prev", w[3])?, &PredefinedMenuItem::separator(h)?, &i("quit", w[4])?])?;
        TrayIconBuilder::with_id("main").icon(h.default_window_icon().cloned().unwrap()).tooltip("Euterpe").menu(&m).show_menu_on_left_click(false)
            .on_menu_event(|h, e| { let p = h.state::<Arc<App>>().player.clone(); let id = e.id().as_ref().to_string(); match id.as_str() { "open" => { let h = h.clone(); std::thread::spawn(move || { let _ = window(&h); }); } "quit" => { p.persist(); h.exit(0) } _ => { std::thread::spawn(move || match id.as_str() { "toggle" => p.toggle(), "next" => p.skip(1), "prev" => p.skip(-1), _ => {} }); } } })
            .on_tray_icon_event(|t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let h = t.app_handle().clone(); std::thread::spawn(move || { let _ = window(&h); }); })
            .build(h)?; Ok(())
    }
    /// Lock screen, headset buttons and media keys.
    pub fn media(h: &AppHandle) -> Option<MediaControls> {
        #[cfg(windows)]
        let hwnd = unsafe { use windows_sys::Win32::UI::WindowsAndMessaging::*; let c: Vec<u16> = "STATIC\0".encode_utf16().collect(); Some(CreateWindowExW(0, c.as_ptr(), c.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null())) };
        #[cfg(not(windows))]
        let hwnd = None;
        let mut c = MediaControls::new(PlatformConfig { dbus_name: "euterpe", display_name: "Euterpe", hwnd }).ok()?; let h = h.clone();
        c.attach(move |e| { let h = h.clone(); std::thread::spawn(move || { let p = h.state::<Arc<App>>().player.clone(); match e {
            MediaControlEvent::Toggle => p.toggle(), MediaControlEvent::Play => if !p.is_playing() { p.toggle() }, MediaControlEvent::Pause | MediaControlEvent::Stop => p.pause(),
            MediaControlEvent::Next => p.skip(1), MediaControlEvent::Previous => p.skip(-1), MediaControlEvent::SetPosition(t) => p.seek(t.0.as_millis() as u64), MediaControlEvent::Raise => { let _ = window(&h); } _ => {} } }); }).ok()?;
        Some(c)
    }
    pub fn show(c: &mut MediaControls, a: &App, s: &Value, last: &mut String) {
        let t = &s["track"]; let id = t["id"].as_str().unwrap_or("").to_string();
        if id != *last { let own = t["cover"].as_str().and_then(|s| s.strip_prefix("file:")).map(|i| a.sleeve(i, 480).map(|p| format!("file://{}", p.display())).unwrap_or_default()); let _ = c.set_metadata(MediaMetadata { title: t["name"].as_str(), artist: t["by"].as_str(), album: t["album"].as_str(), cover_url: own.as_deref().or(t["cover"].as_str()).filter(|s| !s.is_empty()), duration: t["dur"].as_u64().filter(|d| *d > 0).map(Duration::from_secs) }); *last = id; }
        let at = Some(MediaPosition(Duration::from_millis(s["time"]["pos"].as_u64().unwrap_or(0))));
        let _ = c.set_playback(if s["track"].is_null() { MediaPlayback::Stopped } else if s["time"]["playing"].as_bool() == Some(true) { MediaPlayback::Playing { progress: at } } else { MediaPlayback::Paused { progress: at } });
    }
}

/// Files the system or another start of the program hands over. Opening several at once arrives one by one, so a moment is left for the others.
#[cfg(desktop)]
fn hand(h: &AppHandle, l: Vec<PathBuf>) {
    static LAST: AtomicU64 = AtomicU64::new(0); if l.is_empty() { return; } let n = LAST.fetch_add(1, Relaxed) + 1; WAITING.lock().push(l); let h = h.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(280)); if LAST.load(Relaxed) != n { return; } let Some(a) = h.try_state::<Arc<App>>().map(|a| a.inner().clone()) else { return }; let l = std::mem::take(&mut *WAITING.lock()); let several = l.len() > 1; let l = l.concat(); if !l.is_empty() { a.take_in(if several { euterpe_core::files::sorted(l) } else { l }); } });
}
/// What came before the library was open stays here until it is.
#[cfg(desktop)]
static WAITING: Mutex<Vec<Vec<PathBuf>>> = Mutex::new(vec![]);
/// As large as the window is meant to be, or as the screen has room for.
#[cfg(desktop)]
fn roomy(h: &AppHandle) -> tauri::LogicalSize<f64> { let m = h.primary_monitor().ok().flatten().map(|m| m.work_area().size.to_logical::<f64>(m.scale_factor())).unwrap_or(tauri::LogicalSize::new(1280.0, 900.0)); tauri::LogicalSize::new(m.width.clamp(360.0, 1280.0), (m.height - 36.0).clamp(560.0, 820.0)) }

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let b = tauri::Builder::default();
    #[cfg(desktop)]
    // One copy per library: a run with its own data folder stands beside the installed one.
    let b = if std::env::var_os("EUTERPE_DATA").is_some() { b } else { b.plugin(tauri_plugin_single_instance::init(|h, l, cwd| { let _ = window(h); hand(h, disk::named(l.into_iter().skip(1), std::path::Path::new(&cwd))); })) };
    #[cfg(desktop)]
    let b = b.plugin(tauri_plugin_dialog::init());
    #[cfg(desktop)]
    let b = b.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    let ctx = tauri::generate_context!();
    // Updates need a release address and a signing key; without them the check is skipped.
    #[cfg(desktop)]
    let updates = ctx.config().plugins.0.contains_key("updater");
    #[cfg(desktop)]
    let b = if updates { b.plugin(tauri_plugin_updater::Builder::new().build()) } else { b };
    b.register_asynchronous_uri_scheme_protocol("cover", |ctx, req, res| {
        let h = ctx.app_handle().clone();
        std::thread::spawn(move || {
            let b = h.try_state::<Arc<App>>().and_then(|a| cover(&a, &percent(req.uri().path())));
            let r = tauri::http::Response::builder().header("Access-Control-Allow-Origin", "*");
            res.respond(match b { Some(b) => { let m = if b.starts_with(&[0x89, b'P']) { "image/png" } else if b.get(8..12) == Some(b"WEBP") { "image/webp" } else { "image/jpeg" }; r.header("Content-Type", m).header("Cache-Control", "max-age=604800").body(b) } None => r.status(404).body(vec![]) }.unwrap());
        });
    })
    .setup(move |t| {
        let h = t.handle().clone(); let dir = std::env::var_os("EUTERPE_DATA").map(PathBuf::from).unwrap_or(t.path().app_local_data_dir()?);
        for d in ["audio", "covers"] { std::fs::create_dir_all(dir.join(d))?; }
        euterpe_core::log_to(&dir); { let old = std::panic::take_hook(); std::panic::set_hook(Box::new(move |i| { euterpe_core::log(&format!("panic: {i}")); old(i); })); }
        // A library that cannot be read must not keep the program from starting. Without any place to write, this session lives in memory.
        let (db, restored) = match Db::open_kept(&dir) { Ok((d, r)) => (d, r.map(|at| json!({"from": (at > 0).then_some(at), "lasting": true}))), Err(e) => { euterpe_core::log(&format!("library: {e}")); (Db::memory()?, Some(json!({"from": null, "lasting": false}))) } };
        let lasting = restored.as_ref().is_none_or(|r| r["lasting"] == true); let db = Arc::new(db); let client = Arc::new(Client::default());
        euterpe_core::titles::meet(db.singers().unwrap_or_default());
        account::place(&dir); if let Some(c) = account::load() { client.set_cookie(Some(c)); }
        let (tx, rx) = std::sync::mpsc::channel::<Value>(); let tx = Mutex::new(tx);
        let eh = h.clone();
        let emit: Emit = Arc::new(move |n, v| { if n == "state" { let _ = tx.lock().send(v.clone()); } if n == "pos" && away() { return; } if eh.get_webview_window("main").is_some() || eh.get_webview_window("words").is_some() { let _ = eh.emit(n, v); } });
        let sh = h.clone(); let player = Player::new(client.clone(), db.clone(), dir.join("audio"), emit.clone(), Arc::new(move || !away() && sh.get_webview_window("main").is_some()));
        let lang = player.settings.lock().ui["lang"].as_str().unwrap_or("zh-TW").to_string(); client.set_language(&lang);
        let app = Arc::new(App { client, db, player, agent: euterpe_core::innertube::agent(), dir, emit, hush: AtomicBool::new(false), away: AtomicBool::new(false), asking: AtomicBool::new(false), learning: AtomicBool::new(false), keeping: Mutex::new(()), copied: Default::default(), importing: AtomicBool::new(false), growing: AtomicBool::new(false), tried: Default::default(), share: share::Share::new(), known: Default::default(), eyes: AtomicU64::new(0), scanning: AtomicBool::new(false), rescan: AtomicBool::new(false), reading: Default::default(), dropped: Default::default() });
        t.manage(app.clone()); account::attach(&h); app.share_start(); { let app = app.clone(); std::thread::spawn(move || app.warm()); }
        #[cfg(target_os = "android")]
        phone::follow(&h, rx);
        #[cfg(target_os = "ios")]
        std::thread::spawn(move || for _ in rx {});
        #[cfg(desktop)]
        {
            desk::tray(&h, &lang)?;
            if let Some(c) = desk::media(&h) { let c = Arc::new(Mutex::new(Holder(c))); let h = h.clone(); std::thread::spawn(move || { let last = Arc::new(Mutex::new(String::new())); for s in rx { let (c, last) = (c.clone(), last.clone()); let a = h.state::<Arc<App>>().inner().clone(); let _ = h.run_on_main_thread(move || desk::show(&mut c.lock().0, &a, &s, &mut last.lock())); } }); }
        }
        // Right after a crash the web view's folder is still held by the old process for a moment.
        for n in 0.. { match window(&h) { Ok(()) => break, Err(e) if n < 14 => { euterpe_core::log(&format!("window: {e}")); std::thread::sleep(Duration::from_millis(500)); } Err(e) => return Err(e.into()) } }
        #[cfg(desktop)]
        { let mut l = disk::named(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()), &std::env::current_dir().unwrap_or_default()); if l.is_empty() { l = WAITING.lock().pop().unwrap_or_default(); } hand(&h, l); app.scan(); }
        #[cfg(desktop)]
        if updates { let h = h.clone(); std::thread::spawn(move || loop { std::thread::sleep(Duration::from_secs(20)); let h2 = h.clone(); tauri::async_runtime::block_on(async move { use tauri_plugin_updater::UpdaterExt; if let Ok(u) = h2.updater() { if let Ok(Some(up)) = u.check().await { let v = up.version.clone(); if let Ok(b) = up.download(|_, _| {}, || {}).await {
            // Installing ends the program on Windows: wait until nothing plays and nobody is looking, and keep the place first.
            let p = h2.state::<Arc<App>>().player.clone(); let mut calm = 0; while calm < 4 { std::thread::sleep(Duration::from_secs(30)); let seen = h2.get_webview_window("main").is_some_and(|w| !w.is_minimized().unwrap_or(false)); calm = if seen || p.is_playing() { 0 } else { calm + 1 }; }
            p.persist(); if up.install(b).is_ok() { let _ = h2.emit("updated", v); } } } } }); std::thread::sleep(Duration::from_secs(12 * 3600)); }); }
        #[cfg(target_os = "windows")]
        { let _ = std::thread::Builder::new().name("sweep".into()).stack_size(64 << 10).spawn(|| loop { std::thread::sleep(Duration::from_secs(60)); sweep(); }); }
        #[cfg(windows)]
        clip::watch(app.clone());
        // Quiet housekeeping once the first screen is up.
        std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(8)); if let Some(r) = restored { (app.emit)("restored", r); } loop { if lasting { if let Err(e) = app.db.copy_daily(&app.dir) { euterpe_core::log(&format!("backup: {e}")); } } let _ = app.db.tidy(); euterpe_core::stream::trim_cache(&app.dir.join("covers"), 200 << 20);  if disk::ABLE { app.scan(); } app.grow(); app.recheck(); app.learn(); if app.client.signed_in() { let last = app.db.kv("synced").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0); if now_ms() - last > 6 * 3_600_000 { let r = app.sync(); (app.emit)("account", json!({"signedIn": app.client.signed_in(), "error": r.err().map(|e| e.to_string())})); } } std::thread::sleep(Duration::from_secs(1800)); } });
        Ok(())
    })
    .invoke_handler(tauri::generate_handler![api, look, open, piece, #[cfg(desktop)] pick, #[cfg(desktop)] login, #[cfg(desktop)] shape, #[cfg(desktop)] words])
    .build(ctx).expect("start")
    .run(|h, e| match e {
        // Closing the window frees the whole interface; the player keeps going from the tray.
        tauri::RunEvent::ExitRequested { api, code: None, .. } => { let a = h.state::<Arc<App>>(); let stay = a.player.settings.lock().tray; a.eyes.fetch_add(1, Relaxed); a.player.parted(); a.player.persist(); if !stay { a.share_part(true); } if stay { api.prevent_exit(); } }
        // The official player only plays inside a window. Closing it while it plays, with "keep playing" on, leaves the small one, and closing that one closes.
        #[cfg(desktop)]
        tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::CloseRequested { api, .. }, .. } if label == "main" => {
            let p = h.state::<Arc<App>>().player.clone();
            if !SMALL.load(Relaxed) && p.framed_now() && p.is_playing() && p.settings.lock().tray { api.prevent_close(); let h = h.clone(); tauri::async_runtime::spawn(async move { if shape(h.clone(), "mini".into()).await.is_ok() { let _ = h.emit("shrunk", ()); } }); }
        }
        #[cfg(desktop)]
        tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::DragDrop(d), .. } if label == "main" => { use tauri::DragDropEvent::*; match d {
            Enter { paths, .. } => { let _ = h.emit("drag", json!({"on": true, "sound": paths.iter().any(|p| p.is_dir() || euterpe_core::files::plays(p))})); }
            Drop { paths, .. } => { let _ = h.emit("drag", json!({"on": false})); hand(h, paths); } Leave => { let _ = h.emit("drag", json!({"on": false})); } _ => {} } }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Opened { urls } => { let _ = window(h); hand(h, urls.iter().filter_map(|u| u.to_file_path().ok()).collect()); }
        // A click in the Dock after the window was closed.
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => if let Err(e) = window(h) { euterpe_core::log(&format!("window: {e}")); },
        tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } if label == "main" => { let p = h.state::<Arc<App>>().player.clone(); std::thread::spawn(move || p.parted()); }
        #[cfg(target_os = "windows")]
        tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(_), .. } if label == "main" => if let Some(w) = h.get_webview_window("main") { lean(&w, w.is_minimized().unwrap_or(false)); },
        // The task was swiped away or closed by the system, and the app is opened again while its process still lives.
        #[cfg(target_os = "android")]
        tauri::RunEvent::ActivityRequested { activity_id, .. } => if let Err(e) = window_on(h, Some(activity_id)) {
            // The window of the last activity may still be on its way out.
            euterpe_core::log(&format!("window: {e}")); let h = h.clone(); std::thread::spawn(move || for _ in 0..20 { std::thread::sleep(Duration::from_millis(250)); if window_on(&h, Some(activity_id)).is_ok() { return; } });
        },
        _ => {}
    });
}
#[cfg(desktop)]
struct Holder(souvlaki::MediaControls);
// Only ever touched on the main thread; the lock moves the pointer, not the calls.
#[cfg(desktop)]
unsafe impl Send for Holder {}
