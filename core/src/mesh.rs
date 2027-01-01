//! One library on several devices. Every single thing the person made is a mark with the time it last changed; the later change wins.
//! A device hands out everything it knows, and taking in the same thing twice changes nothing, so the order in which devices meet does not matter.
use crate::{db::{add_list, put_all, Db}, model::Track, now_ms};
use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashMap, HashSet}, sync::atomic::Ordering::Relaxed};

/// What a mark says. The first letters tell the kind:
/// `l:` a like, `b:` a block, `m:` a small note (own lyrics, own marks, names of blocked singers), `p:` a playlist, `c:` its cover, `e:` a song in it, `a:` a song put aside, `d:` an answer to "which of the two", `s:` a setting.
type Marks = BTreeMap<String, (i64, Option<String>)>;
/// The settings that describe a taste rather than a device, with the values they start from.
const TASTE: [(&str, fn() -> Value); 5] = [("explore", || json!(0.3)), ("autoplay", || json!(true)), ("weave", || json!(6)), ("best", || json!("")), ("heed", || json!(1))];
/// The form of the documents. A device that does not know a newer one leaves it alone.
pub const FORM: u64 = 1;
const DAY: i64 = 86_400_000;

/// What came in from elsewhere and has to be shown.
#[derive(Default, Debug, PartialEq, Clone)]
pub struct Touched { pub library: bool, pub aside: bool, pub plays: usize, /// Settings that changed, by name.
    pub settings: Vec<(String, Value)>, /// A document was written by a newer version of the program.
    pub newer: bool }
impl Touched { pub fn any(&self) -> bool { self.library || self.aside || self.plays > 0 || !self.settings.is_empty() } }

