//! Catalogue client. Everything here works without an account; cookies, when the
//! person has signed in, are attached to library requests only, never to audio.
use crate::model::*;
use anyhow::{anyhow, bail, Result};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::{collections::HashMap, time::{Duration, Instant}};

const MUSIC: &str = "https://music.youtube.com";
const PLAYER: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
pub(crate) const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const VISION_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const PRODUCER_UA: &str = "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
const VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const IOS_UA: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_2_1 like Mac OS X;)";
const VR_OLD_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1) gzip";
/// Between two requests for an audio address: a person skipping quickly should not look like a crowd.
const PLAYER_GAP: Duration = Duration::from_millis(550);
/// An address is kept until shortly before it expires, and never longer than six hours.
const URL_KEEP_BACK_MS: i64 = 10 * 60_000;

/// Clients that hand out audio without a PO token or a signature to solve, in the order they are tried.
/// The old Android VR last: on 2027-01-01 it answered a bot check to most songs, but it costs nothing until everything above fails.
struct Player { name: &'static str, version: &'static str, num: &'static str, ua: &'static str,
    make: &'static str, model: &'static str, os: &'static str, os_version: &'static str, sdk: Option<u32> }
const PLAYERS: [Player; 5] = [
    Player { name: "VISIONOS", version: "1.02", num: "101", ua: VISION_UA, make: "Apple", model: "RealityDevice17,1", os: "visionOS", os_version: "26.5.23O471", sdk: None },
    Player { name: "IOS_PRODUCER", version: "0.147.945", num: "92", ua: PRODUCER_UA, make: "Apple", model: "iPhone16,2", os: "iPhone", os_version: "18.3.2.22D82", sdk: None },
    Player { name: "ANDROID_VR", version: "1.65.10", num: "28", ua: VR_UA, make: "Oculus", model: "Quest 3", os: "Android", os_version: "12L", sdk: Some(32) },
    Player { name: "IOS", version: "20.10.4", num: "5", ua: IOS_UA, make: "Apple", model: "iPhone16,2", os: "iPhone", os_version: "18.2.1.22D72", sdk: None },
    Player { name: "ANDROID_VR", version: "1.61.48", num: "28", ua: VR_OLD_UA, make: "Oculus", model: "Quest 3", os: "Android", os_version: "12", sdk: Some(32) },
];
#[derive(Clone, Copy, Debug, PartialEq)]
enum Why { Offline, Refused, BotCheck, NeedsToken, Unplayable }
impl Why {
    fn tag(self) -> &'static str { match self { Why::Offline => "offline", Why::Refused => "refused", Why::BotCheck => "bot check", Why::NeedsToken => "needs token", Why::Unplayable => "unplayable" } }
    /// How long this client is left alone after such an answer. A plain "no such song" does not rest it.
    fn rest(self) -> Option<Duration> { match self { Why::NeedsToken => Some(Duration::from_secs(8 * 3600)), Why::BotCheck => Some(Duration::from_secs(10 * 60)), Why::Refused => Some(Duration::from_secs(2 * 60)), Why::Offline | Why::Unplayable => None } }
}

pub const F_SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";
pub const F_VIDEOS: &str = "EgWKAQIQAWoKEAkQChAFEAMQBA==";
pub const F_ALBUMS: &str = "EgWKAQIYAWoKEAkQChAFEAMQBA==";
pub const F_ARTISTS: &str = "EgWKAQIgAWoKEAkQChAFEAMQBA==";
pub const F_PLAYLISTS: &str = "EgWKAQIoAWoKEAkQChAFEAMQBA==";

/// Which copy of a song to save for listening without a connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// The highest bitrate on offer, WebM/Opus when it is near the best.
    #[default]
    High,
    /// The best AAC in MP4, for players that do not take Opus.
    Aac,
    /// The smallest stream on offer (about 50 kbps), to fit more songs on the device.
    Small,
}

#[derive(Clone, Debug)]
pub struct Audio {
    pub url: String,
    pub len: u64,
    pub mime: String,
    pub bitrate: u32,
    pub dur_ms: u64,
    pub loudness_db: f32,
}

pub struct Client {
    agent: ureq::Agent,
    locale: RwLock<(String, String)>,
    visitor: RwLock<Option<(String, Instant)>>,
    cookie: RwLock<Option<String>>,
    pace: Mutex<Pace>,
    /// Issued audio addresses, until ten minutes before their own end: `(audio, good until, which client)`.
    urls: RwLock<HashMap<String, (Audio, Instant, usize)>>,
    /// Clients left alone for a while after a refusal, a bot check, or an answer that can no longer be played directly.
    health: Mutex<HashMap<usize, Instant>>,
    /// On a fresh try after an address stopped working, which client to ask first.
    prefer: Mutex<HashMap<String, usize>>,
    /// A little space between requests for audio addresses.
    next_player: Mutex<Instant>,
}
/// Keeps bulk work gentle and backs off when the service asks for a pause. Each kind of request rests by itself: a limit on searching does not stop the music.
struct Pace { next: Instant, rests: HashMap<String, (Instant, u32)>, /// Between two requests somebody is waiting for.
    brisk: Duration }
const GAP: Duration = Duration::from_millis(650);
const BRISK: Duration = Duration::from_millis(230);

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().max_idle_connections(6)
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(15))
        .max_idle_connections_per_host(8)
        .build()
}

impl Default for Client { fn default() -> Self { Self::new("zh-TW", "TW") } }

impl Client {
    pub fn new(hl: &str, gl: &str) -> Self {
        Self {
            agent: agent(),
            locale: RwLock::new((hl.into(), gl.into())),
            visitor: RwLock::new(None),
            cookie: RwLock::new(None),
            pace: Mutex::new(Pace { next: Instant::now(), rests: HashMap::new(), brisk: BRISK }),
            urls: RwLock::new(HashMap::new()),
            health: Mutex::new(HashMap::new()),
            prefer: Mutex::new(HashMap::new()),
            next_player: Mutex::new(Instant::now()),
        }
    }
    pub fn language(&self) -> String { self.locale.read().0.clone() }
    pub fn set_language(&self, hl: &str) { self.locale.write().0 = hl.into(); }
    pub fn set_cookie(&self, c: Option<String>) { *self.cookie.write() = c; }
    pub fn signed_in(&self) -> bool { self.cookie.read().is_some() }

