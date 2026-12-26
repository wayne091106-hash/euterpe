//! Audio engine: decoder threads feed a lock-free mixer inside the output callback.
use crate::dsp::{Eq, Resampler, FFT};
use crate::stream::{Buffer, Cursor, Gate};
use crate::stretch::Stretch;
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{bounded, unbounded, Receiver, RecvTimeoutError::Disconnected, Sender};
use parking_lot::Mutex;
use ringbuf::{traits::*, HeapCons, HeapProd, HeapRb};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, errors::Error as SErr, formats::*, io::*, meta::MetadataOptions, probe::Hint, units::Time};

#[derive(Debug, Clone, PartialEq)]
pub enum Event { Started(u64), Finished(u64), Failed(u64), Idle, /// The device in use is gone; playback has been paused.
    Unplugged, /// No output device could be opened.
    Mute }

pub struct Deck {
    pub token: u64,
    cons: HeapCons<f32>,
    rs: Resampler,
    slow: Stretch,
    rate: f64,
    base_ms: f64,
    frames: f64,
    dur_ms: f64,
    gain: f32,
    gain_to: f32,
    lead: Arc<AtomicU32>,
    ended: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}
impl Drop for Deck { fn drop(&mut self) { self.stop.store(true, Relaxed); } }
impl Deck {
    fn heard(&self) -> f64 { self.frames / self.rate * 1000.0 }
    fn pos(&self) -> f64 { self.base_ms + self.heard() + self.lead.load(Relaxed) as f64 / self.rate * 1000.0 }
    fn left(&self) -> f64 { self.dur_ms - self.pos() }
    #[inline]
    fn frame(&mut self) -> Option<[f32; 2]> {
        let Self { rs, slow, cons, ended, frames, .. } = self;
        let (o, _) = rs.next(|| { let (f, n) = slow.next(|| { if cons.occupied_len() < 2 { return None; } Some([cons.try_pop()?, cons.try_pop()?]) }, || ended.load(Relaxed))?; *frames += n; Some(f) })?;
         self.gain += (self.gain_to - self.gain) * 0.0008;
        Some([o[0] * self.gain, o[1] * self.gain])
    }
    /// Enough decoded to start without a gap.
    pub fn ready(&self) -> bool { self.cons.occupied_len() > (self.rate * 0.6) as usize || self.ended.load(Relaxed) }
    fn drained(&self) -> bool { self.ended.load(Relaxed) && self.cons.occupied_len() < 2 && self.slow.is_empty() }
    /// `tape`: a slower song sounds lower as well.
    fn pace(&mut self, speed: f64, rate: f64, tape: bool) { let (t, s) = if tape { (1.0, speed) } else { (speed, 1.0) }; self.slow.tempo = t; self.rs.set(self.rate * s / rate); }
}
/// Match perceived level between tracks; never boost by more than 6 dB.
fn level(db: f32) -> f32 { 10f32.powf((-db).clamp(-14.0, 6.0) / 20.0) }

pub struct Source { pub token: u64, pub buf: Arc<Buffer>, pub dur_ms: u64, pub gain_db: f32 }

