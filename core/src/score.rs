//! What a finished download can tell us about a song: its shape, tempo, most repeated passage,
//! and harmony, which is enough to line up two versions of the same song.
use crate::stream::{Buffer, Cursor};
use anyhow::Result;
use rustfft::{num_complex::Complex, FftPlanner};
use std::sync::Arc;
use crate::sound;
use symphonia::core::audio::SampleBuffer;

pub const POINTS: usize = 480;
const STEP: usize = 1024;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Score {
    pub dur_ms: u32, pub bpm: f32, pub beat_ms: f32, /// How regular the pulse is, 0 to 1.
    pub sure: f32, pub hook_ms: u32, pub hook_len: u32,
    pub loud: Vec<u8>, pub tone: Vec<u8>, /// Twelve pitch classes per frame of `frame_ms`.
    pub chroma: Vec<u8>, pub frame_ms: f32,
}

fn mono(buf: Arc<Buffer>) -> Result<(Vec<f32>, f32)> {
    if sound::boxed(&mut Cursor::new(buf.clone())) && !crate::mp4::sound(&mut Cursor::new(buf.clone()), buf.len, buf.loaded() == 1.0)? { anyhow::bail!("broken"); }
    let o = sound::open(Box::new(Cursor::new(buf)))?; let (rate, mut d) = (o.rate(), o.decoder()?); let sound::Opened { mut fmt, track: id, .. } = o; let dec = (rate / 11025).max(1) as usize;
    let mut out = Vec::with_capacity(11025 * 240); let (mut acc, mut n) = (0.0f32, 0usize); let mut sb: Option<SampleBuffer<f32>> = None;
    while let Ok(p) = fmt.next_packet() {
        if p.track_id() != id { continue; }
        let Ok(a) = d.decode(&p) else { continue }; let spec = *a.spec(); let ch = spec.channels.count();
        if sb.as_ref().map_or(true, |s| s.capacity() < a.capacity() * ch) { sb = Some(SampleBuffer::new(a.capacity() as u64, spec)); }
        let b = sb.as_mut().unwrap(); b.copy_interleaved_ref(a);
        for f in b.samples().chunks_exact(ch) { acc += f.iter().sum::<f32>() / ch as f32; n += 1; if n == dec { out.push(acc / dec as f32); acc = 0.0; n = 0; } }
        if out.len() > 11025 * 900 { break; }
    }
    Ok((out, rate as f32 / dec as f32))
}

fn spread(v: &[f32], n: usize) -> Vec<f32> { if v.is_empty() { return vec![0.0; n]; } (0..n).map(|i| { let a = i * v.len() / n; let b = ((i + 1) * v.len() / n).max(a + 1).min(v.len()); v[a.min(b - 1)..b].iter().sum::<f32>() / (b - a.min(b - 1)) as f32 }).collect() }
fn level(v: Vec<f32>) -> Vec<u8> { let mut s = v.clone(); s.sort_by(f32::total_cmp); let (lo, hi) = (s[s.len() / 50], s[s.len() * 49 / 50]); v.iter().map(|x| ((x - lo) / (hi - lo).max(1e-6) * 255.0).clamp(0.0, 255.0) as u8).collect() }

