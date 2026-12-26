//! What the program remembers of the sound of a song, small enough to keep for a whole library:
//! the peaks of its spectrum, which find the same recording again through noise, and the line
//! its voice follows, which finds a song from humming.
use rayon::prelude::*;
use rustfft::{num_complex::Complex, FftPlanner};
use std::collections::HashMap;

/// Every sound is brought to this rate first.
pub const RATE: f32 = 11025.0;
const W: usize = 1024;
const HOP: usize = 256;
/// Frames of the melody line per second.
pub const PACE: f32 = 10.0;
/// Steps of the melody line in one octave, and how many are kept. Zero stands for silence.
const OCT: usize = 36;
const TOP: usize = 126;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace { /// Peaks as (frame, bin), in order of time.
    pub peaks: Vec<(u16, u16)>, pub line: Vec<u8> }
impl Trace {
    pub fn pack(&self) -> Vec<u8> { self.peaks.iter().flat_map(|p| [p.0.to_le_bytes(), p.1.to_le_bytes()].concat()).collect() }
    pub fn unpack(b: &[u8], line: Vec<u8>) -> Self { Self { peaks: b.chunks_exact(4).map(|c| (u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]]))).collect(), line } }
}
/// `rate` may differ a little from `RATE`. Of very long sounds only the beginning is kept.
pub fn trace(x: &[f32], rate: f32) -> Trace {
    let x = &x[..x.len().min((RATE * 900.0) as usize)]; if (rate - RATE).abs() < 1.0 { return Trace { peaks: peaks(x), line: line(x) }; }
    let mut r = crate::dsp::Resampler::new(); r.set((rate / RATE) as f64); let mut it = x.iter(); let mut y = vec![]; while let Some((f, _)) = r.next(|| it.next().map(|v| [*v, *v])) { y.push(f[0]); } Trace { peaks: peaks(&y), line: line(&y) }
}

