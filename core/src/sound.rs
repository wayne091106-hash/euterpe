//! Opens any sound file this program can play: which container it is, which track holds the sound, and the decoder for it.
use anyhow::{Context, Result};
use opuscule::{Channels as Sides, Decoder as Plain, MsDecoder, SampleRate};
use std::io::{Read, Seek, SeekFrom};
use symphonia::core::{audio::*, codecs::*, errors::{decode_error, Result as SResult}, formats::*, io::*, meta::MetadataOptions, probe::{Hint, ProbedMetadata}};

/// Kinds of files a music folder is searched for.
pub const KINDS: &[&str] = &["mp3", "m4a", "m4b", "aac", "flac", "wav", "ogg", "oga", "opus", "webm", "weba", "mka", "aif", "aiff", "caf"];
/// Films are not looked for, but their sound plays when they are opened.
pub const FILMS: &[&str] = &["mp4", "m4v", "mov", "mkv"];

pub struct Opened { pub fmt: Box<dyn FormatReader>, pub meta: ProbedMetadata, pub track: u32, pub params: CodecParameters }
impl Opened {
    pub fn decoder(&self) -> Result<Box<dyn Decoder>> { decoder(&self.params) }
    pub fn rate(&self) -> u32 { if self.params.codec == CODEC_TYPE_OPUS { RATE } else { self.params.sample_rate.unwrap_or(44100) } }
    /// Length in ms as far as the file says it.
    pub fn length(&self) -> Option<u64> { let (n, b) = (self.params.n_frames?, self.params.time_base?); let t = b.calc_time(n); Some(t.seconds * 1000 + (t.frac * 1000.0) as u64).filter(|d| *d > 0) }
}
pub fn decoder(p: &CodecParameters) -> Result<Box<dyn Decoder>> { Ok(if p.codec == CODEC_TYPE_OPUS { Box::new(Opus::try_new(p, &Default::default())?) } else { symphonia::default::get_codecs().make(p, &DecoderOptions::default())? }) }
pub fn open(src: Box<dyn MediaSource>) -> Result<Opened> {
    let p = symphonia::default::get_probe().format(&Hint::new(), MediaSourceStream::new(src, Default::default()), &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())?;
    // A film has its picture first: the first track that has a rate is the sound.
    let t = p.format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some()).context("no track")?; let (track, params) = (t.id, t.codec_params.clone());
    Ok(Opened { fmt: p.format, meta: p.metadata, track, params })
}
/// Whether this is an MP4 file, whose numbers have to be looked at before the decoder may trust them. The place in the file is kept.
pub fn boxed(r: &mut (impl Read + Seek)) -> bool { let mut h = [0u8; 8]; let ok = r.read_exact(&mut h).is_ok(); let _ = r.seek(SeekFrom::Start(0)); ok && [&b"ftyp"[..], b"moov", b"mdat", b"free", b"skip", b"wide"].contains(&&h[4..8]) }

/// Left and right out of any number of channels.
pub fn two(f: &[f32]) -> [f32; 2] { match f { [a] => [*a, *a], [a, b] => [*a, *b], [a, b, c] => [(a + c * 0.707) * 0.6, (b + c * 0.707) * 0.6], [a, b, c, d] => [(a + c * 0.707) * 0.6, (b + d * 0.707) * 0.6], [a, b, c, _, d, e, ..] => [(a + (c + d) * 0.707) * 0.45, (b + (c + e) * 0.707) * 0.45], [a, b, c, d, e] => [(a + (c + d) * 0.707) * 0.45, (b + (c + e) * 0.707) * 0.45], [] => [0.0; 2] } }

