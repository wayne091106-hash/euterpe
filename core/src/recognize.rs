//! Audio fingerprint for the Shazam service. The signature layout follows ShazamAPI by Numenorean,
//! which credits SongRec by marin-m (GPL-3.0) as its source.
use anyhow::{anyhow, bail, Result};
use base64::Engine as _;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{unbounded, RecvTimeoutError};
use rustfft::{num_complex::Complex, FftPlanner};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const BINS: usize = 1025;
const RATE: u32 = 16000;

/// Mono 16 kHz samples in -1..1.
pub fn signature(pcm: &[f32]) -> Vec<u8> {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(2048);
    let win: Vec<f32> = (1..=2048).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / 2049.0).cos()).collect();
    let mut raw = vec![vec![1e-10f32; BINS]; 256];
    let mut spread = vec![vec![0f32; BINS]; 256];
    let mut peaks: [Vec<(u32, u16, u16)>; 4] = Default::default();
    let (mut ring, mut buf) = (vec![0f32; 2048], vec![Complex::default(); 2048]);
    let passes = pcm.len() / 128;
    for n in 0..passes {
        ring.copy_within(128.., 0);
        for (d, s) in ring[1920..].iter_mut().zip(&pcm[n * 128..]) { *d = s * 32767.0; }
        for i in 0..2048 { buf[i] = Complex::new(ring[i] * win[i], 0.0); }
        fft.process(&mut buf);
        let at = n % 256;
        for b in 0..BINS { raw[at][b] = (buf[b].norm_sqr() / 131072.0).max(1e-10); }
        let mut line = raw[at].clone();
        for b in 0..BINS - 2 { line[b] = line[b].max(line[b + 1]).max(line[b + 2]); }
        let mut carry = line.clone();
        for back in [1usize, 3, 6] {
            let row = &mut spread[(at + 256 - back) % 256];
            for (r, c) in row.iter_mut().zip(&mut carry) { *r = r.max(*c); *c = *r; }
        }
        spread[at] = line;
        let done = n + 1;
        if done < 46 { continue; }
        let pos = done % 256;
        let back = |k: usize| (pos + 256 - k) % 256;
        let (m46, m49) = (&raw[back(46)], &spread[back(49)]);
        for b in 10..1015 {
            let v = m46[b];
            if v < 1.0 / 64.0 || v < m49[b - 1] { continue; }
            let near = [-10i32, -7, -4, -3, 1, 2, 5, 8].iter().map(|o| m49[(b as i32 + o) as usize]).fold(0.0, f32::max);
            if v <= near { continue; }
            let times = [203usize, 211].into_iter().chain((165..201).step_by(7)).chain((214..250).step_by(7));
            if v <= times.map(|o| spread[(pos + o) % 256][b - 1]).fold(near, f32::max) { continue; }
            let mag = |x: f32| x.max(1.0 / 64.0).ln() * 1477.3 + 6144.0;
            let (c, l, r) = (mag(v), mag(m46[b - 1]), mag(m46[b + 1]));
            let curve = c * 2.0 - l - r;
            if curve <= 0.0 { continue; }
            let bin = b as f32 * 64.0 + (r - l) * 32.0 / curve;
            let hz = bin * (RATE as f32 / 2.0 / 1024.0 / 64.0);
            let band = match hz { h if h < 250.0 => continue, h if h < 520.0 => 0, h if h < 1450.0 => 1, h if h < 3500.0 => 2, h if h <= 5500.0 => 3, _ => continue };
            peaks[band].push(((done - 46) as u32, c as u16, bin as u16));
        }
    }
    let mut body = vec![];
    for (i, list) in peaks.iter().enumerate().filter(|p| !p.1.is_empty()) {
        let (mut b, mut last) = (vec![], 0u32);
        for &(pass, mag, bin) in list {
            if pass - last >= 255 { b.push(0xff); b.extend(pass.to_le_bytes()); last = pass; }
            b.push((pass - last) as u8); b.extend(mag.to_le_bytes()); b.extend(bin.to_le_bytes()); last = pass;
        }
        body.extend((0x6003_0040u32 + i as u32).to_le_bytes()); body.extend((b.len() as u32).to_le_bytes());
        let pad = (4 - b.len() % 4) % 4; body.extend(b); body.extend(vec![0; pad]);
    }
    let size = body.len() as u32 + 8;
    let mut out = vec![];
    for w in [0xcafe2580u32, 0, size, 0x94119c00, 0, 0, 0, 3 << 27, 0, 0, (passes * 128) as u32 + (RATE as f32 * 0.24) as u32, (15 << 19) + 0x40000, 0x40000000, size] { out.extend(w.to_le_bytes()); }
    out.extend(body);
    let crc = crc32fast::hash(&out[8..]);
    out[4..8].copy_from_slice(&crc.to_le_bytes());
    out
}