fn hann(n: usize) -> Vec<f32> { (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect() }

/// Points that stand out from everything around them, about thirty in a second.
pub fn peaks(x: &[f32]) -> Vec<(u16, u16)> {
    if x.len() < W { return vec![]; }
    let f = FftPlanner::<f32>::new().plan_fft_forward(W); let win = hann(W); let mut buf = vec![Complex::default(); W];
    let n = ((x.len() - W) / HOP + 1).min(u16::MAX as usize); let b = W / 2;
    let mut s = vec![0f32; n * b];
    for t in 0..n { for i in 0..W { buf[i] = Complex::new(x[t * HOP + i] * win[i], 0.0); } f.process(&mut buf); for k in 4..b - 4 { s[t * b + k] = (buf[k].norm_sqr() + 1e-9).ln(); } }
    // Largest value nearby, first along frequency, then along time.
    let (rf, rt) = (12usize, 7usize); let mut m = vec![f32::MIN; n * b];
    for t in 0..n { let r = &s[t * b..(t + 1) * b]; for k in 4..b - 4 { m[t * b + k] = r[k.saturating_sub(rf).max(4)..(k + rf + 1).min(b - 4)].iter().cloned().fold(f32::MIN, f32::max); } }
    let mut out: Vec<(u16, u16, f32)> = vec![];
    for t in 0..n { for k in 5..b - 5 { let v = s[t * b + k]; if v < m[t * b + k] { continue; }
        if (t.saturating_sub(rt)..(t + rt + 1).min(n)).all(|q| m[q * b + k] <= v) { out.push((t as u16, k as u16, v)); } } }
    // The strongest of every second, so that quiet passages keep theirs as well.
    let per = (RATE / HOP as f32) as usize; let mut keep = vec![]; let mut i = 0;
    while i < out.len() { let sec = out[i].0 as usize / per; let mut j = i; while j < out.len() && out[j].0 as usize / per == sec { j += 1; } let mut g = out[i..j].to_vec(); g.sort_by(|a, b| b.2.total_cmp(&a.2)); g.truncate(30); g.sort_by_key(|p| (p.0, p.1)); keep.extend(g.into_iter().map(|p| (p.0, p.1))); i = j; }
    keep
}
/// Pairs of peaks: both bins, the time between them, and when the first one sounds.
fn pairs(p: &[(u16, u16)], fan: usize, mut f: impl FnMut(u32, u16)) {
    for (i, a) in p.iter().enumerate() { let mut n = 0; for b in &p[i + 1..] { let d = b.0 - a.0; if d < 3 { continue; } if d > 63 || n >= fan { break; } if a.1.abs_diff(b.1) > 120 { continue; } n += 1; f((a.1 as u32) << 15 | (b.1 as u32) << 6 | d as u32, a.0); } }
}
/// What was heard, ready to be looked for.
pub struct Heard { at: HashMap<u32, Vec<u16>>, bits: Vec<u64>, n: usize }
impl Heard {
    pub fn new(x: &[f32]) -> Self {
        let p = peaks(x); let mut at: HashMap<u32, Vec<u16>> = HashMap::new(); let mut n = 0;
        // A bin may lie one further down or up when the sound went through a room.
        pairs(&p, 9, |h, t| { n += 1; for (a, b) in [(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] { let k = (h as i32 + (a << 15) + (b << 6)) as u32; at.entry(k).or_default().push(t); } });
        let mut bits = vec![0u64; 1 << 12]; for k in at.keys() { let q = k.wrapping_mul(0x9E37_79B1) >> 14; bits[(q >> 6) as usize] |= 1 << (q & 63); } Self { at, bits, n }
    }
    /// Pairs that agree on one place in the song: how many, and which second.
    pub fn against(&self, song: &[(u16, u16)]) -> (u32, f32) {
        let mut v: HashMap<i32, u32> = HashMap::new();
        pairs(song, 5, |h, t| { let q = h.wrapping_mul(0x9E37_79B1) >> 14; if self.bits[(q >> 6) as usize] >> (q & 63) & 1 == 0 { return; } if let Some(l) = self.at.get(&h) { for q in l { *v.entry((t as i32 - *q as i32).div_euclid(2)).or_default() += 1; } } });
        let (k, n) = v.iter().map(|(k, n)| (*k, n + v.get(&(k + 1)).copied().unwrap_or(0))).max_by_key(|x| x.1).unwrap_or((0, 0)); (n, k as f32 * 2.0 * HOP as f32 / RATE)
    }
    pub fn len(&self) -> usize { self.n }
    pub fn is_empty(&self) -> bool { self.n == 0 }
}
/// The same recording among the known ones: its place in the list, the second it was at, and how clearly it leads.
pub fn same(h: &Heard, songs: &[Trace]) -> Option<(usize, f32, f32)> {
    let mut l: Vec<(u32, usize, f32)> = songs.par_iter().enumerate().map(|(i, s)| { let (n, at) = h.against(&s.peaks); (n, i, at) }).collect();
    l.sort_by(|a, b| b.0.cmp(&a.0)); let best = l.first()?; let next = l.get(1).map_or(0, |x| x.0).max(4) as f32; let lead = best.0 as f32 / next;
    (best.0 >= 12 && (lead >= 1.9 || best.0 >= 60)).then_some((best.1, best.2, lead))
}

/// The lines of the two clearest voices, one after the other: for each tenth of a second a step above 110 Hz, in thirds of a semitone, or zero.
pub fn line(x: &[f32]) -> Vec<u8> {
    const N: usize = 2048; if x.len() < N { return vec![]; }
    let f = FftPlanner::<f32>::new().plan_fft_forward(N * 2); let win = hann(N); let mut buf = vec![Complex::default(); N * 2]; let hop = (RATE / PACE) as usize; let n = (x.len() - N) / hop + 1;
    // Where the overtones of every step fall in the spectrum.
    let place: Vec<Vec<(usize, f32, f32)>> = (0..TOP).map(|s| { let f0 = 110.0 * 2f32.powf(s as f32 / OCT as f32); (1..=9).filter_map(|h| { let b = f0 * h as f32 * (N * 2) as f32 / RATE; (b < (N - 2) as f32 && f0 * (h as f32) < 5000.0).then(|| (b as usize, b.fract(), 0.84f32.powi(h - 1))) }).collect() }).collect();
    let mut sal = vec![0f32; n * TOP]; let mut mean = vec![0f32; N];
    let mut loud = vec![0f32; n];
    for t in 0..n {
        for (i, b) in buf.iter_mut().enumerate() { *b = Complex::new(if i < N { x[t * hop + i] * win[i] } else { 0.0 }, 0.0); } f.process(&mut buf);
        let m: Vec<f32> = buf[..N].iter().map(|c| c.norm()).collect(); loud[t] = m.iter().map(|v| v * v).sum::<f32>().sqrt();
        // Even out the spectrum: what matters is what stands out from its neighbourhood, and from what sounds all the time.
        let mut sum = vec![0f32; N + 1]; for i in 0..N { sum[i + 1] = sum[i] + m[i]; }
        let w: Vec<f32> = (0..N).map(|i| { let r = 12 + i / 6; let (a, b) = (i.saturating_sub(r), (i + r).min(N)); let v = (m[i] / ((sum[b] - sum[a]) / (b - a) as f32 + 1e-6) - 1.0).clamp(0.0, 6.0); mean[i] += (v - mean[i]) * 0.03; (v - 0.5 * mean[i]).max(0.0) }).collect();
        for s in 0..TOP { sal[t * TOP + s] = place[s].iter().map(|(b, f, g)| (w[*b] * (1.0 - f) + w[b + 1] * f).sqrt() * g).sum(); }
        // Singers move in the middle of the range: very low and very high lines are mostly instruments.
        for s in 0..TOP { let o = (s as f32 - 58.0) / 46.0; sal[t * TOP + s] *= (-0.5 * o * o).exp(); }
    }
    // The best path: a voice glides or jumps, but does not flicker. What is left once that one is taken away gives a second voice.
    let mut l = loud.clone(); l.sort_by(f32::total_cmp); let hush = (l[n * 9 / 10] * 0.06).max(1e-3); let mut out = vec![];
    for voice in 0..2 {
        let mut d = sal[..TOP].to_vec(); let mut from = vec![0u8; n * TOP];
        for t in 1..n { let (bi, bv) = d.iter().cloned().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap(); let mut e = vec![0f32; TOP];
            for s in 0..TOP { let mut b = (bv - 2.6, bi); for q in s.saturating_sub(9)..(s + 10).min(TOP) { let v = d[q] - 0.16 * q.abs_diff(s) as f32; if v > b.0 { b = (v, q); } } e[s] = b.0 + sal[t * TOP + s]; from[t * TOP + s] = b.1 as u8; } d = e; }
        let mut s = d.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |x| x.0); let mut path = vec![0usize; n]; for t in (0..n).rev() { path[t] = s; s = from[t * TOP + s] as usize; }
        let mut v: Vec<f32> = (0..n).map(|t| sal[t * TOP + path[t]]).collect(); v.sort_by(f32::total_cmp); let floor = v[n * 3 / 5] * 0.55;
        out.extend((0..n).map(|t| if sal[t * TOP + path[t]] < floor || loud[t] < hush { 0 } else { path[t] as u8 + 1 }));
        if voice == 0 { for t in 0..n { for s in 0..TOP { let d = (s as i32 - path[t] as i32).rem_euclid(OCT as i32); if d.min(OCT as i32 - d) <= 4 { sal[t * TOP + s] *= 0.25; } } } }
    }
    out
}

/// A hummed line made ready: short gaps closed, long ones left out.
fn sung(l: &[u8]) -> Vec<u8> { let mut o: Vec<u8> = vec![]; let mut gap = 0; for &v in l { if v == 0 { gap += 1; if gap <= 2 { if let Some(&p) = o.last() { o.push(p); } } } else { gap = 0; o.push(v); } } o }
fn octave(v: u8) -> i32 { (v as i32 - 1).rem_euclid(OCT as i32) }

/// How far a hummed line is from the closest passage of a song, whatever the key and within a range of tempo. Smaller is closer.
pub fn apart(q: &[i32], song: &[u8]) -> (f32, f32) {
    let (n, m) = (q.len(), song.len() / 2); if n < 25 || m < n { return (1.0, 0.0); } const KEYS: usize = OCT / 2; let w = m + 2;
    // Off by a third of a tone costs little, everything beyond two semitones costs the same: a wrong note stays one wrong note.
    let cost: Vec<f32> = (0..OCT as i32).map(|d| { let d = d.min(OCT as i32 - d) as f32; (d / 7.0).min(1.0).powf(1.3) }).collect();
    let off = |x: i32, v: u8| if v == 0 { 0.55 } else { cost[(x - octave(v)).rem_euclid(OCT as i32) as usize] };
    // For every step a voice may take, what each moment of the song would cost.
    let row: Vec<Vec<f32>> = (0..OCT as i32).map(|x| (0..m).map(|j| off(x, song[j]).min(off(x, song[m + j]) + SECOND)).collect()).collect();
    let mut best = (9e9f32, 0);
    for k in 0..KEYS as i32 { let (mut a, mut b, mut z) = (vec![1e6f32; w], vec![1e6f32; w], vec![1e6f32; w]);
        for (i, &x) in q.iter().enumerate() { let e = &row[((x + 2 * k) % OCT as i32) as usize][..m]; let out = &mut z[2..]; if i == 0 { out.copy_from_slice(e); } else { let (b1, b0, a1, same) = (&b[1..m + 1], &b[..m], &a[1..m + 1], &b[2..]);
            for j in 0..m { let e = e[j]; out[j] = b1[j].min(b0[j] + 0.12).min(a1[j] + e * 0.5 + 0.12).min(same[j] + 0.35) + e; } }
            std::mem::swap(&mut a, &mut b); std::mem::swap(&mut b, &mut z); }
        for (j, v) in b[2..].iter().enumerate() { if *v < best.0 { best = (*v, j); } } }
    (best.0 / n as f32, (best.1 as f32 / PACE - n as f32 / PACE).max(0.0))
}
const SECOND: f32 = 0.2;
const PLAIN: f32 = 0.3;
/// Known songs that come closest to a hummed line, best first: place in the list, distance, second.
pub fn hummed(hum: &[f32], songs: &[Trace], n: usize) -> Vec<(usize, f32, f32)> {
    let l = line(hum); let q: Vec<i32> = sung(&l[..l.len() / 2]).into_iter().map(octave).collect(); if q.len() < 25 { return vec![]; }
    // Some songs are close to anything. How close the same line comes when it is turned round tells how much of that is chance.
    let back: Vec<i32> = q.iter().rev().cloned().collect();
    let mut r: Vec<(usize, f32, f32)> = songs.par_iter().enumerate().filter(|(_, s)| !s.line.is_empty()).map(|(i, s)| { let (d, at) = apart(&q, &s.line); (i, d - PLAIN * apart(&back, &s.line).0, at) }).collect(); r.sort_by(|a, b| a.1.total_cmp(&b.1)); r.truncate(n); r
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A small tune with overtones; `key` in semitones, `pace` as a factor, `wrong` moves every note a little.
    fn tune(seed: u32, key: f32, pace: f32, wrong: f32) -> Vec<f32> {
        let mut h = seed; let mut next = || { h ^= h << 13; h ^= h >> 17; h ^= h << 5; h as f32 / u32::MAX as f32 }; let mut out = vec![]; let mut ph = 0f32; let mut note = 0f32;
        for i in 0..40 { note = (note + (next() * 9.0 - 4.5).round()).clamp(-6.0, 9.0); let len = ((0.25 + next() * 0.4) * pace * RATE) as usize; let off = ((i * 7 % 5) as f32 - 2.0) * wrong; let f = 262.0 * 2f32.powf((note + key + off) / 12.0); for k in 0..len { ph += f / RATE; let e = (k as f32 / 300.0).min(1.0) * ((len - k) as f32 / 300.0).min(1.0); out.push(e * (1..5).map(|m| (std::f32::consts::TAU * ph * m as f32).sin() / m as f32).sum::<f32>() * 0.3); } } out
    }
    #[test]
    fn a_tune_is_found_in_another_key() {
        let songs: Vec<Trace> = (1..12).map(|s| trace(&tune(s * 7919, 0.0, 1.0, 0.0), RATE)).collect(); let hum = tune(4 * 7919, 3.4, 1.12, 0.3); let cut = &hum[hum.len() / 5..hum.len() * 4 / 5];
        let r = hummed(cut, &songs, 3); assert_eq!(r[0].0, 3, "{r:?}"); assert!(hummed(&vec![0.0; 80000], &songs, 3).is_empty());
    }
    #[test]
    fn a_recording_is_found_and_nothing_is_made_up() {
        let songs: Vec<Trace> = (1..12).map(|s| trace(&tune(s * 104729, 0.0, 1.0, 0.0), RATE)).collect(); let x = tune(6 * 104729, 0.0, 1.0, 0.0); let seg = &x[x.len() / 3..x.len() / 3 + 77000];
        assert_eq!(same(&Heard::new(seg), &songs).map(|r| r.0), Some(5)); assert!(same(&Heard::new(&tune(99, 0.0, 1.0, 0.0)[..77000]), &songs).is_none());
        let t = &songs[0]; assert_eq!(*t, Trace::unpack(&t.pack(), t.line.clone()));
    }
}