    /// Seconds until requests are welcome again, if the service asked for a pause.
    pub fn resting(&self) -> Option<u64> { let n = Instant::now(); self.pace.lock().rests.values().filter_map(|r| r.0.checked_duration_since(n)).max().map(|d| d.as_secs() + 1) }
    pub fn rests(&self, kind: &str) -> Option<u64> { self.pace.lock().rests.get(kind).and_then(|r| r.0.checked_duration_since(Instant::now())).map(|d| d.as_secs() + 1) }
    /// Wait for a turn before a bulk request. Everything done in a loop goes through here.
    pub fn turn(&self) { self.take_turn(None) }
    /// The same for work a person is watching. It goes faster, and slows down for good once the service has objected.
    pub fn turn_soon(&self, kind: &str) { self.take_turn(Some(kind)) }
    fn take_turn(&self, soon: Option<&str>) {
        let at = { let mut p = self.pace.lock(); let now = Instant::now(); let rest = match soon { Some(k) => p.rests.get(k).map(|r| r.0), None => p.rests.values().map(|r| r.0).max() }; let at = p.next.max(now); let to = at.max(rest.unwrap_or(now)); p.next = at + if soon.is_some() { p.brisk } else { GAP }; to };
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
    }
    fn refused(&self, kind: &str) {
        let mut p = self.pace.lock(); let now = Instant::now(); let (t, n) = p.rests.get(kind).copied().unwrap_or((now, 0)); if t > now { return; }
        let n = (n + 1).min(6); p.brisk = (p.brisk * 2).min(GAP * 2); p.rests.insert(kind.into(), (now + Duration::from_secs(30 << n), n)); crate::log(&format!("service asked for a pause: {kind}, {} s", 30 << n));
    }
    fn post(&self, ep: &str, mut body: Value, auth: bool) -> Result<Value> {
        if self.rests(ep).is_some() { bail!("busy"); }
        let (hl, gl) = self.locale.read().clone();
        body["context"] = json!({"client": {
            "clientName": "WEB_REMIX", "clientVersion": "1.20261201.01.00", "hl": hl, "gl": gl
        }});
        let mut req = self.agent.post(&format!("{MUSIC}/youtubei/v1/{ep}?prettyPrint=false"))
            .set("Origin", MUSIC).set("User-Agent", UA);
        if auth {
            let guard = self.cookie.read();
            let c = guard.as_deref().ok_or_else(|| anyhow!("signed_out"))?;
            req = req.set("Cookie", c).set("Authorization", &auth_header(c)?).set("X-Goog-AuthUser", "0");
        }
        match req.send_json(body) {
            Ok(r) => { self.pace.lock().rests.remove(ep); Ok(r.into_json()?) }
            Err(ureq::Error::Status(401, _)) if auth => bail!("signed_out"),
            Err(ureq::Error::Status(403 | 429, _)) => { self.refused(ep); bail!("busy") }
            Err(ureq::Error::Status(c, _)) => bail!("http_{c}"),
            Err(_) => bail!("offline"),
        }
    }

    pub fn search(&self, q: &str, filter: Option<&str>) -> Result<Vec<Section>> {
        let mut b = json!({"query": q});
        if let Some(f) = filter { b["params"] = json!(f); }
        Ok(sections(&self.post("search", b, false)?))
    }
    pub fn search_tracks(&self, q: &str, filter: &str) -> Result<Vec<Track>> {
        Ok(Page { sections: self.search(q, Some(filter))?, ..Default::default() }.tracks())
    }
    pub fn suggest(&self, q: &str) -> Result<Vec<String>> {
        let v = self.post("music/get_search_suggestions", json!({"input": q}), false)?;
        let mut out = vec![];
        walk(&v, &mut |k, v| {
            if k == "searchSuggestionRenderer" { out.push(runs(&v["suggestion"])); false } else { true }
        });
        Ok(out)
    }
    pub fn radio(&self, id: &str) -> Result<Vec<Track>> { if crate::files::own(id) { bail!("local"); }
        let v = self.post("next", json!({"videoId": id, "playlistId": format!("RDAMVM{id}"), "isAudioOnly": true}), false)?;
        Ok(panel_tracks(&v))
    }
    /// One song by its number.
    pub fn track(&self, id: &str) -> Result<Track> { self.radio(id)?.into_iter().find(|t| t.id == id).ok_or_else(|| anyhow!("empty")) }
    pub fn browse(&self, id: &str) -> Result<Page> { self.browse_as(id, false) }
    pub fn browse_as(&self, id: &str, auth: bool) -> Result<Page> {
        let v = self.post("browse", json!({"browseId": id}), auth)?;
        let mut page = header(&v);
        page.sections = sections(&v);
        // Long playlists arrive in parts.
        if id.starts_with("VL") {
            let mut token = continuation(&v);
            let mut parts = 0;
            while let Some(t) = token.take() {
                parts += 1;
                if parts > 50 { break; }
                // A list that belongs to the account is compared with the library, so half of it must not pass for the whole.
                let v = match self.post("browse", json!({"continuation": t}), auth) { Ok(v) => v, Err(e) if auth => return Err(e), Err(_) => break };
                let more = loose_items(&v);
                if more.is_empty() { break; }
                match page.sections.last_mut() {
                    Some(s) => s.items.extend(more),
                    None => page.sections.push(Section { title: String::new(), items: more }),
                }
                token = continuation(&v);
            }
        }
        // Album rows carry neither cover nor artist: inherit them from the header.
        for s in &mut page.sections {
            for i in &mut s.items {
                if let Item::Track(t) = i {
                    if t.cover.is_empty() { t.cover = page.cover.clone(); }
                    if t.artist.is_empty() { t.artist = page.sub.clone(); }
                    if id.starts_with("MPRE") {
                        t.album = Some(page.title.clone());
                        t.album_id = Some(id.into());
                    }
                }
            }
        }
        Ok(page)
    }
    pub fn playlist(&self, id: &str, auth: bool) -> Result<Page> {
        let id = if id.starts_with("VL") { id.to_string() } else { format!("VL{id}") };
        self.browse_as(&id, auth)
    }
    pub fn charts(&self) -> Result<Vec<Section>> {
        let gl = self.locale.read().1.clone();
        Ok(sections(&self.post("browse", json!({"browseId": "FEmusic_charts", "formData": {"selectedValues": [gl]}}), false)?))
    }
    pub fn like(&self, id: &str, on: bool) -> Result<()> { if crate::files::own(id) { bail!("local"); }
        self.post(if on { "like/like" } else { "like/removelike" }, json!({"target": {"videoId": id}}), true)?;
        Ok(())
    }
    /// Browse id of the lyrics tab for a track.
    fn lyrics_tab(&self, id: &str) -> Result<String> {
        let v = self.post("next", json!({"videoId": id, "isAudioOnly": true}), false)?;
        let mut found = None;
        walk(&v, &mut |k, v| {
            if k == "browseId" {
                if let Some(s) = v.as_str().filter(|s| s.starts_with("MPLY")) { found = Some(s.to_string()); }
            }
            found.is_none()
        });
        found.ok_or_else(|| anyhow!("none"))
    }
    /// Timed lyrics from the catalogue: (start ms, text).
    pub fn timed_lyrics(&self, id: &str) -> Result<Vec<(u64, String)>> { if crate::files::own(id) { bail!("local"); }
        let tab = self.lyrics_tab(id)?;
        let (hl, gl) = self.locale.read().clone();
        let v: Value = self.agent.post(&format!("{MUSIC}/youtubei/v1/browse?prettyPrint=false"))
            .set("Origin", MUSIC).set("User-Agent", UA)
            .send_json(json!({"browseId": tab, "context": {"client": {
                "clientName": "ANDROID_MUSIC", "clientVersion": "7.21.50", "hl": hl, "gl": gl}}}))?
            .into_json()?;
        let mut out = vec![];
        walk(&v, &mut |k, v| {
            if k == "timedLyricsData" {
                for l in v.as_array().into_iter().flatten() {
                    let at = l["cueRange"]["startTimeMilliseconds"].as_str().and_then(|s| s.parse().ok());
                    if let (Some(at), Some(t)) = (at, l["lyricLine"].as_str()) { out.push((at, t.to_string())); }
                }
                return false;
            }
            true
        });
        if out.is_empty() { bail!("none") }
        Ok(out)
    }

