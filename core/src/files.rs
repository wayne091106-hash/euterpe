//! Sound files of the person's own: found in their folders, read, and matched to the songs of the library.
//! The files themselves are only ever read. Nothing about them leaves this device.
use crate::{db::{put_all, Db}, lyrics, model::Track, mp4, sound, taste, titles};
use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use std::{collections::{HashMap, HashSet}, fs::File, path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, LazyLock}, time::UNIX_EPOCH};
use symphonia::core::meta::{MetadataRevision, StandardTagKey as K, Value};

/// A song that exists only as a file here. Its number can never be one of the catalogue's.
pub fn own(id: &str) -> bool { id.starts_with('~') }
fn ext(p: &Path) -> String { p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase() }
pub fn plays(p: &Path) -> bool { let e = ext(p); sound::KINDS.contains(&e.as_str()) || sound::FILMS.contains(&e.as_str()) }
fn stem(p: &Path) -> String { p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }

/// What a file says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags { pub title: String, pub artist: String, pub album: String, pub no: u32, pub dur_ms: u64, /// Loudness above the common level, in dB.
    pub gain: Option<f32>, pub lyrics: String, /// The number of the video it was saved from.
    pub video: Option<String>, pub cover: bool }

static ID: LazyLock<regex::Regex> = LazyLock::new(|| titles::pattern(r"\s*\[([A-Za-z0-9_-]{11})\]\s*$"));
static LINK: LazyLock<regex::Regex> = LazyLock::new(|| titles::pattern(r"(?:youtube\.com/watch\?(?:\S*&)?v=|youtu\.be/)([A-Za-z0-9_-]{11})(?:[^A-Za-z0-9_-]|$)"));
static NUMBER: LazyLock<regex::Regex> = LazyLock::new(|| titles::pattern(r"^\d{1,3}(?:\s*[.)]\s*|\s+-\s+|_)"));

