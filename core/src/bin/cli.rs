//! Developer tool: exercise the core without an interface.
use euterpe_core::{db::Db, engine::*, import, innertube::*, lyrics, recognize, score, stream::*, taste::*};
use std::{collections::{HashMap, HashSet}, path::Path, sync::atomic::*, time::*};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let c = Client::default(); let t0 = Instant::now();
    match a.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..] {
        ["search", q] => for s in c.search(q, None)? { println!("## {} ({})", s.title, s.items.len()); for i in s.items.iter().take(4) { println!("  {}", serde_json::to_string(i)?); } },
        ["browse", id] => { let p = c.browse(id)?; println!("{} | {} | {}", p.title, p.sub, p.cover); for s in &p.sections { println!("## {} ({})", s.title, s.items.len()); for i in s.items.iter().take(2) { println!("  {}", serde_json::to_string(i)?); } } }
        ["score", id] => { let s = c.audio(id)?; let b = Buffer::fetch(agent(), s.url, s.len, None); while b.loaded() < 1.0 { if b.lost() { anyhow::bail!("lost at {:.2} of {} bytes", b.loaded(), s.len); } std::thread::sleep(Duration::from_millis(20)); } let r = score::analyse(b)?.0; println!("{}", serde_json::json!({"dur": r.dur_ms, "bpm": r.bpm, "sure": r.sure, "hook": r.hook_ms, "hookLen": r.hook_len, "loud": r.loud, "tone": r.tone})); }
        ["align", a, b] => {
            let get = |id: &str| -> anyhow::Result<score::Score> { let s = c.audio(id)?; let b = Buffer::fetch(agent(), s.url, s.len, None); while b.loaded() < 1.0 { if b.lost() { anyhow::bail!("lost at {:.2} of {} bytes", b.loaded(), s.len); } std::thread::sleep(Duration::from_millis(20)); } let t = Instant::now(); let r = score::analyse(b)?.0; println!("{id} {:.1}s bpm {:.2} sure {:.2} hook {:.1}s+{:.1} in {:?}", r.dur_ms as f32 / 1e3, r.bpm, r.sure, r.hook_ms as f32 / 1e3, r.hook_len as f32 / 1e3, t.elapsed()); Ok(r) };
            let (x, y) = (get(a)?, get(b)?); let t = Instant::now(); match score::align(&x, &y) { Some(m) => { println!("alike {:.3} shift {} in {:?}", m.alike, m.shift, t.elapsed()); for k in 1..10 { let s = x.dur_ms as f32 * k as f32 / 10.0; print!("{:.0}->{:.1}  ", s / 1e3, m.at(s) / 1e3); } println!(); } None => println!("no match") }
        }
        ["words", db, step] => { // how many liked songs have timed lyrics
            let l: Vec<_> = Db::open(Path::new(db))?.liked()?.into_iter().step_by(step.parse()?).collect(); let (i, sync, plain, gone, bad) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
            std::thread::scope(|s| for _ in 0..4 { s.spawn(|| while let Some(t) = l.get(i.fetch_add(1, Ordering::Relaxed)) { match lyrics::find(&c, &agent(), t) { Ok(r) if r.synced => &sync, Ok(r) if !r.lines.is_empty() => &plain, Ok(_) => &gone, Err(_) => &bad }.fetch_add(1, Ordering::Relaxed); }); });
            println!("of {}: synced {sync:?} plain {plain:?} none {gone:?} failed {bad:?} in {:?}", l.len(), t0.elapsed());
        }
        ["charts"] => for s in c.charts()? { println!("## {} ({}) {}", s.title, s.items.len(), serde_json::to_string(&s.items[0])?); },
        ["suggest", q] => println!("{:?}", c.suggest(q)?),
        ["lyrics", id] => { let t = c.radio(id)?.into_iter().next().unwrap(); let l = lyrics::find(&c, &agent(), &t)?; println!("{} / {} synced={} lines={} from {}", t.title, t.artist, l.synced, l.lines.len(), l.source); }
        ["play", id, secs] => {
            let s = c.audio(id)?; println!("resolved {:?} {}k {:.1} dB", t0.elapsed(), s.bitrate / 1000, s.loudness_db);
            let e = Engine::start(); e.volume(0.0);
            let src = Source { token: 1, buf: Buffer::fetch(agent(), s.url, s.len, None), dur_ms: s.dur_ms, gain_db: s.loudness_db };
            e.play(src.deck(0)?); println!("deck {:?}", t0.elapsed());
            while e.position() == 0 { std::thread::sleep(Duration::from_millis(2)); } println!("sound {:?}", t0.elapsed());
            std::thread::sleep(Duration::from_secs_f32(secs.parse()?)); println!("pos {} / {}", e.position(), e.duration());
            let t = Instant::now(); e.play(src.deck(120_000)?); std::thread::sleep(Duration::from_millis(500)); println!("seek built {:?} pos {}", t.elapsed(), e.position());
            e.speed(1.25); std::thread::sleep(Duration::from_millis(600)); let p = e.position(); std::thread::sleep(Duration::from_secs(1)); println!("x1.25 advances {} ms/s", e.position() - p);
            println!("events {:?}", e.events.try_iter().collect::<Vec<_>>());
        }
        ["identify", id, at] => {
            // Decode a clip offline through the mixer, resampled to 16 kHz.
            let s = c.audio(id)?; let (e, mut m) = Engine::mixer(16000.0); e.volume(1.0);
            let src = Source { token: 1, buf: Buffer::fetch(agent(), s.url, s.len, None), dur_ms: s.dur_ms, gain_db: 0.0 };
            e.play(src.deck(at.parse::<u64>()? * 1000)?); let mut pcm = vec![];
            while pcm.len() < 16000 * 9 { let mut b = [0f32; 512]; std::thread::sleep(Duration::from_millis(2)); m.fill(&mut b, 2); pcm.extend(b.chunks(2).map(|x| (x[0] + x[1]) / 2.0)); }
            let t = Instant::now(); println!("{:?} {:?}", recognize::identify(&agent(), &pcm)?, t.elapsed());
        }
        ["import", db, f] => { let d = Db::open(Path::new(db))?; let r = import::file(&c, &d, f, &std::fs::read_to_string(f)?, &|_, _, _| {})?; println!("added {} plays {} missed {} in {:?}", r.added, r.plays, r.missed.len(), t0.elapsed()); for m in r.missed { println!("  - {m}"); } }
        // A pack is what the interface reads out of a Google export.
        ["takeout", db, f] => { let d = Db::open(Path::new(db))?; let r = euterpe_core::takeout::bring(&c, &d, serde_json::from_str(&std::fs::read_to_string(f)?)?, &|_, _, _| {})?; println!("added {} plays {} lists {} missed {:?} in {:?}", r.added, r.plays, r.lists, r.missed, t0.elapsed()); println!("{} strays", r.strays.len()); for (a, b) in r.strays { println!("  {} / {}  ->  {}", a.title, a.artist, b.map(|b| format!("{} / {}", b.title, b.artist)).unwrap_or_default()); } }
        ["ahead", db] => ahead(&Db::open(Path::new(db))?)?,
        ["loves", db, day] => loves(&Db::open(Path::new(db))?, day.parse()?)?,
        ["crawl", db] => {
            let d = Db::open(Path::new(db))?; let have = d.near()?; let l: Vec<_> = d.liked()?.into_iter().filter(|t| !have.contains_key(&t.id)).collect(); let (i, bad) = (AtomicUsize::new(0), AtomicUsize::new(0));
            std::thread::scope(|s| for _ in 0..8 { s.spawn(|| while let Some(t) = l.get(i.fetch_add(1, Ordering::Relaxed)) { c.turn(); match c.radio(&t.id) { Ok(r) if !r.is_empty() => d.set_near(&t.id, &r).unwrap(), _ => { bad.fetch_add(1, Ordering::Relaxed); } } }); });
            println!("{} seeds, {} failed, {:?}", l.len(), bad.into_inner(), t0.elapsed());
        }
        ["taste", db, x] => {
            let d = Db::open(Path::new(db))?; let (n, s) = (d.near()?, d.signals()?); let tr = all(&d, &n, &s)?;
            let w = s.iter().map(|(k, v)| (k.clone(), worth(v))).collect(); let g = clusters(&n, &w, &tr, 6);
            for (i, c) in g.iter().enumerate() { println!("#{i} {} songs {:?}", c.seeds.len(), c.artists); }
            for p in recommend(&n, &s, &tr, &g, &Options { explore: x.parse()?, limit: 30, exclude: &HashSet::new(), now: 0, salt: 1, cluster: None, tune: Tune::default() }) { println!("{:.2} #{} {} / {}  <- {}", p.score, p.cluster as i64, p.track.title, p.track.artist, p.because.and_then(|b| tr.get(&b)).map(|t| t.title.chars().take(24).collect::<String>()).unwrap_or_default()); }
            println!("{:?}", t0.elapsed());
        }
        ["match", q] => for (t, s) in import::find(&c, q, "") { println!("{s:.2} {} / {}", t.title, t.artist); },
        ["resolve", q] => for (q, f) in [(q, F_VIDEOS), (q, F_SONGS)] { match c.search_tracks(q, f) { Ok(l) => for t in l.iter().take(4) { println!("{:.2} {} / {}", euterpe_core::titles::similar(q, &t.title), t.title, t.artist); }, Err(e) => println!("ERR {e}") } },
        ["eval", db] => eval(&Db::open(Path::new(db))?)?,
        _ => println!("usage: search|browse|charts|suggest|lyrics|play|identify|import|crawl|taste|eval"),
    }
    Ok(())
}
type Tracks = HashMap<String, euterpe_core::model::Track>;
fn all(d: &Db, n: &Near, s: &HashMap<String, euterpe_core::db::Signal>) -> anyhow::Result<Tracks> { let ids: HashSet<String> = n.values().flatten().map(|x| x.0.clone()).chain(s.keys().cloned()).collect(); d.get(&ids.into_iter().collect::<Vec<_>>()) }