    /// Whether the owner of a video allows the official player on other pages. This is the service's public oEmbed address.
    pub fn embeddable(&self, id: &str) -> Result<bool> { if crate::files::own(id) { bail!("local"); }
        if self.rests("oembed").is_some() { bail!("busy"); }
        match self.agent.get("https://www.youtube.com/oembed").query("format", "json").query("url", &format!("https://www.youtube.com/watch?v={id}")).call() {
            Ok(_) => Ok(true), Err(ureq::Error::Status(429, _)) => { self.refused("oembed"); bail!("busy") } Err(ureq::Error::Status(400 | 401 | 404, _)) => Ok(false), Err(ureq::Error::Status(..)) => bail!("busy"), Err(_) => bail!("offline"),
        }
    }
    fn visitor(&self) -> Option<String> {
        // Renewed by age alone, never in answer to a refusal.
        if let Some((v, t)) = self.visitor.read().clone() { if t.elapsed().as_secs() < 6 * 3600 { return Some(v); } }
        let html = self.agent.get("https://www.youtube.com/").set("User-Agent", UA).call().ok()?.into_string().ok()?;
        let at = html.find("\"visitorData\":\"")? + 15;
        let v = html[at..].split('"').next()?.to_string();
        *self.visitor.write() = Some((v.clone(), Instant::now()));
        Some(v)
    }
    /// Resolve a directly playable AAC stream, anonymously. Clients that need no PO token are tried in turn; `refused`
    /// only after all of them decline: `refused` for all songs, `unplayable` for this one, `offline` without a connection.
    /// A working address is kept until shortly before its own end; a client that answered badly is left alone for a while.
    pub fn audio(&self, id: &str) -> Result<Audio> { if crate::files::own(id) { bail!("local"); }
        if let Some((a, until, _)) = self.urls.read().get(id) { if *until > Instant::now() { return Ok(a.clone()); } }
        if (0..PLAYERS.len()).all(|i| self.cooling(i)) { crate::log("direct audio: every client is resting"); bail!("refused"); }
        let visitor = self.visitor().unwrap_or_default();
        let start = self.preferred(id);
        let (mut refused, mut unplayable) = (false, false);
        for k in 0..PLAYERS.len() {
            let i = (start + k) % PLAYERS.len();
            let c = &PLAYERS[i];
            if self.cooling(i) { continue; }
            match self.player(id, &visitor, c, None) {
                Ok(a) => {
                    self.health.lock().remove(&i);
                    self.prefer.lock().remove(id);
                    self.keep_address(id, &a, i);
                    return Ok(a);
                }
                Err(Why::Offline) => bail!("offline"),
                Err(w) => {
                    if let Some(d) = w.rest() { self.health.lock().insert(i, Instant::now() + d); }
                    match w { Why::Refused | Why::BotCheck | Why::NeedsToken => refused = true, Why::Unplayable => unplayable = true, Why::Offline => {} }
                    crate::log(&format!("direct audio: {} {} answered no ({})", c.name, c.version, w.tag()));
                }
            }
        }
        if refused { bail!("refused"); }
        if unplayable { bail!("unplayable"); }
        bail!("offline");
    }
    /// Resolve the audio stream to save on this device in the quality asked for. Addresses are not kept, and each try
    /// starts with the client after the one that answered last, so a saved song does not reuse a stream address that
    /// playback may still need.
    pub fn audio_best(&self, id: &str, quality: Quality) -> Result<Audio> {
        if crate::files::own(id) { bail!("local"); }
        if (0..PLAYERS.len()).all(|i| self.cooling(i)) { crate::log("download audio: every client is resting"); bail!("refused"); }
        let visitor = self.visitor().unwrap_or_default();
        let start = self.preferred(id);
        let (mut refused, mut unplayable) = (false, false);
        for k in 0..PLAYERS.len() {
            let i = (start + k) % PLAYERS.len();
            let c = &PLAYERS[i];
            if self.cooling(i) { continue; }
            match self.player(id, &visitor, c, Some(quality)) {
                Ok(a) => {
                    self.health.lock().remove(&i);
                    self.prefer.lock().insert(id.into(), (i + 1) % PLAYERS.len());
                    return Ok(a);
                }
                Err(Why::Offline) => bail!("offline"),
                Err(w) => {
                    if let Some(d) = w.rest() { self.health.lock().insert(i, Instant::now() + d); }
                    match w { Why::Refused | Why::BotCheck | Why::NeedsToken => refused = true, Why::Unplayable => unplayable = true, Why::Offline => {} }
                    crate::log(&format!("download audio: {} {} answered no ({})", c.name, c.version, w.tag()));
                }
            }
        }
        if refused { bail!("refused"); }
        if unplayable { bail!("unplayable"); }
        bail!("offline");
    }
    /// An address a song was using stopped working: forget it, and ask the client after the one that gave it next time.
    pub fn invalidate(&self, id: &str) {
        if let Some((_, _, i)) = self.urls.write().remove(id) { self.prefer.lock().insert(id.into(), (i + 1) % PLAYERS.len()); }
    }
    /// Which client to ask first: after a fresh rejection, the next one; after an address simply ran out, the next one as well.
    fn preferred(&self, id: &str) -> usize {
        if let Some(i) = self.prefer.lock().remove(id) { return i % PLAYERS.len(); }
        self.urls.write().remove(id).map_or(0, |(_, _, i)| (i + 1) % PLAYERS.len())
    }
    /// A client that answered badly is left alone for a while, so the next song is not sent to it again.
    fn cooling(&self, i: usize) -> bool {
        let mut h = self.health.lock();
        match h.get(&i) {
            Some(t) if *t > Instant::now() => true,
            Some(_) => { h.remove(&i); false }
            None => false,
        }
    }
    fn keep_address(&self, id: &str, a: &Audio, by: usize) {
        let mut urls = self.urls.write(); let now = Instant::now();
        urls.retain(|_, (_, t, _)| *t > now);
        if urls.len() >= 64 { urls.clear(); }
        urls.insert(id.into(), (a.clone(), address_end(&a.url), by));
    }
    /// Between two requests for an address: a person skipping quickly should not look like a crowd.
    fn player_turn(&self) {
        let at = { let mut n = self.next_player.lock(); let now = Instant::now(); let at = (*n).max(now); *n = at + PLAYER_GAP; at };
        let wait = at.saturating_duration_since(Instant::now());
        if !wait.is_zero() { std::thread::sleep(wait); }
    }
    fn player(&self, id: &str, visitor: &str, c: &Player, quality: Option<Quality>) -> std::result::Result<Audio, Why> {
        self.player_turn();
        let mut ctx = json!({
            "clientName": c.name, "clientVersion": c.version, "userAgent": c.ua,
            "deviceMake": c.make, "deviceModel": c.model, "osName": c.os, "osVersion": c.os_version,
            "hl": "en", "gl": "US", "visitorData": visitor,
        });
        if let Some(sdk) = c.sdk { ctx["androidSdkVersion"] = json!(sdk); }
        let v: Value = self.agent.post(PLAYER)
            .set("User-Agent", c.ua).set("X-Goog-Visitor-Id", visitor)
            .set("X-YouTube-Client-Name", c.num).set("X-YouTube-Client-Version", c.version)
            .send_json(json!({"videoId": id, "contentCheckOk": true, "racyCheckOk": true, "context": {"client": ctx}}))
            .map_err(|e| match e { ureq::Error::Status(code, _) => why_status(code), _ => Why::Offline })?
            .into_json().map_err(|_| Why::Unplayable)?;
        match quality { Some(q) => parse_player_for(&v, q), None => parse_player(&v) }
    }
}

