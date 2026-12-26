//! How the person listens to their own songs. Most people start near the top of a list and skip what they are not in the
//! mood for, so a new song is played more often without being loved more. What counts is how far a song stands above
//! others of its age, whether it is heard to the end, and whether listening starts with it.
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Habit { /// Times started, heard to the end, and left within the first fifth.
    pub plays: u32, pub done: u32, pub cut: u32, /// Times it was the first song after a pause.
    pub first: u32, /// How often it would have been played, and played first, if only its age mattered.
    pub usual: f32, pub usual_first: f32, /// Share of the person's songs that are heard to the end.
    pub base: f32 }
const DAY: i64 = 86_400_000;
/// Songs are compared with others that were added about as long ago.
const AGES: [i64; 5] = [0, 14 * DAY, 45 * DAY, 120 * DAY, i64::MAX];
/// Below this there is no habit to speak of.
const ENOUGH: usize = 80;

impl Habit {
    /// Plays beyond the usual, in units of what chance alone would do.
    pub fn more(&self) -> f32 { ((self.plays as f32 - self.usual) / (self.usual + 2.0).sqrt()).clamp(-3.0, 6.0) }
    /// Listening starts with it more often than with others.
    pub fn starts(&self) -> f32 { ((self.first as f32 - self.usual_first) / (self.usual_first + 1.0).sqrt()).clamp(-1.0, 5.0) }
    /// Heard to the end more or less often than the person's other songs, careful with few plays.
    pub fn keeps(&self) -> f32 { let k = 8.0; ((self.done as f32 + k * self.base) / (self.plays as f32 + k) - self.base) - 0.5 * self.cut as f32 / (self.plays as f32 + k) }
}
/// `plays` are song, moment and share heard, oldest first, for the person's own songs only; `added` is when each song came in, once for every upload of it that is kept.
pub fn habits(plays: &[(&str, i64, f32)], added: &[(&str, i64)]) -> HashMap<String, Habit> {
    let mut born: HashMap<&str, i64> = HashMap::new(); for (k, a) in added { let e = born.entry(k).or_insert(*a); *e = (*e).min(*a); }
    let l: Vec<&(&str, i64, f32)> = plays.iter().filter(|p| born.get(p.0).is_some_and(|a| *a <= p.1)).collect(); if l.len() < ENOUGH { return HashMap::new(); }
    let mut days: Vec<i64> = added.iter().map(|x| x.1).collect(); days.sort_unstable();
    // How many songs of each age were there at each play.
    let there: Vec<[f32; 4]> = l.iter().map(|p| std::array::from_fn(|b| { let n = |t: i64| days.partition_point(|d| *d <= t) as f32; n(p.1.saturating_sub(AGES[b])) - if AGES[b + 1] == i64::MAX { 0.0 } else { n(p.1 - AGES[b + 1]) } })).collect();
    let age = |t: i64, a: i64| (0..4).find(|b| t - a < AGES[b + 1]).unwrap_or(3);
    // How much more often songs of one age are played than those of another, found by letting the two sides agree.
    let mut seen = [0f32; 4]; for p in &l { seen[age(p.1, born[p.0])] += 1.0; } let mut rate = [1f32; 4];
    for _ in 0..12 { let mut share = [0f32; 4]; for n in &there { let all: f32 = (0..4).map(|b| rate[b] * n[b]).sum(); if all > 0.0 { for b in 0..4 { share[b] += n[b] / all; } } } for b in 0..4 { if share[b] > 0.0 { rate[b] = (seen[b] / share[b]).max(0.02); } } }
    let mut sum = vec![0f32]; for n in &there { let all: f32 = (0..4).map(|b| rate[b] * n[b]).sum(); sum.push(sum.last().unwrap() + if all > 0.0 { 1.0 / all } else { 0.0 }); }
    let upto = |t: i64| sum[l.partition_point(|p| p.1 < t)];
    let mut out: HashMap<String, Habit> = HashMap::new(); for (k, a) in added { out.entry(k.to_string()).or_default().usual += (0..4).map(|b| rate[b] * ((if AGES[b + 1] == i64::MAX { *sum.last().unwrap() } else { upto(a + AGES[b + 1]) }) - upto(a + AGES[b]))).sum::<f32>(); }
    let mut last = i64::MIN; let (mut done, mut told) = (0u32, 0u32);
    for (id, at, f) in l { let h = out.get_mut(*id).unwrap(); h.plays += 1; if *f >= 0.85 { h.done += 1; done += 1; } else if *f < 0.2 { h.cut += 1; } told += 1; if at.saturating_sub(last) > 30 * 60_000 { h.first += 1; } last = *at; }
    let base = done as f32 / told.max(1) as f32; let firsts = out.values().map(|h| h.first).sum::<u32>() as f32 / told.max(1) as f32; for h in out.values_mut() { h.base = base; h.usual_first = h.usual * firsts; } out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_song_is_not_loved_for_being_new() {
        // Ten old songs, then ten new ones that stand at the top and are played twice as often. One old song is always wanted.
        let names: Vec<String> = (0..20).map(|i| format!("s{i}")).collect(); let start = 1_700_000_000_000i64; let added: Vec<(&str, i64)> = names.iter().enumerate().map(|(i, n)| (n.as_str(), start + if i < 10 { 0 } else { 100 * DAY })).collect();
        let mut plays: Vec<(&str, i64, f32)> = vec![]; let mut t = start + 60_000;
        for day in 0..110i64 { t = t.max(start + day * DAY); let l: Vec<usize> = if day < 100 { (0..10).filter(|i| (i + day as usize) % 2 == 0).collect() } else { (10..20).chain((0..10).filter(|i| (i + day as usize) % 2 == 0)).collect() }; plays.push((&names[3], t, 1.0)); t += 200_000; for i in l { let f = if i == 5 { 0.05 } else { 1.0 }; plays.push((&names[i], t, f)); t += 200_000; } }
        let h = habits(&plays, &added); let top = h.iter().max_by(|a, b| a.1.more().total_cmp(&b.1.more())).unwrap(); assert_eq!(top.0, "s3"); assert_eq!(h["s3"].first, 110);
        assert!((10..20).all(|i| h[&names[i]].more() < 1.5), "{:?}", names[10..].iter().map(|n| h[n].more()).collect::<Vec<_>>()); assert!(h["s5"].keeps() < -0.4 && h["s1"].keeps() > 0.0);
        // Kept in two uploads it is expected twice as often.
        let mut two = added.clone(); two.push(("s3", start)); assert!(habits(&plays, &two)["s3"].usual > h["s3"].usual * 1.7);
        assert!(habits(&plays[..20], &added).is_empty());
    }
}