/// Notes that belong to the library.
pub(crate) fn personal(k: &str) -> bool { ["me:", "ol:", "by:", "pc:"].iter().any(|p| k.starts_with(p)) || ["aside", "duels", "settings", "remote"].contains(&k) }
fn num(x: f64) -> Value { json!((x * 1000.0).round() / 1000.0) }
fn plain(id: &str) -> bool { (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') }
fn read<T: serde::de::DeserializeOwned>(c: &Connection, k: &str) -> Result<Option<T>> { Ok(c.query_row("SELECT v FROM kv WHERE k=?1", [k], |r| r.get::<_, String>(0)).optional()?.and_then(|s| serde_json::from_str(&s).ok())) }
fn write(c: &Connection, k: &str, v: &str) -> Result<()> { c.execute("INSERT INTO kv VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v", [k, v])?; Ok(()) }

/// Everything the library holds now, with the time a thing carries by itself.
fn named(c: &Connection, me: &str) -> Result<()> {
    // A list has one name everywhere. One that came from the account is named after it, so that two devices signed in to the same account mean the same list.
    let remote: HashMap<String, i64> = read(c, "remote")?.unwrap_or_default(); let by: HashMap<i64, &String> = remote.iter().map(|(a, i)| (*i, a)).collect();
    let new: Vec<(i64, i64)> = { let mut s = c.prepare_cached("SELECT id,at FROM playlists WHERE id NOT IN (SELECT list FROM uids)")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; v };
    for (id, at) in new { use sha1::Digest;
        let own = || sha1::Sha1::digest(format!("{me} {id} {at}")).iter().take(10).map(|b| format!("{b:02x}")).collect::<String>();
        let uid = by.get(&id).map(|a| format!("r.{a}")).filter(|u| c.query_row("SELECT 1 FROM uids WHERE uid=?1", [u], |_| Ok(())).optional().is_ok_and(|x| x.is_none())).unwrap_or_else(own);
        c.execute("INSERT OR IGNORE INTO uids VALUES(?1,?2)", params![id, uid])?; }
    Ok(())
}
fn present(c: &Connection, me: &str) -> Result<BTreeMap<String, (i64, String)>> {
    named(c, me)?; let mut m = BTreeMap::new();
    let mut each = |q: &str, f: &mut dyn FnMut(&rusqlite::Row) -> rusqlite::Result<(String, i64, String)>| -> Result<()> { let mut s = c.prepare_cached(q)?; let mut r = s.query([])?; while let Some(x) = r.next()? { let (k, at, v) = f(x)?; m.insert(k, (at, v)); } Ok(()) };
    each("SELECT id,at,weight FROM likes", &mut |r| { let at: i64 = r.get(1)?; Ok((format!("l:{}", r.get::<_, String>(0)?), at, json!([at, num(r.get(2)?)]).to_string())) })?;
    each("SELECT id,at FROM blocks", &mut |r| { let at: i64 = r.get(1)?; Ok((format!("b:{}", r.get::<_, String>(0)?), at, at.to_string())) })?;
    each("SELECT k,v FROM kv WHERE k LIKE 'me:%' OR k LIKE 'ol:%' OR k LIKE 'by:%'", &mut |r| Ok((format!("m:{}", r.get::<_, String>(0)?), 1, r.get(1)?)))?;
    each("SELECT u.uid,p.at,p.name FROM playlists p JOIN uids u ON u.list=p.id", &mut |r| { let at: i64 = r.get(1)?; Ok((format!("p:{}", r.get::<_, String>(0)?), at, json!([at, r.get::<_, String>(2)?]).to_string())) })?;
    each("SELECT u.uid,p.at,k.v FROM playlists p JOIN uids u ON u.list=p.id JOIN kv k ON k.k='pc:'||p.id", &mut |r| Ok((format!("c:{}", r.get::<_, String>(0)?), r.get(1)?, r.get(2)?)))?;
    each("SELECT u.uid,p.at,e.id,e.pos FROM entries e JOIN playlists p ON p.id=e.list JOIN uids u ON u.list=p.id", &mut |r| Ok((format!("e:{}:{}", r.get::<_, String>(0)?, r.get::<_, String>(2)?), r.get(1)?, r.get::<_, i64>(3)?.to_string())))?;
    for t in read::<Vec<Track>>(c, "aside")?.unwrap_or_default() { m.insert(format!("a:{}", t.id), (1, "1".into())); }
    for (a, b, x) in read::<Vec<crate::love::Duel>>(c, "duels")?.unwrap_or_default() { let k = if a < b { json!([a, b]) } else { json!([b, a]) }; m.insert(format!("d:{k}"), (1, json!([a, b, x]).to_string())); }
    if let Some(s) = read::<Value>(c, "settings")? { for (k, d) in TASTE { let v = &s[k]; let v = v.as_f64().filter(|_| !v.is_u64()).map_or(v.clone(), num); if !v.is_null() && v != d() { m.insert(format!("s:{k}"), (1, v.to_string())); } } }
    // A song that exists only as a file here means nothing to another device. The names of blocked singers may hold any sign.
    m.retain(|k, _| k.starts_with("m:by:") || !k.contains('~')); Ok(m)
}
fn marks(c: &Connection) -> Result<Marks> { let mut s = c.prepare_cached("SELECT k,at,v FROM marks")?; let v = s.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
fn set(c: &Connection, m: &mut Marks, k: &str, at: i64, v: Option<String>) -> Result<()> { c.prepare_cached("INSERT INTO marks VALUES(?1,?2,?3) ON CONFLICT(k) DO UPDATE SET at=excluded.at,v=excluded.v")?.execute(params![k, at, v])?; m.insert(k.into(), (at, v)); Ok(()) }
/// Compare the library with what was written down about it, and note what the person changed since. Returns how many changes there were.
fn note(c: &Connection, m: &mut Marks, me: &str) -> Result<usize> {
    // The first time, things keep the age they have. Later on a change happened now, and always after the change it replaces.
    let first = read::<i64>(c, "meshed")?.is_none(); let now = now_ms(); let here = present(c, me)?; let mut n = 0;
    for (k, (at, v)) in &here { match m.get(k) { Some((_, Some(old))) if old == v => {} old => { let at = if first && old.is_none() { (*at).clamp(1, now) } else { now.max(old.map_or(0, |o| o.0 + 1)) }; set(c, m, k, at, Some(v.clone()))?; n += 1; } } }
    let gone: Vec<(String, i64)> = m.iter().filter(|(k, (_, v))| v.is_some() && !here.contains_key(*k)).map(|(k, (at, _))| (k.clone(), *at)).collect();
    for (k, at) in gone {
        // Back at the value it starts from is a value too.
        let v = k.strip_prefix("s:").and_then(|k| TASTE.iter().find(|x| x.0 == k)).map(|x| x.1().to_string()); if v.is_some() && m[&k].1 == v { continue; }
        set(c, m, &k, now.max(at + 1), v)?; n += 1; }
    if first { write(c, "meshed", &now.to_string())?; } Ok(n)
}
/// Whether a mark can be what it claims to be. Nothing is bent into shape: that would look like a change made here.
fn fits(k: &str, v: &str) -> bool {
    let Some((kind, id)) = k.split_once(':') else { return false }; if k.len() > 600 || v.len() > 500_000 { return false; }
    let pair = || serde_json::from_str::<(i64, Value)>(v).ok().filter(|x| crate::sane(x.0));
    match kind {
        "l" => plain(id) && pair().and_then(|x| x.1.as_f64()).is_some_and(|w| (0.0..=1.0).contains(&w) && num(w) == json!(w)),
        "b" => v.parse().is_ok_and(crate::sane) && (plain(id) || id.starts_with("by:")),
        "m" => ["me:", "ol:", "by:"].iter().any(|p| id.starts_with(p)),
        "p" => pair().is_some_and(|x| x.1.is_string()), "c" => v.starts_with("data:image/") && v.len() <= 400_000,
        "e" => id.rsplit_once(':').is_some_and(|(u, t)| !u.is_empty() && plain(t)) && v.parse::<i64>().is_ok(),
        "a" => plain(id) && v == "1", "d" => serde_json::from_str::<crate::love::Duel>(v).is_ok(),
        "s" => match id { "explore" => v.parse::<f64>().is_ok_and(|x| (0.0..=1.0).contains(&x)), "autoplay" => v == "true" || v == "false", "weave" => v.parse::<u8>().is_ok_and(|x| x <= 50), "heed" => v.parse::<u8>().is_ok_and(|x| x <= 2), "best" => serde_json::from_str::<String>(v).is_ok_and(|x| x.len() <= 100), _ => false },
        _ => false,
    }
}

/// What one device hands to the others.
#[derive(Default)]
pub struct Bundle { pub name: &'static str, /// The same for two devices that know the same.
    pub hash: String, pub body: Value }

/// What people call the list of the songs they love most.
const BEST: [&str; 14] = ["喜歡", "喜欢", "最愛", "最爱", "我的最愛", "我的最爱", "favorites", "favourites", "favorite songs", "favourite songs", "my favorites", "my favourites", "お気に入り", "好きな曲"];
impl Db {
    /// The name a playlist has on every device.
    pub fn list_name(&self, id: i64) -> Result<String> { let me = self.device()?; let c = self.c.lock(); named(&c, &me)?; Ok(c.query_row("SELECT uid FROM uids WHERE list=?1", [id], |r| r.get(0))?) }
    /// The playlist that holds the songs loved most: the chosen one, or one that is called so. `-` stands for none.
    pub fn best_list(&self, chosen: &str) -> Result<Option<i64>> {
        if chosen == "-" { return Ok(None); } let all = self.playlists()?;
        if !chosen.is_empty() {
            let by = { let c = self.c.lock(); c.query_row("SELECT list FROM uids WHERE uid=?1", [chosen], |r| r.get::<_, i64>(0)).optional()? };
            // Two devices that find they hold the same list agree on one name for it, so the number is kept as well.
            if let Some(i) = by.or_else(|| self.kv("best").and_then(|s| s.parse().ok())).filter(|i| all.iter().any(|p| p.id == *i)) { return Ok(Some(i)); }
        }
        Ok(all.iter().filter(|p| p.count > 0 && BEST.contains(&p.name.trim().to_lowercase().as_str())).max_by_key(|p| p.count).map(|p| p.id))
    }
    /// A number of this device's own, made once.
    pub fn device(&self) -> Result<String> {
        if let Some(d) = self.kv("device").filter(|d| d.len() == 16 && plain(d)) { return Ok(d); }
        let d: String = self.c.lock().query_row("SELECT lower(hex(randomblob(8)))", [], |r| r.get(0))?; self.set_kv("device", &d)?; Ok(d)
    }
    /// Whether anything of the person's changed since the last look.
    pub fn stirred(&self) -> bool { self.stir.load(Relaxed) }
    /// Take in what other devices know and note what changed here. With nothing to take in it only does the latter. All of it happens or nothing.
    pub fn mesh(&self, from: &[Value]) -> Result<Touched> {
        let me = self.device()?; let mut t = Touched::default(); let mut c = self.c.lock(); let tx = c.transaction()?;
        let mut m = marks(&tx)?; note(&tx, &mut m, &me)?;
        for b in from { if b["v"].as_u64().is_none_or(|v| v > FORM) { t.newer = true; continue; } take(&tx, &mut m, b, &mut t)?; }
        if !from.is_empty() { note(&tx, &mut m, &me)?; }
        tx.commit()?; self.stir.store(false, Relaxed); Ok(t)
    }
    /// Everything this device knows: the marks, the plays of earlier months and the plays of this one. Only the last changes with every song.
    pub fn bundles(&self) -> Result<Vec<Bundle>> {
        use sha1::Digest; let c = self.c.lock(); let hash = |v: &Value| sha1::Sha1::digest(v.to_string()).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let turn: i64 = c.query_row("SELECT CAST(strftime('%s','now','start of month') AS INTEGER)*1000", [], |r| r.get(0))?;
        let m: Vec<Value> = marks(&c)?.into_iter().map(|(k, (at, v))| json!([k, at, v])).collect(); let m = json!(m);
        let plays = |q: &str| -> Result<Value> { let mut s = c.prepare_cached(q)?; let v: Vec<Value> = s.query_map([turn], |r| Ok(json!([r.get::<_, String>(0)?, r.get::<_, i64>(1)?, num(r.get(2)?)])))?.collect::<rusqlite::Result<_>>()?; Ok(json!(v)) };
        let (old, new) = (plays("SELECT id,at,frac FROM plays WHERE at<?1 AND id NOT LIKE '~%' ORDER BY at,id")?, plays("SELECT id,at,frac FROM plays WHERE at>=?1 AND id NOT LIKE '~%' ORDER BY at,id")?); drop(c);
        let pack = |name, key: &str, l: Value| -> Result<Bundle> {
            let ids: HashSet<String> = l.as_array().into_iter().flatten().filter_map(|x| { let s = x[0].as_str()?; Some(if key == "plays" { s } else if x[2].is_null() { return None } else if let Some(i) = s.strip_prefix("l:").or(s.strip_prefix("a:")).or(s.strip_prefix("b:")) { i } else if s.starts_with("e:") { s.rsplit(':').next()? } else { return None }.to_string()) }).collect();
            let mut ids: Vec<String> = ids.into_iter().collect(); ids.sort(); let t = self.get(&ids)?; let t: Vec<&Track> = ids.iter().filter_map(|i| t.get(i)).collect();
            Ok(Bundle { name, hash: hash(&l), body: json!({"v": FORM, key: l, "tracks": t}) }) };
        Ok(vec![pack("lib", "marks", m)?, pack("old", "plays", old)?, pack("new", "plays", new)?])
    }
}

fn take(c: &Connection, m: &mut Marks, b: &Value, t: &mut Touched) -> Result<()> {
    let Some(_) = b.as_object() else { bail!("format") }; let now = now_ms();
    // What is known here about a song stays.
    { let known: HashSet<String> = { let mut s = c.prepare_cached("SELECT id FROM tracks")?; let v = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; v };
      let new: Vec<Track> = b["tracks"].as_array().into_iter().flatten().filter_map(|x| serde_json::from_value::<Track>(x.clone()).ok()).filter(|x| plain(&x.id) && !known.contains(&x.id)).collect(); put_all(c, &new)?; }
    let known = |id: &str| -> Result<bool> { Ok(c.prepare_cached("SELECT 1 FROM tracks WHERE id=?1")?.query_row([id], |_| Ok(())).optional()?.is_some()) };
    for x in b["plays"].as_array().into_iter().flatten() {
        let (Some(id), Some(at), Some(f)) = (x[0].as_str(), x[1].as_i64(), x[2].as_f64()) else { continue }; if !crate::sane(at) || !(0.0..=1.0).contains(&f) || !known(id)? { continue; }
        t.plays += c.prepare_cached("INSERT OR IGNORE INTO plays VALUES(?1,?2,?3)")?.execute(params![id, at, f])?;
    }
    // Only what is newer than what is known here. Lists come before their songs.
    let mut l: Vec<(String, i64, Option<String>)> = b["marks"].as_array().into_iter().flatten().filter_map(|x| Some((x[0].as_str()?.to_string(), x[1].as_i64()?, x[2].as_str().map(String::from))))
        .filter(|(k, at, v)| *at >= 1 && *at <= now + DAY && v.as_deref().is_none_or(|v| fits(k, v)) && m.get(k).is_none_or(|(a, w)| (*at, v) > (*a, w))).collect();
    if l.is_empty() { return Ok(()); } l.sort_by_key(|x| (!x.0.starts_with("p:"), x.0.clone()));
    let there: HashSet<String> = b["marks"].as_array().into_iter().flatten().filter(|x| !x[2].is_null()).filter_map(|x| x[0].as_str()).filter(|k| k.starts_with("p:")).map(|k| k[2..].to_string()).collect();
    let songs = |u: &str| -> HashSet<&str> { let p = format!("e:{u}:"); b["marks"].as_array().into_iter().flatten().filter(|x| !x[2].is_null()).filter_map(|x| x[0].as_str()?.strip_prefix(&p)).collect() };
    let list = |u: &str| -> Result<Option<i64>> { Ok(c.prepare_cached("SELECT p.id FROM playlists p JOIN uids u ON u.list=p.id WHERE u.uid=?1")?.query_row([u], |r| r.get(0)).optional()?) };
    let mut aside: Option<Vec<Track>> = None; let mut duels: Option<Vec<crate::love::Duel>> = None;
    for (k, at, v) in l {
        let (kind, id) = k.split_once(':').unwrap_or(("", "")); let w = v.as_deref();
        match (kind, w) {
            ("l", Some(w)) => { if !known(id)? { continue; } let (d, x): (i64, f64) = serde_json::from_str(w)?; c.execute("INSERT INTO likes VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET at=excluded.at,weight=excluded.weight", params![id, d, x])?; t.library = true; }
            ("l", None) => { c.execute("DELETE FROM likes WHERE id=?1", [id])?; t.library = true; }
            ("b", Some(w)) => { c.execute("INSERT INTO blocks VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET at=excluded.at", params![id, w.parse::<i64>()?])?; t.library = true; }
            ("b", None) => { c.execute("DELETE FROM blocks WHERE id=?1", [id])?; t.library = true; }
            ("m", Some(w)) => write(c, id, w)?, ("m", None) => { if !["me:", "ol:", "by:"].iter().any(|p| id.starts_with(p)) { continue; } c.execute("DELETE FROM kv WHERE k=?1", [id])?; }
            ("p", Some(w)) => {
                let (d, name): (i64, String) = serde_json::from_str(w)?; t.library = true;
                if let Some(i) = list(id)? { c.execute("UPDATE playlists SET name=?2,at=?3 WHERE id=?1", params![i, name, d])?; } else {
                    // The same list was brought to both devices by hand before they knew each other: it stays one list, under the smaller of the two names.
                    let mine: Vec<(i64, String)> = { let mut s = c.prepare_cached("SELECT p.id,u.uid FROM playlists p JOIN uids u ON u.list=p.id WHERE p.name=?1")?; let v = s.query_map([&name], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; v }; let theirs = songs(id); let mut twin = None;
                    for (i, u) in mine { if there.contains(&u) || theirs.is_empty() { continue; } let ours: Vec<String> = { let mut s = c.prepare_cached("SELECT id FROM entries WHERE list=?1")?; let v = s.query_map([i], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; v }; if ours.len() == theirs.len() && ours.iter().all(|x| theirs.contains(x.as_str())) { twin = Some((i, u)); break; } }
                    match twin {
                        Some((_, u)) if u.as_str() < id => { set(c, m, &k, now.max(at + 1), None)?; continue; }
                        Some((i, _)) => { c.execute("DELETE FROM uids WHERE uid=?1", [id])?; c.execute("UPDATE uids SET uid=?2 WHERE list=?1", params![i, id])?; c.execute("UPDATE playlists SET at=?2 WHERE id=?1", params![i, d])?; }
                        None => {
                            // One that was deleted here and is back elsewhere gets its number back.
                            let i = match c.query_row("SELECT list FROM uids WHERE uid=?1", [id], |r| r.get::<_, i64>(0)).optional()? { Some(i) => { c.execute("INSERT INTO playlists VALUES(?1,?2,?3)", params![i, name, d])?; c.execute("DELETE FROM kv WHERE k='gone:'||?1", [i])?; i } None => { let i = add_list(c, &name, d)?; c.execute("INSERT INTO uids VALUES(?1,?2)", params![i, id])?; i } };
                            if let Some(a) = id.strip_prefix("r.") { let mut r: HashMap<String, i64> = read(c, "remote")?.unwrap_or_default(); r.insert(a.into(), i); write(c, "remote", &serde_json::to_string(&r)?)?; }
                        }
                    }
                }
            }
            ("p", None) => { t.library = true;
                if let Some(i) = list(id)? { crate::db::drop_list(c, i)?; }
                // Deleted elsewhere: the account must not bring it back here.
                else if let Some(a) = id.strip_prefix("r.") { let mut r: HashMap<String, i64> = read(c, "remote")?.unwrap_or_default(); if !r.contains_key(a) { r.insert(a.into(), 0); write(c, "remote", &serde_json::to_string(&r)?)?; } } }
            ("c", w) => if let Some(i) = list(id)? { match w { Some(w) => write(c, &format!("pc:{i}"), w)?, None => { c.execute("DELETE FROM kv WHERE k='pc:'||?1", [i])?; } } t.library = true; },
            ("e", w) => { let Some((u, s)) = id.rsplit_once(':') else { continue }; if let Some(i) = list(u)? { match w { Some(w) => { if !known(s)? { continue; } c.prepare_cached("INSERT INTO entries VALUES(?1,?2,?3) ON CONFLICT(list,id) DO UPDATE SET pos=excluded.pos")?.execute(params![i, s, w.parse::<i64>()?])?; } None => { c.execute("DELETE FROM entries WHERE list=?1 AND id=?2", params![i, s])?; } } t.library = true; } }
            ("a", w) => { if aside.is_none() { aside = Some(read(c, "aside")?.unwrap_or_default()); } let l = aside.as_mut().unwrap(); if w.is_none() { l.retain(|x| x.id != id); } else if !l.iter().any(|x| x.id == id) { let Some(x) = b["tracks"].as_array().into_iter().flatten().find(|x| x["id"] == id).and_then(|x| serde_json::from_value(x.clone()).ok()) else { continue }; l.push(x); } t.aside = true; }
            ("d", w) => { if duels.is_none() { duels = Some(read(c, "duels")?.unwrap_or_default()); } let l = duels.as_mut().unwrap(); let key = |d: &crate::love::Duel| if d.0 < d.1 { json!([d.0, d.1]) } else { json!([d.1, d.0]) }.to_string(); l.retain(|d| key(d) != id); if let Some(w) = w { let d: crate::love::Duel = serde_json::from_str(w)?; if key(&d) != id { continue; } l.push(d); } t.library = true; }
            ("s", Some(w)) => { let mut s: Value = read(c, "settings")?.unwrap_or_else(|| json!({})); let x: Value = serde_json::from_str(w)?; s[id] = x.clone(); write(c, "settings", &s.to_string())?; t.settings.push((id.into(), x)); }
            _ => continue,
        }
        set(c, m, &k, at, v)?;
    }
    if let Some(l) = aside { write(c, "aside", &serde_json::to_string(&l)?)?; } if let Some(l) = duels { write(c, "duels", &serde_json::to_string(&l)?)?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(i: &str) -> Track { Track { id: i.into(), title: format!("t{i}"), artist: "x".into(), dur: 200, ..Default::default() } }
    fn out(d: &Db) -> Vec<Value> { d.mesh(&[]).unwrap(); d.bundles().unwrap().into_iter().map(|b| b.body).collect() }
    fn hashes(d: &Db) -> Vec<String> { d.mesh(&[]).unwrap(); d.bundles().unwrap().into_iter().map(|b| b.hash).collect() }
    fn meet(l: &[&Db]) { for _ in 0..3 { for a in l { for b in l { if !std::ptr::eq(*a, *b) { b.mesh(&out(a)).unwrap(); } } } } }
    /// What a person sees, without the numbers that differ between devices.
    fn seen(d: &Db) -> Value {
        let ids = |l: Vec<Track>| l.into_iter().map(|t| t.id).collect::<Vec<_>>(); let mut like = ids(d.liked().unwrap()); like.sort(); let mut no = d.blocked().unwrap(); no.sort(); let mut put: Vec<String> = d.kv("aside").and_then(|s| serde_json::from_str::<Vec<Track>>(&s).ok()).map(ids).unwrap_or_default(); put.sort();
        let mut p: Vec<Value> = d.playlists().unwrap().iter().map(|p| json!([p.name, ids(d.playlist(p.id).unwrap())])).collect(); p.sort_by_key(|x| x.to_string()); let mut n = d.plays().unwrap(); n.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
        json!({"like": like, "no": no, "lists": p, "plays": n, "aside": put, "words": d.kv("ol:a")})
    }
    #[test]
    fn two_libraries_become_one() {
        let (a, b) = (Db::memory().unwrap(), Db::memory().unwrap());
        // Before they knew each other nothing is missing, it is only not known yet.
        a.like(&song("a"), true, 1.0, 1000).unwrap(); b.like(&song("b"), true, 0.6, 2000).unwrap(); a.played(&song("p"), 5000, 0.9).unwrap(); let l = a.new_playlist("night").unwrap(); a.add_to(l, &[song("a"), song("c")]).unwrap(); a.set_kv(&format!("pc:{l}"), "data:image/png;x").unwrap();
        meet(&[&a, &b]); assert_eq!(seen(&a), seen(&b)); assert_eq!(b.liked().unwrap().len(), 2); assert_eq!((b.like_of("a").unwrap(), b.playlists().unwrap()[0].cover.as_str()), (Some((1000, 1.0)), "data:image/png;x"));
        // Both change the same list without seeing each other: both changes stay.
        let m = b.playlists().unwrap()[0].id; a.add_to(l, &[song("d")]).unwrap(); b.add_to(m, &[song("e")]).unwrap(); b.remove_from(m, "a").unwrap(); b.rename_playlist(m, "late").unwrap(); a.like(&song("b"), false, 1.0, 0).unwrap();
        meet(&[&a, &b]); assert_eq!(seen(&a), seen(&b)); let mut s: Vec<String> = a.playlist(l).unwrap().into_iter().map(|t| t.id).collect(); s.sort(); assert_eq!(s, ["c", "d", "e"]); assert_eq!(a.playlists().unwrap()[0].name, "late"); assert!(!b.is_liked("b").unwrap());
        // Liked again later wins over taken back, although the like carries its old day.
        std::thread::sleep(std::time::Duration::from_millis(3)); b.like(&song("b"), true, 1.0, 2000).unwrap(); meet(&[&a, &b]); assert!(a.is_liked("b").unwrap());
        // A list deleted on one device can be brought back on the other.
        a.delete_playlist(l).unwrap(); meet(&[&a, &b]); assert!(b.playlists().unwrap().is_empty()); assert!(b.regain(m).unwrap()); std::thread::sleep(std::time::Duration::from_millis(3)); meet(&[&a, &b]); assert_eq!(a.playlist(l).unwrap().len(), 3); assert!(a.gone().unwrap().is_empty());
    }
    #[test]
    fn the_same_list_brought_to_both_stays_one() {
        let (a, b) = (Db::memory().unwrap(), Db::memory().unwrap()); for d in [&a, &b] { let l = d.new_playlist("mix").unwrap(); d.add_to(l, &[song("a"), song("b")]).unwrap(); } meet(&[&a, &b]); assert_eq!((a.playlists().unwrap().len(), b.playlists().unwrap().len()), (1, 1)); assert_eq!(seen(&a), seen(&b));
        // Two equal lists somebody made on purpose are still two everywhere.
        let l = a.new_playlist("mix").unwrap(); a.add_to(l, &[song("a"), song("b")]).unwrap(); meet(&[&a, &b]); assert_eq!((a.playlists().unwrap().len(), b.playlists().unwrap().len()), (2, 2));
        // A playlist of the account is known as such on the other device, and stays deleted there.
        let c = a.merge_list("VL1", "mine", &[song("q")]).unwrap().unwrap(); meet(&[&a, &b]); assert_eq!(b.playlists().unwrap().len(), 3); let n = b.merge_list("VL1", "mine", &[song("q"), song("r")]).unwrap().unwrap(); assert_eq!((b.playlists().unwrap().len(), b.playlist(n).unwrap().len()), (3, 2));
        a.delete_playlist(c).unwrap(); let d = Db::memory().unwrap(); meet(&[&a, &b, &d]); assert_eq!(b.merge_list("VL1", "mine", &[song("q")]).unwrap(), None); assert_eq!(d.merge_list("VL1", "mine", &[song("q")]).unwrap(), None);
        a.like(&song("z"), true, 1.0, 9).unwrap(); meet(&[&a, &d]); a.like(&song("z"), false, 1.0, 9).unwrap(); meet(&[&a, &d]); assert_eq!(d.merge_likes(&[song("z")]).unwrap(), 0);
    }
    #[test]
    fn nonsense_is_left_out() {
        let d = Db::memory().unwrap(); d.like(&song("a"), true, 1.0, 5).unwrap(); out(&d); let far = now_ms() + 9 * DAY;
        let t = d.mesh(&[json!({"v": 1, "marks": [["l:a", far, null], ["l:no", 9, "[5,1.0]"], ["l:a b", 9, "[5,1.0]"], ["m:settings", 9, "{}"], ["m:settings", 9, null], ["s:weave", 9, "900"], ["x", 9, "1"], ["p:q", 9, "oops"], [1, 2, 3], ["e:q:a", 9, "1"]], "plays": [["a", far, 1.0], ["a", 5, 7.0], ["none", 5, 1.0]], "tracks": [{"id": "../x"}, 5]}), json!({"v": 2, "marks": [["l:a", 9, null]]})]).unwrap();
        assert!(t.newer && t.plays == 0 && t.settings.is_empty()); assert!(d.is_liked("a").unwrap() && d.liked().unwrap().len() == 1 && d.playlists().unwrap().is_empty() && d.plays().unwrap().is_empty()); assert!(d.mesh(&[json!([1])]).unwrap().newer);
        // Settings of taste travel, others do not, and going back to the first value travels too.
        let e = Db::memory().unwrap(); e.set_kv("settings", r#"{"volume":0.1,"explore":0.35,"weave":4}"#).unwrap(); let t = d.mesh(&out(&e)).unwrap(); assert_eq!(t.settings.len(), 2); assert_eq!(d.kv("settings").unwrap(), r#"{"explore":0.35,"weave":4}"#);
        e.set_kv("settings", r#"{"volume":0.1,"explore":0.3,"weave":4}"#).unwrap(); assert_eq!(d.mesh(&out(&e)).unwrap().settings, [("explore".to_string(), json!(0.3))]); meet(&[&d, &e]); assert_eq!(hashes(&d), hashes(&e));
    }
    #[test]
    fn any_order_ends_the_same() {
        for seed in 1..=60u64 {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15); let mut r = move |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 11) % n };
            let l: Vec<Db> = (0..3).map(|_| Db::memory().unwrap()).collect(); let ids = ["a", "b", "c", "d", "e", "f"]; let mut desk: Vec<Vec<Value>> = vec![vec![]; 3];
            for _ in 0..120 {
                let k = r(3) as usize; let d = &l[k]; let t = song(ids[r(6) as usize]); let p = d.playlists().unwrap(); let some = (!p.is_empty()).then(|| p[r(p.len() as u64) as usize].id);
                match r(15) {
                    0 | 1 => d.like(&t, true, [0.6, 1.0][r(2) as usize], 1000 + r(50) as i64).unwrap(), 2 => d.like(&t, false, 1.0, 0).unwrap(), 3 => { d.put(&[t.clone()]).unwrap(); d.block(&t.id, r(2) == 0).unwrap() }
                    4 => { let n = d.new_playlist(["m", "n"][r(2) as usize]).unwrap(); d.add_to(n, &[t]).unwrap() } 5 | 6 => if let Some(p) = some { d.add_to(p, &[t]).unwrap() }, 7 => if let Some(p) = some { d.remove_from(p, &t.id).unwrap() }, 8 => if let Some(p) = some { d.reorder(p, &t.id, r(4) as usize).unwrap() },
                    9 => if let Some(p) = some { if r(3) == 0 { d.delete_playlist(p).unwrap() } else { d.rename_playlist(p, ["m", "n", "o"][r(3) as usize]).unwrap() } }, 10 => if let Some(g) = d.gone().unwrap().first() { d.regain(g.0).unwrap(); },
                    11 => { d.played(&t, 1000 + r(900) as i64, [0.1, 1.0][r(2) as usize]).unwrap(); } 12 => d.set_kv("aside", &serde_json::to_string(&[t]).unwrap()).unwrap(), 13 => if r(2) == 0 { d.set_kv("ol:a", &r(9).to_string()).unwrap() } else { d.drop_kv("ol:a").unwrap() },
                    // Each device leaves what it knows on the shared desk and reads what lies there, however old.
                    _ => { desk[k] = out(d); let from = desk[r(3) as usize].clone(); d.mesh(&from).unwrap(); }
                }
            }
            meet(&[&l[0], &l[1], &l[2]]); let (a, b, c) = (seen(&l[0]), seen(&l[1]), seen(&l[2])); assert_eq!(a, b, "seed {seed}"); assert_eq!(b, c, "seed {seed}");
            // Now everybody knows the same, and looking again finds nothing to say.
            let h = hashes(&l[0]); assert_eq!(h, hashes(&l[1]), "seed {seed}"); assert_eq!(h, hashes(&l[2]), "seed {seed}"); std::thread::sleep(std::time::Duration::from_millis(2)); assert_eq!(h, hashes(&l[0])); assert!(!l[0].mesh(&out(&l[2])).unwrap().any());
        }
    }
}