/// How far a song lies above -14 LUFS, near enough to bring files without a note about it to one level. Quiet passages do not count.
pub fn level_of(x: &[f32], rate: f32) -> f32 {
    let p: Vec<f32> = x.chunks((rate * 0.4) as usize).map(|c| c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).filter(|p| *p > 1e-7).collect(); let mean = |l: &mut dyn Iterator<Item = f32>| { let (mut s, mut n) = (0.0, 0); for v in l { s += v; n += 1; } s / n.max(1) as f32 };
    let gate = mean(&mut p.iter().copied()) * 0.1; let m = mean(&mut p.iter().copied().filter(|v| *v > gate)); if m <= 0.0 { return 0.0; } 10.0 * m.log10() + 2.3 + 14.0
}
/// The same as `analyse`, with the level of the song.
pub fn weigh(buf: Arc<Buffer>) -> Result<(Score, crate::ear::Trace, f32)> { let (x, rate) = mono(buf)?; Ok((measure(&x, rate), crate::ear::trace(&x, rate), level_of(&x, rate))) }
/// Shape and tempo of a song, together with what is remembered of its sound.
pub fn analyse(buf: Arc<Buffer>) -> Result<(Score, crate::ear::Trace)> { let (x, rate) = mono(buf)?; Ok((measure(&x, rate), crate::ear::trace(&x, rate))) }
pub fn measure(x: &[f32], rate: f32) -> Score {
    let dur = x.len() as f32 / rate; if dur < 5.0 { return Score::default(); }
    let mut pl = FftPlanner::<f32>::new();
    // Pulse: how much each short frame rises over the last.
    let (w, hop) = (512, 128); let f = pl.plan_fft_forward(w); let win: Vec<f32> = (0..w).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / w as f32).cos()).collect();
    let mut c = vec![Complex::default(); w]; let mut last = vec![0.0f32; w / 2]; let (mut flux, mut low, mut cent) = (vec![], vec![], vec![]);
    for k in (0..x.len().saturating_sub(w)).step_by(hop) {
        for i in 0..w { c[i] = Complex::new(x[k + i] * win[i], 0.0); } f.process(&mut c);
        let (mut s, mut l, mut a, mut b) = (0.0, 0.0, 0.0, 1e-6);
        for i in 1..w / 2 { let p = c[i].norm(); let m = (1.0 + 60.0 * p).ln(); let d = (m - last[i]).max(0.0); s += d; if i < 8 { l += d; } last[i] = m; a += p * i as f32; b += p; }
        flux.push(s); low.push(l); cent.push(a / b);
    }
    let fr = rate / hop as f32;
    let flat = |v: &[f32]| -> Vec<f32> { let r = (fr * 0.6) as usize; let mut sum = vec![0.0f64; v.len() + 1]; for i in 0..v.len() { sum[i + 1] = sum[i] + v[i] as f64; } (0..v.len()).map(|i| { let (a, b) = (i.saturating_sub(r), (i + r).min(v.len())); (v[i] - ((sum[b] - sum[a]) / (b - a) as f64) as f32).max(0.0) }).collect() };
    let (on, lo) = (flat(&flux), flat(&low));
    let ac = |l: f32| -> f32 { let n = on.len(); let mut s = 0.0; let (i, t) = (l as usize, l.fract()); if i + 1 >= n { return 0.0; } for k in (0..n - i - 1).step_by(2) { s += on[k] * (on[k + i] * (1.0 - t) + on[k + i + 1] * t); } s / ((n - i) as f32 / 2.0) };
    let zero = ac(0.0).max(1e-9); let mut best = (0.0f32, 0.0f32);
    let mut bpm = 60.0; while bpm < 190.0 { let l = 60.0 / bpm * fr; let s = (ac(l) + 0.5 * ac(l * 2.0) + 0.25 * ac(l * 4.0)) * (-0.5 * ((bpm / 115.0f32).log2() / 0.9).powi(2)).exp(); if s > best.0 { best = (s, bpm); } bpm += 0.5; }
    // Silence has no pulse.
    if best.1 == 0.0 { return Score { dur_ms: (x.len() as f32 / rate * 1000.0) as _, ..Default::default() }; }
    // Refine over many bars, where a small error in tempo becomes a large one in time.
    let mut fine = (0.0, best.1); for i in -40..=40 { let b = best.1 + i as f32 * 0.02; let l = 60.0 / b * fr; let s = ac(l * 16.0) + ac(l * 32.0) + ac(l * 8.0); if s > fine.0 { fine = (s, b); } }
    let bpm = fine.1; let l = 60.0 / bpm * fr; let sure = (ac(l) / zero / 0.6).clamp(0.0, 1.0);
    let comb = |v: &[f32], off: f32, step: f32| { let (mut s, mut n, mut p) = (0.0, 0, off); while (p as usize) < v.len() { s += v[p as usize]; n += 1; p += step; } s / n.max(1) as f32 };
    let mut ph = (0.0, 0.0); for i in 0..48 { let o = i as f32 / 48.0 * l; let s = comb(&on, o, l); if s > ph.0 { ph = (s, o); } }
    let bar = (0..4).map(|b| ph.1 + b as f32 * l).max_by(|a, b| comb(&lo, *a, l * 4.0).total_cmp(&comb(&lo, *b, l * 4.0))).unwrap();
    // Shape.
    let block = (rate * 0.05) as usize; let rms: Vec<f32> = x.chunks(block).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt().max(1e-4).log10()).collect();
    let loud = level(spread(&rms, POINTS)); let tone = level(spread(&cent, POINTS));
    // Harmony.
    let big = 4096; let g = pl.plan_fft_forward(big); let hann: Vec<f32> = (0..big).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / big as f32).cos()).collect(); let mut c = vec![Complex::default(); big];
    let note: Vec<Option<usize>> = (0..big / 2).map(|i| { let h = i as f32 * rate / big as f32; (80.0..2100.0).contains(&h).then(|| ((12.0 * (h / 440.0).log2()).round() as i32).rem_euclid(12) as usize) }).collect();
    let per = ((rate * 0.5) / STEP as f32).round().max(1.0) as usize; let mut ch: Vec<[f32; 12]> = vec![]; let (mut sum, mut n) = ([0.0f32; 12], 0);
    for k in (0..x.len().saturating_sub(big)).step_by(STEP) {
        for i in 0..big { c[i] = Complex::new(x[k + i] * hann[i], 0.0); } g.process(&mut c);
        for i in 2..big / 2 - 1 { if let Some(p) = note[i] { let m = c[i].norm(); if m > c[i - 1].norm() && m >= c[i + 1].norm() { sum[p] += m.sqrt(); } } }
        n += 1; if n == per { unit(&mut sum); ch.push(sum); sum = [0.0; 12]; n = 0; }
    }
    let frame_ms = (per * STEP) as f32 / rate * 1000.0;
    let (h, hl) = hook(&ch, &loud, frame_ms);
    let snap = |ms: f32| if sure > 0.35 { let b = 240_000.0 / bpm; let o = bar / fr * 1000.0; (((ms - o) / b).round() * b + o).max(0.0) } else { ms };
    Score { dur_ms: (dur * 1000.0) as u32, bpm, beat_ms: bar / fr * 1000.0, sure, hook_ms: snap(h) as u32, hook_len: hl as u32, loud, tone, chroma: ch.iter().flat_map(|c| c.iter().map(|v| (v * 255.0) as u8)).collect(), frame_ms }
}
fn unit(v: &mut [f32; 12]) { let m = v.iter().sum::<f32>() / 12.0; for x in v.iter_mut() { *x = (*x - m * 0.7).max(0.0); } let n = v.iter().map(|x| x * x).sum::<f32>().sqrt(); if n > 1e-6 { for x in v.iter_mut() { *x /= n; } } }
fn dot(a: &[f32; 12], b: &[f32; 12]) -> f32 { a.iter().zip(b).map(|(x, y)| x * y).sum() }

