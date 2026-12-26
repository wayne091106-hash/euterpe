//! A look at an MP4 file before it is decoded. The decoder believes every number in the file, and a damaged one
//! can claim tables of many gigabytes: asking for that much memory ends the whole program.
use std::io::{Read, Result, Seek, SeekFrom};

/// Kind of a box, where its content begins, and where it ends.
type Part = ([u8; 4], usize, usize);
fn u32_at(b: &[u8], i: usize) -> Option<u64> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as u64) }
/// The boxes inside `b[at..end]`, or nothing when one of them does not fit.
fn parts(b: &[u8], mut at: usize, end: usize) -> Option<Vec<Part>> {
    let mut out = vec![];
    while at + 8 <= end {
        let kind: [u8; 4] = b[at + 4..at + 8].try_into().ok()?; let (mut size, mut head) = (u32_at(b, at)?, 8);
        // Zero means up to the end, one that a longer number follows.
        if size == 0 { size = (end - at) as u64; } if size == 1 { if at + 16 > end { return None; } size = u32_at(b, at + 8)? << 32 | u32_at(b, at + 12)?; head = 16; }
        if size < head || size > (end - at) as u64 { return None; }
        out.push((kind, at + head as usize, at + size as usize)); at += size as usize;
    }
    Some(out)
}
/// `len` is the length of the file: no sample can be longer.
fn fits(b: &[u8], (kind, at, end): Part, len: u64) -> bool {
    let room = (end - at) as u64; let table = |from: usize, each: u64| u32_at(b, at + from).is_some_and(|n| from as u64 + 4 + n * each <= room);
    let inside = |at: usize| parts(b, at, end).is_some_and(|l| l.into_iter().all(|p| fits(b, p, len)));
    match &kind {
        b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"mvex" | b"udta" | b"moof" | b"traf" => inside(at),
        b"hdlr" => room >= 24,
        b"stts" => table(4, 8), b"stsc" => table(4, 12), b"stco" => table(4, 4), b"co64" => table(4, 8),
        b"stsz" => u32_at(b, at + 4).is_some_and(|all| if all > 0 { all <= len } else { table(8, 4) && (0..u32_at(b, at + 8).unwrap_or(0) as usize).all(|i| u32_at(b, at + 12 + i * 4).is_some_and(|s| s <= len)) }),
        b"trun" => (|| { let flags = u32_at(b, at)? & 0xff_ffff; let n = u32_at(b, at + 4)?; let each = [0x100, 0x200, 0x400, 0x800].iter().filter(|f| flags & **f > 0).count() as u64 * 4; let from = 8 + if flags & 1 > 0 { 4 } else { 0 } + if flags & 4 > 0 { 4 } else { 0 };
            if from + n * each > room { return None; } let size = if flags & 0x100 > 0 { 4 } else { 0 }; Some(flags & 0x200 == 0 || (0..n).all(|i| u32_at(b, at + (from + i * each + size) as usize).is_some_and(|s| s <= len))) })().unwrap_or(false),
        _ => true,
    }
}
/// Whether the numbers in the file can be true. Reads up to its table of contents, or every piece when the file is `whole`.
pub fn sound(r: &mut (impl Read + Seek), len: u64, whole: bool) -> Result<bool> {
    let mut at = 0u64; let mut known = false;
    while at + 8 <= len {
        r.seek(SeekFrom::Start(at))?; let mut h = [0u8; 16]; r.read_exact(&mut h[..8])?; let (mut size, mut head) = (u32_at(&h, 0).unwrap_or(0), 8); let kind: [u8; 4] = h[4..8].try_into().unwrap_or_default();
        if size == 1 { r.read_exact(&mut h[8..])?; size = u32_at(&h, 8).unwrap_or(0) << 32 | u32_at(&h, 12).unwrap_or(0); head = 16; } if size == 0 { size = len - at; }
        if size < head || size > len - at { return Ok(false); }
        if matches!(&kind, b"moov" | b"moof") {
            if size > 32 << 20 { return Ok(false); } let mut b = vec![0u8; (size - head) as usize]; r.read_exact(&mut b)?; let end = b.len();
            if !fits(&b, (kind, 0, end), len) { return Ok(false); } known |= &kind == b"moov"; if known && !whole { return Ok(true); }
        }
        at += size;
    }
    Ok(known)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn numbers_that_cannot_be_true() {
        let good = include_bytes!("../tests/half1.m4a").to_vec(); let ok = |b: &[u8]| sound(&mut Cursor::new(b), b.len() as u64, true).unwrap_or(false); assert!(ok(&good) && sound(&mut Cursor::new(&good), good.len() as u64, false).unwrap());
        for (k, off) in [(b"stsc", 8), (b"stts", 8), (b"stco", 8), (b"stsz", 12)] { let Some(i) = good.windows(4).position(|w| w == k) else { continue }; let mut b = good.clone(); b[i + off..i + off + 4].copy_from_slice(&0xbd00_0000u32.to_be_bytes()); assert!(!ok(&b), "{}", String::from_utf8_lossy(k)); }
        assert!(!ok(&good[..good.len() / 2]) && !ok(b"not a film at all, just words"));
    }
}