impl Source {
    /// Open and start decoding at `from_ms`. Blocks until enough of the file is there.
    pub fn deck(&self, from_ms: u64) -> Result<Deck> { self.deck_unless(from_ms, Default::default()) }
    /// The same, given up as soon as `drop` is set.
    pub fn deck_unless(&self, from_ms: u64, drop: Arc<AtomicBool>) -> Result<Deck> { std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.build(from_ms, drop))).unwrap_or_else(|_| Err(anyhow!("broken"))) }
    fn build(&self, from_ms: u64, drop: Arc<AtomicBool>) -> Result<Deck> {
        let gate = Arc::new(Gate { drop, ..Default::default() });
        if !crate::mp4::sound(&mut Cursor::gated(self.buf.clone(), gate.clone()), self.buf.len, self.buf.loaded() == 1.0)? { anyhow::bail!("broken"); }
        let mss = MediaSourceStream::new(Box::new(Cursor::gated(self.buf.clone(), gate.clone())), Default::default());
        let mut hint = Hint::new(); hint.with_extension("m4a");
        let mut fmt = symphonia::default::get_probe().format(&hint, mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())?.format;
        gate.jump.store(true, Relaxed);
        let tr = fmt.default_track().context("no track")?;
        let (id, params) = (tr.id, tr.codec_params.clone());
        let rate = params.sample_rate.unwrap_or(44100);
        let mut dec = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;
        let mut base = 0.0;
        if from_ms > 0 {
            let t = Time::new(from_ms / 1000, (from_ms % 1000) as f64 / 1000.0);
            let s = fmt.seek(SeekMode::Accurate, SeekTo::Time { time: t, track_id: Some(id) }).map_err(|e| anyhow!("seek {e}"))?;
            base = params.time_base.map(|b| { let x = b.calc_time(s.actual_ts); x.seconds as f64 * 1000.0 + x.frac * 1000.0 }).unwrap_or(from_ms as f64);
        }
        gate.open.store(true, Relaxed);
        let (prod, cons) = HeapRb::<f32>::new(rate as usize * 2 * 2).split();
        let flags = [(); 2].map(|_| Arc::new(AtomicBool::new(false))); let lead = Arc::new(AtomicU32::new(0)); let stop = gate.stop.clone();
        let ([ended, failed], quit, skipped) = (flags.clone(), stop.clone(), lead.clone());
        std::thread::Builder::new().name("decode".into()).stack_size(512 << 10).spawn(move || {
            // A decoder that trips over a broken file ends its song, nothing else.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut feed = Feed { out: prod, stop: quit.clone(), hold: VecDeque::with_capacity(PAD + 1), lead: if from_ms == 0 { PAD } else { 0 }, skipped };
                let mut sb: Option<SampleBuffer<f32>> = None;
                let mut errs = 0;
                loop {
                    if quit.load(Relaxed) { return true; }
                    let pkt = match fmt.next_packet() {
                        Ok(p) => p,
                        Err(SErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return true,
                        Err(SErr::ResetRequired) => return true,
                        Err(_) => return false,
                    };
                    if pkt.track_id() != id { continue; }
                    match dec.decode(&pkt) {
                        Ok(a) => {
                            let spec = *a.spec();
                            let need = a.capacity() * spec.channels.count();
                            if sb.as_ref().map_or(true, |s| s.capacity() < need) { sb = Some(SampleBuffer::new(a.capacity() as u64, spec)); }
                            let b = sb.as_mut().unwrap(); b.copy_interleaved_ref(a);
                            if !feed.push(b.samples(), spec.channels.count()) { return true; }
                        }
                        Err(SErr::DecodeError(_)) => { errs += 1; if errs > 40 { return false; } }
                        Err(_) => return false,
                    }
                }
            }));
            if !matches!(r, Ok(true)) { failed.store(true, Relaxed); }
            ended.store(true, Relaxed);
        })?;
        let [ended, failed] = flags; let gain = level(self.gain_db);
        Ok(Deck { token: self.token, cons, rs: Resampler::new(), slow: Stretch::new(rate as f64), rate: rate as f64, base_ms: base, frames: 0.0, dur_ms: self.dur_ms as f64, gain, gain_to: gain, lead, ended, failed, stop })
    }
}
/// AAC adds up to this many empty frames at either end of a file, and these files do not say how many.
/// The first block is never sound: it only prepares the second one.
const PAD: usize = 2112;
const BLOCK: usize = 1024;
const HUSH: f32 = 1e-4;
/// Passes decoded sound on and leaves out the padding, so that songs which belong together join up.
struct Feed { out: HeapProd<f32>, stop: Arc<AtomicBool>, hold: VecDeque<[f32; 2]>, lead: usize, skipped: Arc<AtomicU32> }
impl Feed {
    fn push(&mut self, s: &[f32], ch: usize) -> bool {
        for f in s.chunks_exact(ch) {
            let f = [f[0], if ch > 1 { f[1] } else { f[0] }]; let hush = f[0].abs() < HUSH && f[1].abs() < HUSH;
            if self.lead > 0 { if hush || self.lead > PAD - BLOCK { self.lead -= 1; self.skipped.fetch_add(1, Relaxed); continue; } self.lead = 0; }
            // The last silent frames wait here until sound follows them; at the end of the file nobody asks for them.
            if hush { self.hold.push_back(f); if self.hold.len() > PAD { let x = self.hold.pop_front().unwrap_or_default(); if !self.put(x) { return false; } } continue; }
            while let Some(x) = self.hold.pop_front() { if !self.put(x) { return false; } }
            if !self.put(f) { return false; }
        }
        true
    }
    fn put(&mut self, f: [f32; 2]) -> bool {
        while self.out.vacant_len() < 2 { if self.stop.load(Relaxed) { return false; } std::thread::sleep(Duration::from_millis(12)); }
        let _ = self.out.try_push(f[0]); let _ = self.out.try_push(f[1]); true
    }
}