/// The passage that comes back most often, weighted towards the loud part of the song.
fn hook(c: &[[f32; 12]], loud: &[u8], frame: f32) -> (f32, f32) {
    let len = (22_000.0 / frame) as usize; let n = c.len(); if n < len * 2 + 8 { return (0.0, n as f32 * frame); }
    let mut again = vec![0.0f32; n - len];
    for lag in (len / 2)..(n - len) { // similarity along one diagonal, as a running window
        let d: Vec<f32> = (0..n - lag).map(|i| dot(&c[i], &c[i + lag])).collect(); if d.len() < len { continue; } let mut s: f32 = d[..len].iter().sum();
        for i in 0..=d.len() - len { if i > 0 { s += d[i + len - 1] - d[i - 1]; } let v = s / len as f32; if i < again.len() && v > again[i] { again[i] = v; } if i + lag < again.len() && v > again[i + lag] { again[i + lag] = v; } }
    }
    let at = |i: usize| loud[(i * loud.len() / n).min(loud.len() - 1)] as f32 / 255.0;
    let energy: Vec<f32> = (0..n - len).map(|i| (i..i + len).map(at).sum::<f32>() / len as f32).collect();
    // A chorus usually starts with a lift, and not in the first seconds.
    let score = |i: usize| again[i] + 0.55 * energy[i] + 0.25 * (energy[i] - if i >= 8 { (i - 8..i).map(at).sum::<f32>() / 8.0 } else { energy[i] }) - if (i as f32) * frame < 18_000.0 { 0.15 } else { 0.0 };
    let i = (0..n - len).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap();
    // Start where the sound lifts rather than somewhere in the run-up.
    let w = (4000.0 / frame) as usize; let lift = |k: usize| (k..(k + w).min(n)).map(at).sum::<f32>() / w as f32 - (k.saturating_sub(w)..k).map(at).sum::<f32>() / w as f32;
    let k = (i.max(w)..(i + len / 2).min(n - w)).max_by(|a, b| lift(*a).total_cmp(&lift(*b))).unwrap_or(i); let i = if lift(k) > 0.10 { k } else { i };
    (i as f32 * frame, len.min(n - i) as f32 * frame)
}