#[derive(Clone, Debug, Serialize)]
pub struct Match { pub title: String, pub artist: String, pub cover: String, pub album: String }

pub fn identify(agent: &ureq::Agent, pcm: &[f32]) -> Result<Option<Match>> {
    let sig = base64::engine::general_purpose::STANDARD.encode(signature(pcm));
    let t = crate::now_ms();
    let uuid = |s: u64| { let a = (t as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15 ^ s); format!("{:08X}-{:04X}-4{:03X}-A{:03X}-{:012X}", a >> 32, a >> 16 & 0xffff, a & 0xfff, a >> 20 & 0xfff, a.rotate_left(23) & 0xffff_ffff_ffff) };
    let url = format!("https://amp.shazam.com/discovery/v5/zh-TW/TW/iphone/-/tag/{}/{}", uuid(1), uuid(7));
    let v: Value = agent.post(&url)
        .query_pairs([("sync", "true"), ("webv3", "true"), ("sampling", "true"), ("connected", ""), ("shazamapiversion", "v3"), ("sharehub", "true"), ("hubv5minorversion", "v5.1"), ("hidelb", "true"), ("video", "v3")])
        .set("X-Shazam-Platform", "IPHONE").set("X-Shazam-AppVersion", "14.1.0").set("User-Agent", "Shazam/3685 CFNetwork/1197 Darwin/20.0.0")
        .send_json(json!({"timezone": "Asia/Taipei", "timestamp": t, "context": {}, "geolocation": {},
            "signature": {"uri": format!("data:audio/vnd.shazam.sig;base64,{sig}"), "samplems": pcm.len() as u64 * 1000 / RATE as u64}}))
        .map_err(|e| match e { ureq::Error::Status(429, _) => anyhow!("busy"), _ => anyhow!("offline") })?.into_json()?;
    let tr = &v["track"];
    if !tr.is_object() { return Ok(None); }
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    Ok(Some(Match { title: s(&tr["title"]), artist: s(&tr["subtitle"]), cover: s(&tr["images"]["coverarthq"]), album: s(&tr["sections"][0]["metadata"][0]["text"]) }))
}

/// Bring a recording to a common loudness, without its constant offset.
fn even(pcm: &[f32]) -> Vec<f32> {
    let n = pcm.len().max(1) as f32; let mid = pcm.iter().sum::<f32>() / n; let rms = (pcm.iter().map(|x| (x - mid) * (x - mid)).sum::<f32>() / n).sqrt(); let g = (0.12 / rms.max(1e-6)).min(400.0);
    pcm.iter().map(|x| ((x - mid) * g).clamp(-1.0, 1.0)).collect()
}
/// Nothing but the noise of the converter.
pub fn silent(pcm: &[f32]) -> bool { let k = RATE as usize / 4; let loud = pcm.chunks(k).filter(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt() > 0.0006).count(); loud < 4 }

/// The same music asked about in different portions. The service may not know one and still know the next.
fn portions(len: usize) -> Vec<(usize, usize)> {
    let s = RATE as usize; let mut out = vec![];
    for (from, secs) in [(0, 10), (8, 10), (4, 6), (16, 10), (12, 7), (20, 9), (2, 12)] { let (a, b) = (from * s, ((from + secs) * s).min(len)); if b > a + 4 * s && !out.contains(&(a, b)) { out.push((a, b)); } }
    if out.is_empty() && len > 3 * s { out.push((0, len)); } out
}
/// Look for a finished recording again, slowly enough for the service. An error means that it could not be asked.
pub fn search(agent: &ureq::Agent, pcm: &[f32], stop: &dyn Fn() -> bool) -> Result<Option<Match>> {
    let (mut asked, mut last) = (0, None);
    for (k, (a, b)) in portions(pcm.len()).into_iter().enumerate() {
        if k > 0 { for _ in 0..35 { if stop() { return Ok(None); } std::thread::sleep(Duration::from_millis(100)); } }
        match identify(agent, &even(&pcm[a..b])) { Ok(Some(m)) => return Ok(Some(m)), Ok(None) => asked += 1, Err(e) => { if e.to_string() == "offline" { return Err(e); } last = Some(e); } }
    }
    match last { Some(e) if asked == 0 => Err(e), _ => Ok(None) }
}

