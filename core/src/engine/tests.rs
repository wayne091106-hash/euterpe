use super::*;
use crate::stream::{cached, trim_cache, Loss};
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, sync::atomic::AtomicUsize};

const TONE: &[u8] = include_bytes!("../../tests/tone.m4a");

/// What the test server does with a request.
#[derive(Clone, Copy)]
enum Do { Serve, Say(u16), /// Send this many bytes, then keep the line open in silence.
    Hold(usize), /// Send this many bytes, then hang up.
    Cut(usize) }
struct Server { port: u16, asked: Arc<AtomicUsize>, off: Arc<AtomicBool> }
impl Server {
    fn new(port: u16, plan: impl Fn(usize, usize) -> Do + Send + Sync + 'static) -> Server {
        let l = TcpListener::bind(("127.0.0.1", port)).unwrap(); let port = l.local_addr().unwrap().port(); l.set_nonblocking(true).unwrap();
        let (asked, off, plan) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(plan)); let (a, o) = (asked.clone(), off.clone());
        std::thread::spawn(move || while !o.load(Relaxed) { match l.accept() { Ok((s, _)) => { let (a, o, plan) = (a.clone(), o.clone(), plan.clone()); std::thread::spawn(move || serve(s, &a, &o, &*plan)); } Err(_) => std::thread::sleep(Duration::from_millis(5)) } });
        Server { port, asked, off }
    }
    fn get(&self, q: &str) -> Arc<Buffer> { Buffer::fetch(ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(1)).timeout_read(Duration::from_secs(20)).build(), format!("http://127.0.0.1:{}/a{q}", self.port), TONE.len() as u64, None) }
    fn asked(&self) -> usize { self.asked.load(Relaxed) }
}
impl Drop for Server { fn drop(&mut self) { self.off.store(true, Relaxed); } }
fn serve(s: TcpStream, asked: &AtomicUsize, off: &AtomicBool, plan: &dyn Fn(usize, usize) -> Do) {
    s.set_nonblocking(false).unwrap(); let mut r = BufReader::new(s.try_clone().unwrap()); let mut s = s;
    let (mut line, mut span) = (String::new(), (0, 0));
    loop { line.clear(); if r.read_line(&mut line).unwrap_or(0) == 0 { return; } if line.trim().is_empty() { break; } if let Some(x) = line.to_lowercase().strip_prefix("range: bytes=") { let (a, b) = x.trim().split_once('-').unwrap(); span = (a.parse().unwrap(), b.parse::<usize>().unwrap() + 1); } }
    if off.load(Relaxed) { return; }
    let (body, n) = (&TONE[span.0..span.1], asked.fetch_add(1, Relaxed)); let head = format!("HTTP/1.1 206 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let mut some = |k: usize| { let _ = s.write_all(head.as_bytes()); let _ = s.write_all(&body[..k.min(body.len())]); let _ = s.flush(); };
    match plan(n, span.0) { Do::Serve => some(body.len()), Do::Cut(k) => some(k), Do::Hold(k) => { some(k); while !off.load(Relaxed) { std::thread::sleep(Duration::from_millis(10)); } }
        Do::Say(c) => { let _ = write!(s, "HTTP/1.1 {c} No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); } }
}
fn until(secs: f32, mut f: impl FnMut() -> bool) -> bool { let t = Instant::now(); while t.elapsed().as_secs_f32() < secs { if f() { return true; } std::thread::sleep(Duration::from_millis(5)); } false }
fn source(token: u64, buf: Arc<Buffer>, dur_ms: u64) -> Source { Source { token, buf, dur_ms, gain_db: 0.0 } }
fn file(token: u64, b: &[u8], dur_ms: u64) -> Source { source(token, Buffer::from_bytes(b.to_vec()), dur_ms) }
fn deck(s: &Source, ms: u64) -> Deck { let d = s.deck(ms).unwrap(); assert!(until(5.0, || d.ready())); d }
/// Run the mixer, waiting for the decoders, also of songs that fade out, instead of falling silent. Returns the left channel.
fn run(m: &mut Mixer, ms: usize) -> Vec<f32> {
    let mut o = vec![]; for _ in 0..ms / 10 { until(3.0, || m.cur.iter().chain(m.old.iter().map(|o| &o.0)).all(|c| c.cons.occupied_len() > 4000 || c.ended.load(Relaxed))); let mut b = [0f32; 960]; m.fill(&mut b, 2); o.extend(b.chunks(2).map(|x| x[0])); } o
}
fn mixer() -> (Engine, Mixer) { let (e, mut m) = Engine::mixer(48000.0); e.volume(1.0); m.vol = 1.0; (e, m) }
fn jump(o: &[f32]) -> f32 { o.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max) }

#[test]
fn a_song_starts_with_the_first_part() {
    let s = Server::new(0, |n, _| if n == 0 { Do::Serve } else { Do::Hold(0) }); let b = s.get(""); let t = Instant::now(); let src = source(1, b.clone(), 60_000);
    let d = src.deck(0).unwrap(); assert!(until(3.0, || d.ready())); println!("ready after {:?} with {:.0} % of the file", t.elapsed(), b.loaded() * 100.0); assert!(b.loaded() < 0.4);
    let (e, mut m) = mixer(); e.play(d); assert!(run(&mut m, 500).iter().fold(0f32, |a, x| a.max(x.abs())) > 0.2);
}
#[test]
fn a_dropped_line_is_waited_for() {
    let s = Server::new(0, |n, _| if n == 0 { Do::Serve } else { Do::Cut(100_000) }); let port = s.port; let b = s.get(""); let src = source(1, b.clone(), 60_000);
    let d = deck(&src, 0); let (e, mut m) = mixer(); e.play(d); run(&mut m, 200); assert!(until(3.0, || s.asked() >= 2)); drop(s);
    assert!(until(10.0, || b.away())); assert_eq!(b.loss(), None); let got = b.loaded(); assert!(got > 0.4 && got < 1.0, "{got}");
    // Play up to where the data ends: it waits there, and says so.
    let mut last = 0; for _ in 0..6000 { let mut o = [0f32; 960]; m.fill(&mut o, 2); if e.is_waiting() { last += 1; std::thread::sleep(Duration::from_millis(2)); } if last > 60 { break; } }
    let at = e.position(); assert!(e.is_waiting() && e.is_playing() && at > 15_000, "{at}"); std::thread::sleep(Duration::from_secs(8)); assert_eq!(b.loss(), None);
    let s = Server::new(port, |_, _| Do::Serve); assert!(until(8.0, || b.loaded() == 1.0)); assert!(!b.away()); println!("waited at {at} ms, back after {} requests", s.asked());
    run(&mut m, 500); assert!((at + 300..at + 700).contains(&e.position()), "{} after {at}", e.position()); assert!(e.events.try_iter().all(|x| !matches!(x, Event::Failed(_))));
    let mut whole = vec![]; Cursor::new(b).read_to_end(&mut whole).unwrap(); assert!(whole == TONE);
}
#[test]
fn a_refusal_is_taken_as_one() {
    // An address that itself answers 401/403/410 may simply have run out; a fresh one is asked for first.
    for c in [401, 403, 410] { let s = Server::new(0, move |n, _| if n == 0 { Do::Serve } else { Do::Say(c) }); let b = s.get(""); assert!(until(3.0, || b.lost())); assert_eq!(b.loss(), Some(Loss::Expired), "{c}"); std::thread::sleep(Duration::from_millis(700)); assert_eq!(s.asked(), 2, "{c}"); }
    // A rate limit, or anything else the service answers, stays a refusal.
    for c in [429, 404] { let s = Server::new(0, move |n, _| if n == 0 { Do::Serve } else { Do::Say(c) }); let b = s.get(""); assert!(until(3.0, || b.lost())); assert_eq!(b.loss(), Some(Loss::Refused), "{c}"); std::thread::sleep(Duration::from_millis(700)); assert_eq!(s.asked(), 2, "{c}"); }
    let s = Server::new(0, |_, _| Do::Say(403)); let b = s.get("?expire=1000&x=1"); assert!(until(3.0, || b.lost())); assert_eq!(b.loss(), Some(Loss::Expired)); assert_eq!(s.asked(), 1);
}
#[test]
fn silence_from_a_reachable_service_is_a_refusal() {
    let s = Server::new(0, |n, _| if n == 0 { Do::Serve } else { Do::Cut(0) }); let b = s.get(""); let t = Instant::now(); assert!(until(40.0, || b.lost())); println!("given up after {:?}, {} requests", t.elapsed(), s.asked()); assert_eq!(b.loss(), Some(Loss::Refused)); assert_eq!(s.asked(), 7);
}
#[test]
fn nobody_reads_nobody_loads() {
    let s = Server::new(0, |_, at| if at == 0 { Do::Serve } else { Do::Cut(4000) }); let b = s.get(""); assert!(until(3.0, || s.asked() >= 2)); drop(b); std::thread::sleep(Duration::from_millis(1500)); let n = s.asked(); std::thread::sleep(Duration::from_secs(4)); assert_eq!(s.asked(), n);
    // A decoder that waits for data does not keep the download alive once its deck is gone.
    let s = Server::new(0, |n, _| if n < 2 { Do::Serve } else { Do::Hold(0) }); let src = source(1, s.get(""), 60_000); let b = Arc::downgrade(&src.buf); let d = deck(&src, 0); drop(src); assert!(b.upgrade().is_some()); drop(d); assert!(until(2.0, || b.strong_count() <= 1), "{}", b.strong_count());
}
#[test]
fn opening_can_be_called_off() {
    let s = Server::new(0, |n, _| if n == 0 { Do::Serve } else { Do::Hold(0) }); let src = source(1, s.get(""), 60_000); let stop = Arc::new(AtomicBool::new(false)); let k = stop.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); k.store(true, Relaxed); }); let t = Instant::now(); assert!(src.deck_unless(55_000, stop).is_err()); assert!(t.elapsed().as_secs_f32() < 1.5 && !src.buf.lost());
}
#[test]
fn places_are_the_same_with_and_without_the_whole_file() {
    let s = Server::new(0, |_, _| Do::Serve); for ms in [0u64, 12_345, 31_000, 58_000] { let (a, b) = (deck(&source(1, s.get(""), 60_000), ms), deck(&file(1, TONE, 60_000), ms)); assert_eq!(a.pos(), b.pos()); assert!((a.pos() - ms as f64).abs() < 60.0, "{} for {ms}", a.pos()); }
}
#[test]
fn skipping_during_a_fade_does_not_click() {
    let t = file(1, TONE, 60_000); let mut worst = 0f32;
    for k in 0..12 { let (e, mut m) = mixer(); e.play(deck(&t, 5000)); let calm = jump(&run(&mut m, 300)[4800..]); 
        let n = Source { token: 2, buf: t.buf.clone(), dur_ms: 60_000, gain_db: 0.0 }; e.blend(deck(&n, 9000 + k * 37), 2000.0); let a = run(&mut m, 500 + k as usize * 10);
        let n = Source { token: 3, buf: t.buf.clone(), dur_ms: 60_000, gain_db: 0.0 }; e.play(deck(&n, 20_000 + k * 53)); let b = run(&mut m, 400); let all = [a, b].concat(); worst = worst.max(jump(&all) / calm); }
    println!("largest step {worst:.2} times that of the tone alone"); assert!(worst < 2.2);
}
#[test]
fn halves_of_one_song_join() {
    let (a, b) = (file(1, include_bytes!("../../tests/half1.m4a"), 3000), file(2, include_bytes!("../../tests/half2.m4a"), 3000)); let (e, mut m) = mixer(); e.play(deck(&a, 0)); e.set_next(Some(deck(&b, 0))); let o = run(&mut m, 6400);
    // The longest stretch in which the tone is missing.
    let end = o.iter().rposition(|x| x.abs() > 0.1).unwrap(); let (mut hole, mut n) = (0, 0); for x in &o[4800..end] { if x.abs() < 0.05 { n += 1; hole = hole.max(n); } else { n = 0; } }
    println!("hole {hole} frames, {:.1} ms; heard {} ms; step {:.3}", hole as f32 / 48.0, end / 48, jump(&o[4800..end])); assert!(hole < 300, "{hole}");
    assert_eq!(e.events.try_iter().collect::<Vec<_>>(), [Event::Started(1), Event::Finished(1), Event::Started(2), Event::Finished(2), Event::Idle]);
}
/// From the rising zero crossings of the middle part.
fn pitch(o: &[f32]) -> f64 { let z: Vec<f64> = o.windows(2).enumerate().filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0).map(|(i, w)| i as f64 + (-w[0] / (w[1] - w[0])) as f64).collect(); (z.len() - 1) as f64 / (z[z.len() - 1] - z[0]) * 48000.0 }
#[test]
fn slow_practice_keeps_the_pitch() {
    let own = { let (e, mut m) = mixer(); e.play(deck(&file(1, TONE, 60_000), 0)); pitch(&run(&mut m, 2000)[9600..]) };
    for (speed, tape) in [(0.5, false), (0.75, false), (1.5, false), (2.0, false), (0.75, true)] {
        let (e, mut m) = mixer(); e.speed(speed); e.tape(tape); m.commands(); m.speed = speed; e.play(deck(&file(1, TONE, 60_000), 50_000)); let o = run(&mut m, (10_000.0 / speed) as usize + 600); let end = o.iter().rposition(|x| x.abs() > 0.05).unwrap(); let (p, len) = (pitch(&o[9600..end - 9600]), end as f64 / 48.0);
        println!("{speed} x, tape {tape}: {p:.2} Hz of {own:.2}, {len:.0} ms for ten seconds, heard {}", e.done()); assert!((p - if tape { own * speed } else { own }).abs() < 2.0); assert!((len - 10_000.0 / speed).abs() < 80.0, "{len}"); assert!((9900..10_100).contains(&e.done()));
    }
}
#[test]
fn places_stay_true_at_another_speed() {
    // The place reported moves with the speed, also across a jump and a change of speed.
    let t = file(1, TONE, 60_000); let (e, mut m) = mixer(); e.play(deck(&t, 10_000)); run(&mut m, 500); e.speed(0.75); run(&mut m, 1000); let a = e.position(); let o = run(&mut m, 4000); let b = e.position(); assert!((2980..3020).contains(&(b - a)), "{}", b - a); let calm = jump(&o);
    e.play(deck(&t, 40_000)); let o = [run(&mut m, 2000), { e.speed(1.0); run(&mut m, 1000) }, { e.speed(1.6); run(&mut m, 1000) }, { e.tape(true); run(&mut m, 500) }, { e.tape(false); e.speed(1.0); run(&mut m, 1500) }].concat(); println!("largest step {:.2} times the tone's own", jump(&o) / calm); assert!(jump(&o) < calm * 2.0); assert!(m.cur.as_ref().unwrap().slow.is_empty());
}
#[test]
fn halves_join_at_another_speed() {
    let (a, b) = (file(1, include_bytes!("../../tests/half1.m4a"), 3000), file(2, include_bytes!("../../tests/half2.m4a"), 3000)); let (e, mut m) = mixer(); e.speed(0.75); m.commands(); m.speed = 0.75; e.play(deck(&a, 0)); e.set_next(Some(deck(&b, 0))); let o = run(&mut m, 8600);
    let end = o.iter().rposition(|x| x.abs() > 0.1).unwrap(); let (mut hole, mut n) = (0, 0); for x in &o[4800..end] { if x.abs() < 0.05 { n += 1; hole = hole.max(n); } else { n = 0; } } println!("hole {hole} frames, sound for {} ms", end / 48); assert!(hole < 480, "{hole}"); assert!((7850..8100).contains(&(end / 48)), "{}", end / 48);
    assert_eq!(e.events.try_iter().collect::<Vec<_>>(), [Event::Started(1), Event::Finished(1), Event::Started(2), Event::Finished(2), Event::Idle]);
}
#[test]
fn stopping_after_a_song_leaves_its_ending_alone() {
    let (a, b) = (file(1, TONE, 60_000), file(2, TONE, 60_000)); let (e, mut m) = mixer(); e.crossfade(6000); e.last(true); e.play(deck(&a, 53_000)); e.set_next(Some(deck(&b, 0)));
    let o = run(&mut m, 9000); let end = o.iter().rposition(|x| x.abs() > 0.1).unwrap() / 48; println!("sound for {end} ms"); assert!((6850..7150).contains(&end), "{end}"); let half = o[48 * 4000..48 * 6000].iter().fold(0f32, |a, x| a.max(x.abs())); assert!(half > 0.3, "{half}");
    assert_eq!(e.events.try_iter().collect::<Vec<_>>(), [Event::Started(1), Event::Finished(1)]); assert!(!e.is_playing());
    // Without it the fade begins six seconds before the end, and the tail still counts as heard.
    let (e, mut m) = mixer(); e.crossfade(6000); e.play(deck(&a, 53_000)); e.set_next(Some(deck(&b, 0))); run(&mut m, 2000); assert_eq!(e.events.try_iter().collect::<Vec<_>>(), [Event::Started(1), Event::Finished(1), Event::Started(2)]); assert!((6800..7100).contains(&e.done()), "{}", e.done());
}
#[test]
fn only_listening_counts_as_heard() {
    let a = file(1, TONE, 60_000); let (e, mut m) = mixer(); e.play(deck(&a, 0)); run(&mut m, 3000); e.play(deck(&a, 57_000)); run(&mut m, 5000); assert!((5800..6300).contains(&e.done()), "{}", e.done());
}
#[test]
fn paused_from_the_start() {
    let (e, mut m) = mixer(); e.cue(deck(&file(1, TONE, 60_000), 5000), 0.0, false); assert_eq!(jump(&run(&mut m, 300)), 0.0); assert!(!e.is_playing()); e.playing(true); assert!(jump(&run(&mut m, 300)) > 0.01);
}
#[test]
fn the_output_waits_without_a_device_open() {
    // What the output thread does while closed: empty blocks carry out commands and start nothing.
    let (e, mut m) = mixer(); e.play(deck(&file(1, TONE, 60_000), 0)); m.fill(&mut [], 2); assert!(m.wants() && e.is_playing()); assert_eq!(e.events.try_recv(), Ok(Event::Started(1)));
    run(&mut m, 300); e.playing(false); run(&mut m, 21_000); assert!(m.st.still.load(Relaxed) >= REST); m.rest(); e.playing(true); let o = run(&mut m, 200); assert!(jump(&o[..480]) < 0.05 && jump(&o) > 0.01);
}
#[test]
fn a_damaged_file_is_not_kept() {
    let dir = std::env::temp_dir().join(format!("euterpe-{}", crate::now_ms())); std::fs::create_dir_all(&dir).unwrap(); let f = |n: &str| dir.join(n);
    for (n, b) in [("good", TONE.to_vec()), ("short", TONE[..300_000].to_vec()), ("empty", vec![]), ("text", b"<html>no</html>".to_vec()), ("zero", vec![0; 4000])] { std::fs::write(f(n), b).unwrap(); assert_eq!(cached(&f(n)).is_some(), n == "good", "{n}"); assert_eq!(f(n).exists(), n == "good", "{n}"); }
    // The file used last stays.
    std::fs::write(f("new"), vec![1; 1000]).unwrap(); std::fs::File::options().append(true).open(f("good")).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap(); cached(&f("good")).unwrap(); std::fs::File::options().append(true).open(f("new")).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    trim_cache(&dir, TONE.len() as u64); assert!(f("good").exists() && !f("new").exists()); std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn broken_files_end_and_nothing_else() {
    let hook = std::panic::take_hook(); std::panic::set_hook(Box::new(|i| if std::thread::current().name() != Some("decode") { eprintln!("{i}") }));
    let mut x = 3u64; let mut r = |n: usize| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 33) as usize % n }; let small = include_bytes!("../../tests/half1.m4a"); let (mut open, mut bad) = (0, 0);
    for k in 0..300 { let mut b = small.to_vec(); for _ in 0..1 + r(40) { let i = if k % 2 == 0 { r(b.len()) } else { r(1900) }; b[i] = r(256) as u8; } if k % 5 == 0 { b.truncate(r(b.len()).max(1)); }
        let s = file(1, &b, 3000); match s.deck((k as u64 % 3) * 900) { Ok(d) => { open += 1; let (ended, failed) = (d.ended.clone(), d.failed.clone()); let mut d = d; assert!(until(5.0, || { while d.frame().is_some() {} ended.load(Relaxed) }), "{k} hangs"); bad += failed.load(Relaxed) as i32; } Err(_) => bad += 1 } }
    std::panic::set_hook(hook); println!("300 broken files: {open} opened, {bad} reported as broken");
}
