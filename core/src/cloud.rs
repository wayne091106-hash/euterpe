//! The shared place between a person's devices: a folder in their own Google Drive that only this program can see.
//! Each device writes its own files and reads those of the others, so nobody overwrites anybody.
use crate::{db::Db, mesh::Touched, now_ms};
use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{collections::HashMap, io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, time::Duration};

/// The only thing asked for: the program's own hidden folder.
const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
const MOST: u64 = 96 << 20;
#[derive(Clone)]
pub struct Keys { pub id: String, pub secret: String }
/// What the person has to type on Google's page.
#[derive(Clone, Debug)]
pub struct Ask { pub device: String, pub code: String, pub url: String, pub until: i64, pub every: u64 }
/// The way back from the person's browser: an address on this computer that only the answer to this very question opens.
pub struct Door { l: TcpListener, back: String, state: String, proof: String, pub url: String, pub until: i64 }
/// Fetches a short permission from the system for an account. The second word is one that has stopped working.
pub type Lender = Box<dyn Fn(&str, Option<&str>) -> Result<String> + Send + Sync>;
/// A lasting permission that stays with the system: only the account is remembered here.
const LENT: &str = "lent:";
#[derive(Clone, Debug)]
struct File { id: String, name: String, hash: String }
pub struct Cloud { agent: ureq::Agent, keys: Keys, auth: String, api: String, page: String, lend: Option<Lender>, stale: Mutex<Option<String>>, /// The permission that lasts, and the short one made from it with its end.
    lasting: Mutex<Option<String>>, short: Mutex<Option<(String, i64)>>, /// Files as they were when last read or written, by number.
    seen: Mutex<HashMap<String, String>>, /// What the other devices were playing.
    far: Mutex<HashMap<String, Value>>, /// The file that says what plays here.
    mine: Mutex<Option<String>>, round: Mutex<()> }

fn pack(v: &Value) -> Result<Vec<u8>> { let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); z.write_all(v.to_string().as_bytes())?; Ok(z.finish()?) }
fn unpack(r: impl Read) -> Result<Value> { let mut s = String::new(); flate2::read::GzDecoder::new(r).take(MOST).read_to_string(&mut s)?; Ok(serde_json::from_str(&s)?) }
fn chance() -> Result<String> { let mut b = [0u8; 32]; getrandom::fill(&mut b).map_err(|_| anyhow!("chance"))?; Ok(plain64(&b)) }
fn plain64(b: &[u8]) -> String { use base64::Engine; base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b) }
fn challenge(proof: &str) -> String { use sha2::Digest; plain64(&sha2::Sha256::digest(proof.as_bytes())) }
fn escape(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn query(q: &str) -> HashMap<String, String> {
    let plain = |s: &str| { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) { (b'%', Some(x)) => { o.push(x); i += 2; } (b'+', _) => o.push(b' '), (x, _) => o.push(x) } i += 1; } String::from_utf8_lossy(&o).into_owned() };
    q.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (plain(k), plain(v))).collect()
}
/// The first line of what a browser asks for. The rest is read as well, or the answer could be lost on its way.
fn asked(s: &TcpStream) -> Option<String> { s.set_nonblocking(false).ok()?; s.set_read_timeout(Some(Duration::from_secs(5))).ok()?; let mut r = BufReader::new(s.take(32 << 10)); let mut first = String::new(); r.read_line(&mut first).ok()?; loop { let mut l = String::new(); if r.read_line(&mut l).ok()? < 3 { break; } } (!first.is_empty()).then_some(first) }
fn reply(mut s: TcpStream, code: &str, page: &str) { let _ = s.set_write_timeout(Some(Duration::from_secs(5))); let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}", page.len()); let _ = s.flush(); let _ = s.shutdown(std::net::Shutdown::Write); }
fn digest(v: &Value) -> String { use sha1::Digest; sha1::Sha1::digest(v.to_string()).iter().map(|b| format!("{b:02x}")).collect() }
/// Google explains a refusal in the body.
fn why(e: ureq::Error) -> (u16, String) { match e { ureq::Error::Status(c, r) => { let v: Value = r.into_json().unwrap_or_default(); (c, v["error"].as_str().or(v["error"]["errors"][0]["reason"].as_str()).or(v["error"]["status"].as_str()).unwrap_or("").to_string()) } _ => (0, "offline".into()) } }