/// Hide a fifth of the likes and measure how many are found again, against simple baselines.
fn eval(d: &Db) -> anyhow::Result<()> {
    let (n, s) = (d.near()?, d.signals()?); let tr = all(d, &n, &s)?; let mut ids: Vec<_> = n.keys().cloned().collect(); ids.sort();
    struct Fold { near: Near, sig: HashMap<String, euterpe_core::db::Signal>, goal: HashSet<String>, groups: Vec<Cluster> }
    // Several shuffles so the numbers do not hinge on one lucky split.
    let folds: Vec<Fold> = (0..4).flat_map(|r| (0..5).map(move |f| (r, f))).map(|(r, f)| {
        let hid: HashSet<String> = ids.iter().enumerate().filter(|(i, _)| ((i * 7919 + 13 + r * 104729) ^ (r * 37)) % (5 + 0) == f).map(|x| x.1.clone()).collect();
        let near: Near = n.iter().filter(|(k, _)| !hid.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let sig: HashMap<_, _> = s.iter().filter(|(k, _)| !hid.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let reach: HashSet<&String> = near.values().flatten().map(|x| &x.0).collect(); let goal = hid.iter().filter(|h| reach.contains(h)).cloned().collect();
        let w = sig.iter().map(|(k, v)| (k.clone(), worth(v))).collect(); let groups = clusters(&near, &w, &tr, 6);
        Fold { near, sig, goal, groups }
    }).collect();
    println!("{} splits, {:.0} findable of {} hidden each", folds.len(), folds.iter().map(|f| f.goal.len()).sum::<usize>() as f32 / folds.len() as f32, ids.len() / 5);
    let show = |name: &str, rank: &(dyn Fn(&Fold) -> Vec<String> + Sync)| {
        let r: Vec<[f32; 4]> = std::thread::scope(|sc| { let hs: Vec<_> = folds.iter().map(|f| { let tr = &tr; sc.spawn(move || {
            let l = rank(f); let hit = |c: usize| l.iter().take(c).filter(|x| f.goal.contains(*x)).count() as f32 / f.goal.len().max(1) as f32;
            [hit(25), hit(50), hit(200), l.iter().take(50).filter_map(|x| tr.get(x)).map(artist_key).collect::<HashSet<_>>().len() as f32]
        }) }).collect(); hs.into_iter().map(|h| h.join().unwrap()).collect() });
        let m = |k: usize| r.iter().map(|x| x[k]).sum::<f32>() / r.len() as f32;
        println!("{name:40} @25 {:.3} @50 {:.3} @200 {:.3} artists {:.0}", m(0), m(1), m(2), m(3));
    };
    show("popularity", &|f| { let mut p: HashMap<&String, u32> = HashMap::new(); for x in f.near.values().flatten() { *p.entry(&x.0).or_default() += 1; } let mut p: Vec<_> = p.into_iter().filter(|x| !f.sig.contains_key(x.0)).collect(); p.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0))); p.into_iter().map(|x| x.0.clone()).collect() });
    let none = HashSet::new();
    let run = |f: &Fold, tune: Tune| recommend(&f.near, &f.sig, &tr, &f.groups, &Options { explore: 0.2, limit: 200, exclude: &none, now: 0, salt: 1, cluster: None, tune }).into_iter().map(|p| p.track.id).collect::<Vec<_>>();
    show("default", &|f| run(f, Tune::default()));
    for half in [10.0, 30.0] { for damp in [0.0, 0.25] { for artist in [0.75, 1.5] { for spread in [0.0, 0.5] { let t = Tune { half, damp, artist, spread }; show(&format!("{half} {damp} {artist} {spread}"), &|f| run(f, t)); } } } }
    Ok(())
}

