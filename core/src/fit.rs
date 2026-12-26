//! Fill an exact stretch of time with whole songs.
const TICK: u64 = 100;
/// Choose items whose lengths add up to `want` as closely as possible. Earlier items are preferred.
/// `overlap` is how much two neighbouring songs share. Returns the chosen places and the remaining error in ms (negative when short).
pub fn fit(want: u64, len: &[u64], overlap: u64) -> (Vec<usize>, i64) {
    let goal = ((want + overlap / 2) / TICK) as usize; if goal == 0 || goal > 12 * 36_000 { return (vec![], -(want as i64)); }
    let slack = 50; let top = goal + slack; let step: Vec<usize> = len.iter().map(|l| ((l.saturating_sub(overlap) + TICK / 2) / TICK) as usize).collect();
    // by[s] is the first item that made the sum s reachable, so following it back never uses an item twice.
    const NONE: u16 = u16::MAX; let mut by = vec![NONE; top + 1]; let mut far = 0usize;
    for (k, &d) in step.iter().enumerate().take(NONE as usize - 1) {
        if d == 0 || d > top { continue; } far = (far + d).min(top);
        for s in (d..=far).rev() { if by[s] == NONE && (s == d || by[s - d] != NONE) { by[s] = k as u16; } }
        if by[goal] != NONE { break; }
    }
    let Some(best) = (0..=goal).flat_map(|e| [goal.checked_sub(e), (e <= slack).then_some(goal + e)]).flatten().find(|&s| s > 0 && by[s] != NONE) else { return (vec![], -(want as i64)) };
    let (mut s, mut out) = (best, vec![]); while s > 0 { let k = by[s] as usize; out.push(k); s -= step[k]; }
    // Rounding adds up over many songs; one exchange brings the true lengths back in line.
    let miss = |o: &[usize]| o.iter().map(|k| len[*k].saturating_sub(overlap) as i64).sum::<i64>() + overlap as i64 - want as i64; let e = miss(&out);
    if e.abs() > 60 { let used: std::collections::HashSet<usize> = out.iter().copied().collect(); let mut b = (e.abs(), 0, 0);
        for i in 0..out.len() { for j in (0..len.len()).filter(|j| step[*j] > 0 && !used.contains(j)) { let n = (e - len[out[i]] as i64 + len[j] as i64).abs(); if n < b.0 { b = (n, i, j); } } } if b.0 < e.abs() { out[b.1] = b.2; } }
    out.reverse(); let sum: u64 = out.iter().map(|k| len[*k].saturating_sub(overlap)).sum::<u64>() + overlap; (out, sum as i64 - want as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fills_to_the_second() {
        let mut x = 12345u64; let len: Vec<u64> = (0..300).map(|_| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); 150_000 + (x >> 33) % 160_000 }).collect();
        for m in [8, 17, 23, 45, 90, 240] { for over in [0, 6000] {
            let (l, e) = fit(m * 60_000, &len, over); assert!(e.abs() < 300, "{m} min off by {e}");
            let mut u = l.clone(); u.sort(); u.dedup(); assert_eq!(u.len(), l.len());
        } }
        assert_eq!(fit(60_000, &len, 0).0, Vec::<usize>::new()); assert_eq!(fit(200_000, &[200_000], 0), (vec![0], 0));
    }
}
