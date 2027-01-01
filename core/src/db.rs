//! Local library. Everything the taste model knows stays in this file on the device.
use crate::{model::Track, now_ms};
use anyhow::Result;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, path::Path, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc}};

/// `r` only reads. The large tables are read through it, so nothing else waits for them.
pub struct Db { pub(crate) c: Mutex<Connection>, r: Option<Mutex<Connection>>, /// Something of the person's was changed.
    pub(crate) stir: Arc<AtomicBool> }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Playlist { pub id: i64, pub name: String, pub count: u32, pub cover: String }
#[derive(Clone, Debug, Default)]
pub struct Signal { pub liked: Option<i64>, pub weight: f32, pub finished: f32, pub skipped: f32, pub last: i64, pub blocked: bool, /// What it says about the person when more is known than these numbers.
    pub worth: Option<f32> }

const COLS: &str = "t.id,t.title,t.artist,t.artist_id,t.album,t.album_id,t.cover,t.dur,t.video";
fn track(r: &Row) -> rusqlite::Result<Track> {
    Ok(Track { id: r.get(0)?, title: r.get(1)?, artist: r.get(2)?, artist_id: r.get(3)?, album: r.get(4)?, album_id: r.get(5)?, cover: r.get(6)?, dur: r.get(7)?, video: r.get(8)? })
}

