//! Android: the system's media controls and the service that keeps the music alive in the background.
//! The other half is `Playback.kt`.
use crate::{cover, App};
use jni::{objects::{GlobalRef, JClass, JString, JValue}, sys::{jboolean, jlong}, JNIEnv, JavaVM};
use serde_json::{json, Value};
use std::{sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc::Receiver, Arc, OnceLock}, time::{Duration, Instant}};
use tauri::{AppHandle, Manager};

static JAVA: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
/// The window is out of sight: nothing has to be drawn, and the official player must not go on.
pub static AWAY: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "system" fn Java_app_euterpe_player_Native_ready(env: JNIEnv, class: JClass) {
    if let (Ok(vm), Ok(c)) = (env.get_java_vm(), env.new_global_ref(class)) { let _ = JAVA.set((vm, c)); }
}

#[no_mangle]
pub extern "system" fn Java_app_euterpe_player_Native_act(mut env: JNIEnv, _: JClass, what: JString, at: jlong) {
    let Ok(what) = env.get_string(&what).map(String::from) else { return };
    match what.as_str() { "away" => AWAY.store(true, Relaxed), "back" => AWAY.store(false, Relaxed), _ => {} }
    let Some(h) = APP.get().cloned() else { return };
    std::thread::spawn(move || {
        let Some(a) = h.try_state::<Arc<App>>().map(|a| a.inner().clone()) else { return }; let p = &a.player;
        match what.as_str() {
            "play" => if !p.is_playing() { p.toggle() }, "pause" => p.pause(), "next" => p.skip(1), "prev" => p.skip(-1), "seek" => p.seek(at.max(0) as u64),
            "like" => if let Some(t) = p.current() { let on = !a.db.is_liked(&t.id).unwrap_or(false); let _ = a.call("like", json!({"track": t, "on": on})); },
            "away" => { p.parted(); p.persist(); a.share_part(false); }
            "back" => { (a.emit)("state", p.state()); a.share_ring(); }
            "sounds" => a.sounds_allowed(at == 1),
            _ => {}
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_app_euterpe_player_Native_chosen(mut env: JNIEnv, _: JClass, who: JString, error: JString) {
    let (Ok(who), Ok(error)) = (env.get_string(&who).map(String::from), env.get_string(&error).map(String::from)) else { return }; let Some(h) = APP.get().cloned() else { return };
    std::thread::spawn(move || if let Some(a) = h.try_state::<Arc<App>>().map(|a| a.inner().clone()) { a.share_chosen(&who, &error); });
}

/// The window was swiped away. Only the player here can go on without one, and only if the person wants that.
#[no_mangle]
pub extern "system" fn Java_app_euterpe_player_Native_stays(_: JNIEnv, _: JClass) -> jboolean {
    APP.get().and_then(|h| h.try_state::<Arc<App>>().map(|a| { let p = &a.player; let on = p.settings.lock().tray; on && p.is_playing() && !p.framed_now() })).unwrap_or(false) as jboolean
}
#[no_mangle]
pub extern "system" fn Java_app_euterpe_player_Native_handed(mut env: JNIEnv, _: JClass, path: JString) {
    let Ok(path) = env.get_string(&path).map(String::from) else { return };
    // The file may be what started the app: the library is still being opened then.
    std::thread::spawn(move || for _ in 0..80 { if let Some(a) = APP.get().and_then(|h| h.try_state::<Arc<App>>().map(|a| a.inner().clone())) { return a.take_in(vec![path.into()]); } std::thread::sleep(Duration::from_millis(150)); });
}
#[no_mangle]
pub extern "system" fn Java_app_euterpe_player_Native_renewed(mut env: JNIEnv, _: JClass, error: JString) {
    let Ok(error) = env.get_string(&error).map(String::from) else { return }; if let Some(a) = APP.get().and_then(|h| h.try_state::<Arc<App>>().map(|a| a.inner().clone())) { std::thread::spawn(move || crate::renew::answered(&a, &error)); }
}
/// The folders the system knows music in, or that it may not say.
pub fn sounds() -> Value {
    let go = || -> Option<String> { let (vm, class) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?; let class: &JClass = class.as_obj().into();
        let r = env.with_local_frame(4, |env| -> jni::errors::Result<String> { let o = env.call_static_method(class, "sounds", "()Ljava/lang/String;", &[])?.l()?; let s = env.get_string(&JString::from(o))?.into(); Ok(s) }); if r.is_err() { let _ = env.exception_clear(); } r.ok() };
    go().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
/// Hand a package of this app to the system.
pub fn install(path: &str) -> Option<()> {
    let (vm, class) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?;
    let r = env.with_local_frame(4, |env| -> jni::errors::Result<()> { let a = env.new_string(path)?; let class: &JClass = class.as_obj().into(); env.call_static_method(class, "install", "(Ljava/lang/String;)V", &[JValue::Object(&a)])?; Ok(()) });
    if r.is_err() { let _ = env.exception_clear(); } r.ok()
}

/// Whether Google's services work on this phone.
pub fn google() -> bool {
    let Some((vm, class)) = JAVA.get() else { return false }; let Ok(mut env) = vm.attach_current_thread() else { return false }; let class: &JClass = class.as_obj().into();
    let r = env.call_static_method(class, "google", "()Z", &[]).and_then(|v| v.z()); if r.is_err() { let _ = env.exception_clear(); } r.unwrap_or(false)
}
/// Let the person choose one of the accounts on this phone. The answer comes through `chosen`.
pub fn choose() -> Option<()> {
    let (vm, class) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?; let class: &JClass = class.as_obj().into();
    let r = env.call_static_method(class, "choose", "()Z", &[]).and_then(|v| v.z()); if r.is_err() { let _ = env.exception_clear(); } r.ok().filter(|x| *x).map(|_| ())
}
/// A short permission from the system, without asking the person. Not to be called on the main thread.
pub fn token(who: &str, old: Option<&str>) -> anyhow::Result<String> {
    let go = || -> Option<String> {
        let (vm, class) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?; let class: &JClass = class.as_obj().into();
        let r = env.with_local_frame(6, |env| -> jni::errors::Result<String> { let (a, b) = (env.new_string(who)?, env.new_string(old.unwrap_or(""))?); let o = env.call_static_method(class, "token", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&a), JValue::Object(&b)])?.l()?; let s = env.get_string(&JString::from(o))?.into(); Ok(s) });
        if r.is_err() { let _ = env.exception_clear(); } r.ok()
    };
    match go() { Some(t) if !t.is_empty() => match t.strip_prefix('!') { Some(e) => anyhow::bail!("{e}"), None => Ok(t) }, _ => anyhow::bail!("google") }
}

#[derive(PartialEq, Clone, Default)]
struct Shown { id: String, title: String, by: String, album: String, dur: i64, mode: i32, liked: bool, speed: f32 }

/// Hand every change to the system. Positions run on by themselves there, so only jumps are told.
pub fn follow(h: &AppHandle, rx: Receiver<Value>) {
    let _ = APP.set(h.clone()); let h = h.clone();
    let _ = std::thread::Builder::new().name("phone".into()).spawn(move || {
        let (mut last, mut said, mut art) = (Shown::default(), (0i64, Instant::now()), String::new());
        loop {
            // A song that is still on its way has no message of its own for the moment it begins to sound.
            let mut v = if last.mode == 2 && last.speed == 0.0 { match rx.recv_timeout(Duration::from_millis(700)) { Ok(v) => v, Err(std::sync::mpsc::RecvTimeoutError::Timeout) => match h.try_state::<Arc<App>>() { Some(a) => a.player.state(), None => continue }, Err(_) => return } } else { match rx.recv() { Ok(v) => v, Err(_) => return } };
            while let Ok(x) = rx.try_recv() { v = x; }
            let t = &v["track"]; let s = |k: &str| t[k].as_str().unwrap_or("").to_string(); let on = v["time"]["playing"].as_bool() == Some(true);
            let dur = v["time"]["dur"].as_i64().filter(|d| *d > 0).unwrap_or(t["dur"].as_i64().unwrap_or(0) * 1000);
            let now = Shown { id: s("id"), title: s("name"), by: s("by"), album: s("album"), dur, liked: v["liked"].as_bool() == Some(true), speed: if on && v["time"]["waiting"].as_bool() == Some(true) { 0.0 } else { v["speed"].as_f64().unwrap_or(1.0) as f32 },
                mode: if t.is_null() { 0 } else if v["embed"].as_bool() == Some(true) { 3 } else if on { 2 } else { 1 } };
            let pos = v["time"]["pos"].as_i64().unwrap_or(0); let due = said.0 + if last.mode == 2 { (said.1.elapsed().as_millis() as f32 * last.speed) as i64 } else { 0 };
            if now == last && (pos - due).abs() < 1200 { continue; }
            if tell(&now, pos).is_none() { std::thread::sleep(Duration::from_millis(200)); continue; }
            said = (pos, Instant::now()); let id = now.id.clone(); last = now;
            if id != art && !id.is_empty() { art = id.clone(); let (url, h) = (s("cover"), h.clone()); if !url.is_empty() { std::thread::spawn(move || {
                let a = h.state::<Arc<App>>().inner().clone();
                // Right after the system wakes the app the network may still be closed to it.
                for wait in [0, 1, 3, 8] { std::thread::sleep(Duration::from_secs(wait)); if a.player.current().is_none_or(|t| t.id != id) { return; } if let Some(b) = cover(&a, &format!("/544/{url}")) { let _ = picture(&id, &b); return; } }
            }); } }
        }
    });
}

fn tell(s: &Shown, pos: i64) -> Option<()> {
    let (vm, class) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?;
    let r = env.with_local_frame(8, |env| -> jni::errors::Result<()> {
        let (a, b, c, d) = (env.new_string(&s.id)?, env.new_string(&s.title)?, env.new_string(&s.by)?, env.new_string(&s.album)?);
        let class: &JClass = class.as_obj().into();
        env.call_static_method(class, "show", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;JJFIZ)V", &[JValue::Object(&a), JValue::Object(&b), JValue::Object(&c), JValue::Object(&d), JValue::Long(s.dur), JValue::Long(pos), JValue::Float(s.speed), JValue::Int(s.mode), JValue::Bool(s.liked as u8)])?; Ok(())
    });
    if r.is_err() { let _ = env.exception_clear(); } r.ok()
}

/// Hand an address to whatever opens it on this device.
pub fn browse(url: &str) -> Option<()> {
    let (vm, class) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?;
    let r = env.with_local_frame(4, |env| -> jni::errors::Result<()> { let a = env.new_string(url)?; let class: &JClass = class.as_obj().into(); env.call_static_method(class, "open", "(Ljava/lang/String;)V", &[JValue::Object(&a)])?; Ok(()) });
    if r.is_err() { let _ = env.exception_clear(); } r.ok()
}

/// What the maker calls this device.
pub fn model() -> Option<String> {
    let (vm, _) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?;
    let r = env.with_local_frame(4, |env| -> jni::errors::Result<String> { let o = env.get_static_field("android/os/Build", "MODEL", "Ljava/lang/String;")?.l()?; let s = env.get_string(&JString::from(o))?.into(); Ok(s) });
    if r.is_err() { let _ = env.exception_clear(); } r.ok().filter(|s| !s.is_empty())
}

fn picture(id: &str, bytes: &[u8]) -> Option<()> {
    let (vm, class) = JAVA.get()?; let mut env = vm.attach_current_thread().ok()?;
    let r = env.with_local_frame(4, |env| -> jni::errors::Result<()> {
        let (a, b) = (env.new_string(id)?, env.byte_array_from_slice(bytes)?); let class: &JClass = class.as_obj().into();
        env.call_static_method(class, "art", "(Ljava/lang/String;[B)V", &[JValue::Object(&a), JValue::Object(&b)])?; Ok(())
    });
    if r.is_err() { let _ = env.exception_clear(); } r.ok()
}
