//! Filters, resampling and the analysis that drives the visuals.
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::f32::consts::PI;
use std::sync::Arc;

pub const EQ_FREQS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

#[derive(Clone, Copy, Default)]
struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z: [[f32; 2]; 2] }
impl Biquad {
    fn peaking(&mut self, rate: f32, freq: f32, db: f32) {
        let a = 10f32.powf(db / 40.0);
        let w = 2.0 * PI * freq.min(rate * 0.45) / rate;
        let alpha = w.sin() / (2.0 * 1.2);
        let n = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / n; self.b1 = -2.0 * w.cos() / n; self.b2 = (1.0 - alpha * a) / n;
        self.a1 = self.b1; self.a2 = (1.0 - alpha / a) / n;
    }
    #[inline]
    fn run(&mut self, x: f32, c: usize) -> f32 {
        let z = &mut self.z[c];
        let y = self.b0 * x + z[0];
        z[0] = self.b1 * x - self.a1 * y + z[1];
        z[1] = self.b2 * x - self.a2 * y;
        y
    }
}
#[derive(Default)]
pub struct Eq { bands: [Biquad; 10], on: [bool; 10], pre: f32 }
impl Eq {
    pub fn set(&mut self, rate: f32, db: &[f32; 10]) {
        for i in 0..10 { self.on[i] = db[i].abs() > 0.05; self.bands[i].peaking(rate, EQ_FREQS[i], db[i]); }
        // Leave headroom equal to the largest boost.
        self.pre = 10f32.powf(-db.iter().cloned().fold(0.0, f32::max) / 20.0);
    }
    #[inline]
    pub fn run(&mut self, f: [f32; 2]) -> [f32; 2] {
        if self.pre == 0.0 { return f; }
        let mut o = [f[0] * self.pre, f[1] * self.pre];
        for i in 0..10 { if self.on[i] { o[0] = self.bands[i].run(o[0], 0); o[1] = self.bands[i].run(o[1], 1); } }
        o
    }
}

const TAPS: usize = 32;
const PHASES: usize = 256;
/// Windowed-sinc interpolator; `step` is source frames per output frame.
pub struct Resampler { table: Vec<f32>, step: f64, cut: f32, frac: f64, hist: [[f32; 2]; TAPS * 2], at: usize }
impl Resampler {
    pub fn new() -> Self { let mut r = Self { table: vec![0.0; TAPS * (PHASES + 1)], step: 0.0, cut: 0.0, frac: 1.0, hist: [[0.0; 2]; TAPS * 2], at: 0 }; r.set(1.0); r }
    pub fn set(&mut self, step: f64) {
        self.step = step; let cut = 0.96 / step.max(1.0) as f32;
        // The table depends on the cutoff alone; a gliding speed does not need a new one for every small step.
        if (cut - self.cut).abs() < 0.004 { return; } self.cut = cut;
        for p in 0..=PHASES {
            let (row, mut sum) = (p * TAPS, 0.0);
            for t in 0..TAPS {
                let x = t as f32 - (TAPS as f32 / 2.0 - 1.0) - p as f32 / PHASES as f32;
                let s = if x.abs() < 1e-6 { cut } else { (PI * x * cut).sin() / (PI * x) };
                let w = 0.5 + 0.5 * (PI * x / (TAPS as f32 / 2.0)).clamp(-PI, PI).cos();
                self.table[row + t] = s * w; sum += s * w;
            }
            for t in 0..TAPS { self.table[row + t] /= sum; }
        }
    }
    /// Pull the next output frame, reading source frames as needed. Returns frames consumed.
    #[inline]
    pub fn next(&mut self, mut src: impl FnMut() -> Option<[f32; 2]>) -> Option<([f32; 2], u32)> {
        let mut used = 0;
        while self.frac >= 1.0 {
            let f = src()?;
            self.hist[self.at] = f; self.hist[self.at + TAPS] = f;
            self.at = (self.at + 1) % TAPS; self.frac -= 1.0; used += 1;
        }
        // Between two rows of the table the filter is interpolated as well.
        let x = self.frac * PHASES as f64; let row = x as usize * TAPS; let t = x.fract() as f32;
        let (h, k, l) = (&self.hist[self.at..self.at + TAPS], &self.table[row..row + TAPS], &self.table[row + TAPS..row + 2 * TAPS]);
        let mut o = [0.0; 2];
        for i in 0..TAPS { let c = k[i] + (l[i] - k[i]) * t; o[0] += h[i][0] * c; o[1] += h[i][1] * c; }
        self.frac += self.step;
        Some((o, used))
    }
}
impl Default for Resampler { fn default() -> Self { Self::new() } }

