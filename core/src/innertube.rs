//! Catalogue client. Everything here works without an account; cookies, when the
//! person has signed in, are attached to library requests only, never to audio.
use crate::model::*;
use anyhow::{anyhow, bail, Context, Result};
use parking_lot::{Mutex, RwLock};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::{collections::HashMap, time::{Duration, Instant}};

const MUSIC: &str = "https://music.youtube.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const VISION_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

pub const F_SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";
pub const F_VIDEOS: &str = "EgWKAQIQAWoKEAkQChAFEAMQBA==";
pub const F_ALBUMS: &str = "EgWKAQIYAWoKEAkQChAFEAMQBA==";
pub const F_ARTISTS: &str = "EgWKAQIgAWoKEAkQChAFEAMQBA==";
pub const F_PLAYLISTS: &str = "EgWKAQIoAWoKEAkQChAFEAMQBA==";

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
    /// Resolve a directly playable AAC stream, anonymously. A refusal is final: `refused` for all songs, `unplayable` for this one.
    pub fn audio(&self, id: &str) -> Result<Audio> { if crate::files::own(id) { bail!("local"); }
        let visitor = self.visitor().unwrap_or_default();
        let v: Value = self.agent.post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .set("User-Agent", VISION_UA).set("X-Goog-Visitor-Id", &visitor)
            .set("X-YouTube-Client-Name", "101").set("X-YouTube-Client-Version", "1.02")
            .send_json(json!({"videoId": id, "contentCheckOk": true, "racyCheckOk": true, "context": {"client": {
                "clientName": "VISIONOS", "clientVersion": "1.02", "deviceMake": "Apple", "deviceModel": "RealityDevice17,1",
                "userAgent": VISION_UA, "osName": "visionOS", "osVersion": "26.5.23O471", "hl": "en", "visitorData": visitor}}}))
            .map_err(|e| match e { ureq::Error::Status(401 | 403 | 429, _) => anyhow!("refused"), ureq::Error::Status(..) => anyhow!("unplayable"), _ => anyhow!("offline") })?
            .into_json()?;
        match v["playabilityStatus"]["status"].as_str() {
            Some("OK") => {}
            _ => bail!("unplayable"),
        }
        let f = v["streamingData"]["adaptiveFormats"].as_array().context("unplayable")?.iter()
            .filter(|f| f["url"].is_string() && f["mimeType"].as_str().is_some_and(|m| m.starts_with("audio/mp4")))
            .max_by_key(|f| f["bitrate"].as_u64().unwrap_or(0)).context("unplayable")?;
        let num = |k: &str| f[k].as_str().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        // Without a length there is no telling when the file is complete.
        if num("contentLength") == 0 { bail!("unplayable"); }
        Ok(Audio {
            url: f["url"].as_str().unwrap_or_default().into(),
            len: num("contentLength"),
            dur_ms: num("approxDurationMs"),
            mime: f["mimeType"].as_str().unwrap_or_default().into(),
            bitrate: f["bitrate"].as_u64().unwrap_or(0) as u32,
            loudness_db: f["loudnessDb"].as_f64().or_else(|| v["playerConfig"]["audioConfig"]["loudnessDb"].as_f64()).unwrap_or(0.0) as f32,
        })
    }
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
}