/// Everything recorded, and what became of it.
#[derive(Default)]
pub struct Take { /// Mono, 16 kHz.
    pub pcm: Vec<f32>, pub found: Option<Match>, /// The place of a song in the list `known` looks through.
    pub own: Option<usize>, /// The service could not be reached: nobody has said that the song is unknown.
    pub unasked: bool }
/// How long to listen, and whether to ask anyone meanwhile.
pub struct Plan { pub system: bool, pub secs: f32, pub ask: bool }

/// Listen to the microphone, or to what this computer is playing. Questions are asked beside the recording, so it never has a gap.
/// `level` receives loudness for the interface, `known` looks among the songs already learnt.
pub fn listen(agent: &ureq::Agent, plan: &Plan, stop: &AtomicBool, mut level: impl FnMut(f32), known: &(dyn Fn(&[f32]) -> Option<usize> + Sync)) -> Result<Take> {
    let host = cpal::default_host();
    // On Windows an input stream opened on an output device records what it plays.
    let (dev, cfg) = if plan.system {
        let d = host.default_output_device().ok_or_else(|| anyhow!("no_device"))?; let c = d.default_output_config().map_err(|_| anyhow!("no_device"))?; (d, c)
    } else {
        let d = host.default_input_device().ok_or_else(|| anyhow!("no_device"))?; let c = d.default_input_config().map_err(|_| anyhow!("no_device"))?; (d, c)
    };
    let (ch, sr) = (cfg.channels().max(1) as usize, cfg.sample_rate().0);
    let (tx, rx) = unbounded::<Vec<f32>>();
    let conf: cpal::StreamConfig = cfg.clone().into();
    let mono = move |x: &mut dyn Iterator<Item = f32>| { let v: Vec<f32> = x.collect(); v.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect::<Vec<_>>() };
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream(&conf, move |d: &[f32], _: &_| { let _ = tx.send(mono(&mut d.iter().copied())); }, |_| {}, None),
        cpal::SampleFormat::I16 => dev.build_input_stream(&conf, move |d: &[i16], _: &_| { let _ = tx.send(mono(&mut d.iter().map(|x| *x as f32 / 32768.0))); }, |_| {}, None),
        cpal::SampleFormat::I32 => dev.build_input_stream(&conf, move |d: &[i32], _: &_| { let _ = tx.send(mono(&mut d.iter().map(|x| *x as f32 / 2147483648.0))); }, |_| {}, None),
        _ => bail!("no_device"),
    }.map_err(|_| anyhow!("denied"))?;
    stream.play().map_err(|_| anyhow!("denied"))?;
    let (ask_tx, ask_rx) = unbounded::<Vec<f32>>(); let (say_tx, say_rx) = unbounded::<Result<Option<Match>>>(); let (own_tx, own_rx) = unbounded::<Vec<f32>>(); let (is_tx, is_rx) = unbounded::<usize>();
    std::thread::scope(|sc| {
        sc.spawn(move || while let Ok(x) = ask_rx.recv() { if say_tx.send(identify(agent, &even(&x))).is_err() { break; } });
        sc.spawn(move || while let Ok(x) = own_rx.recv() { if let Some(i) = known(&x) { let _ = is_tx.send(i); break; } });
        let mut take = Take::default(); let (mut rs, start) = (crate::dsp::Resampler::new(), Instant::now()); rs.set(sr as f64 / RATE as f64);
        // Seconds recorded at which to ask, and how far back each question reaches. No two of them hold the same music.
        let mut asks = [(4.0f32, 4.0f32), (7.5, 7.5), (11.5, 10.0), (15.0, 6.0), (19.0, 11.0), (23.0, 8.0), (27.0, 12.0)].into_iter().peekable(); let (mut mine, mut open, mut no, mut late) = (3.0f32, 0u32, 0u32, Instant::now()); let mut off = false;
        let s = RATE as f32; let end = Duration::from_secs_f32(plan.secs);
        while start.elapsed() < end && !stop.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok(v) => { level((v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()); let mut it = v.into_iter(); while let Some((f, _)) = rs.next(|| it.next().map(|x| [x, x])) { take.pcm.push(f[0]); } }
                Err(RecvTimeoutError::Timeout) => level(0.0),
                Err(_) => break,
            }
            if !plan.ask { continue; }
            let have = take.pcm.len() as f32 / s;
            if have >= mine { mine = have + 2.5; let from = take.pcm.len().saturating_sub((s * 10.0) as usize); let _ = own_tx.send(take.pcm[from..].to_vec()); }
            if let Some(&(at, back)) = asks.peek() { if have >= at && !off && open == 0 && late <= Instant::now() { asks.next(); let from = take.pcm.len().saturating_sub((s * back) as usize); if !silent(&take.pcm[from..]) { open += 1; let _ = ask_tx.send(take.pcm[from..].to_vec()); } } }
            if let Ok(i) = is_rx.try_recv() { take.own = Some(i); break; }
            while let Ok(r) = say_rx.try_recv() { open -= 1; match r { Ok(Some(m)) => take.found = Some(m), Ok(None) => no += 1, Err(e) if e.to_string() == "busy" => late = Instant::now() + Duration::from_secs(4), Err(_) => off = true } }
            if take.found.is_some() { break; }
        }
        drop(stream);
        // An answer that is on its way is worth a moment.
        if take.found.is_none() && take.own.is_none() && open > 0 && !stop.load(Ordering::Relaxed) { if let Ok(Ok(m)) = say_rx.recv_timeout(Duration::from_secs(4)) { if m.is_none() { no += 1; } take.found = m; } }
        take.unasked = plan.ask && no == 0 && take.found.is_none(); drop(ask_tx); drop(own_tx); Ok(take)
    })
}

