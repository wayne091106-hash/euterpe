//! The same library on every device of one person, and going on where another one stopped.
use crate::{account, App};
use anyhow::{bail, Result};
use euterpe_core::{cloud::{Ask, Cloud, Keys}, now_ms};
use parking_lot::{Condvar, Mutex};
use serde_json::{json, Value};
use std::{sync::Arc, time::{Duration, Instant}};

/// How the program introduces itself to Google: on a computer as a desktop program, elsewhere as a device without a browser of its own,
/// for the code. Phones with Google's services are known by their package name and signature. A build without these offers no sharing.
#[cfg(desktop)]
const KEYS: (Option<&str>, Option<&str>) = (option_env!("EUTERPE_GOOGLE_ID"), option_env!("EUTERPE_GOOGLE_SECRET"));
#[cfg(not(desktop))]
const KEYS: (Option<&str>, Option<&str>) = (option_env!("EUTERPE_GOOGLE_TV_ID"), option_env!("EUTERPE_GOOGLE_TV_SECRET"));
/// The ways of asking for permission.
#[allow(dead_code)]
enum How { /// In the browser.
    Page(String), /// In the system's own windows.
    Phone, /// By typing a code on Google's page, on any device.
    Code(Ask) }
#[derive(Default)]
struct Now { ask: Option<(u64, How)>, asked: u64, error: Option<String>, last: i64, busy: bool, /// When something last played here, and what the others were told about it.
    played: i64, told: (String, bool, i64), /// The last handing over that was followed.
    handed: i64, /// Look at the others at once.
    hurry: bool }
pub struct Share { cloud: Option<Cloud>, now: Mutex<Now>, bell: Condvar }

fn cloud() -> Option<Cloud> {
    let c = plain_cloud()?;
    #[cfg(target_os = "android")] let c = c.lending(Box::new(crate::phone::token));
    Some(c)
}
fn plain_cloud() -> Option<Cloud> {
    #[cfg(feature = "fake")]
    if let Some(u) = std::env::var("EUTERPE_CLOUD").ok().or(option_env!("EUTERPE_CLOUD").map(String::from)) { return Some(Cloud::at(Keys { id: "fake".into(), secret: "fake".into() }, &u, &u)); }
    Some(Cloud::new(Keys { id: KEYS.0.filter(|s| !s.is_empty())?.into(), secret: KEYS.1?.into() }))
}
/// What this device is called on the others.
fn name() -> String {
    #[cfg(feature = "fake")]
    if let Ok(n) = std::env::var("EUTERPE_NAME") { return n; }
    #[cfg(target_os = "android")]
    { return crate::phone::model().unwrap_or_else(|| "Android".into()); }
    #[allow(unreachable_code)]
    ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|k| std::env::var(k).ok()).filter(|s| !s.is_empty()).unwrap_or_else(|| if cfg!(target_os = "macos") { "Mac" } else if cfg!(target_os = "ios") { "iPhone" } else { "Linux" }.into())
}
impl Share { pub fn new() -> Self { Self { cloud: cloud(), now: Default::default(), bell: Condvar::new() } } }