/// Ranks the own songs with what was known up to a day (0 for all) and checks the order against what was heard afterwards.
fn loves(d: &Db, day: i64) -> anyhow::Result<()> {
    use euterpe_core::{habit::{self, Habit}, love}; let cut = if day == 0 { i64::MAX } else { day }; let all: HashMap<String, euterpe_core::model::Track> = d.own_tracks()?.into_iter().map(|t| (t.id.clone(), t)).collect(); let near = d.near()?; let sig = d.signals_at(cut)?;
    let mut places = vec![d.liked()?.into_iter().map(|t| t.id).collect::<Vec<_>>()]; for p in d.playlists()? { places.push(d.playlist(p.id)?.into_iter().map(|t| t.id).collect()); }
    let since: HashMap<String, i64> = d.liked_days()?; for p in &mut places { p.retain(|i| since.get(i).is_none_or(|a| *a < cut)); }
    let plays = d.plays()?; let (a, b): (Vec<_>, Vec<_>) = plays.into_iter().partition(|p| p.1 < cut); let past = love::Past { plays: a, since: since.clone() }; let prior = std::env::var("PRIOR").ok().map(|s| { let v: Vec<f32> = s.split(' ').filter_map(|x| x.parse().ok()).collect(); std::array::from_fn(|i| v[i]) }); let t = Instant::now(); let l = love::rank_by(&all, &places, &near, &sig, &past, &[], prior); if day == 0 { println!("{:?}", t.elapsed()); }
    if day == 0 { for (i, x) in l.iter().take(30).enumerate() { println!("{:2} {:5.2} {} / {}  {:?}", i + 1, x.score, x.track.title.chars().take(40).collect::<String>(), x.track.artist.chars().take(16).collect::<String>(), x.reasons()); } }
    if b.is_empty() { return Ok(()); }
    // Judged by what age does not explain: played more than others as old, and heard to the end.
    let key: HashMap<&str, String> = all.iter().map(|(i, t)| (i.as_str(), song_key(t))).collect(); let have: HashSet<&str> = l.iter().map(|x| x.key.as_str()).collect(); let hb: Vec<(&str, i64, f32)> = b.iter().filter_map(|p| Some((key.get(p.0.as_str())?.as_str(), p.1, p.2))).filter(|p| have.contains(p.0)).collect();
    let mut start: HashMap<&str, i64> = have.iter().map(|k| (*k, 0)).collect(); for (i, t) in &since { if let Some(e) = key.get(i.as_str()).and_then(|k| start.get_mut(k.as_str())) { if *e == 0 || *t < *e { *e = *t; } } }
    let after = habit::habits(&hb, &start.into_iter().collect::<Vec<_>>()); let goals: [(&str, fn(&Habit) -> f32); 3] = [("more", |h| h.more()), ("to the end", |h| h.keeps()), ("both", |h| h.more() / 2.0 + h.keeps() * 5.0)]; let mut line = String::new();
    for (n, g) in goals { let r: Vec<(f32, f32)> = l.iter().filter_map(|x| after.get(&x.key).map(|h| (x.score, g(h)))).collect(); line += &format!("{n} {:.3}  ", rho(&r)); }
    let top = |n: usize| { let v: Vec<&Habit> = l[..n.min(l.len())].iter().filter_map(|x| after.get(&x.key)).collect(); format!("{:.2}/{:.0}%", v.iter().map(|h| h.more()).sum::<f32>() / v.len() as f32, 100.0 * v.iter().map(|h| h.done).sum::<u32>() as f32 / v.iter().map(|h| h.plays).sum::<u32>().max(1) as f32) };
    println!("{line} top 20 {} top 50 {} all {}", top(20), top(50), top(9999)); Ok(())
}
/// Rank correlation.
fn rho(r: &[(f32, f32)]) -> f32 {
    let rank = |v: Vec<f32>| { let mut i: Vec<usize> = (0..v.len()).collect(); i.sort_by(|a, b| v[*a].total_cmp(&v[*b])); let mut o = vec![0f32; v.len()]; let mut k = 0; while k < i.len() { let mut e = k; while e + 1 < i.len() && v[i[e + 1]] == v[i[k]] { e += 1; } for x in &i[k..=e] { o[*x] = (k + e) as f32 / 2.0; } k = e + 1; } o };
    let (x, y) = (rank(r.iter().map(|a| a.0).collect()), rank(r.iter().map(|a| a.1).collect())); let n = x.len() as f32; let (mx, my) = (x.iter().sum::<f32>() / n, y.iter().sum::<f32>() / n); let c: f32 = x.iter().zip(&y).map(|(a, b)| (a - mx) * (b - my)).sum(); c / (x.iter().map(|a| (a - mx).powi(2)).sum::<f32>() * y.iter().map(|b| (b - my).powi(2)).sum::<f32>()).sqrt()
}