impl Cloud {
    pub fn new(keys: Keys) -> Self { Self { page: "https://accounts.google.com/o/oauth2/v2/auth".into(), ..Self::at(keys, "https://oauth2.googleapis.com", "https://www.googleapis.com") } }
    /// On a system that knows the person's accounts, permission can come from there.
    pub fn lending(self, l: Lender) -> Self { Self { lend: Some(l), ..self } }
    /// What to remember about a permission the system keeps.
    pub fn lent(account: &str) -> String { format!("{LENT}{account}") }
    pub fn at(keys: Keys, auth: &str, api: &str) -> Self { Self { agent: ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout_read(Duration::from_secs(25)).timeout_write(Duration::from_secs(40)).build(), keys, auth: auth.into(), api: api.into(), page: format!("{auth}/auth"), lend: None, stale: Mutex::new(None), lasting: Mutex::new(None), short: Mutex::new(None), seen: Default::default(), far: Default::default(), mine: Mutex::new(None), round: Mutex::new(()) } }
    pub fn allow(&self, lasting: Option<String>) { *self.short.lock() = None; *self.stale.lock() = None; self.seen.lock().clear(); self.far.lock().clear(); self.mine.lock().take(); *self.lasting.lock() = lasting; }
    pub fn allowed(&self) -> bool { self.lasting.lock().is_some() }