pub const BANDS: usize = 24;
/// One frame of analysis: `[level, bass, mid, high, beat, bands...]`, each 0 to 1.
pub struct Analyzer { fft: Arc<dyn Fft<f32>>, win: Vec<f32>, buf: Vec<Complex<f32>>, prev: Vec<f32>, flux: [f32; 43], fi: usize, beat: f32, env: [f32; 4], bands: [f32; BANDS], peak: f32, rest: f32 }
pub const FFT: usize = 2048;
impl Analyzer {
    pub fn new() -> Self {
        Self { fft: FftPlanner::new().plan_fft_forward(FFT), win: (0..FFT).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / FFT as f32).cos()).collect(),
            buf: vec![Complex::default(); FFT], prev: vec![0.0; FFT / 2], flux: [0.0; 43], fi: 0, beat: 0.0, env: [0.0; 4], bands: [0.0; BANDS], peak: 0.05, rest: 0.0 }
    }
    pub fn run(&mut self, pcm: &[f32], rate: f32, dt: f32) -> [f32; 5 + BANDS] {
        for i in 0..FFT { self.buf[i] = Complex::new(pcm.get(i).copied().unwrap_or(0.0) * self.win[i], 0.0); }
        self.fft.process(&mut self.buf);
        let hz = rate / FFT as f32;
        let mag: Vec<f32> = self.buf[..FFT / 2].iter().map(|c| c.norm() / (FFT as f32 / 4.0)).collect();
        // Slow automatic gain so quiet ballads still move.
        let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len().max(1) as f32).sqrt();
        self.peak = (self.peak * (-dt / 8.0).exp()).max(rms).max(0.02);
        let range = |lo: f32, hi: f32| { let (a, b) = ((lo / hz) as usize, ((hi / hz) as usize).min(FFT / 2 - 1)); let n = (b.max(a + 1) - a) as f32; (mag[a..b.max(a + 1)].iter().map(|m| m * m).sum::<f32>() / n).sqrt() };
        let g = 1.0 / self.peak;
        let raw = [rms * g, range(30.0, 160.0) * g * 2.2, range(250.0, 2000.0) * g * 7.0, range(4000.0, 12000.0) * g * 26.0];
        for i in 0..4 { let v = raw[i].min(1.0); let t = if v > self.env[i] { 0.03 } else { 0.28 }; self.env[i] += (v - self.env[i]) * (1.0 - (-dt / t).exp()); }
        for b in 0..BANDS {
            let f = |k: usize| 40.0 * (14000f32 / 40.0).powf(k as f32 / BANDS as f32);
            let v = (range(f(b), f(b + 1)) * g * (1.5 + b as f32 * 0.9)).min(1.0).powf(0.7);
            let t = if v > self.bands[b] { 0.025 } else { 0.22 };
            self.bands[b] += (v - self.bands[b]) * (1.0 - (-dt / t).exp());
        }
        // Onsets: low-frequency spectral flux against its own recent history.
        let top = (200.0 / hz) as usize;
        let fx: f32 = (1..top).map(|i| (mag[i] - self.prev[i]).max(0.0)).sum::<f32>() * g;
        self.prev.copy_from_slice(&mag);
        let mean = self.flux.iter().sum::<f32>() / 43.0;
        let sd = (self.flux.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / 43.0).sqrt();
        self.flux[self.fi] = fx; self.fi = (self.fi + 1) % 43;
        self.rest -= dt; self.beat *= (-dt / 0.18).exp();
        if fx > mean + 1.6 * sd && fx > 0.02 && self.rest <= 0.0 { self.beat = 1.0; self.rest = 0.26; }
        let mut o = [0.0; 5 + BANDS];
        o[..4].copy_from_slice(&self.env); o[4] = self.beat; o[5..].copy_from_slice(&self.bands);
        o
    }
}
impl Default for Analyzer { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(r: &mut Resampler, step: f64, hz: f32, n: usize) -> Vec<f32> {
        r.set(step); let mut i = 0u32;
        (0..n).map(|_| r.next(|| { let v = (2.0 * PI * hz * i as f32 / 44100.0).sin(); i += 1; Some([v, v]) }).unwrap().0[0]).collect()
    }
    #[test]
    fn resampler_keeps_pitch_and_level() {
        let o = tone(&mut Resampler::new(), 44100.0 / 48000.0, 1000.0, 48000);
        let cross = o[480..].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((cross as i32 - 990).abs() <= 2, "{cross}");
        let peak = o[100..].iter().cloned().fold(0.0, f32::max);
        assert!((peak - 1.0).abs() < 0.02, "{peak}");
    }
    #[test]
    fn faster_raises_pitch() {
        let o = tone(&mut Resampler::new(), 1.25 * 44100.0 / 48000.0, 1000.0, 48000);
        let cross = o[480..].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((cross as i32 - 1237).abs() <= 2, "{cross}");
    }
    #[test]
    fn resampler_adds_nothing_audible() {
        for hz in [1000.0f32, 5000.0, 10000.0, 15000.0] {
            // Take the tone itself out by projection; whatever is left was added on the way.
            let mut r = Resampler::new(); r.set(44100.0 / 48000.0); let mut i = 0u64; let w = 2.0 * std::f64::consts::PI * hz as f64;
            let o: Vec<f64> = (0..49000).map(|_| r.next(|| { let v = (w * i as f64 / 44100.0).sin() as f32; i += 1; Some([v, v]) }).unwrap().0[0] as f64).skip(1000).collect();
            let (mut a, mut b) = (0.0, 0.0); for (n, x) in o.iter().enumerate() { let p = w * n as f64 / 48000.0; a += x * p.sin(); b += x * p.cos(); } let k = 2.0 / o.len() as f64; let (a, b) = (a * k, b * k);
            let rest = (o.iter().enumerate().map(|(n, x)| { let p = w * n as f64 / 48000.0; (x - a * p.sin() - b * p.cos()).powi(2) }).sum::<f64>() / o.len() as f64).sqrt(); let db = 20.0 * (rest / (a.hypot(b) / 2f64.sqrt())).log10();
            println!("{hz} Hz: {db:.1} dB, level {:.2} dB", 20.0 * a.hypot(b).log10()); assert!(db < -75.0, "{hz} Hz: {db}"); assert!(20.0 * a.hypot(b).log10() > -0.5);
        }
    }
    #[test]
    fn eq_boosts_its_band() {
        let mut db = [0.0; 10]; db[5] = 6.0;
        let mut e = Eq::default(); e.set(48000.0, &db);
        let level = |e: &mut Eq, hz: f32| (0..24000).map(|i| { let x = (2.0 * PI * hz * i as f32 / 48000.0).sin(); e.run([x, x])[0].abs() }).skip(8000).fold(0.0, f32::max);
        let (mid, low) = (level(&mut e, 1000.0), level(&mut e, 40.0));
        assert!((mid / low - 1.995).abs() < 0.08, "{}", mid / low);
    }
    #[test]
    fn beat_fires_on_kicks() {
        let mut a = Analyzer::new(); let mut hits = 0; let mut last = 0.0;
        for f in 0..300 {
            let t0 = f as f32 / 60.0;
            let pcm: Vec<f32> = (0..FFT).map(|i| { let t = t0 + i as f32 / 48000.0; let k = t % 0.5; (2.0 * PI * 60.0 * t).sin() * (-k * 18.0).exp() * 0.8 }).collect();
            let o = a.run(&pcm, 48000.0, 1.0 / 60.0); if o[4] > last + 0.5 { hits += 1; } last = o[4];
        }
        assert!((8..=11).contains(&hits), "{hits}");
    }
}