/// How the player's HTTP answer is taken: a refusal, a client that is no longer welcome, or the service being out of reach.
fn why_status(code: u16) -> Why {
    match code {
        401 | 403 | 429 => Why::Refused,
        400..=499 => Why::NeedsToken,
        _ => Why::Offline,
    }
}

/// Read the player's answer. A client that comes back without an address, or asks for the page to be reloaded, is no
/// longer usable anonymously; a bot check is only a pause; a song that is not there stays a plain `Unplayable`.
fn parse_player(v: &Value) -> std::result::Result<Audio, Why> { read_audio(v, None) }
/// The same answer read for saving: every audio-only format counts, and the copy chosen follows the quality asked for.
fn parse_player_for(v: &Value, quality: Quality) -> std::result::Result<Audio, Why> { read_audio(v, Some(quality)) }
/// The highest quality there is, as saving used to choose it before there was a choice.
#[cfg(test)]
fn parse_player_best(v: &Value) -> std::result::Result<Audio, Why> { read_audio(v, Some(Quality::High)) }
fn read_audio(v: &Value, quality: Option<Quality>) -> std::result::Result<Audio, Why> {
    let ps = &v["playabilityStatus"];
    let status = ps["status"].as_str().unwrap_or("");
    if status != "OK" {
        let reason = ps["reason"].as_str().unwrap_or("").to_lowercase();
        return Err(match status {
            "LOGIN_REQUIRED" if reason.contains("bot") || reason.contains("sign in") => Why::BotCheck,
            "UNPLAYABLE" if reason.contains("page needs to be reloaded") => Why::NeedsToken,
            _ => Why::Unplayable,
        });
    }
    let audio: Vec<&Value> = v["streamingData"]["adaptiveFormats"].as_array().into_iter().flatten()
        .filter(|f| f["mimeType"].as_str().is_some_and(|m| match quality {
            // Playback and the AAC choice take MP4 only; the other two take any audio-only stream.
            None | Some(Quality::Aac) => m.starts_with("audio/mp4"),
            Some(_) => m.starts_with("audio/"),
        })).collect();
    if audio.is_empty() { return Err(Why::Unplayable); }
    let with_url: Vec<&Value> = audio.into_iter().filter(|f| f["url"].is_string()).collect();
    let f = if with_url.is_empty() { return Err(Why::NeedsToken); } else { match quality {
        // The smallest stream on offer, WebM/Opus on a near tie.
        Some(Quality::Small) => with_url.into_iter().min_by_key(|f| {
            let bitrate = f["bitrate"].as_u64().unwrap_or(0);
            let webm = f["mimeType"].as_str().is_some_and(|m| m.starts_with("audio/webm"));
            (bitrate / 1000 + u64::from(!webm) * 2, bitrate)
        }).unwrap(),
        // Every audio-only format counts; Opus in WebM reaches the same or a higher bitrate with less, so it wins a near tie.
        Some(Quality::High) => with_url.into_iter().max_by_key(|f| {
            let bitrate = f["bitrate"].as_u64().unwrap_or(0);
            let webm = f["mimeType"].as_str().is_some_and(|m| m.starts_with("audio/webm"));
            (bitrate / 1000 + u64::from(webm) * 8, bitrate)
        }).unwrap(),
        // Playback and the AAC choice: the best MP4 stream there is.
        _ => with_url.into_iter().max_by_key(|f| f["bitrate"].as_u64().unwrap_or(0)).unwrap(),
    } };
    let num = |k: &str| f[k].as_str().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    // Without a length there is no telling when the file is complete.
    if num("contentLength") == 0 { return Err(Why::Unplayable); }
    Ok(Audio {
        url: f["url"].as_str().unwrap_or_default().into(),
        len: num("contentLength"),
        dur_ms: num("approxDurationMs"),
        mime: f["mimeType"].as_str().unwrap_or_default().into(),
        bitrate: f["bitrate"].as_u64().unwrap_or(0) as u32,
        loudness_db: f["loudnessDb"].as_f64().or_else(|| v["playerConfig"]["audioConfig"]["loudnessDb"].as_f64()).unwrap_or(0.0) as f32,
    })
}