/// A recording as a small WAV file, and back.
pub fn wav(pcm: &[f32]) -> Vec<u8> {
    let n = pcm.len() as u32 * 2; let mut o = Vec::with_capacity(n as usize + 44); o.extend(b"RIFF"); o.extend((n + 36).to_le_bytes()); o.extend(b"WAVEfmt "); o.extend(16u32.to_le_bytes()); o.extend([1, 0, 1, 0]); o.extend(RATE.to_le_bytes()); o.extend((RATE * 2).to_le_bytes()); o.extend([2, 0, 16, 0]); o.extend(b"data"); o.extend(n.to_le_bytes());
    // Quiet recordings are lifted, so that they can be heard when played back.
    let top = pcm.iter().fold(0f32, |a, b| a.max(b.abs())); let g = if top > 1e-4 { (0.7 / top).clamp(1.0, 60.0) } else { 1.0 }; for x in pcm { o.extend((((x * g).clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()); } o
}
pub fn unwav(b: &[u8]) -> Vec<f32> { b.get(44..).unwrap_or_default().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect() }
/// From the rate of a recording to the one songs are remembered at.
pub fn slower(pcm: &[f32]) -> Vec<f32> { let mut r = crate::dsp::Resampler::new(); r.set(RATE as f64 / crate::ear::RATE as f64); let mut it = pcm.iter(); let mut o = vec![]; while let Some((f, _)) = r.next(|| it.next().map(|v| [*v, *v])) { o.push(f[0]); } o }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recordings() {
        let x: Vec<f32> = (0..16000).map(|i| (i as f32 * 0.05).sin() * 0.7).collect(); let y = unwav(&wav(&x)); assert_eq!(x.len(), y.len()); assert!(x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 0.001));
        assert!(silent(&vec![0.0; 80000])); assert!(!silent(&[x.clone(), x].concat())); let e = even(&y.iter().map(|v| v * 0.001 + 0.2).collect::<Vec<_>>()); assert!((e.iter().map(|v| v * v).sum::<f32>() / e.len() as f32).sqrt() > 0.1);
    }
    #[test]
    fn every_portion_is_different() {
        let s = 16000; for len in [5 * s, 12 * s, 28 * s] { let p = portions(len); assert!(!p.is_empty()); for (i, a) in p.iter().enumerate() { assert!(a.1 <= len && a.1 - a.0 >= 4 * s); assert!(p[i + 1..].iter().all(|b| b != a)); } } assert!(portions(2 * s).is_empty());
    }
}