const RATE: u32 = 48_000;
/// The longest packet is 120 ms.
const MOST: usize = 5760;
enum Inner { Plain(Box<Plain>), Many(MsDecoder, Vec<Plain>) }
impl Inner {
    fn plain(ch: usize) -> Option<Self> { Some(Self::Plain(Box::new(Plain::new(SampleRate::Hz48000, Sides::from_count(ch)?)))) }
    fn many(ch: usize, h: &[u8]) -> Option<Self> { let m = MsDecoder::new(ch, h[19] as usize, h[20] as usize, h.get(21..21 + ch)?).ok()?; let l = (0..m.nb_streams()).map(|s| Plain::new(SampleRate::Hz48000, m.stream_channels(s))).collect(); Some(Self::Many(m, l)) }
    fn decode(&mut self, b: &[u8], out: &mut [f32]) -> Option<usize> { match self { Self::Plain(d) => d.decode(Some(b), out, false), Self::Many(m, l) => m.decode(l, Some(b), out, false) }.ok() }
}
/// Opus for the decoder interface everything else uses.
struct Opus { params: CodecParameters, dec: Inner, ch: usize, skip: usize, gain: f32, pcm: Vec<f32>, out: AudioBuffer<f32>, left: usize }
fn layout(h: Option<&[u8]>, ch: usize) -> SResult<Inner> { match h { Some(h) if h[18] != 0 && h.len() >= 21 => Inner::many(ch, h), _ => Inner::plain(ch) }.ok_or(symphonia::core::errors::Error::Unsupported("opus layout")) }
impl Decoder for Opus {
    fn try_new(p: &CodecParameters, _: &DecoderOptions) -> SResult<Self> {
        // "OpusHead", version, channels, frames to leave out, rate, gain, kind of layout, and the layout itself when it is not mono or stereo.
        let h = p.extra_data.as_deref().filter(|h| h.len() >= 19 && h.starts_with(b"OpusHead")); let ch = h.map(|h| h[9] as usize).or(p.channels.map(|c| c.count())).unwrap_or(2);
        let skip = h.map_or(0, |h| u16::from_le_bytes([h[10], h[11]]) as usize); let gain = h.map_or(1.0, |h| 10f32.powf(i16::from_le_bytes([h[16], h[17]]) as f32 / 256.0 / 20.0));
        let dec = layout(h, ch)?;
        Ok(Self { params: p.clone(), dec, ch, skip, gain, pcm: vec![0.0; MOST * ch], out: AudioBuffer::new(MOST as u64, SignalSpec::new(RATE, Channels::FRONT_LEFT | Channels::FRONT_RIGHT)), left: 0 })
    }
    fn supported_codecs() -> &'static [CodecDescriptor] { &[] }
    fn reset(&mut self) { if let Ok(d) = layout(self.params.extra_data.as_deref().filter(|h| h.len() >= 19), self.ch) { self.dec = d; } self.left = 0; }
    fn codec_params(&self) -> &CodecParameters { &self.params }
    fn decode(&mut self, p: &Packet) -> SResult<AudioBufferRef<'_>> {
        if p.ts() == 0 { self.left = self.skip; } let Some(n) = self.dec.decode(p.buf(), &mut self.pcm) else { return decode_error("opus") }; let n = n.min(MOST);
        // The first frames only warm the decoder up, the last ones may fill up the packet.
        let from = self.left.min(n); self.left -= from; let to = n.saturating_sub(p.trim_end() as usize).max(from); let (ch, g) = (self.ch, self.gain);
        self.out.clear(); self.out.render_reserved(Some(to - from)); let (l, r) = self.out.chan_pair_mut(0, 1);
        for (i, f) in self.pcm[from * ch..to * ch].chunks_exact(ch).enumerate() {
            // More than four channels come with the middle second and the low one last.
            let [a, b] = match f { [a, c, b, d, e, low @ ..] => two(&[*a, *b, *c, low.first().copied().unwrap_or(0.0), *d, *e]), [a, c, b] => two(&[*a, *b, *c]), f => two(f) }; l[i] = a * g; r[i] = b * g; }
        Ok(self.out.as_audio_buffer_ref())
    }
    fn finalize(&mut self) -> FinalizeResult { Default::default() }
    fn last_decoded(&self) -> AudioBufferRef<'_> { self.out.as_audio_buffer_ref() }
}