enum Cmd { Play(Box<Deck>, f64, bool), Next(Option<Box<Deck>>), Playing(bool), Volume(f32), Rate(f64), Tape(bool), Eq([f32; 10]), Fade(f64), Gain(f32), Last(bool), Warm, Stop }

#[derive(Default)]
pub struct Status { broke: AtomicU64, pos: AtomicU64, dur: AtomicU64, token: AtomicU64, heard: AtomicU64, done: AtomicU64, still: AtomicU32, playing: AtomicBool, waiting: AtomicBool, open: AtomicBool, rate: AtomicU32 }

pub struct Mixer {
    rx: Receiver<Cmd>, ev: Sender<Event>, junk: Sender<Box<Deck>>, st: Arc<Status>, tap: HeapProd<f32>,
    cur: Option<Box<Deck>>, next: Option<Box<Deck>>, /// Decks on their way out: level and step per frame.
    old: Vec<(Box<Deck>, f32, f32)>,
    playing: bool, ramp: f32, vol: f32, vol_to: f32, speed: f64, speed_to: f64, tape: bool, fade_ms: f64, fade_in: (f32, f32), eq: Eq, eq_db: [f32; 10], rate: f64, dirty: bool,
    /// Stop after the current song.
    last: bool, heard: f64, still: f64, /// Sound will be needed in a moment.
    warm: bool,
}
/// Room for this many fading decks is set aside, so the callback never allocates.
const OLD: usize = 4;
impl Mixer {
    fn drop_deck(&mut self, d: Option<Box<Deck>>) { if let Some(d) = d { let _ = self.junk.try_send(d); } }
    /// Move `cur` to the outgoing slots, fading it over `ms`. Whatever was already fading hurries up.
    fn retire(&mut self, ms: f64) {
        let quick = 1.0 / (0.02 * self.rate) as f32; for o in &mut self.old { o.2 = o.2.max(quick); }
        if let Some(d) = self.cur.take() {
            if self.old.len() == OLD { let i = (0..OLD).min_by(|a, b| self.old[*a].1.total_cmp(&self.old[*b].1)).unwrap_or(0); let o = self.old.swap_remove(i).0; self.drop_deck(Some(o)); }
            // A song that is still coming in leaves from the level it has reached.
            self.old.push((d, self.fade_in.0, 1.0 / (ms / 1000.0 * self.rate) as f32));
        }
    }
    fn commands(&mut self) {
        while let Ok(c) = self.rx.try_recv() {
            match c {
                Cmd::Play(d, ms, on) => {
                    let same = self.cur.as_ref().is_some_and(|c| c.token == d.token);
                    self.heard = if same { self.heard + self.cur.as_ref().map(|c| c.heard()).unwrap_or(0.0) } else { 0.0 };
                    self.retire(if ms > 0.0 { ms } else if same { 25.0 } else { 160.0 });
                    self.fade_in = (0.0, 1.0 / (if ms > 0.0 { ms / 1000.0 } else { 0.03 } * self.rate) as f32);
                    if !same { let _ = self.ev.try_send(Event::Started(d.token)); }
                    self.cur = Some(d); self.playing = on;
                }
                Cmd::Next(d) => { let o = std::mem::replace(&mut self.next, d); self.drop_deck(o); }
                Cmd::Playing(p) => self.playing = p,
                Cmd::Volume(v) => self.vol_to = v,
                Cmd::Rate(r) => self.speed_to = r, Cmd::Tape(t) => self.tape = t,
                Cmd::Eq(e) => { self.eq_db = e; self.dirty = true; }
                Cmd::Fade(f) => self.fade_ms = f,
                Cmd::Gain(g) => if let Some(c) = &mut self.cur { c.gain_to = g; },
                Cmd::Last(l) => self.last = l, Cmd::Warm => self.warm = true,
                Cmd::Stop => { self.retire(80.0); let n = self.next.take(); self.drop_deck(n); }
            }
        }
        if self.dirty { self.eq.set(self.rate as f32, &self.eq_db); self.dirty = false; }
    }
    pub fn fill(&mut self, out: &mut [f32], ch: usize) {
        self.commands();
        // The speed glides, so a turn of the dial bends the music and does not break it.
        let n = (out.len() / ch) as f64;
        self.speed += (self.speed_to - self.speed) * (1.0 - (-n / self.rate / 0.09).exp());
        if (self.speed - self.speed_to).abs() < 0.0005 { self.speed = self.speed_to; }
        for d in self.cur.iter_mut().chain(self.old.iter_mut().map(|o| &mut o.0)).chain(self.next.iter_mut()) { d.pace(self.speed, self.rate, self.tape); }
        let step = 1.0 / (0.045 * self.rate) as f32;
        let mut starved = false;
        for f in out.chunks_exact_mut(ch) {
            let want = if self.playing && self.cur.is_some() { 1.0 } else { 0.0 };
            self.ramp += (want - self.ramp).clamp(-step, step);
            self.vol += (self.vol_to - self.vol) * 0.0008;
            let mut s = [0.0f32; 2];
            if self.ramp > 0.0 {
                if self.next.is_some() && self.old.is_empty() && !self.last && self.fade_ms > 0.0 && self.cur.as_ref().is_some_and(|c| c.left() < self.fade_ms) { self.advance(self.fade_ms); }
                let mut x = self.cur.as_mut().and_then(|d| d.frame());
                // The next song begins with the very frame the last one left empty.
                if x.is_none() && self.cur.as_ref().is_some_and(|d| d.drained()) { self.advance(0.0); x = self.cur.as_mut().and_then(|d| d.frame()); }
                match x {
                    Some(x) => { let g = (self.fade_in.0 * std::f32::consts::FRAC_PI_2).sin(); s = [x[0] * g, x[1] * g]; self.fade_in.0 = (self.fade_in.0 + self.fade_in.1).min(1.0); }
                    None => starved = self.cur.is_some(),
                }
            }
            let mut i = 0;
            while i < self.old.len() {
                let (d, g, k) = &mut self.old[i];
                if self.ramp > 0.0 || !self.playing { if let Some(x) = d.frame() { let e = (*g * std::f32::consts::FRAC_PI_2).sin(); s[0] += x[0] * e; s[1] += x[1] * e; } }
                *g -= *k;
                if *g <= 0.0 { let o = self.old.swap_remove(i).0; self.drop_deck(Some(o)); } else { i += 1; }
            }
            s = self.eq.run(s);
            let _ = self.tap.try_push((s[0] + s[1]) * 0.5 * self.ramp);
            let v = self.vol * self.vol * self.ramp;
            for (i, o) in f.iter_mut().enumerate() { *o = if i < 2 { limit(s[i] * v) } else { 0.0 }; }
            if ch == 1 { f[0] = limit((s[0] + s[1]) * 0.5 * v); }
        }
        self.still = if self.wants() || self.ramp > 0.0 || !self.old.is_empty() { 0.0 } else { self.still + n / self.rate };
        let st = &self.st;
        st.playing.store(self.wants(), Relaxed);
        st.waiting.store(starved && self.playing, Relaxed); st.still.store(self.still as u32, Relaxed);
        st.rate.store((self.speed as f32).to_bits(), Relaxed);
        if let Some(d) = &self.cur { st.pos.store(d.pos().max(0.0) as u64, Relaxed); st.dur.store(d.dur_ms as u64, Relaxed); st.token.store(d.token, Relaxed); st.heard.store((self.heard + d.heard()) as u64, Relaxed); }
    }
    fn wants(&self) -> bool { self.playing && self.cur.is_some() }
    /// Pause from the output's side, and say why.
    fn halt(&mut self, why: Event) { self.playing = false; self.st.playing.store(false, Relaxed); let _ = self.ev.try_send(why); }
    /// The output is closed: let go of what was fading, and start from silence next time.
    fn rest(&mut self) { self.ramp = 0.0; self.still = 0.0; while let Some(o) = self.old.pop() { self.drop_deck(Some(o.0)); } }
    fn advance(&mut self, fade: f64) {
        let Some(c) = &self.cur else { return }; let token = c.token;
        // Broken off early: stop here and say where, so another source can carry on from the same moment.
        if c.failed.load(Relaxed) && c.left() > 3000.0 {
            self.st.broke.store(c.pos().max(0.0) as u64, Relaxed); let _ = self.ev.try_send(Event::Failed(token));
            let o = self.cur.take(); self.drop_deck(o); self.fade_in = (1.0, 0.0); return;
        }
        // What is still to fade out will be heard as well.
        self.st.done.store((self.heard + c.heard() + if fade > 0.0 { c.left().max(0.0) } else { 0.0 }) as u64, Relaxed); self.heard = 0.0;
        let _ = self.ev.try_send(Event::Finished(token));
        if self.last { self.last = false; self.playing = false; let o = self.cur.take(); self.drop_deck(o); self.fade_in = (1.0, 0.0); return; }
        if fade > 0.0 { self.retire(fade); self.fade_in = (0.0, 1.0 / (fade / 1000.0 * self.rate) as f32); }
        else {
            // The filter keeps running across the join, so not a frame is lost inside it.
            if let (Some(c), Some(n)) = (&mut self.cur, &mut self.next) { if c.rate == n.rate && n.frames == 0.0 { std::mem::swap(&mut c.rs, &mut n.rs); } }
            let o = self.cur.take(); self.drop_deck(o); self.fade_in = (1.0, 0.0);
        }
        self.cur = self.next.take();
        let _ = self.ev.try_send(match &self.cur { Some(d) => Event::Started(d.token), None => Event::Idle });
    }
}
#[inline]
fn limit(x: f32) -> f32 { let a = x.abs(); if a < 0.9 { x } else { x.signum() * (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh()) } }