/// Old files hold Chinese that was written byte by byte into a field for western letters.
fn mended(s: &str) -> String {
    let high = s.chars().filter(|c| *c as u32 >= 0x80).count(); if high < 3 || s.chars().any(|c| c as u32 > 0xff) { return s.into(); }
    let b: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
    // How many pairs fall among the characters each writing uses most. Western text hardly forms pairs at all.
    let share = |lead: std::ops::RangeInclusive<u8>, tail: &dyn Fn(u8) -> bool| { let (mut i, mut n, mut hit) = (0, 0, 0); while i < b.len() { if b[i] < 0x80 { i += 1; continue; } n += 1; if lead.contains(&b[i]) && b.get(i + 1).is_some_and(|t| tail(*t)) { hit += 1; } i += 2; } hit as f32 / n.max(1) as f32 };
    let (big5, gbk) = (share(0xa4..=0xc6, &|t| (0x40..=0x7e).contains(&t) || (0xa1..=0xfe).contains(&t)), share(0xb0..=0xd7, &|t| t >= 0xa1));
    // Where both fit, Big5 text almost always has second halves below the upper range as well.
    let low = b.windows(2).any(|w| w[0] >= 0xa1 && (0x40..=0x7e).contains(&w[1])); let l = if big5 > gbk || (big5 == gbk && low) { [(big5, encoding_rs::BIG5), (gbk, encoding_rs::GBK)] } else { [(gbk, encoding_rs::GBK), (big5, encoding_rs::BIG5)] };
    l.into_iter().filter(|x| x.0 >= 0.75).find_map(|(_, e)| { let (t, _, bad) = e.decode(&b); (!bad && t.chars().filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c)).count() * 2 >= high / 2).then(|| t.into_owned()) }).unwrap_or_else(|| s.into())
}
fn note(t: &mut Tags, m: &MetadataRevision) {
    for x in m.tags() {
        let v = match &x.value { Value::String(s) => mended(s.trim().trim_matches('\0')), v => v.to_string() }; if v.is_empty() { continue; } let raw = x.key.to_ascii_lowercase(); let mut set = |f: fn(&mut Tags) -> &mut String| { let f = f(t); if f.is_empty() { *f = v.clone(); } };
        match x.std_key { Some(K::TrackTitle) => set(|t| &mut t.title), Some(K::Artist) => set(|t| &mut t.artist), Some(K::Album) => set(|t| &mut t.album), Some(K::Lyrics) => set(|t| &mut t.lyrics), Some(K::TrackNumber) => t.no = v.split('/').next().and_then(|n| n.trim().parse().ok()).unwrap_or(0),
            // The gain brings a song to -18 LUFS; the level used here is 14.
            Some(K::ReplayGainTrackGain) => t.gain = v.to_ascii_lowercase().trim_end_matches("db").trim().parse::<f32>().ok().filter(|g| g.abs() < 40.0).map(|g| -4.0 - g),
            _ => match raw.as_str() { "title" => set(|t| &mut t.title), "artist" => set(|t| &mut t.artist), "album" => set(|t| &mut t.album), "lyrics" => set(|t| &mut t.lyrics), _ => {} } }
        if t.video.is_none() && v.len() < 4000 { t.video = LINK.captures(&v).map(|c| c[1].to_string()); }
    }
    t.cover |= m.visuals().iter().any(|v| v.data.len() > 64);
}
fn opened(p: &Path) -> Result<sound::Opened> {
    let mut f = File::open(p)?; let len = f.metadata()?.len(); if sound::boxed(&mut f) && !mp4::sound(&mut f, len, true)? { anyhow::bail!("broken"); }
    std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(0))?; sound::open(Box::new(f))
}
/// Every note the file carries, wherever it stands in it.
fn revisions(o: &mut sound::Opened, f: &mut dyn FnMut(&MetadataRevision)) { if let Some(m) = o.fmt.metadata().skip_to_latest() { f(m); } if let Some(mut l) = o.meta.get() { if let Some(m) = l.skip_to_latest() { f(m); } } }
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> { std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(anyhow::anyhow!("broken"))) }
pub fn read(p: &Path) -> Result<Tags> {
    let mut t = guarded(|| { let mut o = opened(p)?; o.decoder()?; let mut t = Tags { dur_ms: o.length().unwrap_or(0), ..Default::default() }; revisions(&mut o, &mut |m| note(&mut t, m)); Ok(t) })?;
    let name = stem(p); if let Some(c) = ID.captures(&name) { t.video = Some(c[1].to_string()); } t.cover |= beside(p).is_some();
    if t.title.is_empty() { let s = ID.replace(&name, ""); let s = NUMBER.replace(&s, ""); let s = s.replace('_', " "); match s.split_once(" - ") { Some((a, b)) if !a.trim().is_empty() && !b.trim().is_empty() => { if t.artist.is_empty() { t.artist = a.trim().into(); } t.title = b.trim().into(); } _ => t.title = s.trim().into() } if t.title.is_empty() { t.title = name; } }
    Ok(t)
}
/// A picture that lies next to the file: one with its name, or the one of the folder.
fn beside(p: &Path) -> Option<PathBuf> { let d = p.parent()?; let s = stem(p); [s.as_str(), "cover", "folder", "front", "Cover", "Folder"].iter().flat_map(|n| ["jpg", "png", "webp", "jpeg"].map(|e| d.join(format!("{n}.{e}")))).find(|f| f.is_file()) }
/// The picture of a file, no larger than asked for.
pub fn picture(p: &Path, size: u32) -> Option<Vec<u8>> {
    let mut best: Vec<u8> = vec![]; let _ = guarded(|| { let mut o = opened(p)?; revisions(&mut o, &mut |m| for v in m.visuals() { let front = v.usage == Some(symphonia::core::meta::StandardVisualKey::FrontCover); if best.is_empty() || front { best = v.data.to_vec(); } }); Ok(()) });
    if best.len() <= 64 { if let Some(f) = beside(p).filter(|f| f.metadata().is_ok_and(|m| m.len() < 40 << 20)) { /* A phone lets the program see that a picture is there, not what is in it. */ if let Ok(b) = std::fs::read(f) { best = b; } } }
    let made = || { let t = read(p).ok()?; let seed = if t.album.is_empty() { format!("{}|{}", t.artist, t.title) } else { format!("{}|{}", t.artist, t.album) }; drawn(&seed, size) }; if best.len() <= 64 { return made(); }
    guarded(|| { let mut r = image::ImageReader::new(std::io::Cursor::new(&best)).with_guessed_format()?; let mut l = image::Limits::default(); l.max_image_width = Some(12_000); l.max_image_height = Some(12_000); l.max_alloc = Some(256 << 20); r.limits(l);
        let i = r.decode()?; let i = if i.width().max(i.height()) > size { i.thumbnail(size, size) } else { i }; let mut out = std::io::Cursor::new(vec![]); i.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88))?; Ok(out.into_inner()) }).ok().or_else(made)
}
/// A sleeve for music without one: star trails round a pole. Hue, pole and trails follow from the name, so the songs of an album share theirs.
fn drawn(seed: &str, size: u32) -> Option<Vec<u8>> {
    use sha1::Digest; let h = sha1::Sha1::digest(seed.as_bytes()); let u = |i: usize| h[i % 20] as f32 / 255.0;
    let rgb = |hue: f32, s: f32, l: f32| { let f = |n: f32| { let k = (n + hue / 30.0).rem_euclid(12.0); l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) }; [f(0.0), f(8.0), f(4.0)] };
    let hue = (h[0] as f32 * 256.0 + h[1] as f32) / 65536.0 * 360.0; let (top, low, light) = (rgb(hue, 0.42, 0.15), rgb(hue + 34.0, 0.46, 0.3), rgb(hue + 18.0, 0.7, 0.82)); let pole = (0.2 + 0.6 * u(2), 0.52 + 0.4 * u(3)); let n = 30.0;
    let ring: Vec<[f32; 3]> = { let mut x = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) | 1; let mut r = move || { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (x % 10_000) as f32 / 10_000.0 }; (0..64).map(|_| [r() * std::f32::consts::TAU, 0.5 + 2.4 * r(), if r() < 0.18 { 0.0 } else { 0.25 + 0.75 * r() }]).collect() };
    let px = 1.0 / size as f32; let mix = |a: [f32; 3], b: [f32; 3], k: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
    let i = image::RgbImage::from_fn(size, size, |x, y| {
        let (x, y) = ((x as f32 + 0.5) * px, (y as f32 + 0.5) * px); let (dx, dy) = (x - pole.0, y - pole.1); let d = (dx * dx + dy * dy).sqrt(); let at = d * n; let [from, sweep, b] = ring[(at as usize).min(63)];
        let line = ((0.13 - (at.fract() - 0.5).abs()) / (n * px).max(0.02) + 0.5).clamp(0.0, 1.0); let a = (dy.atan2(dx) - from).rem_euclid(std::f32::consts::TAU); let on = if a < sweep { (a / 0.5).min(1.0) * ((sweep - a) * d / px).clamp(0.0, 1.0) } else { 0.0 };
        image::Rgb(mix(mix(top, low, y * y), light, line * on * b * 0.86).map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)) });
    let mut out = std::io::Cursor::new(vec![]); i.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)).ok()?; Some(out.into_inner())
}
/// Words that came with the file: an LRC file of the same name, or what is written inside.
pub fn words(p: &Path) -> Option<lyrics::Lyrics> {
    let text = std::fs::read(p.with_extension("lrc")).ok().filter(|b| b.len() < 1 << 20).map(|b| { let (t, _, bad) = encoding_rs::UTF_8.decode(&b); if !bad { return t.into_owned(); } mended(&b.iter().map(|c| *c as char).collect::<String>()) }).or_else(|| read(p).ok().map(|t| t.lyrics)).filter(|t| !t.trim().is_empty())?;
    let l = lyrics::parse_lrc(&text); if l.len() > 2 { return Some(lyrics::Lyrics { synced: true, lines: l, source: "LRC".into() }); }
    Some(lyrics::Lyrics { synced: false, lines: text.lines().map(|t| lyrics::Line { at: 0, text: t.trim().into() }).collect(), source: "LRC".into() })
}