/// Stands on a past day and guesses which songs are saved after it, with what was known then.
fn ahead(d: &Db) -> anyhow::Result<()> {
    use euterpe_core::{blend, love}; let (near, since, plays) = (d.near()?, d.liked_days()?, d.plays()?); let month = 30 * 86_400_000i64; let last = *since.values().max().unwrap_or(&0); let none = HashSet::new(); let mut sum: std::collections::BTreeMap<&str, ([f32; 4], f32)> = Default::default();
    for back in 1..=10 { let cut = last - back * month; let sig = d.signals_at(cut)?; let n: Near = near.iter().filter(|(k, _)| since.get(*k).is_some_and(|a| *a < cut)).map(|(k, v)| (k.clone(), v.clone())).collect(); let tr = all(d, &near, &d.signals()?)?;
        let known: HashSet<String> = sig.keys().filter_map(|k| tr.get(k)).map(song_key).collect(); let reach: HashSet<String> = n.values().flatten().filter_map(|x| tr.get(&x.0)).map(song_key).collect(); let goal: HashSet<String> = since.iter().filter(|x| *x.1 >= cut && *x.1 < cut + 3 * month).filter_map(|x| tr.get(x.0)).map(song_key).filter(|k| reach.contains(k) && !known.contains(k)).collect(); if goal.len() < 5 { continue; }
        let mut liked: Vec<(&String, &i64)> = since.iter().filter(|x| *x.1 < cut).collect(); liked.sort_by_key(|x| std::cmp::Reverse(x.1)); let places = vec![liked.into_iter().map(|x| x.0.clone()).collect::<Vec<_>>()]; let past = love::Past { plays: plays.iter().filter(|p| p.1 < cut).cloned().collect(), since: since.iter().filter(|x| *x.1 < cut).map(|(k, v)| (k.clone(), *v)).collect() }; let l = love::rank(&tr, &places, &n, &sig, &past, &[]);
        let mut bare = sig.clone(); for s in bare.values_mut() { s.finished = 0.0; s.skipped = 0.0; } let new = |half: f32, old: f32, new: f32, heard: f32| { let mut s = sig.clone(); love::lean(&mut s, &tr, &l, cut, love::Lean { half, old, new, heard }); s };
        for (name, s) in [("1 likes only", bare), ("2 plays as before", sig.clone()), ("60 .4 1.2 0", new(60.0, 0.4, 1.2, 0.0)), ("60 .4 1.2 .3", new(60.0, 0.4, 1.2, 0.3)), ("30 .4 1.2 0", new(30.0, 0.4, 1.2, 0.0)), ("120 .4 1.2 0", new(120.0, 0.4, 1.2, 0.0)), ("60 .2 1.6 0", new(60.0, 0.2, 1.6, 0.0)), ("60 .6 .8 0", new(60.0, 0.6, 0.8, 0.0)), ("30 .2 2 0", new(30.0, 0.2, 2.0, 0.0)), ("none 1 0 0", new(60.0, 1.0, 0.0, 0.0))] {
            let w = s.iter().map(|(k, v)| (k.clone(), worth(v))).collect(); let g = clusters(&n, &w, &tr, 6); let r: Vec<String> = recommend(&n, &s, &tr, &g, &Options { explore: 0.35, limit: 200, exclude: &none, now: 0, salt: 1, cluster: None, tune: Tune::default() }).iter().map(|p| song_key(&p.track)).collect(); let b: Vec<String> = blend::blend(blend::lists(&n, &s, &tr, &g, &none, 0.4, 1, 60), &HashMap::new(), 50).iter().map(|x| song_key(&x.0.track)).collect();
            let hit = |l: &[String], c: usize| l.iter().take(c).filter(|k| goal.contains(*k)).count() as f32 / goal.len() as f32; let e = sum.entry(name).or_default(); for (i, v) in [hit(&r, 25), hit(&r, 50), hit(&r, 200), hit(&b, 50)].into_iter().enumerate() { e.0[i] += v; } e.1 += 1.0; } }
    for (n, (v, c)) in sum { println!("{n:28} @25 {:.3} @50 {:.3} @200 {:.3} blended @50 {:.3} ({c} days)", v[0] / c, v[1] / c, v[2] / c, v[3] / c); } Ok(())
}