pub struct Engine { tx: Sender<Cmd>, wake: Sender<()>, st: Arc<Status>, pub events: Receiver<Event>, tap: Mutex<(HeapCons<f32>, Vec<f32>)>, rate: Arc<AtomicU32> }

impl Engine {
    pub fn mixer(rate: f64) -> (Engine, Mixer) { let (e, m, _) = Self::parts(rate); (e, m) }
    fn parts(rate: f64) -> (Engine, Mixer, Receiver<()>) {
        let (tx, rx) = unbounded(); let (ev, events) = bounded(64); let (junk, bin) = bounded::<Box<Deck>>(16); let (wake, woken) = bounded(1);
        // Free finished decks away from the audio callback.
        std::thread::Builder::new().name("bin".into()).stack_size(64 << 10).spawn(move || for d in bin { drop(d) }).expect("thread");
        let (tap, cons) = HeapRb::<f32>::new(FFT * 4).split();
        let st = Arc::new(Status::default());
        let m = Mixer { rx, ev, junk, st: st.clone(), tap, cur: None, next: None, old: Vec::with_capacity(OLD), playing: false, ramp: 0.0, vol: 0.8, vol_to: 0.8, speed: 1.0, speed_to: 1.0, tape: false, fade_ms: 0.0, fade_in: (1.0, 0.0), eq: Eq::default(), eq_db: [0.0; 10], rate, dirty: false, last: false, heard: 0.0, still: 0.0, warm: false };
        (Engine { tx, wake, st, events, tap: Mutex::new((cons, vec![0.0; FFT])), rate: Arc::new(AtomicU32::new(rate as u32)) }, m, woken)
    }
    /// The output opens when something is to be heard, and closes after a while of silence or when the engine is dropped.
    pub fn start() -> Engine {
        let (e, m, woken) = Self::parts(48000.0);
        let (m, rate) = (Arc::new(Mutex::new(m)), e.rate.clone());
        std::thread::Builder::new().name("output".into()).spawn(move || output(m, rate, woken)).expect("thread");
        e
    }
    fn send(&self, c: Cmd) { let _ = self.tx.send(c); let _ = self.wake.try_send(()); }
    pub fn play(&self, d: Deck) { self.cue(d, 0.0, true); }
    /// Replace what is playing over `ms`, both audible meanwhile.
    pub fn blend(&self, d: Deck, ms: f64) { self.cue(d, ms, true); }
    /// Put a deck in place, playing or paused.
    /// The wish counts at once: a jump made while the device is still opening must not read it as a pause.
    pub fn cue(&self, d: Deck, ms: f64, on: bool) { self.st.playing.store(on, Relaxed); self.send(Cmd::Play(Box::new(d), ms, on)); }
    pub fn set_next(&self, d: Option<Deck>) { self.send(Cmd::Next(d.map(Box::new))); }
    pub fn playing(&self, on: bool) { self.st.playing.store(on, Relaxed); self.send(Cmd::Playing(on)); }
    pub fn volume(&self, v: f32) { self.send(Cmd::Volume(v.clamp(0.0, 1.0))); }
    pub fn speed(&self, r: f64) { self.send(Cmd::Rate(r.clamp(0.5, 2.0))); }
    /// Let the pitch follow the speed, as on a tape.
    pub fn tape(&self, on: bool) { self.send(Cmd::Tape(on)); }
    pub fn eq(&self, db: [f32; 10]) { self.send(Cmd::Eq(db.map(|x| x.clamp(-12.0, 12.0)))); }
    pub fn crossfade(&self, ms: u32) { self.send(Cmd::Fade(ms.min(12000) as f64)); }
    /// Change the level of the current song, in the terms of `Source::gain_db`.
    pub fn gain(&self, db: f32) { self.send(Cmd::Gain(level(db))); }
    /// Play the current song to its end and nothing after it.
    pub fn last(&self, on: bool) { self.send(Cmd::Last(on)); }
    /// Open the output while the song is still on its way.
    pub fn warm(&self) { self.send(Cmd::Warm); }
    pub fn stop(&self) { self.send(Cmd::Stop); }
    /// Where the last song that broke off had got to.
    pub fn broke(&self) -> u64 { self.st.broke.load(Relaxed) }
    pub fn position(&self) -> u64 { self.st.pos.load(Relaxed) }
    pub fn duration(&self) -> u64 { self.st.dur.load(Relaxed) }
    /// How much of the current song has really been played, in ms. Jumping ahead does not count.
    pub fn heard(&self) -> u64 { self.st.heard.load(Relaxed) }
    /// The same for the song that finished last.
    pub fn done(&self) -> u64 { self.st.done.load(Relaxed) }
    pub fn token(&self) -> u64 { self.st.token.load(Relaxed) }
    pub fn is_playing(&self) -> bool { self.st.playing.load(Relaxed) }
    /// The output device is held open.
    pub fn is_open(&self) -> bool { self.st.open.load(Relaxed) }
    pub fn is_waiting(&self) -> bool { self.st.waiting.load(Relaxed) }
    /// Copy the most recent window of output for analysis.
    pub fn window(&self, out: &mut [f32]) -> f32 {
        let mut g = self.tap.lock(); let (cons, hist) = &mut *g;
        let mut tmp = [0.0; 1024];
        loop { let n = cons.pop_slice(&mut tmp); if n == 0 { break; } hist.drain(..n); hist.extend_from_slice(&tmp[..n]); }
        out.copy_from_slice(&hist[..out.len()]);
        self.rate.load(Relaxed) as f32
    }
}
/// Seconds of silence after which the device is given back, so the computer may sleep.
const REST: u32 = 20;
fn feed<T: cpal::SizedSample + cpal::FromSample<f32>>(dev: &cpal::Device, conf: &cpal::StreamConfig, m: Arc<Mutex<Mixer>>, err: impl FnMut(cpal::StreamError) + Send + 'static) -> Result<cpal::Stream> {
    let (ch, mut t) = (conf.channels as usize, vec![]);
    Ok(dev.build_output_stream(conf, move |o: &mut [T], _: &_| { t.resize(o.len(), 0.0); m.lock().fill(&mut t, ch); for (a, b) in o.iter_mut().zip(&t) { *a = T::from_sample(*b); } }, err, None)?)
}
fn open(host: &cpal::Host, mixer: &Arc<Mutex<Mixer>>, rate: &AtomicU32, broken: Arc<AtomicBool>) -> Result<cpal::Stream> {
    use cpal::SampleFormat::*;
    let dev = host.default_output_device().context("no output")?; let cfg = dev.default_output_config()?; let sr = cfg.sample_rate().0;
    { let mut m = mixer.lock(); m.rate = sr as f64; m.dirty = true; } rate.store(sr, Relaxed);
    let (conf, m, err) = (cpal::StreamConfig::from(cfg.clone()), mixer.clone(), move |_| broken.store(true, Relaxed));
    let s = match cfg.sample_format() { F32 => feed::<f32>(&dev, &conf, m, err)?, I16 => feed::<i16>(&dev, &conf, m, err)?, I32 => feed::<i32>(&dev, &conf, m, err)?, U16 => feed::<u16>(&dev, &conf, m, err)?, U8 => feed::<u8>(&dev, &conf, m, err)?, F64 => feed::<f64>(&dev, &conf, m, err)?, f => return Err(anyhow!("format {f:?}")) };
    s.play()?; Ok(s)
}
fn output(mixer: Arc<Mutex<Mixer>>, rate: Arc<AtomicU32>, wake: Receiver<()>) {
    let host = cpal::default_host(); let name = || host.default_output_device().and_then(|d| d.name().ok()); let mut fails = 0;
    loop {
        // Closed: commands still have to be carried out, so an empty block is asked for whenever one arrives.
        loop { { let mut m = mixer.lock(); m.fill(&mut [], 2); if m.wants() || std::mem::take(&mut m.warm) { break; } } if wake.recv_timeout(Duration::from_secs(60)) == Err(Disconnected) { return; } }
        let (broken, current) = (Arc::new(AtomicBool::new(false)), name());
        let Ok(stream) = open(&host, &mixer, &rate, broken.clone()) else {
            fails += 1; if fails == 2 { fails = 0; mixer.lock().halt(Event::Mute); }
            if wake.recv_timeout(Duration::from_secs(2)) == Err(Disconnected) { return; } continue;
        };
        fails = 0; let st = mixer.lock().st.clone(); st.still.store(0, Relaxed); st.open.store(true, Relaxed); let mut look = Instant::now();
        loop {
            if wake.recv_timeout(Duration::from_millis(500)) == Err(Disconnected) { return; }
            if st.still.load(Relaxed) >= REST { break; }
            if broken.load(Relaxed) || look.elapsed().as_millis() > 1500 { look = Instant::now();
                // Follow the system's default device, but do not carry on aloud when the one in use was taken away. Android tells that by itself, and its devices have no names here.
                if name() != current || broken.load(Relaxed) {
                    let there = cfg!(target_os = "android") || current.as_ref().is_none_or(|c| host.output_devices().is_ok_and(|mut l| l.any(|d| d.name().is_ok_and(|n| n == *c))));
                    if !there { let mut m = mixer.lock(); if m.wants() { m.halt(Event::Unplugged); } } break;
                } }
        }
        drop(stream); st.open.store(false, Relaxed); mixer.lock().rest();
    }
}

#[cfg(test)]
mod tests;