    /// Open a way back for the browser. The person chooses the account on the page `url`.
    pub fn door(&self) -> Result<Door> {
        let l = TcpListener::bind(("127.0.0.1", 0))?; l.set_nonblocking(true)?; let back = format!("http://127.0.0.1:{}", l.local_addr()?.port()); let (state, proof) = (chance()?, chance()?);
        let q = [("client_id", self.keys.id.as_str()), ("redirect_uri", &back), ("response_type", "code"), ("scope", SCOPE), ("code_challenge", &challenge(&proof)), ("code_challenge_method", "S256"), ("state", &state), ("access_type", "offline"), ("prompt", "select_account")].map(|(k, v)| format!("{k}={}", escape(v))).join("&");
        Ok(Door { url: format!("{}?{q}", self.page), l, back, state, proof, until: now_ms() + 600_000 })
    }
    /// Wait for the browser to come back. `stop` ends the waiting, `page` is what the person reads there afterwards.
    pub fn enter(&self, d: &Door, stop: &dyn Fn() -> bool, page: &dyn Fn(bool) -> String) -> Result<Option<String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        loop {
            if stop() { return Ok(None); } if now_ms() > d.until { bail!("late"); }
            // Browsers open connections ahead of time and leave them silent. None of them may hold up the one that matters.
            while let Ok((s, _)) = d.l.accept() { let tx = tx.clone(); std::thread::spawn(move || if let Some(l) = asked(&s) { let _ = tx.send((l, s)); }); }
            let Ok((line, s)) = rx.recv_timeout(Duration::from_millis(120)) else { continue };
            let Some(q) = line.strip_prefix("GET /?").and_then(|l| l.split(' ').next()).map(query) else { reply(s, "404 Not Found", ""); continue };
            if q.get("state") != Some(&d.state) { reply(s, "400 Bad Request", ""); continue; }
            let r = match (q.get("code"), q.get("error").map(String::as_str)) { (Some(c), None) => self.redeem(d, c), (_, Some("access_denied")) => Err(anyhow!("denied")), (_, e) => Err(anyhow!("google {}", e.unwrap_or("format"))) };
            reply(s, "200 OK", &page(r.is_ok())); return r.map(Some);
        }
    }
    fn redeem(&self, d: &Door, code: &str) -> Result<String> {
        match self.agent.post(&format!("{}/token", self.auth)).send_form(&[("client_id", &self.keys.id), ("client_secret", &self.keys.secret), ("code", code), ("code_verifier", &d.proof), ("redirect_uri", &d.back), ("grant_type", "authorization_code")]) { Ok(r) => self.grant(&r.into_json()?), Err(e) => match why(e) { (0, w) => bail!("{w}"), (c, w) => bail!("google {c} {w}") } }
    }
    /// The person can sign in and still leave the box for the folder empty.
    fn grant(&self, v: &Value) -> Result<String> { if v["scope"].as_str().is_some_and(|s| !s.split(' ').any(|x| x == SCOPE)) { bail!("denied"); } let t = v["refresh_token"].as_str().ok_or_else(|| anyhow!("format"))?.to_string(); self.allow(Some(t.clone())); self.keep(v); Ok(t) }
    pub fn ask(&self) -> Result<Ask> {
        let v: Value = self.agent.post(&format!("{}/device/code", self.auth)).send_form(&[("client_id", &self.keys.id), ("scope", SCOPE)]).map_err(|e| anyhow!(match why(e) { (0, w) => w, (_, w) => format!("google {w}") }))?.into_json()?;
        let s = |k: &str| v[k].as_str().map(String::from).ok_or_else(|| anyhow!("format")); Ok(Ask { device: s("device_code")?, code: s("user_code")?, url: s("verification_url").or(s("verification_uri"))?, until: now_ms() + v["expires_in"].as_i64().unwrap_or(900) * 1000, every: v["interval"].as_u64().unwrap_or(5).clamp(1, 60) })
    }
    /// Whether the person has agreed by now: the lasting permission, or nothing yet. `slow`, `denied` and `late` come as errors.
    pub fn answer(&self, a: &Ask) -> Result<Option<String>> {
        match self.agent.post(&format!("{}/token", self.auth)).send_form(&[("client_id", &self.keys.id), ("client_secret", &self.keys.secret), ("device_code", &a.device), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")]) {
            Ok(r) => self.grant(&r.into_json()?).map(Some),
            Err(e) => match why(e).1.as_str() { "authorization_pending" | "offline" => Ok(None), "slow_down" => bail!("slow"), "access_denied" => bail!("denied"), "expired_token" => bail!("late"), w => bail!("google {w}") },
        }
    }
    fn keep(&self, v: &Value) { if let Some(t) = v["access_token"].as_str() { *self.short.lock() = Some((format!("Bearer {t}"), now_ms() + (v["expires_in"].as_i64().unwrap_or(3600) - 120) * 1000)); } }
    fn bearer(&self) -> Result<String> {
        if let Some((t, end)) = &*self.short.lock() { if now_ms() < *end { return Ok(t.clone()); } }
        let Some(l) = self.lasting.lock().clone() else { bail!("signed_out") };
        if let Some(who) = l.strip_prefix(LENT) {
            let old = self.stale.lock().take(); let r = match &self.lend { Some(f) => f(who, old.as_deref()), None => Err(anyhow!("signed_out")) };
            return match r { Ok(t) => { let t = format!("Bearer {t}"); *self.short.lock() = Some((t.clone(), now_ms() + 1_800_000)); Ok(t) } Err(e) => { if e.to_string() == "signed_out" { self.allow(None); } Err(e) } };
        }
        match self.agent.post(&format!("{}/token", self.auth)).send_form(&[("client_id", &self.keys.id), ("client_secret", &self.keys.secret), ("refresh_token", &l), ("grant_type", "refresh_token")]) {
            Ok(r) => { self.keep(&r.into_json()?); self.short.lock().as_ref().map(|x| x.0.clone()).ok_or_else(|| anyhow!("format")) }
            Err(e) => match why(e) { (_, w) if w == "invalid_grant" => { self.allow(None); bail!("signed_out") } (0, w) => bail!("{w}"), (c, w) => bail!("google {c} {w}") },
        }
    }
    /// One request with permission. A permission that ended early is renewed once.
    fn call(&self, make: impl Fn(&ureq::Agent) -> ureq::Request, body: Option<&[u8]>) -> Result<ureq::Response> {
        for n in 0..2 { let r = make(&self.agent).set("Authorization", &self.bearer()?); let r = match body { Some(b) => r.send_bytes(b), None => r.call() }; match r { Ok(r) => return Ok(r), Err(ureq::Error::Status(401, _)) if n == 0 => { let t = self.short.lock().take(); *self.stale.lock() = t.and_then(|t| t.0.strip_prefix("Bearer ").map(String::from)); } Err(e) => match why(e) { (0, w) => bail!("{w}"), (_, w) if w == "storageQuotaExceeded" => bail!("full"), (404, _) => bail!("gone"), (429, _) => bail!("busy"), (_, w) if w.contains("ateLimitExceeded") => bail!("busy"), (c, w) => bail!("google {c} {w}") } } } bail!("signed_out")
    }
    fn files(&self) -> Result<Vec<File>> {
        let (mut l, mut page) = (vec![], None::<String>);
        loop {
            let v: Value = self.call(|a| { let r = a.get(&format!("{}/drive/v3/files", self.api)).query("spaces", "appDataFolder").query("pageSize", "200").query("fields", "nextPageToken,files(id,name,appProperties)"); match &page { Some(p) => r.query("pageToken", p), None => r } }, None)?.into_json()?;
            for f in v["files"].as_array().into_iter().flatten() { if let (Some(i), Some(n)) = (f["id"].as_str(), f["name"].as_str()) { l.push(File { id: i.into(), name: n.into(), hash: f["appProperties"]["h"].as_str().unwrap_or("").into() }); } }
            page = v["nextPageToken"].as_str().map(String::from); if page.is_none() || l.len() > 4000 { return Ok(l); }
        }
    }
    fn get(&self, f: &File) -> Result<Value> { unpack(self.call(|a| a.get(&format!("{}/drive/v3/files/{}", self.api, f.id)).query("alt", "media"), None)?.into_reader().take(MOST)) }
    fn put(&self, name: &str, old: Option<&str>, hash: &str, v: &Value) -> Result<()> {
        let mut meta = json!({"name": name, "appProperties": {"h": hash}}); if old.is_none() { meta["parents"] = json!(["appDataFolder"]); }
        let cut = "euterpe-part"; let mut b = format!("--{cut}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{cut}\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes(); b.extend(pack(v)?); b.extend(format!("\r\n--{cut}--").bytes());
        let r: Value = self.call(|a| match old { Some(i) => a.request("PATCH", &format!("{}/upload/drive/v3/files/{i}", self.api)), None => a.post(&format!("{}/upload/drive/v3/files", self.api)) }.query("uploadType", "multipart").query("fields", "id").set("Content-Type", &format!("multipart/related; boundary={cut}")), Some(&b))?.into_json()?;
        if let Some(i) = r["id"].as_str() { self.seen.lock().insert(i.into(), hash.into()); } Ok(())
    }

    /// Whether this device knows something that is not in the folder yet, as far as was seen.
    pub fn behind(&self, db: &Db) -> Result<bool> { db.mesh(&[])?; let seen = self.seen.lock(); Ok(db.bundles()?.iter().any(|b| !seen.values().any(|h| *h == b.hash) && !b.body[if b.name == "lib" { "marks" } else { "plays" }].as_array().is_some_and(Vec::is_empty))) }
    /// Meet the other devices: read what is new there, take it in, and leave what is new here.
    pub fn meet(&self, db: &Db) -> Result<Touched> {
        let _one = self.round.lock(); let me = db.device()?; let files = self.files()?;
        // The folder was emptied, here or in the settings of the drive. Filling it again would undo that.
        if files.is_empty() && db.kv("shared").is_some() { bail!("wiped"); } let mut from = vec![]; let mut read = vec![]; let mut newer = false;
        { let mut far = self.far.lock(); far.retain(|k, _| files.iter().any(|f| f.id == *k)); }
        for f in &files {
            if self.seen.lock().get(&f.id).is_some_and(|h| *h == f.hash && !h.is_empty()) { continue; } let kind = f.name.split('-').next().unwrap_or("");
            // Files of this device are read as well the first time: the library here may be an older copy.
            if kind == "now" { if !f.name.ends_with(&me) { match self.get(f) { Ok(v) => { self.far.lock().insert(f.id.clone(), v); } Err(_) => continue } } read.push(f.clone()); continue; }
            if !["lib", "old", "new"].contains(&kind) { continue; }
            // One file that cannot be read must not stop the others. It is tried again the next time.
            match self.get(f) { Ok(v) => { from.push(v); read.push(f.clone()); } Err(e) if ["offline", "signed_out", "busy"].contains(&e.to_string().as_str()) => return Err(e), Err(e) => crate::log(&format!("cloud: {} {e}", f.name)) }
        }
        let t = db.mesh(&from)?; newer |= t.newer; for f in read { self.seen.lock().insert(f.id, f.hash); }
        // While a newer program writes here, this one only reads: it would not understand what it replaces.
        if !newer { for b in db.bundles()? { let name = format!("{}-{me}", b.name); if files.iter().any(|f| f.hash == b.hash && f.name.starts_with(b.name)) || (b.name != "lib" && b.body["plays"].as_array().is_some_and(Vec::is_empty)) { continue; }
            self.put(&name, files.iter().find(|f| f.name == name).map(|f| f.id.as_str()), &b.hash, &b.body)?; } }
        Ok(t)
    }
    /// Tell the others what plays here.
    pub fn tell(&self, db: &Db, now: &Value) -> Result<()> { let _one = self.round.lock();
        let name = format!("now-{}", db.device()?); let h = digest(now); let id = self.seen_now(&name)?; match self.put(&name, id.as_deref(), &h, now) { Err(e) if e.to_string() == "gone" => { self.mine.lock().take(); self.put(&name, None, &h, now) } r => r }
    }
    fn seen_now(&self, name: &str) -> Result<Option<String>> { if let Some(i) = &*self.mine.lock() { return Ok(Some(i.clone())); } let i = self.files()?.into_iter().find(|f| f.name == name).map(|f| f.id); *self.mine.lock() = i.clone(); Ok(i) }
    /// What the other devices played last, the latest first.
    pub fn others(&self) -> Vec<Value> { let mut l: Vec<Value> = self.far.lock().values().cloned().collect(); l.sort_by_key(|v| -v["at"].as_i64().unwrap_or(0)); l }
    /// Remove everything this program has put there, for all devices.
    pub fn wipe(&self) -> Result<usize> { let _one = self.round.lock(); let mut n = 0; for f in self.files()? { match self.call(|a| a.delete(&format!("{}/drive/v3/files/{}", self.api, f.id)), None) { Ok(_) => n += 1, Err(e) if e.to_string() == "gone" => {} Err(e) => return Err(e) } } self.seen.lock().clear(); self.far.lock().clear(); self.mine.lock().take(); *self.short.lock() = None; *self.lasting.lock() = None; Ok(n) }
}

/// A stand-in for Google that keeps files in memory, for tests.
#[cfg(any(test, feature = "fake"))]
pub mod fake {
    use serde_json::{json, Value}; use std::{collections::BTreeMap, io::{BufRead, BufReader, Read, Write}, net::TcpListener, sync::{Arc, Mutex}};
    #[derive(Default)]
    pub struct Desk { pub files: BTreeMap<String, (Value, Vec<u8>)>, pub calls: Vec<String>, pub agreed: bool, pub refuse: bool, /// The person says no on the page.
        pub deny: bool, /// Short permissions that have ended.
        pub worn: Vec<String>, sent: Option<(String, String)>, pub fail: u32, n: u32 }
    pub fn serve(port: u16) -> (u16, Arc<Mutex<Desk>>) {
        let l = TcpListener::bind(("127.0.0.1", port)).unwrap(); let port = l.local_addr().unwrap().port(); let desk = Arc::new(Mutex::new(Desk::default())); let d = desk.clone();
        std::thread::spawn(move || for s in l.incoming().flatten() { let d = d.clone(); std::thread::spawn(move || {
            let mut r = BufReader::new(s.try_clone().unwrap()); let mut line = String::new(); if r.read_line(&mut line).is_err() { return; } let mut w = line.split(' '); let (m, path) = (w.next().unwrap_or("").to_string(), w.next().unwrap_or("").to_string()); let (mut n, mut auth) = (0, None::<String>);
            loop { let mut h = String::new(); if r.read_line(&mut h).unwrap_or(0) < 3 { break; } let h = h.to_lowercase(); if let Some(x) = h.strip_prefix("content-length:") { n = x.trim().parse().unwrap_or(0); } if let Some(t) = h.strip_prefix("authorization: bearer ") { auth = Some(t.trim().to_string()); } }
            let mut b = vec![0; n]; let _ = r.read_exact(&mut b); let mut d = d.lock().unwrap(); let route = path.split('?').next().unwrap_or("").to_string(); d.calls.push(format!("{m} {route}")); let text = String::from_utf8_lossy(&b).to_string(); let mut to = String::new(); let auth = auth.is_some_and(|t| t.starts_with("good") && !d.worn.contains(&t));
            let (code, out): (u16, Vec<u8>) = if d.fail > 0 { d.fail -= 1; (503, b"{}".to_vec()) }
                else if route == "/agree" { d.agreed = true; d.deny = false; (200, b"ok".to_vec()) } else if route == "/deny" { d.deny = true; (200, b"ok".to_vec()) }
                else if route == "/auth" { let q = super::query(path.split_once('?').map_or("", |x| x.1)); let g = |k: &str| q.get(k).cloned().unwrap_or_default(); d.sent = Some((g("code_challenge"), g("redirect_uri"))); to = format!("Location: {}?state={}&{}\r\n", g("redirect_uri"), g("state"), if d.deny { "error=access_denied" } else { "code=C%2F1&scope=x" }); (302, vec![]) }
                else if route == "/device/code" { (200, json!({"device_code": "D", "user_code": "ABCD-EFGH", "verification_url": "https://www.google.com/device", "expires_in": 600, "interval": 1}).to_string().into()) }
                else if route == "/token" { if d.refuse { (400, br#"{"error":"invalid_grant"}"#.to_vec()) } else if text.contains("grant_type=authorization_code") && { let q = super::query(&text); let g = |k: &str| q.get(k).cloned().unwrap_or_default(); g("code") != "C/1" || d.sent.take() != Some((super::challenge(&g("code_verifier")), g("redirect_uri"))) } { (400, br#"{"error":"invalid_grant"}"#.to_vec()) } else if text.contains("device_code=") && !d.agreed { (428, br#"{"error":"authorization_pending"}"#.to_vec()) } else { (200, json!({"access_token": "good", "refresh_token": "R", "expires_in": 3600, "scope": super::SCOPE}).to_string().into()) } }
                else if !auth { (401, br#"{"error":{"status":"UNAUTHENTICATED"}}"#.to_vec()) }
                else if m == "GET" && route == "/drive/v3/files" { (200, json!({"files": d.files.iter().map(|(i, f)| { let mut v = f.0.clone(); v["id"] = json!(i); v }).collect::<Vec<_>>()}).to_string().into()) }
                else { let id = route.rsplit('/').next().unwrap_or("").to_string(); let new = m == "POST"; if !new && !d.files.contains_key(&id) { (404, b"{}".to_vec()) } else if m == "GET" { (200, d.files[&id].1.clone()) } else if m == "DELETE" { d.files.remove(&id); (204, vec![]) }
                    else { let find = |h: &[u8], x: &[u8]| h.windows(x.len()).position(|w| w == x).unwrap(); let a = find(&b, b"\r\n\r\n") + 4; let z = a + find(&b[a..], b"\r\n--"); let meta: Value = serde_json::from_slice(&b[a..z]).unwrap(); let c = z + find(&b[z..], b"\r\n\r\n") + 4; let e = b.len() - "\r\n--euterpe-part--".len();
                        d.n += 1; let id = if new { format!("f{}", d.n) } else { id }; d.files.insert(id.clone(), (json!({"name": meta["name"], "appProperties": meta["appProperties"]}), b[c..e].to_vec())); (200, json!({"id": id}).to_string().into()) } };
            let mut s = s; let _ = write!(s, "HTTP/1.1 {code} X\r\n{to}Content-Length: {}\r\nConnection: close\r\n\r\n", out.len()); let _ = s.write_all(&out); let _ = s.flush();
            // The other side ends the connection, so that nothing on the way is lost.
            let _ = s.shutdown(std::net::Shutdown::Write); let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5))); let _ = std::io::copy(&mut r, &mut std::io::sink());
        }); });
        (port, desk)
    }
}

#[cfg(test)]
mod tests {
    use super::*; use crate::model::Track;
    fn song(i: &str) -> Track { Track { id: i.into(), title: i.into(), dur: 9, ..Default::default() } }
    fn made(port: u16) -> Cloud { let u = format!("http://127.0.0.1:{port}"); Cloud::at(Keys { id: "i d".into(), secret: "s".into() }, &u, &u) }
    #[test]
    fn the_browser_comes_back() {
        let (port, desk) = fake::serve(0); let c = std::sync::Arc::new(made(port)); let web = ureq::AgentBuilder::new().redirects(3).build(); let page = |ok: bool| if ok { "in".to_string() } else { "no".to_string() };
        let visit = |url: String| { let web = web.clone(); std::thread::spawn(move || web.get(&url).call().ok().and_then(|r| r.into_string().ok())) };
        // Silence, another address and an answer to another question change nothing.
        let d = c.door().unwrap(); let quiet = TcpStream::connect(d.back.trim_start_matches("http://")).unwrap(); assert!(d.url.contains("client_id=i%20d&redirect_uri=http%3A%2F%2F127.0.0.1%3A") && d.url.contains("code_challenge_method=S256"));
        let (x, y) = (visit(format!("{}/favicon.ico", d.back)), visit(format!("{}/?state=other&code=C", d.back))); std::thread::sleep(Duration::from_millis(100)); let z = visit(d.url.clone());
        assert_eq!(c.enter(&d, &|| false, &page).unwrap().as_deref(), Some("R")); assert_eq!((x.join().unwrap(), y.join().unwrap(), z.join().unwrap().as_deref()), (None, None, Some("in"))); drop(quiet); assert!(c.allowed()); c.meet(&Db::memory().unwrap()).unwrap();
        // The person says no, gives up, or takes too long.
        c.allow(None); desk.lock().unwrap().deny = true; let d = c.door().unwrap(); let z = visit(d.url.clone()); assert_eq!(c.enter(&d, &|| false, &page).unwrap_err().to_string(), "denied"); assert_eq!(z.join().unwrap().as_deref(), Some("no")); assert!(!c.allowed());
        assert_eq!(c.enter(&c.door().unwrap(), &|| true, &page).unwrap(), None); let mut d = c.door().unwrap(); d.until = 0; assert_eq!(c.enter(&d, &|| false, &page).unwrap_err().to_string(), "late");
        // A code that somebody else asked for is worth nothing.
        desk.lock().unwrap().deny = false; let (a, b) = (c.door().unwrap(), c.door().unwrap()); let z = visit(a.url.replace(&escape(&a.back), &escape(&b.back)).replace(&a.state, &b.state)); assert!(c.enter(&b, &|| false, &page).unwrap_err().to_string().contains("invalid_grant")); z.join().unwrap();
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }
    #[test]
    fn the_system_lends_permission() {
        let (port, desk) = fake::serve(0); let old = std::sync::Arc::new(Mutex::new(vec![])); let (o, n) = (old.clone(), std::sync::atomic::AtomicU32::new(0));
        let c = made(port).lending(Box::new(move |who, stale| { o.lock().push((who.to_string(), stale.map(String::from))); match n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) { 2 => bail!("offline"), 3 => Ok("good2".into()), 4 => bail!("signed_out"), i => Ok(format!("good{i}")) } }));
        let db = Db::memory().unwrap(); db.like(&song("a"), true, 1.0, 5).unwrap(); c.allow(Some(Cloud::lent("me@x"))); c.meet(&db).unwrap(); c.meet(&db).unwrap(); assert_eq!(old.lock().len(), 1);
        // One that has ended is handed back and replaced. Without a connection the permission stays.
        desk.lock().unwrap().worn.push("good0".into()); c.meet(&db).unwrap(); assert_eq!(old.lock()[1], ("me@x".into(), Some("good0".into())));
        *c.short.lock() = None; assert_eq!(c.meet(&db).unwrap_err().to_string(), "offline"); assert!(c.allowed()); c.meet(&db).unwrap();
        *c.short.lock() = None; assert_eq!(c.meet(&db).unwrap_err().to_string(), "signed_out"); assert!(!c.allowed());
    }
    #[test]
    fn devices_meet_through_the_folder() {
        let (port, desk) = fake::serve(0); let make = || { let u = format!("http://127.0.0.1:{port}"); Cloud::at(Keys { id: "i".into(), secret: "s".into() }, &u, &u) };
        let (a, b) = (make(), make()); let (x, y) = (Db::memory().unwrap(), Db::memory().unwrap()); assert_eq!(a.meet(&x).unwrap_err().to_string(), "signed_out");
        let ask = a.ask().unwrap(); assert_eq!((ask.code.as_str(), a.answer(&ask).unwrap()), ("ABCD-EFGH", None)); desk.lock().unwrap().agreed = true; let t = a.answer(&ask).unwrap(); assert_eq!(t.as_deref(), Some("R")); b.allow(t);
        x.like(&song("a"), true, 1.0, 5).unwrap(); x.played(&song("b"), now_ms(), 1.0).unwrap(); a.meet(&x).unwrap(); let t = b.meet(&y).unwrap(); assert!(t.library && t.plays == 1 && y.is_liked("a").unwrap());
        // Both know the same: nobody writes any more, and what was read once is not read again.
        for _ in 0..3 { a.meet(&x).unwrap(); b.meet(&y).unwrap(); } let n = desk.lock().unwrap().files.len(); desk.lock().unwrap().calls.clear(); assert!(!a.meet(&x).unwrap().any()); assert!(!b.meet(&y).unwrap().any()); assert_eq!(desk.lock().unwrap().calls, ["GET /drive/v3/files", "GET /drive/v3/files"]); assert_eq!(n, 2);
        y.like(&song("a"), false, 1.0, 5).unwrap(); y.like(&song("c"), true, 1.0, 7).unwrap(); b.meet(&y).unwrap(); assert!(a.meet(&x).unwrap().library); assert!(!x.is_liked("a").unwrap() && x.is_liked("c").unwrap());
        // What plays there is known here, and only there.
        b.tell(&y, &json!({"name": "phone", "at": 5, "pos": 9})).unwrap(); b.tell(&y, &json!({"name": "phone", "at": 6, "pos": 12})).unwrap(); a.meet(&x).unwrap(); b.meet(&y).unwrap(); assert_eq!((a.others().len(), a.others()[0]["pos"].as_i64(), b.others().len()), (1, Some(12), 0));
        // A library lost on this device comes back from what it had left there itself.
        let z = Db::memory().unwrap(); z.set_kv("device", &x.device().unwrap()).unwrap(); let c = make(); c.allow(Some("R".into())); c.meet(&z).unwrap(); assert!(z.is_liked("c").unwrap() && z.plays().unwrap().len() == 1);
        // A failure in the middle changes nothing here and is made up for later.
        x.like(&song("d"), true, 1.0, 9).unwrap(); desk.lock().unwrap().fail = 1; assert!(a.meet(&x).is_err()); a.meet(&x).unwrap(); b.meet(&y).unwrap(); assert!(y.is_liked("d").unwrap());
        // A file that is damaged does not stop the rest.
        desk.lock().unwrap().files.insert("bad".into(), (json!({"name": "lib-0", "appProperties": {"h": "q"}}), b"junk".to_vec())); a.meet(&x).unwrap();
        assert!(a.wipe().unwrap() > 2); assert!(desk.lock().unwrap().files.is_empty()); assert!(x.is_liked("d").unwrap()); y.set_kv("shared", "1").unwrap(); assert_eq!(b.meet(&y).unwrap_err().to_string(), "wiped"); assert!(desk.lock().unwrap().files.is_empty()); a.allow(Some("R".into())); desk.lock().unwrap().refuse = true; *a.short.lock() = None; assert_eq!(a.meet(&x).unwrap_err().to_string(), "signed_out"); assert!(!a.allowed());
    }
}