/// The songs of the library by name, to find the one a file holds.
pub struct Shelf(HashMap<String, Vec<(String, String, u32, u8)>>);
impl Shelf {
    pub fn new(l: &[Track]) -> Self { let mut m: HashMap<String, Vec<_>> = HashMap::new(); taste::warm(l.iter()); for t in l { let k = taste::song_key(t); if own(&t.id) || t.dur == 0 || k.is_empty() { continue; } m.entry(k).or_default().push((t.id.clone(), taste::artist_key(t), t.dur, titles::kind(&t.title))); } Self(m) }
    /// Only the same recording counts: name, singer, kind of version and length have to agree.
    pub fn find(&self, t: &Track) -> Option<&str> {
        if t.dur == 0 { return None; } let (who, kind) = (taste::artist_key(t), titles::kind(&t.title)); if who.is_empty() { return None; }
        self.0.get(&taste::song_key(t))?.iter().filter(|x| x.3 == kind && x.2.abs_diff(t.dur) <= 3 && !x.1.is_empty() && (x.1 == who || (x.1.chars().count() > 1 && who.contains(&x.1)) || (who.chars().count() > 1 && x.1.contains(&who)))).min_by_key(|x| x.2.abs_diff(t.dur)).map(|x| x.0.as_str())
    }
}
/// The song a file holds, as the library knows it. Without a partner there it gets a number made of its own name, so it stays the same song when the file moves.
fn song(g: &Tags, shelf: &Shelf) -> Track {
    let mut t = Track { title: g.title.clone(), artist: g.artist.clone(), album: Some(g.album.clone()).filter(|a| !a.is_empty()), dur: (g.dur_ms as f64 / 1000.0).round() as u32, ..Default::default() };
    if let Some(v) = &g.video { t.id = v.clone(); t.video = true; t.cover = format!("https://i.ytimg.com/vi/{v}/hqdefault.jpg"); return t; }
    if let Some(id) = shelf.find(&t) { t.id = id.into(); return t; }
    use sha1::Digest; let key = format!("{}|{}|{}|{}", titles::norm(&g.title).iter().collect::<String>(), titles::norm(&g.artist).iter().collect::<String>(), titles::norm(&g.album).iter().collect::<String>(), t.dur);
    t.id = format!("~{}", sha1::Sha1::digest(key.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect::<String>()); t.cover = format!("file:{}", t.id); t
}

/// Where the sound of a song lies on this device.
#[derive(Clone, Debug, PartialEq)]
pub struct Place { pub path: PathBuf, pub dur_ms: u64, pub gain: Option<f32> }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found { pub files: usize, pub fresh: usize, pub gone: usize, pub bad: usize }
struct Seen { path: PathBuf, size: i64, at: i64 }
fn look(p: &Path) -> Option<Seen> { let m = p.metadata().ok().filter(|m| m.is_file())?; Some(Seen { path: p.into(), size: m.len() as i64, at: m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64 }) }
/// All sound files below a folder. Links are not followed, so no folder is entered twice.
fn walk(root: &Path) -> std::io::Result<Vec<Seen>> {
    let (mut out, mut todo) = (vec![], vec![(root.to_path_buf(), 0)]); let mut first = true;
    while let Some((d, deep)) = todo.pop() {
        let l = match std::fs::read_dir(&d) { Ok(l) => l, Err(e) if first => return Err(e), Err(_) => continue }; first = false;
        for e in l.flatten() { let n = e.file_name(); let n = n.to_string_lossy(); if n.starts_with('.') || n.starts_with('$') { continue; } let Ok(k) = e.file_type() else { continue }; let p = e.path();
            if k.is_dir() { if deep < 16 { todo.push((p, deep + 1)); } } else if k.is_file() && sound::KINDS.contains(&ext(&p).as_str()) { if let Some(s) = look(&p) { out.push(s); if out.len() >= 60_000 { return Ok(out); } } } }
    }
    Ok(out)
}
fn text(p: &Path) -> String { p.to_string_lossy().into_owned() }
/// One song saved for listening without a connection.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Kept { pub id: String, pub name: String, pub by: String, pub size: u64, pub dur: u32, pub at: i64 }
/// Read several files at once, but leave most of the computer alone.
fn read_all(l: &[Seen], tick: &(dyn Fn(usize, usize) + Sync)) -> Vec<Option<Tags>> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4); let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let mut out: Vec<(usize, Option<Tags>)> = std::thread::scope(|s| { let h: Vec<_> = (0..n.min(l.len())).map(|_| s.spawn(|| { let mut v = vec![]; while let Some(f) = { let i = next.fetch_add(1, Relaxed); l.get(i).map(|f| (i, f)) } { v.push((f.0, read(&f.1.path).ok())); let k = done.fetch_add(1, Relaxed) + 1; if k % 20 == 0 || k == l.len() { tick(k, l.len()); } } v })).collect(); h.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect() });
    out.sort_by_key(|x| x.0); let mut all = vec![None; l.len()]; for (i, t) in out { all[i] = t; } all
}
impl Db {
    fn write_files(&self, root: &str, l: &[Seen], tags: Vec<Option<Tags>>, shelf: &Shelf) -> Result<Vec<Option<Track>>> {
        let mut c = self.c.lock(); let tx = c.transaction()?; let mut out = vec![];
        for (f, g) in l.iter().zip(tags) {
            // A file that cannot be read is written down as well, without a song, so that it is not opened again every time.
            let t = g.as_ref().map(|g| song(g, shelf)); if let Some(t) = &t { let known = tx.query_row("SELECT 1 FROM tracks WHERE id=?1", [&t.id], |_| Ok(())).optional()?.is_some(); if !known || own(&t.id) { put_all(&tx, [t])?; } }
            tx.execute("INSERT INTO files VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(path) DO UPDATE SET id=excluded.id,size=excluded.size,at=excluded.at,dur=excluded.dur,gain=excluded.gain,no=excluded.no,root=CASE WHEN excluded.root='' THEN root ELSE excluded.root END",
                params![text(&f.path), t.as_ref().map_or("", |t| &t.id), f.size, f.at, g.as_ref().map_or(0, |g| g.dur_ms as i64), g.as_ref().and_then(|g| g.gain), g.as_ref().map_or(0, |g| g.no), root])?; out.push(t);
        }
        tx.commit()?; Ok(out)
    }
    /// Bring what is known about a folder up to date. Files that did not change are not opened.
    pub fn scan(&self, root: &Path, tick: &(dyn Fn(usize, usize) + Sync)) -> Result<Found> {
        let l = walk(root)?; let at = text(root);
        let known: HashMap<String, (i64, i64)> = { let c = self.c.lock(); let mut s = c.prepare("SELECT path,size,at FROM files WHERE root=?1")?; let v = s.query_map([&at], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?; v };
        let here: HashSet<String> = l.iter().map(|f| text(&f.path)).collect(); let files = l.len(); let fresh: Vec<Seen> = l.into_iter().filter(|f| known.get(&text(&f.path)) != Some(&(f.size, f.at))).collect(); let shelf = Shelf::new(&self.own_tracks()?);
        let mut bad = 0; for part in fresh.chunks(400) { let n = tick_from(&fresh, part); let tags = read_all(part, &|k, _| tick(n + k, fresh.len())); bad += tags.iter().filter(|t| t.is_none()).count(); self.write_files(&at, part, tags, &shelf)?; }
        let gone: Vec<&String> = known.keys().filter(|p| !here.contains(*p)).collect(); { let mut c = self.c.lock(); let tx = c.transaction()?; for p in &gone { tx.execute("DELETE FROM files WHERE path=?1", [p])?; } tx.commit()?; }
        self.rematch(&shelf)?; Ok(Found { files, fresh: fresh.len(), gone: gone.len(), bad })
    }
    /// A song that has come into the library since then takes over its file, as long as nothing was written down about the file's own song.
    fn rematch(&self, shelf: &Shelf) -> Result<()> {
        let l: Vec<Track> = self.list("WHERE t.id LIKE '~%' AND t.id NOT IN (SELECT id FROM likes UNION SELECT id FROM entries UNION SELECT id FROM plays)", [])?; let mut c = self.c.lock(); let tx = c.transaction()?;
        for t in l { if let Some(id) = shelf.find(&t) { tx.execute("UPDATE files SET id=?1 WHERE id=?2", [id, &t.id])?; } }
        // Songs of files that are gone leave no trace, unless the person did something with them.
        tx.execute("DELETE FROM tracks WHERE id LIKE '~%' AND id NOT IN (SELECT id FROM files UNION SELECT id FROM likes UNION SELECT id FROM entries UNION SELECT id FROM plays)", [])?; tx.commit()?; Ok(())
    }
    /// Files that were opened one by one, in the order given. Those that cannot be read are left out.
    pub fn take_files(&self, l: &[PathBuf]) -> Result<Vec<Track>> {
        let seen: Vec<Seen> = l.iter().filter_map(|p| look(p)).collect(); let known: Vec<Option<Track>> = { let ids: Vec<Option<String>> = { let c = self.c.lock(); seen.iter().map(|f| c.query_row("SELECT id FROM files WHERE path=?1 AND size=?2 AND at=?3 AND id<>''", params![text(&f.path), f.size, f.at], |r| r.get(0)).optional()).collect::<rusqlite::Result<_>>()? }; let m = self.get(&ids.iter().flatten().cloned().collect::<Vec<_>>())?; ids.into_iter().map(|i| i.and_then(|i| m.get(&i).cloned())).collect() };
        let (mut out, mut new, mut at) = (known, vec![], vec![]); for (i, f) in seen.into_iter().enumerate() { if out[i].is_none() { new.push(f); at.push(i); } }
        if !new.is_empty() { let shelf = Shelf::new(&self.own_tracks()?); let tags = read_all(&new, &|_, _| {}); let got = self.write_files("", &new, tags, &shelf)?; let m = self.get(&got.iter().flatten().map(|t| t.id.clone()).collect::<Vec<_>>())?; for (i, t) in at.into_iter().zip(got) { out[i] = t.and_then(|t| m.get(&t.id).cloned()); } }
        Ok(out.into_iter().flatten().collect())
    }
    /// Every song with a file. Of several files the largest is used.
    pub fn places(&self) -> Result<HashMap<String, Place>> { let c = self.c.lock(); let mut s = c.prepare("SELECT id,path,dur,gain FROM files WHERE id<>'' ORDER BY size")?; let v = s.query_map([], |r| Ok((r.get(0)?, Place { path: PathBuf::from(r.get::<_, String>(1)?), dur_ms: r.get::<_, i64>(2)? as u64, gain: r.get(3)? })))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    /// The songs of the folders, album by album.
    pub fn filed(&self) -> Result<Vec<(Track, String)>> {
        let l: Vec<(String, String)> = { let c = self.c.lock(); let mut s = c.prepare("SELECT f.id,f.root,f.path,f.no FROM files f JOIN tracks t ON t.id=f.id WHERE f.root<>'' ORDER BY t.album IS NULL,t.album,f.no,f.path")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; v }; let m = self.get(&l.iter().map(|x| x.0.clone()).collect::<Vec<_>>())?;
        let mut seen = HashSet::new(); Ok(l.into_iter().filter(|x| seen.insert(x.0.clone())).filter_map(|(i, r)| Some((m.get(&i)?.clone(), r))).collect())
    }
    pub fn file_counts(&self) -> Result<HashMap<String, usize>> { let c = self.c.lock(); let mut s = c.prepare("SELECT root,COUNT(DISTINCT id) FROM files WHERE root<>'' AND id<>'' GROUP BY root")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    pub fn drop_root(&self, root: &Path) -> Result<()> { self.c.lock().execute("DELETE FROM files WHERE root=?1", [text(root)])?; self.rematch(&Shelf(HashMap::new())) }
    /// A song saved for listening without a connection. It lives beside the cache, outside every folder of the person's,
    /// so it is not listed as one of their folders but plays like any file they own.
    pub fn add_download(&self, id: &str, path: &Path, size: i64, at: i64, dur_ms: i64, gain: Option<f32>) -> Result<()> {
        let existed = { let c = self.c.lock(); let n: i64 = c.query_row("SELECT COUNT(*) FROM files WHERE path=?1", [text(path)], |r| r.get(0))?; c.execute("INSERT INTO files(path,id,size,at,dur,gain,no,root) VALUES(?1,?2,?3,?4,?5,?6,0,'') ON CONFLICT(path) DO UPDATE SET id=excluded.id,size=excluded.size,at=excluded.at,dur=excluded.dur,gain=excluded.gain,no=0,root=''",
            params![text(path), id, size, at, dur_ms, gain])?; n };
        if existed == 0 { self.stir.store(true, std::sync::atomic::Ordering::Relaxed); }
        Ok(())
    }
    /// Ids of the songs saved for listening without a connection, in the folder given.
    pub fn saved_ids(&self, dir: &Path) -> Result<Vec<String>> {
        let c = self.c.lock(); let mut s = c.prepare("SELECT id,path FROM files WHERE root='' AND id<>''")?;
        let l = s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(l.into_iter().filter(|(_, p)| Path::new(p).starts_with(dir)).map(|(id, _)| id).collect())
    }
    /// Forget the saved copies of a song in the folder given, and hand back the files to delete.
    pub fn drop_downloads(&self, dir: &Path, id: &str) -> Result<Vec<PathBuf>> {
        let c = self.c.lock(); let mut s = c.prepare("SELECT path FROM files WHERE root='' AND id=?1")?;
        let paths: Vec<PathBuf> = s.query_map([id], |r| r.get::<_, String>(0))?.filter_map(|p| p.ok()).map(PathBuf::from).filter(|p| p.starts_with(dir)).collect();
        for p in &paths { c.execute("DELETE FROM files WHERE path=?1", [text(p)])?; }
        if !paths.is_empty() { self.stir.store(true, std::sync::atomic::Ordering::Relaxed); }
        Ok(paths)
    }
    /// The songs saved for listening without a connection in the folder given, newest first.
    pub fn downloads(&self, dir: &Path) -> Result<Vec<Kept>> {
        let c = self.c.lock();
        let mut s = c.prepare("SELECT f.id,COALESCE(NULLIF(t.title,''),f.id),COALESCE(t.artist,''),f.size,COALESCE(t.dur,f.dur/1000),f.at,f.path FROM files f LEFT JOIN tracks t ON t.id=f.id WHERE f.root='' AND f.id<>'' ORDER BY f.at DESC,f.path")?;
        let l: Vec<(String, String, String, i64, i64, i64, String)> = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(l.into_iter().filter(|x| Path::new(&x.6).starts_with(dir)).map(|(id, name, by, size, dur, at, _)| Kept { id, name, by, size: size.max(0) as u64, dur: dur.max(0) as u32, at }).collect())
    }
    pub fn set_gain(&self, p: &Path, g: f32) -> Result<()> { self.c.lock().execute("UPDATE files SET gain=?2 WHERE path=?1", params![text(p), g])?; Ok(()) }
}
fn tick_from(all: &[Seen], part: &[Seen]) -> usize { (part.as_ptr() as usize - all.as_ptr() as usize) / std::mem::size_of::<Seen>() }
/// Names in the order a person would count them: 2 before 10.
fn natural(s: &str) -> Vec<(u64, String)> { let mut out = vec![]; let mut c = s.chars().peekable(); while c.peek().is_some() { let mut w = String::new(); while let Some(x) = c.next_if(|x| !x.is_ascii_digit()) { w.extend(x.to_lowercase()); } let mut n = 0u64; while let Some(x) = c.next_if(char::is_ascii_digit) { n = n.saturating_mul(10).saturating_add(x as u64 - 48); } out.push((n, w)); } out.iter_mut().for_each(|x| x.0 = x.0.min(u64::MAX - 1)); out }
/// What opening these files and folders should play: the files, or everything inside the folders.
pub fn spread(l: &[PathBuf]) -> Vec<PathBuf> { let mut out = vec![]; for p in l { if p.is_dir() { let mut v: Vec<PathBuf> = walk(p).unwrap_or_default().into_iter().map(|f| f.path).collect(); v.sort_by_cached_key(|p| (p.parent().map(text), order(p))); out.extend(v); } else if plays(p) { out.push(p.clone()); } } out.truncate(3000); out }
/// Files that arrived one after another, in the order of their names.
pub fn sorted(mut l: Vec<PathBuf>) -> Vec<PathBuf> { l.sort_by_cached_key(|p| (p.parent().map(text), order(p))); l.dedup(); l }
fn order(p: &Path) -> Vec<(String, u64)> { natural(&stem(p)).into_iter().map(|(n, w)| (w, n)).collect() }
/// The other files in the folder of this one, in order, beginning with those behind it.
pub fn neighbours(p: &Path) -> Vec<PathBuf> { let Some(d) = p.parent() else { return vec![] }; let mut l: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| sound::KINDS.contains(&ext(f).as_str()) && f.is_file()).collect(); l.sort_by_cached_key(|p| order(p)); match l.iter().position(|f| f == p) { Some(i) => l.drain(..=i).for_each(drop), None => {} } l.truncate(300); l }

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: &str, title: &str, artist: &str, dur: u32) -> Track { Track { id: id.into(), title: title.into(), artist: artist.into(), dur, ..Default::default() } }
    #[test]
    fn only_the_same_recording_matches() {
        let s = Shelf::new(&[t("aaaaaaaaaaa", "River Lamp", "Ada Finch", 200), t("bbbbbbbbbbb", "River Lamp", "Other Band", 200), t("ccccccccccc", "River Lamp (Live)", "Ada Finch", 200), t("~x", "Only Here", "Ada Finch", 100)]);
        assert_eq!(s.find(&t("", "River Lamp", "Ada Finch", 202)), Some("aaaaaaaaaaa")); assert_eq!(s.find(&t("", "River Lamp", "Ada Finch", 230)), None); assert_eq!(s.find(&t("", "River Lamp", "", 200)), None);
        assert_eq!(s.find(&t("", "River Lamp", "Somebody", 200)), None); assert_eq!(s.find(&t("", "River Lamp (Live)", "Ada Finch", 201)), Some("ccccccccccc")); assert_eq!(s.find(&t("", "Only Here", "Ada Finch", 100)), None);
    }
    #[test]
    fn old_writing_is_mended() {
        let wrong = |s: &str, e: &'static encoding_rs::Encoding| e.encode(s).0.iter().map(|b| *b as char).collect::<String>();
        for s in ["夜空中最亮的星", "河邊的燈火", "我們的愛情故事"] { assert_eq!(mended(&wrong(s, encoding_rs::BIG5)), s, "big5"); } for s in ["夜空中最亮的星", "河边的灯火", "我们的爱情故事"] { assert_eq!(mended(&wrong(s, encoding_rs::GBK)), s, "gbk"); }
        for s in ["Beyoncé", "Sigur Rós", "Café del Mar", "Motörhead", "Ænima", "夜空", "Für Elise à la façon", "Déjà Vu"] { assert_eq!(mended(s), s); }
    }
    #[test]
    fn names_and_order() {
        let p = |s: &str| ID.captures(s).map(|c| c[1].to_string()); assert_eq!(p("A song [E52qnW59iEE]").as_deref(), Some("E52qnW59iEE")); assert_eq!(p("A song [Live]"), None); assert_eq!(LINK.captures("https://www.youtube.com/watch?v=E52qnW59iEE").map(|c| c[1].to_string()).as_deref(), Some("E52qnW59iEE"));
        assert_eq!(NUMBER.replace("07. River", ""), "River"); assert_eq!(NUMBER.replace("7 Years", ""), "7 Years"); let mut l = ["10 b", "2 a", "1 c"].map(|s| PathBuf::from(format!("{s}.mp3"))); l.sort_by_cached_key(|p| order(p)); assert_eq!(l.map(|p| stem(&p)), ["1 c", "2 a", "10 b"]);
    }
}