/// Until when an address is worth keeping: its own `expire` minus ten minutes, or an hour when it does not say, never over six hours.
fn address_end(url: &str) -> Instant {
    let now = crate::now_ms();
    let end = url.split(['?', '&']).find_map(|p| p.strip_prefix("expire=")).and_then(|s| s.parse::<i64>().ok())
        .map(|t| t * 1000 - URL_KEEP_BACK_MS).unwrap_or(now + 3_600_000);
    let left = (end - now).clamp(0, 6 * 3_600_000) as u64;
    Instant::now() + Duration::from_millis(left)
}

fn auth_header(cookie: &str) -> Result<String> {
    let get = |n: &str| cookie.split("; ").find_map(|c| c.strip_prefix(n)?.strip_prefix('='));
    let sid = get("SAPISID").or_else(|| get("__Secure-3PAPISID")).ok_or_else(|| anyhow!("signed_out"))?;
    let t = crate::now_ms() / 1000;
    let hash = Sha1::digest(format!("{t} {sid} {MUSIC}").as_bytes());
    Ok(format!("SAPISIDHASH {t}_{}", hash.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

// ---- Parsing. Responses are deep and drift often, so look for renderers by name. ----

fn walk<'a>(v: &'a Value, f: &mut dyn FnMut(&str, &'a Value) -> bool) {
    match v {
        Value::Object(m) => for (k, x) in m { if f(k, x) { walk(x, f); } },
        Value::Array(a) => for x in a { walk(x, f); },
        _ => {}
    }
}
fn runs(v: &Value) -> String {
    v["runs"].as_array().map(|r| r.iter().filter_map(|x| x["text"].as_str()).collect()).unwrap_or_default()
}
fn cover(v: &Value) -> String {
    let mut url = String::new();
    walk(v, &mut |k, v| {
        if k == "thumbnails" && url.is_empty() {
            if let Some(u) = v.as_array().and_then(|a| a.last()).and_then(|t| t["url"].as_str()) { url = u.into(); }
        }
        url.is_empty()
    });
    // Square catalogue art scales by suffix.
    if let Some(i) = url.rfind("=w").filter(|_| url.contains("googleusercontent.com")) {
        url.truncate(i);
        url.push_str("=w544-h544-l90-rj");
    }
    url
}
pub fn seconds(s: &str) -> Option<u32> {
    let p: Vec<&str> = s.trim().split(':').collect();
    if !(2..=3).contains(&p.len()) { return None; }
    p.iter().try_fold(0u32, |a, x| Some(a * 60 + x.parse::<u32>().ok()?))
}
fn page_type(n: &Value) -> &str {
    n["browseEndpoint"]["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"].as_str().unwrap_or("")
}
const LABELS: [&str; 14] = ["歌曲", "影片", "音樂影片", "單曲", "專輯", "Song", "Video", "Single", "Album", "曲", "動画", "シングル", "アルバム", "EP"];

/// Fill artist, album and duration from a run list such as `Artist • Album • 4:19`.
/// Play counts share the line with names in some layouts.
const COUNT: [&str; 8] = ["播放次數", "觀看次數", "次播放", "次观看", " plays", " views", "回再生", "回視聴"];
fn byline(t: &mut Track, list: &Value) {
    let empty = vec![];
    let rs = list["runs"].as_array().unwrap_or(&empty);
    let (mut names, mut plain): (Vec<&str>, Option<&str>) = (vec![], None);
    for r in rs {
        let text = r["text"].as_str().unwrap_or("");
        let nav = &r["navigationEndpoint"];
        match page_type(nav) {
            "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => {
                if t.artist_id.is_none() { t.artist_id = nav["browseEndpoint"]["browseId"].as_str().map(Into::into); }
                names.push(text);
            }
            "MUSIC_PAGE_TYPE_ALBUM" => {
                t.album = Some(text.into());
                t.album_id = nav["browseEndpoint"]["browseId"].as_str().map(Into::into);
            }
            _ => {
                if let Some(d) = seconds(text) { t.dur = d; }
                else if plain.is_none() && text.trim().len() > 1 && !LABELS.contains(&text.trim()) && text.trim() != "•" && !COUNT.iter().any(|c| text.contains(c)) { plain = Some(text); }
            }
        }
    }
    if t.artist.is_empty() {
        t.artist = if names.is_empty() { plain.unwrap_or("").trim().into() } else { names.join("、") };
    }
}
/// Episodes and other spoken things share the shelves with songs.
fn spoken(v: &Value) -> bool { let mut y = false; walk(v, &mut |k, v| { if k == "menu" || k == "musicItemThumbnailOverlayRenderer" { return false; } if matches!(k, "musicVideoType" | "pageType") && v.as_str().is_some_and(|s| s.contains("PODCAST") || s.contains("NON_MUSIC")) { y = true; } !y }); y }
fn video_id(v: &Value) -> (Option<String>, bool) {
    let (mut id, mut video) = (None, false);
    walk(v, &mut |k, v| {
        if k == "menu" { return false; }
        if k == "watchEndpoint" && id.is_none() {
            id = v["videoId"].as_str().map(String::from);
            let ty = v["watchEndpointMusicSupportedConfigs"]["watchEndpointMusicConfig"]["musicVideoType"].as_str();
            video = ty.is_some_and(|t| t != "MUSIC_VIDEO_TYPE_ATV");
        }
        true
    });
    (id, video)
}
fn link(nav: &Value, title: String, sub: String, cover: String) -> Option<Item> {
    let id = nav["browseEndpoint"]["browseId"].as_str()?.to_string();
    let l = Link { id, title, sub, cover };
    Some(match page_type(nav) {
        "MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK" => Item::Album(l),
        "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => Item::Artist(l),
        "MUSIC_PAGE_TYPE_PLAYLIST" => Item::Playlist(l),
        _ => return None,
    })
}
fn row(r: &Value) -> Option<Item> {
    let cols: Vec<&Value> = r["flexColumns"].as_array()?.iter()
        .map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"]).collect();
    let title = runs(cols.first()?);
    if title.is_empty() || spoken(r) { return None; }
    let art = cover(&r["thumbnail"]);
    let (vid, video) = video_id(r);
    let id = r["playlistItemData"]["videoId"].as_str().map(String::from).or(vid);
    if r["navigationEndpoint"]["browseEndpoint"].is_object() {
        return link(&r["navigationEndpoint"], title, cols.get(1).map(|c| runs(c)).unwrap_or_default(), art);
    }
    let mut t = Track { id: id?, title, cover: art, video, ..Default::default() };
    for c in &cols[1..] { byline(&mut t, c); }
    if let Some(d) = r["fixedColumns"].as_array().and_then(|f| f.first()) {
        if let Some(s) = seconds(&runs(&d["musicResponsiveListItemFixedColumnRenderer"]["text"])) { t.dur = s; }
    }
    Some(Item::Track(t))
}
fn tile(r: &Value) -> Option<Item> {
    if spoken(r) { return None; }
    let (title, sub, art) = (runs(&r["title"]), runs(&r["subtitle"]), cover(&r["thumbnailRenderer"]));
    let nav = &r["navigationEndpoint"];
    if let Some(id) = nav["watchEndpoint"]["videoId"].as_str() {
        let mut t = Track { id: id.into(), title, cover: art, video: video_id(r).1, ..Default::default() };
        byline(&mut t, &r["subtitle"]);
        return Some(Item::Track(t));
    }
    link(nav, title, sub, art)
}
fn panel_tracks(v: &Value) -> Vec<Track> {
    let mut out: Vec<Track> = vec![];
    walk(v, &mut |k, r| {
        if k == "counterpart" { return false; }
        if k != "playlistPanelVideoRenderer" { return true; }
        if let Some(id) = r["videoId"].as_str() {
            let mut t = Track { id: id.into(), title: runs(&r["title"]), cover: cover(&r["thumbnail"]), video: video_id(r).1, ..Default::default() };
            byline(&mut t, &r["longBylineText"]);
            if let Some(d) = seconds(&runs(&r["lengthText"])) { t.dur = d; }
            if !out.iter().any(|x| x.id == t.id) { out.push(t); }
        }
        false
    });
    out
}
fn loose_items(v: &Value) -> Vec<Item> {
    let mut out = vec![];
    walk(v, &mut |k, r| {
        let got = match k {
            "musicResponsiveListItemRenderer" => row(r),
            "musicTwoRowItemRenderer" => tile(r),
            _ => return true,
        };
        out.extend(got);
        false
    });
    out
}
fn sections(v: &Value) -> Vec<Section> {
    let mut out: Vec<Section> = vec![];
    walk(v, &mut |k, r| {
        let title = match k {
            "musicCarouselShelfRenderer" => runs(&r["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"]),
            "musicShelfRenderer" => runs(&r["title"]),
            "musicPlaylistShelfRenderer" | "gridRenderer" | "itemSectionRenderer" => String::new(),
            "musicCardShelfRenderer" => {
                // The top result is described by the card itself.
                let title = runs(&r["title"]);
                let art = cover(&r["thumbnail"]);
                let nav = &r["title"]["runs"][0]["navigationEndpoint"];
                let mut items = vec![];
                if let Some(id) = nav["watchEndpoint"]["videoId"].as_str() {
                    let mut t = Track { id: id.into(), title, cover: art, ..Default::default() };
                    byline(&mut t, &r["subtitle"]);
                    items.push(Item::Track(t));
                } else { items.extend(link(nav, title, runs(&r["subtitle"]), art)); }
                let head = match items.first() { Some(Item::Artist(l)) => Some((l.title.clone(), l.id.clone())), _ => None };
                items.extend(loose_items(&r["contents"]));
                if let Some((name, id)) = head { for i in &mut items { if let Item::Track(t) = i { if t.artist.is_empty() { t.artist = name.clone(); t.artist_id = Some(id.clone()); } } } }
                if !items.is_empty() { out.push(Section { title: "top".into(), items }); }
                return false;
            }
            _ => return true,
        };
        let items = loose_items(r);
        if !items.is_empty() {
            match out.last_mut() {
                // Unlabelled runs of results belong together.
                Some(s) if title.is_empty() && s.title.is_empty() => s.items.extend(items),
                _ => out.push(Section { title, items }),
            }
        }
        false
    });
    out
}
fn continuation(v: &Value) -> Option<String> {
    let mut t = None;
    walk(v, &mut |k, v| {
        if k == "continuationItemRenderer" {
            walk(v, &mut |k, v| { if k == "token" && t.is_none() { t = v.as_str().map(String::from); } t.is_none() });
            return false;
        }
        t.is_none()
    });
    t
}
fn header(v: &Value) -> Page {
    let mut p = Page::default();
    walk(v, &mut |k, h| {
        if !matches!(k, "musicResponsiveHeaderRenderer" | "musicImmersiveHeaderRenderer" | "musicVisualHeaderRenderer" | "musicDetailHeaderRenderer") { return true; }
        if p.title.is_empty() {
            p.title = runs(&h["title"]);
            p.sub = [runs(&h["straplineTextOne"]), runs(&h["subtitle"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            p.about = [runs(&h["description"]["musicDescriptionShelfRenderer"]["description"]), runs(&h["description"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            p.cover = cover(&h["thumbnail"]);
        }
        false
    });
    p
}

/// How long direct sound rests after a refusal: an hour, then three, then twelve. `last` is how many refusals came in a row and when the last rest ended;
/// six quiet hours after a rest start the row again. Returns the new row and the end of the rest, in milliseconds.
pub fn rest(last: Option<(u32, i64)>, now: i64) -> (u32, i64) {
    const HOUR: i64 = 3_600_000; let n = last.filter(|l| now - l.1 < 6 * HOUR).map_or(0, |l| l.0); (n + 1, now + [1, 3, 12][n.min(2) as usize] * HOUR)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_refusal_rests_longer_each_time() {
        const H: i64 = 3_600_000; let a = rest(None, 0); assert_eq!(a, (1, H)); let b = rest(Some(a), H + 1); assert_eq!(b, (2, 4 * H + 1)); let c = rest(Some(b), 5 * H); assert_eq!(c, (3, 17 * H)); assert_eq!(rest(Some(c), 18 * H).1, 30 * H); assert_eq!(rest(Some(c), 23 * H), (1, 24 * H));
    }
    #[test]
    fn a_limit_on_searching_leaves_the_music_alone() {
        let c = Client::default(); c.refused("search"); assert!(c.rests("search").is_some_and(|s| s > 50)); assert!(c.rests("next").is_none()); assert!(c.resting().is_some());
        let a = Instant::now(); c.turn_soon("next"); assert!(a.elapsed() < Duration::from_secs(2));
        // Asking again while it rests does not make it longer.
        c.refused("search"); assert!(c.rests("search").is_some_and(|s| s <= 60));
    }
    fn answer(v: Value) -> std::result::Result<Audio, Why> { parse_player(&v) }
    #[test]
    fn the_player_answer_is_read_by_what_it_says() {
        let ok = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "video/mp4; codecs=\"avc1\"", "url": "https://v", "bitrate": 900000, "contentLength": "99"},
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://a-low", "bitrate": 65000, "contentLength": "10"},
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://a-high", "bitrate": 135000, "contentLength": "20", "approxDurationMs": "2000", "loudnessDb": -5.0},
            {"mimeType": "audio/webm; codecs=\"opus\"", "url": "https://w", "bitrate": 160000, "contentLength": "30"}
        ]}});
        let a = answer(ok).unwrap(); assert_eq!(a.url, "https://a-high"); assert_eq!((a.len, a.bitrate, a.dur_ms), (20, 135_000, 2000)); assert_eq!(a.loudness_db, -5.0);
        // The right shape, but no direct address: the client now needs a token.
        let token = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "signatureCipher": "s=1&url=https%3A%2F%2Fa", "bitrate": 135000, "contentLength": "20"}
        ]}});
        assert_eq!(answer(token).unwrap_err(), Why::NeedsToken);
        assert_eq!(answer(json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "video/mp4; codecs=\"avc1\"", "url": "https://v", "bitrate": 900000, "contentLength": "99"}]}})).unwrap_err(), Why::Unplayable);
        assert_eq!(answer(json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/mp4", "url": "https://a", "bitrate": 135000}]}})).unwrap_err(), Why::Unplayable);
        // An identity that is asked to prove it is not a robot is only resting; one asked to sign in for good is not.
        assert_eq!(answer(json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Sign in to confirm you’re not a bot"}})).unwrap_err(), Why::BotCheck);
        assert_eq!(answer(json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Please sign in"}})).unwrap_err(), Why::BotCheck);
        assert_eq!(answer(json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "This video is private."}})).unwrap_err(), Why::Unplayable);
        // A page that has to be reloaded means this client no longer hands out direct addresses.
        assert_eq!(answer(json!({"playabilityStatus": {"status": "UNPLAYABLE", "reason": "The page needs to be reloaded."}})).unwrap_err(), Why::NeedsToken);
        assert_eq!(answer(json!({"playabilityStatus": {"status": "UNPLAYABLE", "reason": "Video unavailable"}})).unwrap_err(), Why::Unplayable);
        assert_eq!(answer(json!({"playabilityStatus": {"status": "ERROR", "reason": "This video is unavailable"}})).unwrap_err(), Why::Unplayable);
        assert_eq!(answer(json!({})).unwrap_err(), Why::Unplayable);
    }
    #[test]
    fn the_best_audio_prefers_opus_in_webm() {
        let ok = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "video/mp4; codecs=\"avc1\"", "url": "https://v", "bitrate": 900000, "contentLength": "99"},
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://a", "bitrate": 130000, "contentLength": "20", "approxDurationMs": "2000", "loudnessDb": -5.0},
            {"mimeType": "audio/webm; codecs=\"opus\"", "url": "https://w", "bitrate": 136000, "contentLength": "30", "approxDurationMs": "2100"}
        ]}});
        let a = parse_player_best(&ok).unwrap(); assert_eq!(a.url, "https://w"); assert_eq!(a.mime, "audio/webm; codecs=\"opus\""); assert_eq!((a.len, a.bitrate, a.dur_ms), (30, 136_000, 2100));
        // Only AAC on offer: saving still works, with AAC.
        let aac = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://a", "bitrate": 130000, "contentLength": "20"}
        ]}});
        assert_eq!(parse_player_best(&aac).unwrap().url, "https://a");
        // No address at all still asks for a token; no audio still means unplayable.
        assert_eq!(parse_player_best(&json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 136000, "contentLength": "30"}]}})).unwrap_err(), Why::NeedsToken);
        assert_eq!(parse_player_best(&json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": []}})).unwrap_err(), Why::Unplayable);
    }
    #[test]
    fn saving_follows_the_quality_asked_for() {
        let ok = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "video/mp4; codecs=\"avc1\"", "url": "https://v", "bitrate": 900000, "contentLength": "99"},
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://aac-high", "bitrate": 130000, "contentLength": "20"},
            {"mimeType": "audio/webm; codecs=\"opus\"", "url": "https://opus-high", "bitrate": 160000, "contentLength": "30"},
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.5\"", "url": "https://aac-small", "bitrate": 50000, "contentLength": "8"},
            {"mimeType": "audio/webm; codecs=\"opus\"", "url": "https://opus-small", "bitrate": 49000, "contentLength": "7"}
        ]}});
        assert_eq!(parse_player_for(&ok, Quality::High).unwrap().url, "https://opus-high");
        let aac = parse_player_for(&ok, Quality::Aac).unwrap();
        assert_eq!((aac.url.as_str(), aac.mime.as_str()), ("https://aac-high", "audio/mp4; codecs=\"mp4a.40.2\""));
        assert_eq!(parse_player_for(&ok, Quality::Small).unwrap().url, "https://opus-small");
        // No small WebM on offer: the small AAC stream still fits.
        let aac_only = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "url": "https://aac-high", "bitrate": 130000, "contentLength": "20"},
            {"mimeType": "audio/mp4; codecs=\"mp4a.40.5\"", "url": "https://aac-small", "bitrate": 50000, "contentLength": "8"}
        ]}});
        assert_eq!(parse_player_for(&aac_only, Quality::Small).unwrap().url, "https://aac-small");
        assert_eq!(parse_player_for(&aac_only, Quality::Aac).unwrap().url, "https://aac-high");
        // Saving in small quality with only WebM on offer still works.
        let webm_only = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/webm; codecs=\"opus\"", "url": "https://w", "bitrate": 136000, "contentLength": "30"}
        ]}});
        assert_eq!(parse_player_for(&webm_only, Quality::Aac).unwrap_err(), Why::Unplayable);
        assert_eq!(parse_player_for(&webm_only, Quality::Small).unwrap().url, "https://w");
    }
    #[test]
    fn http_answers_are_told_apart() {
        assert_eq!(why_status(401), Why::Refused); assert_eq!(why_status(403), Why::Refused); assert_eq!(why_status(429), Why::Refused);
        assert_eq!(why_status(400), Why::NeedsToken); assert_eq!(why_status(404), Why::NeedsToken);
        assert_eq!(why_status(500), Why::Offline); assert_eq!(why_status(503), Why::Offline);
    }
    #[test]
    fn only_some_answers_rest_a_client() {
        assert_eq!(Why::NeedsToken.rest(), Some(Duration::from_secs(8 * 3600)));
        assert_eq!(Why::BotCheck.rest(), Some(Duration::from_secs(10 * 60)));
        assert_eq!(Why::Refused.rest(), Some(Duration::from_secs(2 * 60)));
        assert_eq!(Why::Unplayable.rest(), None); assert_eq!(Why::Offline.rest(), None);
    }
    #[test]
    fn an_address_is_kept_until_shortly_before_it_expires() {
        let far = address_end("https://x/audio?expire=9999999999"); let left = far.saturating_duration_since(Instant::now());
        assert!(left <= Duration::from_secs(6 * 3600) && left > Duration::from_secs(6 * 3600 - 60), "{left:?}");
        let hour = address_end("https://x/audio").saturating_duration_since(Instant::now());
        assert!(hour <= Duration::from_secs(3600) && hour > Duration::from_secs(3500), "{hour:?}");
        assert_eq!(address_end("https://x/audio?expire=1").saturating_duration_since(Instant::now()), Duration::ZERO);
    }
    #[test]
    fn a_kept_address_is_used_again_and_a_rejected_one_moves_to_the_next_client() {
        let c = Client::default(); let a = Audio { url: "https://x/audio?expire=9999999999".into(), len: 123, mime: "audio/mp4".into(), bitrate: 128_000, dur_ms: 1000, loudness_db: -5.0 };
        c.keep_address("v1", &a, 1);
        // A kept address answers without going to the network, so this works in a test.
        assert_eq!(c.audio("v1").unwrap().url, a.url);
        c.invalidate("v1"); assert!(!c.urls.read().contains_key("v1")); assert_eq!(c.preferred("v1"), 2);
        c.keep_address("v1", &a, 1); assert_eq!(c.preferred("v1"), 2); // an address that simply ran out also rotates
    }
    #[test]
    fn a_client_in_rest_is_skipped_and_an_expired_rest_is_forgotten() {
        let c = Client::default(); assert!(!c.cooling(0));
        c.health.lock().insert(0, Instant::now() + Duration::from_secs(60)); assert!(c.cooling(0));
        c.health.lock().insert(1, Instant::now() - Duration::from_secs(1)); assert!(!c.cooling(1)); assert!(!c.health.lock().contains_key(&1));
        // With every client resting, a song is refused at once instead of hammering them again.
        for i in 0..PLAYERS.len() { c.health.lock().insert(i, Instant::now() + Duration::from_secs(60)); }
        assert_eq!(c.audio("not-cached").unwrap_err().to_string(), "refused");
    }
}
