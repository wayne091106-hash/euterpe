//! Keeping a library whole: merging with an account, export and import, daily copies.
use crate::{db::Db, import::Report, model::Track, now_ms, titles};
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

type Ids = HashSet<String>;
fn ids(t: &[Track]) -> Ids { t.iter().map(|t| t.id.clone()).collect() }
/// What belongs to the person in the small store: marks, own lyrics, songs put aside, settings and what is known about the account.
const OWN: &str = "k='settings' OR k='aside' OR k='heard' OR k='r:likes' OR k LIKE 'me:%' OR k LIKE 'ol:%' OR k LIKE 'by:%' OR k LIKE 'r:VL%'";

impl Db {
    // Merging. What the account held last time is remembered: a song that was there then and is missing here was taken away by the person.
    pub(crate) fn seen(&self, k: &str) -> Option<Ids> { serde_json::from_str(&self.kv(k)?).ok() }
    fn see(&self, k: &str, now: Ids) -> Result<()> { self.set_kv(k, &serde_json::to_string(&now)?) }
    /// A like that was taken back, here or on another device.
    fn dropped(&self, id: &str) -> bool { self.c.lock().query_row("SELECT 1 FROM marks WHERE k='l:'||?1 AND v IS NULL", [id], |_| Ok(())).is_ok() }
    /// Take over likes that are new in the account. `account` comes newest first. Returns how many were added.
    pub fn merge_likes(&self, account: &[Track]) -> Result<usize> {
        let have: Ids = { let c = self.c.lock(); let mut s = c.prepare("SELECT id FROM likes")?; let v = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; v };
        let known = self.seen("r:likes"); let now = ids(account);
        // Libraries synced before there was a memory: only what stands above the first known song can be new.
        let gone = match &known { Some(k) => k.clone(), None if self.kv("synced").is_some() => ids(&account[account.iter().position(|t| have.contains(&t.id)).unwrap_or(0)..]), None => Ids::new() };
        let (base, mut n) = (now_ms(), 0); for (i, t) in account.iter().enumerate() { if !have.contains(&t.id) && !gone.contains(&t.id) && !self.dropped(&t.id) && self.bring(t, 0.6, base - i as i64)? { n += 1; } }
        // A list that suddenly is much shorter was probably cut off on the way.
        let now = if now.len() * 2 < gone.len() { &now | &gone } else { now }; self.see("r:likes", now)?; Ok(n)
    }
    /// Take over what is new in one of the account's playlists. A playlist deleted here stays deleted.
    pub fn merge_list(&self, account: &str, title: &str, ts: &[Track]) -> Result<Option<i64>> {
        let mut map: HashMap<String, i64> = self.kv("remote").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); let (k, now) = (format!("r:{account}"), ids(ts));
        let Some(&id) = map.get(account) else { let id = self.new_playlist(title)?; self.add_to(id, ts)?; map.insert(account.into(), id); self.set_kv("remote", &serde_json::to_string(&map)?)?; self.see(&k, now)?; return Ok(Some(id)) };
        if self.c.lock().query_row("SELECT 1 FROM playlists WHERE id=?1", [id], |_| Ok(())).optional()?.is_none() { return Ok(None); }
        let have = ids(&self.playlist(id)?);
        let gone = match self.seen(&k) { Some(g) => g, None => {
            // Before there was a memory, the number of a deleted list could go to a new one. A list that shares nothing with the account's is not its copy.
            if !have.is_empty() && have.is_disjoint(&now) { map.insert(account.into(), 0); self.set_kv("remote", &serde_json::to_string(&map)?)?; return Ok(None); }
            match ts.iter().rposition(|t| have.contains(&t.id)) { Some(i) => ids(&ts[..=i]), None => now.clone() } } };
        let new: Vec<Track> = ts.iter().filter(|t| !have.contains(&t.id) && !gone.contains(&t.id)).cloned().collect(); if !new.is_empty() { self.add_to(id, &new)?; }
        let now = if now.len() * 2 < gone.len() { &now | &gone } else { now }; self.see(&k, now)?; Ok(Some(id))
    }

    /// Everything the person made, in one document. Session cookies are never part of the library.
    pub fn dump(&self) -> Result<Value> {
        let map: HashMap<String, i64> = self.kv("remote").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let lists = self.playlists()?.into_iter().map(|p| Ok(json!({"name": p.name, "at": self.c.lock().query_row("SELECT at FROM playlists WHERE id=?1", [p.id], |r| r.get::<_, i64>(0))?, "cover": self.kv(&format!("pc:{}", p.id)), "account": map.iter().find(|x| *x.1 == p.id).map(|x| x.0), "tracks": self.playlist(p.id)?}))).collect::<Result<Vec<_>>>()?;
        let there: HashSet<i64> = self.playlists()?.iter().map(|p| p.id).collect(); let gone: Vec<&String> = map.iter().filter(|x| !there.contains(x.1)).map(|x| x.0).collect();
        let rest = self.own_tracks()?; let plays = self.plays()?; let c = self.c.lock();
        let marks = |q: &str| -> Result<Vec<(String, i64, f64)>> { let mut s = c.prepare(q)?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v) };
        let likes = marks("SELECT id,at,weight FROM likes ORDER BY at DESC,rowid")?; let blocks = marks("SELECT id,at,0.0 FROM blocks ORDER BY at")?;
        let kept: serde_json::Map<String, Value> = { let mut s = c.prepare(&format!("SELECT k,v FROM kv WHERE {OWN} ORDER BY k"))?; let v = s.query_map([], |r| Ok((r.get(0)?, Value::String(r.get(1)?))))?.collect::<rusqlite::Result<_>>()?; v };
        Ok(json!({"app": "Euterpe", "v": 2, "at": now_ms(), "tracks": rest, "liked": likes, "blocked": blocks.iter().map(|b| (&b.0, b.1)).collect::<Vec<_>>(), "playlists": lists, "gone": gone, "plays": plays, "kept": kept}))
    }
    /// Bring an exported library in. What is already here wins; nothing is removed. All of it or nothing.
    pub fn restore(&self, v: &Value) -> Result<Report> {
        if v["app"] != "Euterpe" { bail!("format"); } let mut rep = Report::default(); let list = |v: &Value| -> Vec<Track> { v.as_array().into_iter().flatten().filter_map(|t| serde_json::from_value::<Track>(t.clone()).ok()).filter(|t| (1..=64).contains(&t.id.len()) && t.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).collect() };
        // The first version of the export wrote whole songs where the second has only their marks.
        let old = list(&v["liked"]); let lists: Vec<(&Value, Vec<Track>)> = v["playlists"].as_array().into_iter().flatten().map(|p| (p, list(&p["tracks"]))).collect();
        let have = self.playlists()?.into_iter().map(|p| Ok((p.name, self.playlist(p.id)?.into_iter().map(|t| t.id).collect::<Vec<_>>()))).collect::<Result<Vec<_>>>()?;
        let mut c = self.c.lock(); let tx = c.transaction()?; crate::db::put_all(&tx, list(&v["tracks"]).iter().chain(&old).chain(lists.iter().flat_map(|l| &l.1)))?;
        { let known = |id: &str| -> Result<bool> { Ok(tx.prepare_cached("SELECT 1 FROM tracks WHERE id=?1")?.query_row([id], |_| Ok(())).optional()?.is_some()) };
          // Moments that cannot be and shares above one would spoil every sum later on.
          let row = |x: &Value| Some((x[0].as_str()?.to_string(), x[1].as_i64().filter(|t| crate::sane(*t))?, x[2].as_f64().unwrap_or(1.0).clamp(0.0, 1.0)));
          for x in v["blocked"].as_array().into_iter().flatten().filter_map(row) { tx.execute("INSERT OR IGNORE INTO blocks SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM likes WHERE id=?1)", params![x.0, x.1])?; }
          let base = v["at"].as_i64().filter(|t| crate::sane(*t)).unwrap_or_else(now_ms); let likes = v["liked"].as_array().into_iter().flatten().filter_map(row).chain(old.iter().enumerate().map(|(i, t)| (t.id.clone(), base - i as i64, 1.0)));
          for x in likes { if known(&x.0)? { rep.added += tx.execute("INSERT OR IGNORE INTO likes VALUES(?1,?2,?3)", params![x.0, x.1, x.2])?; } else { rep.missed.push(x.0); } }
          for x in v["plays"].as_array().into_iter().flatten().filter_map(row) { if known(&x.0)? { rep.plays += tx.execute("INSERT OR IGNORE INTO plays VALUES(?1,?2,?3)", params![x.0, x.1, x.2])?; } }
          if let Some(m) = v["kept"].as_object() { for (k, x) in m { if let Some(x) = x.as_str() { tx.execute(&format!("INSERT OR IGNORE INTO kv SELECT k,v FROM (SELECT ?1 k,?2 v) WHERE {OWN}"), [k, x])?; } } }
          let mut map: HashMap<String, i64> = tx.query_row("SELECT v FROM kv WHERE k='remote'", [], |r| r.get::<_, String>(0)).optional()?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
          for g in v["gone"].as_array().into_iter().flatten().filter_map(|g| g.as_str()) { map.entry(g.into()).or_insert(0); }
          // Oldest first, so the numbers keep the order in which the lists were made.
          for (p, ts) in lists.iter().rev() {
              let name = p["name"].as_str().unwrap_or(""); if have.iter().any(|h| h.0 == name && h.1.iter().eq(ts.iter().map(|t| &t.id))) { continue; }
              let id = crate::db::add_list(&tx, name, p["at"].as_i64().filter(|t| crate::sane(*t)).unwrap_or(base))?; for (i, t) in ts.iter().enumerate() { tx.execute("INSERT OR IGNORE INTO entries VALUES(?1,?2,?3)", params![id, t.id, i as i64 + 1])?; } rep.lists += 1;
              if let Some(c) = p["cover"].as_str().filter(|c| c.starts_with("data:image/") && c.len() <= 400_000) { tx.execute("INSERT OR REPLACE INTO kv VALUES(?1,?2)", params![format!("pc:{id}"), c])?; }
              if let Some(a) = p["account"].as_str() { map.entry(a.into()).or_insert(id); }
          }
          if !map.is_empty() { tx.execute("INSERT OR REPLACE INTO kv VALUES('remote',?1)", [serde_json::to_string(&map)?])?; } }
        tx.commit()?; Ok(rep)
    }

    /// The most heard artists since a moment, counting songs that were heard at least half way: name, plays, picture of their most played song.
    pub fn top_artists(&self, since: i64, n: usize) -> Result<Vec<(String, u32, String)>> {
        let l: Vec<(String, u32)> = { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT id,COUNT(*) FROM plays WHERE frac>=0.5 AND at>?1 GROUP BY id ORDER BY 2 DESC,1")?; let v = s.query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; v };
        let m = self.get(&l.iter().map(|x| x.0.clone()).collect::<Vec<_>>())?; let mut by: HashMap<String, (u32, String)> = HashMap::new();
        for (id, k) in l { if let Some(t) = m.get(&id) { by.entry(titles::clean(&t.title, &t.artist, t.video).by).or_insert((0, t.cover.clone())).0 += k; } }
        by.remove(""); let mut v: Vec<_> = by.into_iter().map(|(a, (k, c))| (a, k, c)).collect(); v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0))); v.truncate(n); Ok(v)
    }
    /// Drop saved pages nobody has opened for long. Lyrics are kept for a year.
    pub fn tidy(&self) -> Result<usize> {
        let c = self.c.lock(); let old = |d: i64| now_ms() - d * 86_400_000;
        c.execute("DELETE FROM kv WHERE k LIKE 'gone:%' AND (NOT json_valid(v) OR COALESCE(json_extract(v,'$.gone'),0) < ?1)", [old(30)])?;
        let n = c.execute("DELETE FROM kv WHERE k LIKE 'em:%' AND (NOT json_valid(v) OR COALESCE(json_extract(v,'$.at'),0) < ?1)", [old(30)])?;
        Ok(n + c.execute("DELETE FROM kv WHERE k LIKE 'k:%' AND (NOT json_valid(v) OR COALESCE(json_extract(v,'$[0]'),0) < CASE WHEN k LIKE 'k:l:%' THEN ?1 ELSE ?2 END)", [old(365), old(60)])?)
    }

    // Copies.
    /// Open the library in `dir`. A damaged one is set aside and the newest good copy takes its place; then the second value says from when it is, or 0 when there was none.
    pub fn open_kept(dir: &Path) -> Result<(Db, Option<i64>)> {
        let f = dir.join("library.db"); let hurt = |e: &anyhow::Error| matches!(e.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()), Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)) || e.to_string() == "damaged";
        let sound = |f: &Path| -> Result<Db> { if std::fs::metadata(f).is_ok_and(|m| m.len() == 0) || !whole(f)? { bail!("damaged"); } Db::open(f) };
        // A library that is gone although there are copies of it: an earlier rescue did not finish.
        if f.exists() || copies(dir).is_empty() { match sound(&f) { Ok(d) => return Ok((d, None)), Err(e) if !hurt(&e) => return Err(e), _ => {} } }
        let at = now_ms(); for x in ["", "-wal", "-shm"] { let p = dir.join(format!("library.db{x}")); if p.exists() { std::fs::rename(&p, dir.join(format!("damaged-{at}.db{x}")))?; } }
        for c in copies(dir) { let part = dir.join("library.part"); std::fs::copy(&c, &part)?; std::fs::rename(&part, &f)?; if let Ok(d) = sound(&f) { let t = std::fs::metadata(&c)?.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_millis() as i64; return Ok((d, Some(t))); } for x in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(dir.join(format!("library.db{x}"))); } }
        Ok((Db::open(&f)?, Some(0)))
    }
    /// One copy a day, the last three are kept. Returns whether one was made.
    pub fn copy_daily(&self, dir: &Path) -> Result<bool> {
        let to = dir.join("backup"); std::fs::create_dir_all(&to)?;
        let tmp = to.join("new.part"); let _ = std::fs::remove_file(&tmp);
        let f = { let c = self.c.lock(); let day: String = c.query_row("SELECT strftime('%Y%m%d','now','localtime')", [], |r| r.get(0))?; let f = to.join(format!("library-{day}.db"));
            // An empty library must not push the good copies out.
            if f.exists() || c.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get::<_, i64>(0))? == 0 { return Ok(false); } c.execute("VACUUM INTO ?1", [tmp.to_str().context("path")?])?; f };
        if !whole(&tmp)? { let _ = std::fs::remove_file(&tmp); bail!("damaged"); } std::fs::rename(&tmp, f)?; for c in copies(dir).into_iter().skip(3) { let _ = std::fs::remove_file(c); } Ok(true)
    }
}
fn whole(f: &Path) -> Result<bool> { Ok(Connection::open(f)?.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0))? == "ok") }
/// Daily copies, newest first.
fn copies(dir: &Path) -> Vec<PathBuf> {
    // A copy dated after tomorrow was made while the clock was wrong: it counts as the oldest.
    let last: String = Connection::open_in_memory().and_then(|c| c.query_row("SELECT 'library-' || strftime('%Y%m%d','now','+1 day') || '.db'", [], |r| r.get(0))).unwrap_or_default(); let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("backup")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("library-") && n.ends_with(".db"))).collect(); v.sort_by_key(|p| (name(p) <= last, name(p))); v.reverse(); v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(i: &str) -> Track { Track { id: i.into(), title: format!("song {i}"), artist: "x".into(), dur: 200, cover: "c".into(), ..Default::default() } }
    fn ts(s: &str) -> Vec<Track> { s.split_whitespace().map(t).collect() }
    fn names(l: Vec<Track>) -> String { l.into_iter().map(|t| t.id).collect::<Vec<_>>().join(" ") }
    struct Rng(u64); impl Rng { fn below(&mut self, n: u64) -> u64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (self.0 >> 33) % n } }

    #[test]
    fn what_was_taken_away_stays_away() {
        let d = Db::memory().unwrap(); assert_eq!(d.merge_likes(&ts("c b a")).unwrap(), 3); assert_eq!(names(d.liked().unwrap()), "c b a");
        d.like(&t("b"), false, 1.0, 1).unwrap(); d.block("a", true).unwrap(); std::thread::sleep(std::time::Duration::from_millis(20)); assert_eq!(d.merge_likes(&ts("d c b a")).unwrap(), 1); assert_eq!(names(d.liked().unwrap()), "d c"); assert!(d.signals().unwrap()["a"].blocked);
        // Undoing the block brings the like back as it was.
        d.block("a", false).unwrap(); assert_eq!(names(d.liked().unwrap()), "d c a");
        // A blocked song that turns up in the account for the first time stays blocked.
        d.put(&ts("z")).unwrap(); d.block("z", true).unwrap(); assert_eq!(d.merge_likes(&ts("z d c b a")).unwrap(), 0); assert!(!d.is_liked("z").unwrap());
        // A library from before the memory existed.
        let d = Db::memory().unwrap(); for x in ts("b d") { d.like(&x, true, 0.6, 1).unwrap(); } d.set_kv("synced", "1").unwrap(); assert_eq!(d.merge_likes(&ts("e d c b a")).unwrap(), 1); assert!(d.is_liked("e").unwrap() && !d.is_liked("c").unwrap() && !d.is_liked("a").unwrap());
    }
    #[test]
    fn synced_playlists_keep_their_distance() {
        let d = Db::memory().unwrap(); let id = d.merge_list("VL1", "one", &ts("a b c")).unwrap().unwrap(); d.set_kv(&format!("pc:{id}"), "data:image/x").unwrap(); d.remove_from(id, "b").unwrap(); d.add_to(id, &ts("m")).unwrap();
        d.merge_list("VL1", "one", &ts("a b c d")).unwrap(); assert_eq!(names(d.playlist(id).unwrap()), "a c m d");
        d.delete_playlist(id).unwrap(); let mine = d.new_playlist("mine").unwrap(); assert_ne!(mine, id); assert_eq!(d.playlists().unwrap()[0].cover, "");
        assert_eq!(d.merge_list("VL1", "one", &ts("a b c d e")).unwrap(), None); assert!(d.playlist(mine).unwrap().is_empty()); assert!(d.merge_list("VL2", "two", &ts("q")).unwrap().is_some()); assert_eq!(d.playlists().unwrap().len(), 2);
        // Left over from before: the number points at a list of the person's own.
        let d = Db::memory().unwrap(); let mine = d.new_playlist("mine").unwrap(); d.add_to(mine, &ts("p q")).unwrap(); d.set_kv("remote", &format!("{{\"VL1\":{mine}}}")).unwrap(); assert_eq!(d.merge_list("VL1", "one", &ts("a b")).unwrap(), None); assert_eq!(names(d.playlist(mine).unwrap()), "p q");
    }
    #[test]
    fn a_thousand_histories() {
        let mut r = Rng(7);
        for _ in 0..1000 {
            let d = Db::memory().unwrap(); let (mut acc, mut removed, mut own): (Vec<Track>, Ids, HashMap<i64, Ids>) = (vec![], Ids::new(), HashMap::new()); let mut lists: Vec<(String, Vec<Track>)> = vec![]; let mut dead: HashSet<String> = HashSet::new();
            for step in 0..30 {
                let x = t(&format!("s{}", r.below(12)));
                match r.below(8) {
                    0 => if !acc.contains(&x) { acc.insert(0, x) }, 1 => if d.is_liked(&x.id).unwrap() { d.like(&x, false, 1.0, step).unwrap(); if acc.contains(&x) && d.seen("r:likes").is_some_and(|s| s.contains(&x.id)) { removed.insert(x.id); } },
                    2 => { d.like(&x, true, 1.0, step).unwrap(); removed.remove(&x.id); } 3 => { let id = d.new_playlist("own").unwrap(); d.add_to(id, &[x.clone()]).unwrap(); own.insert(id, ids(&[x])); }
                    4 => lists.push((format!("VL{}", lists.len()), vec![x])), 5 => if !lists.is_empty() { let i = r.below(lists.len() as u64) as usize; if !lists[i].1.contains(&x) { lists[i].1.push(x); } },
                    6 => if let Some(p) = d.playlists().unwrap().first() { let id = p.id; d.delete_playlist(id).unwrap(); own.remove(&id); let m: HashMap<String, i64> = d.kv("remote").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); if let Some(k) = m.iter().find(|x| *x.1 == id) { dead.insert(k.0.clone()); } },
                    _ => {
                        let sync = |d: &Db| { d.merge_likes(&acc).unwrap(); for (k, l) in &lists { d.merge_list(k, "theirs", l).unwrap(); } }; sync(&d);
                        for i in &removed { assert!(!d.is_liked(i).unwrap(), "{i} came back"); } for (id, l) in &own { assert_eq!(&ids(&d.playlist(*id).unwrap()), l); }
                        let shown = d.playlists().unwrap(); assert_eq!(shown.iter().filter(|p| p.name == "theirs").count(), lists.iter().filter(|l| !dead.contains(&l.0)).count());
                        let a = d.dump().unwrap(); sync(&d); let b = d.dump().unwrap(); for k in ["liked", "playlists", "blocked"] { assert_eq!(a[k], b[k]); }
                    }
                }
            }
        }
    }
    #[test]
    fn an_export_comes_back_whole() {
        let d = Db::memory().unwrap(); for (i, x) in ts("a b c d").iter().enumerate() { d.like(x, true, 0.5, 1000 + i as i64).unwrap(); } d.block("b", true).unwrap(); d.put(&ts("w")).unwrap(); d.block("w", true).unwrap(); d.played(&t("p"), 5, 0.9).unwrap(); d.played(&t("a"), 6, 0.1).unwrap();
        let l = d.merge_list("VL9", "list", &ts("c q a")).unwrap().unwrap(); d.set_kv(&format!("pc:{l}"), "data:image/png;x").unwrap(); let k = d.merge_list("VL8", "gone", &ts("c")).unwrap().unwrap(); d.delete_playlist(k).unwrap(); d.new_playlist("empty").unwrap(); for (k, v) in [("me:a", "{\"from\":5}"), ("ol:a", "{}"), ("settings", "{\"volume\":0.3}"), ("k:charts", "[1,2]")] { d.set_kv(k, v).unwrap(); }
        let mut v = d.dump().unwrap(); let text = serde_json::to_string(&v).unwrap(); let e = Db::memory().unwrap(); e.new_playlist("before").unwrap(); let r = e.restore(&serde_json::from_str(&text).unwrap()).unwrap(); assert_eq!((r.added, r.plays, r.lists, r.missed.len()), (4, 2, 2, 0)); let r = e.restore(&v).unwrap(); assert_eq!((r.added, r.plays, r.lists), (0, 0, 0)); assert!(e.kv("k:charts").is_none());
        let b = e.playlists().unwrap().iter().find(|p| p.name == "before").unwrap().id; e.delete_playlist(b).unwrap(); let mut w = e.dump().unwrap(); for x in [&mut v, &mut w] { x["at"] = json!(0); } assert_eq!(v, w);
        assert_eq!(e.merge_list("VL8", "gone", &ts("c")).unwrap(), None); assert!(e.merge_list("VL9", "list", &ts("c q a r")).unwrap().is_some()); assert_eq!(e.playlists().unwrap().len(), 2);
        // The first version of the format, and files that are something else.
        let o = json!({"app": "Euterpe", "at": 5000, "liked": ts("a b"), "playlists": [{"name": "l", "tracks": ts("b c")}], "plays": [["a", 7, 1.0], ["unknown", 8, 1.0]]}); let e = Db::memory().unwrap(); let r = e.restore(&o).unwrap(); assert_eq!((r.added, r.plays, r.lists), (2, 1, 1)); assert_eq!(names(e.liked().unwrap()), "a b"); assert!(e.restore(&json!({"a": 1})).is_err());
        assert!(crate::import::file(&Default::default(), &e, "x.json", &text, &|_, _, _| {}).unwrap().added > 0);
    }
    #[test]
    fn a_damaged_library_is_replaced_by_its_copy() {
        let dir = std::env::temp_dir().join(format!("keep-{}", now_ms())); std::fs::create_dir_all(dir.join("backup")).unwrap(); let f = dir.join("library.db");
        let (d, r) = Db::open_kept(&dir).unwrap(); assert_eq!(r, None); assert!(!d.copy_daily(&dir).unwrap()); for x in 0..3000 { d.like(&t(&format!("s{x}")), true, 1.0, x).unwrap(); }
        for k in ["20200101", "20200102", "20200103", "20200104"] { std::fs::write(dir.join(format!("backup/library-{k}.db")), "old").unwrap(); } assert!(d.copy_daily(&dir).unwrap()); assert!(!d.copy_daily(&dir).unwrap()); assert_eq!(copies(&dir).len(), 3); drop(d);
        for kind in 0..3 {
            let b = std::fs::read(&f).unwrap(); let mut x = b.clone(); match kind { 0 => x = b"not a library".to_vec(), 1 => x.clear(), _ => { let n = x.len(); for i in (4096..n).step_by(3) { x[i] = 0xa5; } } } std::fs::write(&f, &x).unwrap(); for s in ["-wal", "-shm"] { let _ = std::fs::remove_file(dir.join(format!("library.db{s}"))); }
            let (d, r) = Db::open_kept(&dir).unwrap(); assert!(r.unwrap() > 0, "kind {kind}"); assert_eq!(d.liked().unwrap().len(), 3000); drop(d); let (_, r) = Db::open_kept(&dir).unwrap(); assert_eq!(r, None);
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("damaged-")).count(), 3);
        // Every copy bad as well: an empty library, not a dead program.
        for c in copies(&dir) { std::fs::write(c, "bad").unwrap(); } std::fs::write(&f, "bad").unwrap(); let (d, r) = Db::open_kept(&dir).unwrap(); assert_eq!(r, Some(0)); assert!(d.liked().unwrap().is_empty()); drop(d); let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn artists_of_the_month() {
        let d = Db::memory().unwrap(); let now = now_ms(); let by = |i: &str, a: &str| Track { artist: a.into(), ..t(i) };
        for k in 0..50 { d.played(&by("old", "Then"), now - 90 * 86_400_000 + k, 1.0).unwrap(); } for k in 0..3 { d.played(&by("n", "Now"), now - 1000 + k, 1.0).unwrap(); } d.played(&by("old", "Then"), now - 10, 1.0).unwrap(); d.played(&by("s", "Skipped"), now - 20, 0.1).unwrap();
        assert_eq!(d.top_artists(now - 30 * 86_400_000, 10).unwrap().iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>(), [("Now", 3), ("Then", 1)]);
    }
    #[test]
    fn known_songs_are_not_made_poorer() {
        let d = Db::memory().unwrap(); let poor = Track { title: "Song (Official Video)".into(), dur: 0, ..t("a") }; let rich = Track { title: "Song".into(), artist: "Band".into(), video: true, ..t("a") }; let get = || d.get(&["a".to_string()]).unwrap()["a"].clone();
        d.put(&[poor.clone()]).unwrap(); d.put(&[rich.clone()]).unwrap(); assert_eq!(get(), rich); d.put(&[poor]).unwrap(); assert_eq!(get(), rich);
    }
    #[test]
    fn saved_pages_age() { let d = Db::memory().unwrap(); for (k, days) in [("k:b:1", 100), ("k:b:2", 5), ("k:l:1", 100), ("k:l:2", 400)] { d.set_kv(k, &format!("[{},{{}}]", now_ms() - days * 86_400_000)).unwrap(); } d.set_kv("me:a", "{}").unwrap(); assert_eq!(d.tidy().unwrap(), 2); assert!(d.kv("k:b:2").is_some() && d.kv("k:l:1").is_some() && d.kv("me:a").is_some()); }
}