impl Db {
    pub fn open(p: &Path) -> Result<Self> { let mut d = Self::init(Connection::open(p)?)?; let r = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?; r.busy_timeout(std::time::Duration::from_secs(5))?; r.execute_batch("PRAGMA cache_size=-512;")?; d.r = Some(Mutex::new(r)); Ok(d) }
    fn reader(&self) -> parking_lot::MutexGuard<'_, Connection> { self.r.as_ref().unwrap_or(&self.c).lock() }
    pub fn memory() -> Result<Self> { Self::init(Connection::open_in_memory()?) }
    fn init(c: Connection) -> Result<Self> {
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA cache_size=-512; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS tracks(id TEXT PRIMARY KEY,title TEXT NOT NULL,artist TEXT NOT NULL,artist_id TEXT,album TEXT,album_id TEXT,cover TEXT NOT NULL,dur INTEGER NOT NULL,video INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS likes(id TEXT PRIMARY KEY REFERENCES tracks(id),at INTEGER NOT NULL,weight REAL NOT NULL);
            CREATE TABLE IF NOT EXISTS blocks(id TEXT PRIMARY KEY,at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS plays(id TEXT NOT NULL REFERENCES tracks(id),at INTEGER NOT NULL,frac REAL NOT NULL,UNIQUE(id,at));
            CREATE TABLE IF NOT EXISTS playlists(id INTEGER PRIMARY KEY,name TEXT NOT NULL,at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS entries(list INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,id TEXT NOT NULL REFERENCES tracks(id),pos INTEGER NOT NULL,PRIMARY KEY(list,id));
            CREATE TABLE IF NOT EXISTS near(seed TEXT NOT NULL,id TEXT NOT NULL,rank INTEGER NOT NULL,PRIMARY KEY(seed,id)) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS kv(k TEXT PRIMARY KEY,v TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS scores(id TEXT PRIMARY KEY,dur INTEGER,bpm REAL,beat REAL,sure REAL,hook INTEGER,hook_len INTEGER,frame REAL,loud BLOB,tone BLOB,chroma BLOB);
            CREATE TABLE IF NOT EXISTS ears(id TEXT PRIMARY KEY,peaks BLOB NOT NULL,line BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS marks(k TEXT PRIMARY KEY,at INTEGER NOT NULL,v TEXT);
            CREATE TABLE IF NOT EXISTS uids(list INTEGER PRIMARY KEY,uid TEXT NOT NULL UNIQUE);
            CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY,id TEXT NOT NULL,size INTEGER NOT NULL,at INTEGER NOT NULL,dur INTEGER NOT NULL,gain REAL,no INTEGER NOT NULL,root TEXT NOT NULL) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS files_id ON files(id);
            CREATE INDEX IF NOT EXISTS plays_at ON plays(at);")?;
        if c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? < 1 {
            // Playlist numbers are never given out twice. Start above every number that is still written down somewhere, and drop covers of lists that are gone.
            c.execute_batch("INSERT OR IGNORE INTO kv SELECT 'lists',MAX(COALESCE((SELECT MAX(id) FROM playlists),0),COALESCE((SELECT MAX(j.value) FROM kv,json_each(CASE WHEN json_valid(kv.v) THEN kv.v ELSE '{}' END) j WHERE kv.k='remote'),0),COALESCE((SELECT MAX(CAST(substr(k,4) AS INTEGER)) FROM kv WHERE k LIKE 'pc:%'),0));
                DELETE FROM kv WHERE k LIKE 'pc:%' AND CAST(substr(k,4) AS INTEGER) NOT IN (SELECT id FROM playlists); PRAGMA user_version=1;")?;
        }
        let stir = Arc::new(AtomicBool::new(true)); let s = stir.clone(); c.update_hook(Some(move |_, _: &str, table: &str, _| if ["likes", "blocks", "plays", "playlists", "entries"].contains(&table) { s.store(true, Relaxed); }));
        Ok(Self { c: Mutex::new(c), r: None, stir })
    }
    pub fn put(&self, ts: &[Track]) -> Result<()> {
        let mut c = self.c.lock(); let tx = c.transaction()?; put_all(&tx, ts)?; tx.commit()?; Ok(())
    }
    pub fn score(&self, id: &str) -> Option<crate::score::Score> {
        self.c.lock().query_row("SELECT dur,bpm,beat,sure,hook,hook_len,frame,loud,tone,chroma FROM scores WHERE id=?1", [id], |r| Ok(crate::score::Score { dur_ms: r.get(0)?, bpm: r.get(1)?, beat_ms: r.get(2)?, sure: r.get(3)?, hook_ms: r.get(4)?, hook_len: r.get(5)?, frame_ms: r.get(6)?, loud: r.get(7)?, tone: r.get(8)?, chroma: r.get(9)? })).ok()
    }
    pub fn set_score(&self, id: &str, s: &crate::score::Score) -> Result<()> { self.c.lock().execute("INSERT OR REPLACE INTO scores VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)", params![id, s.dur_ms, s.bpm, s.beat_ms, s.sure, s.hook_ms, s.hook_len, s.frame_ms, s.loud, s.tone, s.chroma])?; Ok(()) }
    pub fn has_ear(&self, id: &str) -> bool { self.c.lock().query_row("SELECT 1 FROM ears WHERE id=?1", [id], |_| Ok(())).is_ok() }
    pub fn set_ear(&self, id: &str, t: &crate::ear::Trace) -> Result<()> { self.c.lock().execute("INSERT OR REPLACE INTO ears VALUES(?1,?2,?3)", params![id, t.pack(), t.line])?; Ok(()) }
    /// Every song whose sound is known.
    pub fn ears(&self) -> Result<(Vec<String>, Vec<crate::ear::Trace>)> { let c = self.reader(); let mut s = c.prepare_cached("SELECT id,peaks,line FROM ears WHERE id NOT IN (SELECT id FROM blocks)")?; let r = s.query_map([], |r| Ok((r.get::<_, String>(0)?, crate::ear::Trace::unpack(&r.get::<_, Vec<u8>>(1)?, r.get(2)?))))?.collect::<rusqlite::Result<Vec<_>>>()?; Ok(r.into_iter().unzip()) }
    pub fn ear_ids(&self) -> Result<HashSet<String>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT id FROM ears")?; let v = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    pub fn get(&self, ids: &[String]) -> Result<HashMap<String, Track>> {
        let c = if ids.len() > 50 { self.reader() } else { self.c.lock() }; let mut s = c.prepare_cached(&format!("SELECT {COLS} FROM tracks t WHERE id=?1"))?;
        let mut m = HashMap::new();
        for i in ids { if let Some(t) = s.query_row([i], track).optional()? { m.insert(i.clone(), t); } }
        Ok(m)
    }
    /// When and how strongly a song was liked, so that taking the like back can be undone.
    pub fn like_of(&self, id: &str) -> Result<Option<(i64, f32)>> { Ok(self.c.lock().query_row("SELECT at,weight FROM likes WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?) }
    /// Names that stand on official releases: they settle which side of a dash is the singer.
    pub fn singers(&self) -> Result<Vec<String>> { let c = self.c.lock(); let mut s = c.prepare("SELECT DISTINCT artist FROM tracks WHERE video=0 AND artist<>''")?; let v = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    pub fn like(&self, t: &Track, on: bool, weight: f32, at: i64) -> Result<()> {
        self.put(std::slice::from_ref(t))?;
        let c = self.c.lock();
        if on { c.execute("INSERT INTO likes VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET weight=MAX(weight,excluded.weight)", params![t.id, at, weight])?; c.execute("DELETE FROM blocks WHERE id=?1", [&t.id])?; }
        else { c.execute("DELETE FROM likes WHERE id=?1", [&t.id])?; }
        Ok(())
    }
    /// Take over a like from somewhere else. A song the person has blocked stays blocked.
    pub fn bring(&self, t: &Track, weight: f32, at: i64) -> Result<bool> { if self.c.lock().query_row("SELECT 1 FROM blocks WHERE id=?1", [&t.id], |_| Ok(())).optional()?.is_some() { return Ok(false); } self.like(t, true, weight, at)?; Ok(true) }
    pub fn blocked(&self) -> Result<Vec<String>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT id FROM blocks ORDER BY at DESC,rowid DESC")?; let v = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    /// A song by its number, or everything by one singer as `by:` and the singer's key.
    /// A like survives underneath a block, out of sight, so taking the block back restores it.
    pub fn block(&self, id: &str, on: bool) -> Result<()> {
        let c = self.c.lock();
        if on { c.execute("INSERT OR IGNORE INTO blocks VALUES(?1,?2)", params![id, now_ms()])?; }
        else { c.execute("DELETE FROM blocks WHERE id=?1", [id])?; }
        Ok(())
    }
    /// `frac` is how much of the track was heard, 0 to 1.
    pub fn played(&self, t: &Track, at: i64, frac: f32) -> Result<bool> {
        self.put(std::slice::from_ref(t))?;
        Ok(self.c.lock().execute("INSERT OR IGNORE INTO plays VALUES(?1,?2,?3)", params![t.id, at, frac])? > 0)
    }
    /// Many plays at once; ones that are known already stay as they are.
    pub fn played_many(&self, l: &[(Track, i64, f32)]) -> Result<usize> {
        let mut c = self.c.lock(); let tx = c.transaction()?; let mut n = 0; let mut seen = HashSet::new(); put_all(&tx, l.iter().filter(|x| seen.insert(&x.0.id)).map(|x| &x.0))?;
        { let mut s = tx.prepare_cached("INSERT OR IGNORE INTO plays VALUES(?1,?2,?3)")?; for (t, at, f) in l { n += s.execute(params![t.id, at, f])?; } } tx.commit()?; Ok(n)
    }
    /// A like is as old as the earliest day it is known from.
    pub fn since(&self, id: &str, at: i64) -> Result<()> { self.c.lock().execute("UPDATE likes SET at=MIN(at,?2) WHERE id=?1", params![id, at])?; Ok(()) }
    pub(crate) fn list(&self, tail: &str, p: impl rusqlite::Params) -> Result<Vec<Track>> {
        let c = self.c.lock(); let mut s = c.prepare_cached(&format!("SELECT {COLS} FROM tracks t {tail}"))?;
        let v = s.query_map(p, track)?.collect::<rusqlite::Result<_>>()?; Ok(v)
    }
    pub fn liked(&self) -> Result<Vec<Track>> { self.list("JOIN likes l ON l.id=t.id WHERE t.id NOT IN (SELECT id FROM blocks) ORDER BY l.at DESC, l.rowid", []) }
    pub fn recent(&self, n: u32) -> Result<Vec<Track>> { self.list("JOIN (SELECT id,MAX(at) m FROM plays GROUP BY id) p ON p.id=t.id ORDER BY m DESC LIMIT ?1", [n]) }
    pub fn most_played(&self, since: i64, n: u32) -> Result<Vec<Track>> { self.list("JOIN (SELECT id,SUM(frac) f FROM plays WHERE at>?1 GROUP BY id) p ON p.id=t.id ORDER BY f DESC LIMIT ?2", params![since, n]) }
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let c = self.c.lock();
        let mut s = c.prepare_cached("SELECT p.id,p.name,(SELECT COUNT(*) FROM entries WHERE list=p.id),COALESCE((SELECT v FROM kv WHERE k='pc:'||p.id),(SELECT cover FROM entries e JOIN tracks t ON t.id=e.id WHERE e.list=p.id ORDER BY pos LIMIT 1),'') FROM playlists p ORDER BY p.at DESC,p.id DESC")?;
        let v = s.query_map([], |r| Ok(Playlist { id: r.get(0)?, name: r.get(1)?, count: r.get(2)?, cover: r.get(3)? }))?.collect::<rusqlite::Result<_>>()?; Ok(v)
    }
    pub fn playlist(&self, id: i64) -> Result<Vec<Track>> { self.list("JOIN entries e ON e.id=t.id WHERE e.list=?1 ORDER BY e.pos,e.id", [id]) }
    pub fn new_playlist(&self, name: &str) -> Result<i64> { add_list(&self.c.lock(), name, now_ms()) }
    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> { self.c.lock().execute("UPDATE playlists SET name=?2 WHERE id=?1", params![id, name])?; Ok(()) }
    /// Put a song in another place of its list.
    pub fn reorder(&self, id: i64, track: &str, to: usize) -> Result<()> {
        let mut c = self.c.lock(); let tx = c.transaction()?; let mut l: Vec<String> = { let mut s = tx.prepare_cached("SELECT id FROM entries WHERE list=?1 ORDER BY pos")?; let v = s.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; v };
        let Some(k) = l.iter().position(|x| x == track) else { return Ok(()) }; let x = l.remove(k); l.insert(to.min(l.len()), x);
        { let mut s = tx.prepare_cached("UPDATE entries SET pos=?3 WHERE list=?1 AND id=?2")?; for (i, x) in l.iter().enumerate() { s.execute(params![id, x, i as i64 + 1])?; } } tx.commit()?; Ok(())
    }
    /// Deleted lists that can still be brought back: number, name, songs, day.
    pub fn gone(&self) -> Result<Vec<(i64, String, usize, i64)>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT v FROM kv WHERE k LIKE 'gone:%'")?; let v: Vec<String> = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; let mut l: Vec<_> = v.iter().filter_map(|s| serde_json::from_str::<Gone>(s).ok()).map(|g| (g.id, g.name, g.songs.len(), g.gone)).collect(); l.sort_by_key(|x| -x.3); Ok(l) }
    pub fn regain(&self, id: i64) -> Result<bool> {
        let Some(g) = self.kv(&format!("gone:{id}")).and_then(|s| serde_json::from_str::<Gone>(&s).ok()) else { return Ok(false) }; let mut c = self.c.lock(); let tx = c.transaction()?;
        tx.execute("INSERT OR IGNORE INTO playlists VALUES(?1,?2,?3)", params![g.id, g.name, g.at])?; for (i, t) in g.songs.iter().enumerate() { tx.execute("INSERT OR IGNORE INTO entries SELECT ?1,?2,?3 WHERE EXISTS(SELECT 1 FROM tracks WHERE id=?2)", params![g.id, t, i as i64 + 1])?; }
        if let Some(p) = &g.cover { tx.execute("INSERT OR REPLACE INTO kv VALUES('pc:'||?1,?2)", params![g.id, p])?; } tx.execute("DELETE FROM kv WHERE k='gone:'||?1", [id])?; tx.commit()?; Ok(true)
    }
    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        let mut c = self.c.lock(); let tx = c.transaction()?; drop_list(&tx, id)?; tx.commit()?; Ok(()) }
    pub fn add_to(&self, id: i64, ts: &[Track]) -> Result<()> {
        self.put(ts)?; let mut c = self.c.lock(); let tx = c.transaction()?;
        for t in ts { tx.execute("INSERT OR IGNORE INTO entries VALUES(?1,?2,(SELECT COALESCE(MAX(pos),0)+1 FROM entries WHERE list=?1))", params![id, t.id])?; }
        tx.commit()?; Ok(())
    }
    /// The playlists a song is in.
    pub fn lists_of(&self, id: &str) -> Result<Vec<i64>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT list FROM entries WHERE id=?1")?; let v = s.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    pub fn remove_from(&self, id: i64, track: &str) -> Result<()> { self.c.lock().execute("DELETE FROM entries WHERE list=?1 AND id=?2", params![id, track])?; Ok(()) }
    pub fn set_near(&self, seed: &str, ts: &[Track]) -> Result<()> {
        self.put(ts)?; let mut c = self.c.lock(); let tx = c.transaction()?;
        tx.execute("DELETE FROM near WHERE seed=?1", [seed])?;
        for (i, t) in ts.iter().enumerate().filter(|(_, t)| t.id != seed) { tx.execute("INSERT OR IGNORE INTO near VALUES(?1,?2,?3)", params![seed, t.id, i as u32])?; }
        tx.commit()?; Ok(())
    }
    /// Forget the surroundings of songs the person does not have, except the newest ones.
    pub fn thin_near(&self, keep: usize) -> Result<usize> { Ok(self.c.lock().execute("DELETE FROM near WHERE seed IN (SELECT v.seed FROM (SELECT DISTINCT seed FROM near) v WHERE seed NOT IN (SELECT id FROM likes UNION SELECT id FROM entries UNION SELECT id FROM plays) ORDER BY (SELECT MAX(rowid) FROM tracks t WHERE t.id=v.seed) DESC LIMIT -1 OFFSET ?1)", [keep as i64])?) }
    pub fn near(&self) -> Result<HashMap<String, Vec<(String, u32)>>> {
        let c = self.reader(); let mut s = c.prepare_cached("SELECT seed,id,rank FROM near ORDER BY seed,rank")?;
        let mut m: HashMap<String, Vec<(String, u32)>> = HashMap::new(); let mut q = s.query([])?;
        while let Some(r) = q.next()? { m.entry(r.get(0)?).or_default().push((r.get(1)?, r.get(2)?)); }
        Ok(m)
    }
    pub fn signals(&self) -> Result<HashMap<String, Signal>> { self.signals_at(i64::MAX) }
    /// The day each song was liked.
    pub fn liked_days(&self) -> Result<HashMap<String, i64>> { let c = self.reader(); let mut s = c.prepare_cached("SELECT id,at FROM likes")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    /// What was known before a moment.
    pub fn signals_at(&self, until: i64) -> Result<HashMap<String, Signal>> {
        let c = self.reader(); let mut m: HashMap<String, Signal> = HashMap::new(); let now = now_ms().min(until);
        let mut s = c.prepare_cached("SELECT id,at,weight FROM likes WHERE at<?1")?; let mut q = s.query([until])?;
        while let Some(r) = q.next()? { let e = m.entry(r.get(0)?).or_default(); e.liked = Some(r.get(1)?); e.weight = r.get(2)?; }
        let mut s = c.prepare_cached("SELECT id,at,frac FROM plays WHERE at<?1")?; let mut q = s.query([until])?;
        while let Some(r) = q.next()? {
            let (at, f): (i64, f32) = (r.get(1)?, r.get(2)?); let e = m.entry(r.get(0)?).or_default();
            // Listening fades with a 120 day half-life.
            let w = 0.5f32.powf((now - at).max(0) as f32 / (120.0 * 86_400_000.0));
            if f >= 0.6 { e.finished += w } else if f < 0.2 { e.skipped += w }
            e.last = e.last.max(at);
        }
        let mut s = c.prepare_cached("SELECT id FROM blocks")?; let mut q = s.query([])?;
        while let Some(r) = q.next()? { m.entry(r.get(0)?).or_default().blocked = true; }
        Ok(m)
    }
    pub fn kv(&self, k: &str) -> Option<String> { self.c.lock().query_row("SELECT v FROM kv WHERE k=?1", [k], |r| r.get(0)).ok() }
    pub fn set_kv(&self, k: &str, v: &str) -> Result<()> { let c = self.c.lock(); if crate::mesh::personal(k) { self.stir.store(true, Relaxed); } c.execute("INSERT INTO kv VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v", [k, v])?; Ok(()) }
    /// Every play, oldest first, for the export.
    pub fn plays(&self) -> Result<Vec<(String, i64, f32)>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT id,at,frac FROM plays ORDER BY at")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    /// Songs heard between two moments, oldest first, with the time each one began to count.
    pub fn heard_between(&self, from: i64, to: i64) -> Result<Vec<(i64, f32, Track)>> {
        let l: Vec<(i64, f32, String)> = { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT at,frac,id FROM plays WHERE at>=?1 AND at<?2 AND frac>=0.5 ORDER BY at")?; let v = s.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?; v };
        let m = self.get(&l.iter().map(|x| x.2.clone()).collect::<Vec<_>>())?; Ok(l.into_iter().filter_map(|(a, f, i)| Some((a, f, m.get(&i)?.clone()))).collect())
    }
    /// Every time a song was heard to the half.
    pub fn heard_times(&self) -> Result<Vec<(String, i64)>> { let c = self.reader(); let mut s = c.prepare_cached("SELECT id,at FROM plays WHERE frac>=0.5")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    /// For every local day since `from`: the day, how many songs, and the one heard most. A day turns at four in the morning.
    pub fn calendar(&self, from: i64) -> Result<Vec<(String, u32, String)>> {
        let c = self.c.lock(); let mut s = c.prepare_cached("SELECT d,SUM(n),id FROM (SELECT date((at-14400000)/1000,'unixepoch','localtime') d,id,COUNT(*) n,SUM(frac) f FROM plays WHERE at BETWEEN MAX(?1,1) AND ?2 AND frac>=0.5 GROUP BY 1,2 ORDER BY 1,f) GROUP BY d HAVING MAX(f) ORDER BY d")?;
        let v = s.query_map([from, now_ms() + 86_400_000], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v)
    }
    /// A song counts as played once half of it was heard, here and everywhere else.
    /// Everything known about one song: first time, last time, count.
    pub fn story(&self, id: &str) -> Result<(Option<i64>, Option<i64>, u32, Vec<(String, u32)>)> {
        let c = self.c.lock(); let (a, b, n) = c.query_row("SELECT MIN(at),MAX(at),COUNT(*) FROM plays WHERE id=?1 AND frac>=0.5 AND at BETWEEN 1 AND ?2", params![id, now_ms() + 86_400_000], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut s = c.prepare_cached("SELECT strftime('%Y-%m',at/1000,'unixepoch','localtime'),COUNT(*) FROM plays WHERE id=?1 AND frac>=0.5 AND at BETWEEN 1 AND ?2 GROUP BY 1 ORDER BY 1")?; let v = s.query_map(params![id, now_ms() + 86_400_000], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; Ok((a, b, n, v))
    }
    /// Changes whenever songs are liked, filed or played.
    pub fn known_count(&self) -> Result<i64> { Ok(self.c.lock().query_row("SELECT (SELECT COUNT(*)+COALESCE(SUM(at%997),0) FROM likes)*31+(SELECT COUNT(*) FROM entries)*7+(SELECT COUNT(*) FROM plays)", [], |r| r.get(0))?) }
    /// Ids of everything liked or filed.
    pub fn kept_ids(&self) -> Result<HashSet<String>> { let c = self.reader(); let mut s = c.prepare_cached("SELECT id FROM likes UNION SELECT id FROM entries")?; let v = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    /// Everything liked, filed or played.
    pub fn own_tracks(&self) -> Result<Vec<Track>> { self.list("WHERE t.id IN (SELECT id FROM likes UNION SELECT id FROM entries UNION SELECT id FROM plays)", []) }
    pub fn all_tracks(&self) -> Result<Vec<Track>> { self.list("", []) }
    pub fn tempos(&self) -> Result<HashMap<String, f32>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT id,bpm FROM scores WHERE sure>0.3")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    pub fn drop_kv(&self, k: &str) -> Result<()> { let c = self.c.lock(); if crate::mesh::personal(k) { self.stir.store(true, Relaxed); } c.execute("DELETE FROM kv WHERE k=?1", [k])?; Ok(()) }
    /// Listening hours per local calendar day for the last `days`, oldest first. Songs of unknown length count as three and a half minutes.
    pub fn daily(&self, days: i64) -> Result<Vec<(i64, f32)>> {
        let c = self.c.lock(); let from = now_ms() - days * 86_400_000;
        let mut s = c.prepare_cached("SELECT CAST(strftime('%s',date(p.at/1000,'unixepoch','localtime')) AS INTEGER)/86400,SUM(p.frac*COALESCE(NULLIF(t.dur,0),210))/3600.0 FROM plays p JOIN tracks t ON t.id=p.id WHERE p.at>?1 AND p.at<?2 GROUP BY 1 ORDER BY 1")?;
        let v = s.query_map([from, now_ms() + 86_400_000], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v)
    }
}

/// Write songs down. A source that does not even know the length does not overwrite the name of a song that is known properly.
pub(crate) fn put_all<'a>(tx: &Connection, ts: impl IntoIterator<Item = &'a Track>) -> Result<()> {
    let mut s = tx.prepare_cached("INSERT INTO tracks VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(id) DO UPDATE SET title=CASE WHEN excluded.title='' OR (excluded.dur=0 AND dur>0) THEN title ELSE excluded.title END,artist=CASE WHEN excluded.artist='' OR (excluded.dur=0 AND dur>0 AND artist<>'') THEN artist ELSE excluded.artist END,artist_id=COALESCE(excluded.artist_id,artist_id),album=COALESCE(excluded.album,album),album_id=COALESCE(excluded.album_id,album_id),cover=CASE WHEN excluded.cover='' THEN cover ELSE excluded.cover END,dur=MAX(dur,excluded.dur),video=MAX(video,excluded.video)")?;
    for t in ts { s.execute(params![t.id, t.title, t.artist, t.artist_id, t.album, t.album_id, t.cover, t.dur, t.video])?; } Ok(())
}
/// A deleted playlist as it was.
#[derive(serde::Serialize, serde::Deserialize)]
struct Gone { id: i64, name: String, at: i64, gone: i64, cover: Option<String>, songs: Vec<String> }
/// Take a playlist away, and keep it for a while so that it can be brought back.
pub(crate) fn drop_list(c: &Connection, id: i64) -> Result<()> {
    let songs: Vec<String> = { let mut s = c.prepare_cached("SELECT id FROM entries WHERE list=?1 ORDER BY pos")?; let v = s.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; v }; let cover = c.query_row("SELECT v FROM kv WHERE k='pc:'||?1", [id], |r| r.get(0)).optional()?;
    if let Some((name, at)) = c.query_row("SELECT name,at FROM playlists WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()? { c.execute("INSERT OR REPLACE INTO kv VALUES('gone:'||?1,?2)", params![id, serde_json::to_string(&Gone { id, name, at, gone: now_ms(), cover, songs })?])?; }
    c.execute("DELETE FROM entries WHERE list=?1", [id])?; c.execute("DELETE FROM playlists WHERE id=?1", [id])?; c.execute("DELETE FROM kv WHERE k='pc:'||?1", [id])?; Ok(())
}
pub(crate) fn add_list(c: &Connection, name: &str, at: i64) -> Result<i64> {
    let id: i64 = c.query_row("SELECT 1+MAX(COALESCE((SELECT MAX(id) FROM playlists),0),COALESCE((SELECT CAST(v AS INTEGER) FROM kv WHERE k='lists'),0))", [], |r| r.get(0))?;
    c.execute("INSERT INTO playlists VALUES(?1,?2,?3)", params![id, name, at])?; c.execute("INSERT OR REPLACE INTO kv VALUES('lists',?1)", [id])?; Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_keep_their_order_and_come_back() {
        let d = Db::memory().unwrap(); let t = |i: &str| Track { id: i.into(), title: i.into(), ..Default::default() }; let l = d.new_playlist("x").unwrap(); d.add_to(l, &[t("a"), t("b"), t("c")]).unwrap();
        let ids = || d.playlist(l).unwrap().into_iter().map(|t| t.id).collect::<String>(); d.reorder(l, "c", 0).unwrap(); assert_eq!(ids(), "cab"); d.reorder(l, "c", 9).unwrap(); assert_eq!(ids(), "abc"); d.add_to(l, &[t("d")]).unwrap(); assert_eq!(ids(), "abcd");
        d.delete_playlist(l).unwrap(); assert_eq!((d.playlists().unwrap().len(), d.gone().unwrap()[0].2), (0, 4)); assert!(d.regain(l).unwrap()); assert_eq!(ids(), "abcd"); assert!(d.gone().unwrap().is_empty() && !d.regain(l).unwrap());
    }
    #[test]
    fn days_follow_the_local_calendar() {
        let d = Db::memory().unwrap(); let t = Track { id: "a".into(), title: "a".into(), dur: 3600, ..Default::default() };
        let q = |s: &str| -> i64 { d.c.lock().query_row(s, [], |r| r.get(0)).unwrap() };
        let midnight = q("SELECT CAST(strftime('%s',date('now','localtime'),'utc') AS INTEGER)") * 1000; let day = q("SELECT CAST(strftime('%s',date('now','localtime')) AS INTEGER)/86400");
        d.played(&t, midnight + 1000, 1.0).unwrap(); d.played(&t, midnight - 1000, 0.5).unwrap();
        let u = Track { id: "b".into(), title: "b".into(), dur: 60, ..Default::default() }; d.played(&u, midnight + 5 * 3_600_000, 0.2).unwrap(); d.played(&t, midnight + 6 * 3_600_000, 0.9).unwrap();
        let c = d.calendar(midnight - 86_400_000).unwrap(); assert_eq!(c.len(), 2); assert_eq!((c[1].1, c[1].2.as_str()), (1, "a")); assert_eq!(c[0].1, 2); assert_eq!(d.heard_between(midnight, midnight + 86_400_000).unwrap().len(), 2); assert_eq!(d.story("a").unwrap().2, 3);
        d.c.lock().execute("INSERT INTO plays VALUES('a',9000000000000000,1.0)", []).unwrap(); assert_eq!(d.calendar(0).unwrap().len(), 2); assert_eq!(d.story("a").unwrap().2, 3); assert!(d.daily(3).is_ok());
        d.c.lock().execute("DELETE FROM plays WHERE at>?1", [midnight + 5000]).unwrap();
        assert_eq!(d.daily(3).unwrap(), vec![(day - 1, 0.5), (day, 1.0)]); assert_eq!(d.plays().unwrap().len(), 2);
    }
    #[test]
    fn library() {
        let d = Db::memory().unwrap(); let t = |i: &str| Track { id: i.into(), title: i.into(), ..Default::default() };
        d.like(&t("a"), true, 0.6, 1).unwrap(); d.like(&t("b"), true, 1.0, 2).unwrap();
        assert_eq!(d.liked().unwrap().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert!(d.played(&t("a"), 5, 1.0).unwrap()); assert!(!d.played(&t("a"), 5, 1.0).unwrap());
        let p = d.new_playlist("x").unwrap(); d.add_to(p, &[t("a"), t("c"), t("a")]).unwrap(); assert_eq!(d.playlist(p).unwrap().len(), 2);
        d.delete_playlist(p).unwrap(); assert!(d.playlist(p).unwrap().is_empty());
        d.block("b", true).unwrap(); assert!(d.signals().unwrap()["b"].blocked); assert_eq!(d.liked().unwrap().len(), 1);
    }
}
impl Db {
    pub fn is_liked(&self, id: &str) -> Result<bool> { Ok(self.c.lock().query_row("SELECT 1 FROM likes WHERE id=?1 AND id NOT IN (SELECT id FROM blocks)", [id], |_| Ok(())).optional()?.is_some()) }
    pub fn liked_ids(&self) -> Result<Vec<String>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT id FROM likes WHERE id NOT IN (SELECT id FROM blocks)")?; let v = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
    pub fn play_counts(&self) -> Result<HashMap<String, u32>> { let c = self.c.lock(); let mut s = c.prepare_cached("SELECT id,COUNT(*) FROM plays WHERE frac>=0.5 GROUP BY id")?; let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?; Ok(v) }
}
