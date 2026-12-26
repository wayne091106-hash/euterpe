//! Every kind of file the program says it plays, from opening to seeking, and a folder of them.
use euterpe_core::{db::Db, engine::{Engine, Source}, files, score, stream::Buffer};
use std::path::{Path, PathBuf};
fn at(n: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sounds").join(n) }
const ALL: &[&str] = &["a.mp3", "a.flac", "a.wav", "a.ogg", "a.opus", "a.webm", "a.m4a", "b.m4a", "a.aac", "a.aiff", "pic.mp3", "film.mp4"];
/// Plays a file into memory from `from` on.
fn heard(n: &str, from: u64) -> (Vec<f32>, f32) {
    let (e, mut m) = Engine::mixer(48000.0); e.volume(1.0); let dur = files::read(&at(n)).unwrap().dur_ms;
    let d = Source { token: 1, buf: Buffer::file(&at(n)).unwrap(), dur_ms: dur, gain_db: 0.0 }.deck(from).unwrap_or_else(|e| panic!("{n}: {e}")); while !d.ready() { std::thread::sleep(std::time::Duration::from_millis(2)); }
    // Where the player says it begins: some files can only be entered at certain places.
    e.play(d); let mut out = vec![0f32; 48000 * 2 * 3]; let mut from = None; for c in out.chunks_mut(960) { m.fill(c, 2); from.get_or_insert(e.position() as f32 - 10.0); std::thread::sleep(std::time::Duration::from_micros(300)); } (out, from.unwrap())
}
fn power(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() }
/// First moment, in ms, at which the left side is loud.
fn begins(x: &[f32]) -> f32 { x.chunks(2).position(|f| f[0].abs() > 0.1).map_or(-1.0, |i| i as f32 / 48.0) }

#[test]
fn every_kind_is_read() {
    for n in ALL { let t = files::read(&at(n)).unwrap_or_else(|e| panic!("{n}: {e}")); // A bare AAC stream does not say how long it is; its length is an estimate.
        assert!(t.dur_ms.abs_diff(3000) < if *n == "a.aac" { 400 } else { 130 }, "{n}: {}", t.dur_ms);
        if !["a.aac", "a.aiff", "a.webm", "film.mp4"].contains(n) { assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.no), ("Lamp", "Ada", "River", 3), "{n}"); } assert!(!t.title.is_empty(), "{n}"); assert_eq!(t.cover, *n == "pic.mp3", "{n}"); }
    assert!(files::read(&at("../files.rs")).is_err()); let p = files::picture(&at("pic.mp3"), 32).unwrap(); assert_eq!(&p[..2], [0xff, 0xd8]); let made = files::picture(&at("a.mp3"), 480).expect("a sleeve is drawn"); assert_eq!(made, files::picture(&at("a.mp3"), 480).unwrap()); std::fs::write(std::env::temp_dir().join("eu-sleeve.jpg"), made).ok();
}
#[test]
fn every_kind_plays_in_time() {
    for n in ALL { let (x, _) = heard(n, 0); let b = begins(&x); assert!((440.0..560.0).contains(&b), "{n} begins at {b}"); let p = power(&x[48000 * 2..48000 * 4]); assert!((0.15..0.3).contains(&p), "{n}: {p}");
        // From the middle on there is sound at once, and it ends on time.
        let (y, at) = heard(n, 1500); let b = begins(&y); assert!((0.0..120.0).contains(&b), "{n} after a jump: {b}"); assert!((1380.0..1530.0).contains(&at), "{n} enters at {at}"); let (x, at) = heard(n, 250); let b = begins(&x) + at; assert!((465.0..535.0).contains(&b), "{n}: after a jump to {at} the tone comes at {b}"); assert!(power(&y[48000 * 2 * 7 / 4..48000 * 4]) < 0.02, "{n} goes on"); assert!(power(&y[48000 * 2 / 2..48000 * 2]) > 0.15, "{n} stops"); }
    assert!(power(&heard("six.opus", 0).0[48000..48000 * 4]) > 0.08);
}
#[test]
fn every_kind_is_measured() { for n in ALL { let (_, _, l) = score::weigh(Buffer::file(&at(n)).unwrap()).unwrap_or_else(|e| panic!("{n}: {e}")); assert!((-4.0..6.0).contains(&l), "{n}: {l}"); } }
#[test]
fn a_folder_is_followed() {
    let dir = std::env::temp_dir().join(format!("eu-files-{}", std::process::id())); let sub = dir.join("in").join("ner"); std::fs::create_dir_all(&sub).unwrap(); let put = |n: &str, to: &Path| { std::fs::copy(at(n), to).unwrap(); };
    put("a.mp3", &dir.join("one.mp3")); put("a.aac", &sub.join("Somebody - A Tune [E52qnW59iEE].aac")); put("a.aiff", &sub.join("02. Somebody - Another.aiff")); std::fs::write(dir.join("broken.mp3"), b"nothing").unwrap(); std::fs::write(dir.join("one.lrc"), "[00:01.00]a\n[00:02.00]b\n[00:03.00]c\n").unwrap();
    let d = Db::memory().unwrap(); let f = d.scan(&dir, &|_, _| {}).unwrap(); assert_eq!((f.files, f.fresh, f.bad), (4, 4, 1)); let l = d.filed().unwrap(); assert_eq!(l.len(), 3);
    let by = |t: &str| l.iter().find(|x| x.0.title == t).unwrap_or_else(|| panic!("{t}")).0.clone(); assert_eq!(by("A Tune").id, "E52qnW59iEE"); assert_eq!(by("Another").artist, "Somebody"); let one = by("Lamp"); assert!(files::own(&one.id));
    // Nothing changed: nothing is opened. A moved file stays the same song, with what was written down about it.
    assert_eq!(d.scan(&dir, &|_, _| {}).unwrap().fresh, 0); d.like(&one, true, 1.0, 5).unwrap(); std::fs::rename(dir.join("one.mp3"), sub.join("two.mp3")).unwrap(); let f = d.scan(&dir, &|_, _| {}).unwrap(); assert_eq!((f.fresh, f.gone), (1, 1)); assert!(d.places().unwrap()[&one.id].path.ends_with("two.mp3")); assert!(d.is_liked(&one.id).unwrap());
    // What only this device can play is not told to others.
    d.like(&by("A Tune"), true, 1.0, 6).unwrap(); d.mesh(&[]).unwrap(); let s = serde_json::to_string(&d.bundles().unwrap().into_iter().map(|b| b.body).collect::<Vec<_>>()).unwrap(); assert!(s.contains("l:E52qnW59iEE") && !s.contains('~'), "{s}");
    assert_eq!(files::words(&dir.join("one.mp3")).unwrap().lines.len(), 3); let o = d.take_files(&files::spread(&[sub.join("two.mp3"), dir.clone()])).unwrap(); assert_eq!(o[0].id, one.id); assert_eq!(files::neighbours(&sub.join("02. Somebody - Another.aiff")).len(), 2);
    d.drop_root(&dir).unwrap(); assert!(d.filed().unwrap().is_empty()); assert!(d.is_liked(&one.id).unwrap()); assert!(d.scan(&dir.join("nowhere"), &|_, _| {}).is_err()); std::fs::remove_dir_all(&dir).unwrap();
}