/// Time correspondence between two versions, whatever their key and tempo.
#[derive(Clone, Debug)]
pub struct Match { pub shift: usize, pub alike: f32, path: Vec<(u32, u32)>, fa: f32, fb: f32, speed: f32 }
impl Match {
    pub fn at(&self, ms: f32) -> f32 {
        let p = &self.path; let i = ms / self.fa; let k = p.partition_point(|q| (q.0 as f32) <= i);
        let q = if k == 0 { let q = p[0]; (q.0 as f32, q.1 as f32) } else { let q = p[k - 1]; if k < p.len() { let r = p[k]; let t = (i - q.0 as f32) / (r.0 - q.0).max(1) as f32; return (q.1 as f32 + t.clamp(0.0, 1.0) * (r.1 - q.1) as f32) * self.fb; } (q.0 as f32, q.1 as f32) };
        ((q.1 * self.fb) + (ms - q.0 * self.fa) * self.speed).max(0.0)
    }
}
pub fn align(a: &Score, b: &Score) -> Option<Match> {
    let read = |s: &Score| -> Vec<[f32; 12]> { s.chroma.chunks_exact(12).map(|c| std::array::from_fn(|i| c[i] as f32 / 255.0)).collect() };
    let (x, y) = (read(a), read(b)); if x.len() < 20 || y.len() < 20 || x.len() > 1400 || y.len() > 1400 { return None; }
    let mean = |v: &[[f32; 12]]| -> [f32; 12] { std::array::from_fn(|i| v.iter().map(|c| c[i]).sum::<f32>()) }; let (p, q) = (mean(&x), mean(&y));
    let turn = |c: &[f32; 12], s: usize| -> [f32; 12] { std::array::from_fn(|i| c[(i + 12 - s) % 12]) };
    let mut keys: Vec<(f32, usize)> = (0..12).map(|s| (dot(&p, &turn(&q, s)), s)).collect(); keys.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (n, m) = (x.len(), y.len()); let mut best: Option<Match> = None;
    for &(_, s) in &keys[..3] {
        let z: Vec<_> = y.iter().map(|c| turn(c, s)).collect(); let w = m + 1; let mut d = vec![0.0f32; (n + 1) * w]; let mut from = vec![0u8; (n + 1) * w];
        // Local alignment: matching frames earn, mismatches and uneven steps cost.
        let (mut top, mut end) = (0.0, (0, 0));
        for i in 1..=n { for j in 1..=m { let e = dot(&x[i - 1], &z[j - 1]) - 0.62;
            let o = [(d[(i - 1) * w + j - 1] + e, 1), (if i > 1 { d[(i - 2) * w + j - 1] + e - 0.08 } else { 0.0 }, 2), (if j > 1 { d[(i - 1) * w + j - 2] + e - 0.08 } else { 0.0 }, 3), (d[(i - 1) * w + j] - 0.3, 4), (d[i * w + j - 1] - 0.3, 5)];
            let (v, k) = o.into_iter().fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a }); d[i * w + j] = v; from[i * w + j] = k; if v > top { top = v; end = (i, j); } } }
        let (mut i, mut j) = end; let mut path = vec![]; let mut sum = 0.0;
        while i > 0 && j > 0 && from[i * w + j] > 0 { path.push((i as u32 - 1, j as u32 - 1)); sum += dot(&x[i - 1], &z[j - 1]); match from[i * w + j] { 1 => { i -= 1; j -= 1 } 2 => { i -= 2; j -= 1 } 3 => { i -= 1; j -= 2 } 4 => i -= 1, _ => j -= 1 } }
        if path.len() < 12 { continue; } path.reverse(); path.dedup_by_key(|p| p.0);
        let cover = (path.last().unwrap().0 - path[0].0) as f32 / n.min(m) as f32; let alike = sum / path.len() as f32 * cover.min(1.0);
        let speed = ((path.last().unwrap().1 - path[0].1) as f32 * b.frame_ms / ((path.last().unwrap().0 - path[0].0).max(1) as f32 * a.frame_ms)).clamp(0.5, 2.0);
        if best.as_ref().map_or(true, |b| alike > b.alike) { best = Some(Match { shift: s, alike, path, fa: a.frame_ms, fb: b.frame_ms, speed }); }
    }
    best.filter(|m| m.alike > 0.35)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silence_has_no_score() { assert!(measure(&vec![0.0; 11025 * 40], 11025.0).bpm == 0.0); }
    /// A small tune: chords with a click on each beat, a repeated loud section, any key and tempo.
    fn tune(bpm: f32, key: i32, lead: f32) -> Vec<f32> {
        let r = 11025.0; let form = [0, 1, 2, 3, 4, 5, 4, 5, 1, 0, 3, 2, 4, 5, 4, 5, 2, 1]; let chords = [[0, 4, 7], [2, 5, 9], [4, 7, 11], [5, 9, 0], [7, 11, 2], [9, 0, 4]];
        let bar = 240.0 / bpm; let n = ((lead + bar * form.len() as f32 * 2.0) * r) as usize;
        (0..n).map(|i| { let t = i as f32 / r - lead; if t < 0.0 { return 0.0005 * ((i * 7919 % 101) as f32 / 50.0 - 1.0); } let b = t / bar; let k = form[(b / 2.0) as usize % form.len()]; let big = if k >= 4 { 0.24 } else { 0.1 };
            let beat = (t * bpm / 60.0).fract(); let first = ((t * bpm / 60.0) as i32) % 4 == 0; let env = (-beat * 14.0).exp();
            let tone: f32 = chords[k].iter().map(|c| (std::f32::consts::TAU * 261.6 * 2f32.powf((c + key) as f32 / 12.0) * t).sin()).sum::<f32>() * big / 3.0;
            tone + env * 0.25 * ((i * 7919 % 101) as f32 / 50.0 - 1.0) + if first { env * 0.3 * (std::f32::consts::TAU * 70.0 * t).sin() } else { 0.0 } }).collect()
    }
    #[test] fn tempo_and_hook() {
        for bpm in [84.0, 120.0, 138.0] { let s = measure(&tune(bpm, 0, 1.0), 11025.0); let r = s.bpm / bpm; assert!((r - 1.0).abs() < 0.01 || (r - 2.0).abs() < 0.02 || (r - 0.5).abs() < 0.005, "{bpm} -> {}", s.bpm); assert_eq!(s.loud.len(), POINTS);
            let bar = 240.0 / bpm; let k = ((s.hook_ms as f32 / 1000.0 - 1.0) / (bar * 2.0)) as usize; assert!([3, 4, 5, 11, 12, 13].contains(&k), "{bpm} hook in part {k}"); }
    }
    #[test] fn versions_line_up() {
        let a = measure(&tune(100.0, 0, 1.0), 11025.0);
        for (bpm, key, lead) in [(100.0, 0, 6.0), (125.0, 3, 1.0), (88.0, -2, 4.0)] { let b = measure(&tune(bpm, key, lead), 11025.0); let m = align(&a, &b).expect("match");
            for t in [15.0f32, 40.0, 60.0] { let want = (t - 1.0) * 100.0 / bpm + lead; let got = m.at(t * 1000.0) / 1000.0; assert!((got - want).abs() < 1.6, "bpm {bpm} key {key}: {t}s -> {got}, expected {want}"); } }
    }
}
