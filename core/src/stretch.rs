//! Changes how fast a song plays and keeps its pitch: short pieces are laid over each other where they fit best (WSOLA).
const NEAR: usize = 4;
#[derive(Clone, Copy, PartialEq)]
enum State { /// Frames pass straight through.
    Off, On, /// Hand out what is still held, then pass through.
    Flush }
/// All room is set aside when the song is opened; nothing is allocated while it plays.
pub struct Stretch {
    pub tempo: f64, state: State, half: usize, reach: usize, buf: Vec<[f32; 2]>, len: usize, out: Vec<[f32; 2]>, at: usize, win: Vec<f32>, a: Vec<f32>, b: Vec<f32>,
    /// Where the sound would go on by itself, and where it should be by the clock. Both count from the start of `buf`.
    cont: usize, ideal: f64,
}
fn dot(a: &[f32], b: &[f32]) -> f32 { let mut s = [0f32; 8]; let (x, y) = (a.chunks_exact(8), b.chunks_exact(8)); let r: f32 = x.remainder().iter().zip(y.remainder()).map(|(a, b)| a * b).sum(); for (x, y) in x.zip(y) { for i in 0..8 { s[i] += x[i] * y[i]; } } s.iter().sum::<f32>() + r }
/// The shift at which `b` is most like `a`. Without a clear answer it stays at `best`.
fn fit(a: &[f32], b: &[f32], shifts: usize, mut best: usize) -> usize {
    let n = a.len(); let score = |k: usize| { let c = &b[k..k + n]; dot(a, c) / (dot(c, c) + 1e-6).sqrt() }; let mut top = score(best) + 1e-5;
    for k in 0..shifts { let s = score(k); if s > top { top = s; best = k; } } best
}
impl Stretch {
    /// Pieces of 40 ms, half overlapping, shifted by up to 10 ms.
    pub fn new(rate: f64) -> Self {
        let half = (rate * 0.02) as usize; let reach = (rate * 0.01) as usize;
        Self { tempo: 1.0, state: State::Off, half, reach, buf: vec![[0.0; 2]; 8 * half + 4 * reach], len: 0, out: vec![[0.0; 2]; half], at: half, win: (0..half).map(|i| 0.5 - 0.5 * (std::f32::consts::PI * (i as f32 + 0.5) / half as f32).cos()).collect(), a: vec![0.0; half], b: vec![0.0; half + 2 * reach + 2 * NEAR + 2], cont: 0, ideal: 0.0 }
    }
    /// Nothing is held back here.
    pub fn is_empty(&self) -> bool { self.state == State::Off }
    /// The next frame, and how many frames of the song it stands for. `None`: the song's data is not here yet, or it is over.
    #[inline]
    pub fn next(&mut self, mut pull: impl FnMut() -> Option<[f32; 2]>, ended: impl Fn() -> bool) -> Option<([f32; 2], f64)> {
        if self.state == State::Off { if self.tempo == 1.0 { return pull().map(|f| (f, 1.0)); } self.state = State::On; (self.len, self.cont, self.ideal, self.at) = (0, 0, 0.0, self.half); }
        if self.state == State::On { if self.at < self.half { self.at += 1; return Some((self.out[self.at - 1], self.tempo)); } if self.tempo != 1.0 { let over = ended(); if self.piece(&mut pull) { self.at = 1; return Some((self.out[0], self.tempo)); } if !over { return None; } } self.state = State::Flush; }
        if self.cont < self.len {
            let n = self.cont as f64 - self.ideal + 1.0; self.cont += 1; self.ideal = self.cont as f64; let f = self.buf[self.cont - 1];
            // The speed changed again meanwhile: go on from here.
            if self.tempo != 1.0 && !ended() { self.state = State::On; self.at = self.half; } return Some((f, n));
        }
        self.state = State::Off; if self.tempo == 1.0 { pull().map(|f| (f, 1.0)) } else { None }
    }
    fn piece(&mut self, pull: &mut impl FnMut() -> Option<[f32; 2]>) -> bool {
        let (h, r) = (self.half, self.reach);
        let old = self.cont.min((self.ideal as usize).saturating_sub(r + NEAR)).min(self.len); if old > h { self.buf.copy_within(old..self.len, 0); self.len -= old; self.cont -= old; self.ideal -= old as f64; }
        let goal = self.ideal as usize; let need = (goal + r + NEAR + 1).max(self.cont) + h; while self.len < need { match pull() { Some(f) => { self.buf[self.len] = f; self.len += 1; } None => return false } }
        // Search roughly on every fourth frame, then exactly around the best place. Both channels move together.
        let lo = goal.saturating_sub(r); let mono = |f: &[[f32; 2]]| f.iter().map(|x| x[0] + x[1]).sum::<f32>();
        let (n, m) = (h / NEAR, (goal + r - lo) / NEAR); for i in 0..n { let p = self.cont + i * NEAR; self.a[i] = mono(&self.buf[p..p + NEAR]); } for i in 0..n + m { let p = lo + i * NEAR; self.b[i] = mono(&self.buf[p..p + NEAR]); }
        let k = lo + fit(&self.a[..n], &self.b[..n + m], m, ((goal - lo) / NEAR).min(m - 1)) * NEAR;
        let lo = k.saturating_sub(NEAR); let m = k + NEAR - lo + 1; for i in 0..h { self.a[i] = mono(&self.buf[self.cont + i..][..1]); } for i in 0..h + m { self.b[i] = mono(&self.buf[lo + i..][..1]); }
        let k = lo + fit(&self.a, &self.b[..h + m], m, k - lo);
        for i in 0..h { let (w, x, y) = (self.win[i], self.buf[self.cont + i], self.buf[k + i]); self.out[i] = [x[0] + (y[0] - x[0]) * w, x[1] + (y[1] - x[1]) * w]; }
        self.cont = k + h; self.ideal += h as f64 * self.tempo; true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: f64 = 44100.0;
    fn run(tempo: f64, n: usize, f: impl Fn(usize) -> [f32; 2]) -> (Vec<[f32; 2]>, f64) { let mut s = Stretch::new(R); s.tempo = tempo; let (mut i, mut o, mut sum) = (0, vec![], 0.0); while let Some((x, a)) = s.next(|| { i += 1; (i <= n).then(|| f(i - 1)) }, || true) { o.push(x); sum += a; } assert!(s.is_empty()); (o, sum) }
    fn tone(hz: f64) -> impl Fn(usize) -> [f32; 2] { move |i| { let x = (i as f64 * hz * std::f64::consts::TAU / R).sin() as f32 * 0.5; [x, -0.5 * x] } }
    /// From the rising zero crossings, with the place between two frames worked out.
    fn pitch(o: &[[f32; 2]]) -> f64 { let z: Vec<f64> = o.windows(2).enumerate().filter(|(_, w)| w[0][0] < 0.0 && w[1][0] >= 0.0).map(|(i, w)| i as f64 + (-w[0][0] / (w[1][0] - w[0][0])) as f64).collect(); (z.len() - 1) as f64 / (z[z.len() - 1] - z[0]) * R }
    #[test]
    fn slower_and_faster_at_the_same_pitch() {
        for tempo in [0.5, 0.75, 0.9, 1.1, 1.25, 1.5, 2.0] { for hz in [60.0, 440.0, 3000.0] {
            let n = 5 * R as usize; let (o, sum) = run(tempo, n, tone(hz)); let (p, off) = (pitch(&o), (o.len() as f64 - n as f64 / tempo) / R * 1000.0); let level = o[2000..o.len() - 2000].chunks_exact(4410).map(|c| (c.iter().map(|x| x[0] * x[0]).sum::<f32>() / c.len() as f32).sqrt()).fold((9f32, 0f32), |a, x| (a.0.min(x), a.1.max(x)));
            println!("{tempo} x, {hz} Hz: {p:.2} Hz, length off by {off:.0} ms, counted {:.4}, level {:.3} to {:.3}", sum / n as f64, level.0, level.1); assert!((p - hz).abs() < 2.0 && off.abs() < 60.0 && (sum / n as f64 - 1.0).abs() < 1e-6); assert!(level.0 > 0.33 && level.1 < 0.38); assert!(o.iter().all(|x| (x[1] + 0.5 * x[0]).abs() < 1e-4)); } }
    }
    #[test]
    fn at_speed_one_nothing_changes() { let (o, _) = run(1.0, 5000, tone(440.0)); assert!(o.iter().enumerate().all(|(i, x)| *x == tone(440.0)(i))); }
    #[test]
    fn changing_while_it_plays_does_not_click() {
        let f = tone(440.0); let calm = 0.5 * 440.0 * std::f32::consts::TAU / R as f32; let mut s = Stretch::new(R); let (mut i, mut last, mut worst, mut sum) = (0, None::<[f32; 2]>, 0f32, 0.0); let mut n = 0;
        for k in 0..60 { s.tempo = [1.0, 0.75, 1.0, 1.5, 0.5][k % 5]; for _ in 0..700 + k * 97 { let (x, a) = s.next(|| { i += 1; Some(f(i - 1)) }, || false).unwrap(); sum += a; n += 1; if let Some(l) = last { worst = worst.max((x[0] - l[0]).abs()); } last = Some(x); } }
        println!("{n} frames, largest step {:.2} times the tone's own; counted {sum:.0} of {i} read", worst / calm); assert!(worst < calm * 1.3); assert!((sum - i as f64).abs() < 0.1 * R);
        s.tempo = 1.0; for _ in 0..9000 { s.next(|| { i += 1; Some(f(i - 1)) }, || false); } assert!(s.is_empty());
    }
    #[test]
    fn it_waits_for_data() { let mut s = Stretch::new(R); s.tempo = 0.75; let f = tone(440.0); let (mut i, mut have, mut o) = (0, 0, vec![]); for _ in 0..4000 { have += 13; while let Some((x, _)) = s.next(|| (i < have).then(|| { i += 1; tone(440.0)(i - 1) }), || false) { o.push(x); } } let (whole, _) = run(0.75, 60_000, f); assert!(o.len() > 60_000 && o[..] == whole[..o.len()]); }
}