impl App {
    fn cloud(&self) -> Result<&Cloud> { match &self.share.cloud { Some(c) => Ok(c), None => bail!("none") } }
    pub fn share_start(self: &Arc<Self>) {
        let Some(c) = &self.share.cloud else { return }; account::own_device(&self.db, &self.dir);
        { let mut n = self.share.now.lock(); n.played = self.db.kv("played_at").and_then(|s| s.parse().ok()).unwrap_or(0); n.last = self.db.kv("shared").and_then(|s| s.parse().ok()).unwrap_or(0); n.handed = self.db.kv("handed").and_then(|s| s.parse().ok()).unwrap_or(0); n.hurry = true; } c.allow(account::cloud(&self.dir));
        let me = self.clone(); let _ = std::thread::Builder::new().name("share".into()).stack_size(1 << 20).spawn(move || me.share_run());
    }
    fn share_run(self: Arc<Self>) {
        let c = self.share.cloud.as_ref().unwrap(); let (mut poll, mut quiet, mut fails) = (Instant::now(), Instant::now(), 0u32);
        loop {
            let hurry = { let mut n = self.share.now.lock(); if !n.hurry { if c.allowed() { self.share.bell.wait_for(&mut n, Duration::from_secs(if crate::away() && !self.player.is_playing() { 30 } else { 2 })); } else { self.share.bell.wait(&mut n); } } std::mem::take(&mut n.hurry) };
            if !c.allowed() { continue; } let on = self.player.is_playing(); if on { self.share.now.lock().played = now_ms(); } if hurry { fails = 0; }
            // Asleep in a pocket: nothing here changes, and what changes elsewhere can wait until somebody looks.
            if crate::away() && !on && !hurry { continue; }
            if !hurry && fails > 0 && poll > Instant::now() { continue; }
            // Changes come in groups. They leave together once it has been quiet for a moment.
            if self.db.stirred() { if quiet.elapsed() > Duration::from_secs(20) { quiet = Instant::now(); } } let due = self.db.stirred() && quiet.elapsed() > Duration::from_secs(4);
            let r = if hurry || poll <= Instant::now() || (due && c.behind(&self.db).unwrap_or(true)) { self.share_meet() } else { Ok(()) }.and_then(|_| self.share_tell(false, false));
            match r {
                Ok(()) => { fails = 0; if poll <= Instant::now() || hurry { poll = Instant::now() + Duration::from_secs(match (crate::away(), self.player.watched() || on) { (true, _) => 30, (_, true) => 8, _ => 300 }); } }
                Err(e) => { fails += 1; poll = Instant::now() + Duration::from_secs((15u64 << fails.min(6)).min(600)); let e = e.to_string(); if e == "signed_out" { account::keep_cloud(&self.dir, None); } else if e == "wiped" { self.share_stop(); } else if e != "offline" { euterpe_core::log(&format!("share: {e}")); } self.share.now.lock().error = Some(e.split(' ').next().unwrap_or("google").into()); self.share_say(); }
            }
        }
    }
    fn share_meet(self: &Arc<Self>) -> Result<()> {
        let c = self.cloud()?; self.share.now.lock().busy = true; let r = c.meet(&self.db); let was = { let mut n = self.share.now.lock(); n.busy = false; n.error.take() }; let t = r?;
        let at = now_ms(); { let mut n = self.share.now.lock(); n.last = at; if t.newer { n.error = Some("newer".into()); } } let _ = self.db.set_kv("shared", &at.to_string());
        if !t.settings.is_empty() { { let mut s = self.player.settings.lock(); if let Ok(mut v) = serde_json::to_value(&*s) { for (k, x) in &t.settings { v[k] = x.clone(); } if let Ok(n) = serde_json::from_value(v) { *s = n; } } } self.player.save_settings(); if t.settings.iter().any(|(k, _)| k == "weave") { self.player.reweave(); } (self.emit)("settings", Value::Null); }
        if t.aside { (self.emit)("aside", json!(self.player.aside().iter().map(crate::player::view).collect::<Vec<_>>())); }
        if t.library || t.plays > 0 { euterpe_core::titles::meet(self.db.singers().unwrap_or_default()); (self.emit)("library", json!({})); self.grow(); }
        // Somebody went on listening on another device: this one falls silent.
        // The moment is the other device's; it is only compared with moments of the same kind, because two clocks never agree.
        let me = self.db.device()?; let handed = self.share.now.lock().handed; let new = c.others().into_iter().filter(|v| v["took"]["from"] == me.as_str()).max_by_key(|v| v["took"]["at"].as_i64()).filter(|v| v["took"]["at"].as_i64().is_some_and(|a| a > handed));
        if let Some(v) = new { let a = v["took"]["at"].as_i64().unwrap_or(0); self.share.now.lock().handed = a; let _ = self.db.set_kv("handed", &a.to_string()); if at - a < 600_000 && self.player.is_playing() { self.player.pause(); (self.emit)("handed", json!({"name": v["name"]})); } }
        let _ = was; self.share_say(); Ok(())
    }
    /// Nothing leaves this device any more. What it knows stays.
    fn share_stop(&self) { if let Some(c) = &self.share.cloud { c.allow(None); } account::keep_cloud(&self.dir, None); { let mut n = self.share.now.lock(); *n = Now { played: n.played, handed: n.handed, asked: n.asked, ..Default::default() }; } let _ = self.db.drop_kv("shared"); }
    /// Tell the others what plays here: when it changes, and once a minute while it goes on.
    fn share_tell(self: &Arc<Self>, now: bool, last: bool) -> Result<()> {
        let c = self.cloud()?; let on = self.player.is_playing(); let id = self.player.current().map(|t| t.id).unwrap_or_default(); let at = now_ms();
        let played = { let n = self.share.now.lock(); if id.is_empty() || n.played == 0 || (n.told.0 == id && n.told.1 == on && !(on && (now || at - n.told.2 > 60_000))) || (!on && n.told.2 == 0) { return Ok(()); } n.played };
        let Some(mut v) = self.player.share() else { return Ok(()) }; let took = self.db.kv("took").and_then(|s| serde_json::from_str::<Value>(&s).ok()); v["name"] = json!(name()); v["device"] = json!(self.db.device()?); v["at"] = json!(played); v["sent"] = json!(at); v["playing"] = json!(on && !last); if let Some(t) = took { v["took"] = t; }
        c.tell(&self.db, &v)?; self.share.now.lock().told = (id, on, at); let _ = self.db.set_kv("played_at", &played.to_string()); Ok(())
    }
    /// The program ends or goes out of sight: leave word, but do not make anybody wait for it.
    pub fn share_part(self: &Arc<Self>, last: bool) {
        if !self.share.cloud.as_ref().is_some_and(|c| c.allowed()) { return; } let (tx, rx) = std::sync::mpsc::channel(); let me = self.clone(); std::thread::spawn(move || { let _ = me.share_tell(true, last); let _ = tx.send(()); }); let _ = rx.recv_timeout(Duration::from_millis(1500));
    }
    pub fn share_ring(&self) { self.share.now.lock().hurry = true; self.share.bell.notify_all(); }
    /// What another device played after this one last did, if it is worth going on with.
    fn beyond(&self) -> Option<Value> {
        let c = self.share.cloud.as_ref()?; if self.player.is_playing() { return None; } let played = self.share.now.lock().played; let no: (String, i64) = self.db.kv("beyond").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let v = c.others().into_iter().find(|v| v["list"].as_array().is_some_and(|l| !l.is_empty()))?; let at = v["at"].as_i64()?; if at <= played || now_ms() - at > 3 * 86_400_000 || (v["device"] == no.0.as_str() && at - no.1 < 30 * 60_000) { return None; } Some(v)
    }
    fn share_state(&self) -> Value {
        let Some(c) = &self.share.cloud else { return json!({"ready": false}) }; let me = self.db.device().unwrap_or_default(); let beyond = self.beyond().map(|v| { let t: Option<euterpe_core::model::Track> = serde_json::from_value(v["list"][0]["track"].clone()).ok(); json!({"name": v["name"], "at": v["at"], "playing": v["playing"], "pos": reach(&v), "track": t.as_ref().map(crate::player::view)}) });
        let others: Vec<Value> = c.others().iter().filter(|v| v["device"] != me.as_str()).map(|v| json!({"name": v["name"], "at": v["at"]})).collect(); let n = self.share.now.lock();
        json!({"ready": true, "on": c.allowed(), "last": n.last, "busy": n.busy, "error": n.error, "ask": n.ask.as_ref().map(|a| match &a.1 { How::Page(u) => json!({"how": "page", "test": cfg!(feature = "fake").then_some(u)}), How::Phone => json!({"how": "phone"}), How::Code(a) => json!({"how": "code", "code": a.code, "url": a.url, "until": a.until}) }), "beyond": beyond, "others": others})
    }
    fn share_say(&self) { (self.emit)("cloud", self.share_state()); }
    fn share_wait(&self, how: How) -> u64 { let id = { let mut n = self.share.now.lock(); n.asked += 1; n.ask = Some((n.asked, how)); n.error = None; n.asked }; self.share_say(); id }
    fn waiting(&self, id: u64) -> bool { self.share.now.lock().ask.as_ref().is_some_and(|x| x.0 == id) }
    /// The question is answered, one way or the other. An answer to an older question no longer counts.
    fn share_end(self: &Arc<Self>, id: u64, r: Result<Option<String>>) {
        { let mut n = self.share.now.lock(); if n.ask.as_ref().is_none_or(|x| x.0 != id) { if matches!(r, Ok(Some(_))) { drop(n); if let Some(c) = &self.share.cloud { c.allow(account::cloud(&self.dir)); } } return; } n.ask = None;
          if let Err(e) = &r { let e = e.to_string(); euterpe_core::log(&format!("share: {e}")); n.error = Some(e.split(' ').next().unwrap_or("google").into()); } }
        if let Ok(Some(t)) = r { let _ = self.db.drop_kv("shared"); account::keep_cloud(&self.dir, Some(&t)); self.share_say(); self.share_ring(); } else { self.share_say(); }
    }
    /// A computer asks in the person's own browser, where they are signed in already. A phone asks the system. A code to type is for phones without Google's services.
    fn share_ask(self: &Arc<Self>, _lang: &str) -> Result<()> {
        #[cfg(desktop)] return self.share_page(_lang);
        #[cfg(target_os = "android")] if crate::phone::google() { self.share_wait(How::Phone); return if crate::phone::choose().is_some() { Ok(()) } else { self.share_code() }; }
        #[allow(unreachable_code)] self.share_code()
    }
    #[cfg(desktop)]
    fn share_page(self: &Arc<Self>, lang: &str) -> Result<()> {
        let d = self.cloud()?.door()?; let url = d.url.clone(); let id = self.share_wait(How::Page(url.clone())); let me = self.clone(); let lang = lang.to_string();
        std::thread::spawn(move || { let Some(c) = &me.share.cloud else { return }; let r = c.enter(&d, &|| !me.waiting(id), &|ok| farewell(&lang, ok)); let ok = matches!(r, Ok(Some(_))); me.share_end(id, r); if ok { account::front(); } });
        turn_to(&url)
    }
    fn share_code(self: &Arc<Self>) -> Result<()> {
        let a = self.cloud()?.ask()?; let id = self.share_wait(How::Code(a.clone())); let me = self.clone();
        std::thread::spawn(move || { let mut every = a.every;
            loop {
                std::thread::sleep(Duration::from_secs(every)); if !me.waiting(id) { return; } if now_ms() > a.until { return me.share_end(id, Err(anyhow::anyhow!("late"))); }
                match me.cloud().and_then(|c| c.answer(&a)) { Ok(None) => {} Err(e) if e.to_string() == "slow" => every += 5, r => return me.share_end(id, r) }
            } }); Ok(())
    }
    /// For tests: ask the system for an account it does not have and leave word of the answer.
    #[cfg(all(target_os = "android", feature = "fake"))]
    fn share_try(&self) { let r = match crate::phone::token("nobody@example.com", Some("old")) { Ok(_) => "token".into(), Err(e) => e.to_string() }; let _ = self.agent.get(&format!("{}/said/{r}", option_env!("EUTERPE_CLOUD").unwrap_or(""))).call(); }
    /// What came of the system's own windows.
    #[cfg(target_os = "android")]
    pub fn share_chosen(self: &Arc<Self>, who: &str, error: &str) {
        let Some(id) = self.share.now.lock().ask.as_ref().filter(|x| matches!(x.1, How::Phone)).map(|x| x.0) else { return };
        match error { "" => { let t = Cloud::lent(who); if let Some(c) = &self.share.cloud { c.allow(Some(t.clone())); } self.share_end(id, Ok(Some(t))) } "cancel" => { #[cfg(feature = "fake")] self.share_try(); self.share_end(id, Ok(None)) }
            // The services are there and do not help, for instance on a copy signed by somebody else. The code still works.
            "none" => if let Err(e) = self.share_code() { self.share_end(id, Err(e)) }, e => self.share_end(id, Err(anyhow::anyhow!("{e}"))) }
    }
    pub fn share_call(self: &Arc<Self>, what: &str, a: &Value) -> Result<Value> {
        match what {
            "on" => self.share_ask(a["lang"].as_str().unwrap_or(""))?,
            // The page was closed or did not come up.
            "again" => { let u = match &self.share.now.lock().ask { Some((_, How::Page(u))) => Some(u.clone()), _ => None }; match u { Some(u) => turn_to(&u)?, None => self.share_ask(a["lang"].as_str().unwrap_or(""))? } } "cancel" => { self.share.now.lock().ask = None; } "now" => self.share_ring(),
            // Only this device stops. Taking the permission back at Google would sign out all of them.
            "off" => { let c = self.cloud()?; if a["wipe"].as_bool() == Some(true) { c.wipe()?; } self.share_stop(); }
            "pass" => if let Some(v) = self.beyond() { self.db.set_kv("beyond", &json!([v["device"], v["at"]]).to_string())?; },
            "take" => { let Some(v) = self.beyond() else { bail!("gone") }; self.db.set_kv("took", &json!({"from": v["device"], "at": now_ms()}).to_string())?; let p = reach(&v); if !self.player.take_over(&v, p) { bail!("gone"); } self.share.now.lock().played = now_ms(); self.share_ring(); }
            _ => {}
        }
        let v = self.share_state(); if what != "state" { (self.emit)("cloud", v.clone()); } Ok(v)
    }
}
/// Open Google's page. A test answers it itself.
fn turn_to(url: &str) -> Result<()> { #[cfg(feature = "fake")] if url.starts_with("http://127.0.0.1") { return Ok(()); } crate::show(url).map_err(|_| anyhow::anyhow!("browser")) }
/// What the browser says once it is done.
fn farewell(lang: &str, ok: bool) -> String {
    let (h, p) = match (lang, ok) { ("zh-TW", true) => ("登入好了", "這一頁可以關掉，回 Euterpe 繼續聽歌"), ("zh-TW", _) => ("還沒登入", "回 Euterpe 再試一次"), ("zh-CN", true) => ("登录好了", "这一页可以关掉，回 Euterpe 继续听歌"), ("zh-CN", _) => ("还没登录", "回 Euterpe 再试一次"), ("ja", true) => ("ログインしました", "このページを閉じて Euterpe に戻ってください"), ("ja", _) => ("ログインできませんでした", "Euterpe に戻って、もう一度お試しください"), (_, true) => ("You’re signed in", "Close this page and go back to Euterpe"), _ => ("Not signed in", "Go back to Euterpe and try again") };
    let lang = if ["zh-TW", "zh-CN", "ja"].contains(&lang) { lang } else { "en" };
    format!("<!doctype html><html lang=\"{lang}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Euterpe</title><style>html{{color-scheme:dark;background:linear-gradient(#1c1f2b,#0f1118) fixed;color:#f1f1f6;font:16px/1.6 system-ui,sans-serif}}body{{margin:0;min-height:100vh;display:grid;place-content:center;padding:0 24px;box-sizing:border-box}}h1{{font-weight:250;font-size:clamp(40px,7vw,64px);line-height:1.2;margin:0 0 12px}}p{{margin:0;color:#b9bccb}}</style><h1>{h}</h1><p>{p}</p><script>history.replaceState(null,'','/')</script></html>")
}
/// Where the other device is by now.
fn reach(v: &Value) -> u64 {
    // A song that had just begun there may not have known its length yet.
    let whole = v["list"][0]["track"]["dur"].as_u64().unwrap_or(0) * 1000; let (pos, dur, sent) = (v["pos"].as_u64().unwrap_or(0), v["dur"].as_u64().filter(|d| *d > 0).unwrap_or(whole), v["sent"].as_i64().unwrap_or(0)); let gone = now_ms() - sent;
    if v["playing"].as_bool() == Some(true) && (0..100_000).contains(&gone) { (pos + (gone as f64 * v["speed"].as_f64().unwrap_or(1.0)) as u64).min(dur.saturating_sub(4000).max(pos)) } else { pos }
}
