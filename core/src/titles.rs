//! Turns noisy upload titles into an artist and a song name.
use regex::Regex;
use std::sync::LazyLock;

/// Without the table that speeds up long texts. Every thread fills one per pattern, which came to 70 MB for titles in many
/// scripts, and a title is read in 0.04 ms without it.
pub fn pattern(r: &str) -> Regex { regex::RegexBuilder::new(r).dfa_size_limit(0).build().expect("pattern") }
macro_rules! re { ($n:ident, $r:expr) => { static $n: LazyLock<Regex> = LazyLock::new(|| pattern($r)); } }
re!(BRACKETS, r"【[^】]*】|「[^」]{9,}」|『[^』]{9,}』|“[^”]*”|\[[^\]]*\]|［[^］]*］|（[^（）]*(（[^（）]*）)?[^（）]*[）)]|\{[^}]*\}");
// A round bracket glued to a Latin word belongs to it, as in "execute(me)".
re!(ROUND, r"(^|[^A-Za-z.])\s*\([^()]*(\([^()]*\))?[^()]*[)）]|\s\([^()]*[)）]");
re!(NOISE, r"(?i)official\s*(4k\s*)?(hd\s*)?(music|lyrics?|live)?\s*(video|mv)?|music video|lyrics?\s*video|\bm/?v\b|\blyrics?\b|動態歌詞|动态歌词|繁中歌詞|歌詞|歌词|pinyin|高音質|完整版|官方|無損音樂|out\s?now!*|[♪♫◈♬✧]|\b4k\b|\bhd\b");
re!(TAGS, r"#\S+");
// Where the name ends for certain: a quoted line, notes, or a word about the upload.
re!(ENDS, r"(?i)[♪♫♬]|\s//\s|「[^」]{9,}|『[^』]{9,}|官方|\s(ft|feat)\.|動態歌詞|动态歌词|\bofficial\b");
// Named works: 《song》, but not the film or show it was written for.
re!(NAMED, r"[「『《〈]\s*([^」』》〉]+?)\s*[」』》〉]");
re!(SQUARE, r"[【\[]\s*([^】\]]+?)\s*[】\]]");
re!(WORK, r"(?i)(電影|电影|電視劇|电视剧|影視劇|影视剧|劇集|剧集|動畫|动画|動漫|动漫|アニメ|映画|ドラマ|遊戲|手游|游戏|綜藝|综艺)\s*$");
re!(UPLOAD, r"(?i)歌詞|歌词|lyrics?|video|\bbgm\b|playlist|播放清單|播放清单|\bmad\b|\bamv\b|\bai\b|完整版|纯享|純享|official|官方|cover|翻唱|^抖音|^tik\s?tok$|^hd$|音質|音质|作業|創作|创作|^m/?v$|^#|王者|\b4k\b|推薦|音樂|音乐|sheet|^\d+\s*(min|分|h)");
re!(ABOUT, r"^\s*(電影|电影|電視劇|电视剧|動畫|动画|影視劇|影视剧)?\s*(中文)?(主題曲|主题曲|片尾曲|片頭曲|片头曲|插曲)");
re!(CREDIT, r"(?i)\s*[(（]\s*(合作演出|合唱|feat\.?|ft\.?)[^)）]*[)）]");
re!(SINGS, r"^(.+?)\s*[/／]?\s*演唱\s*[:：]\s*(.+)$");
re!(LENGTH, r"[《【\[(]\s*\d+\s*(min|分鐘|分钟|hours?|h)\s*[》】\])]");
re!(TAGGED, r"(?i)^[^-–—|｜\[【]+(\([^)]*\)\s*)?[\[【][^\]】]*(lyrics?|video|歌詞|歌词)[^\]】]*[\]】]\s*[-–—|｜]\s");
// Said right behind a song, never behind a singer.
re!(ABOUT_SONG, r"(?i)[(（][^()（）]*(主題曲|主题曲|推廣曲|推广曲|心動曲|片頭曲|片头曲|片尾曲|插曲|\bost\b|remix|slowed|sped up|phonk|版\s*[)）])");
re!(SUNG_BY, r"(?i)\b(covered by|cover(?:ed)? by|sung by)\s*([^)）\]】｜|]+)");
re!(COVERING, r"(?i)弾いてみた|歌ってみた|\bcover\b|翻唱|covered by");
re!(MIXES, r"(?i)\bbeats\b|\bbgm\b|作業用|playlist|\d+\s*hours?\b|music for\b|\bsession\b");
re!(HAILED, r"^[^！!《【\-]{1,12}[！!]\s*");
re!(FANFARE, r"神曲|新歌|好聽|好听|^把|的$|超赞|超讚|清音|合作|拉满|全新|OST|ED\d?$|OP\d?$|[！!，。]|主題|主题|アニメ");
re!(INTRO, r"^(.*?)\s*(这首|這首|一首|的新歌|新歌)");
re!(PURE, r"^(純音樂|纯音乐|音樂|MV|m/v)\s+");

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed { pub artist: String, pub title: String }

fn edge(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(|c: char| "-–—─|｜/／·,，:：~#＃[【「『《〈(（“”".contains(c) || c.is_whitespace()).to_string()
}
fn unround(s: &str) -> String { ROUND.replace_all(s, "$1 ").into_owned() }
fn tidy(s: &str) -> String { let s = &LENGTH.replace_all(s, " "); edge(&NOISE.replace_all(&TAGS.replace_all(&unround(&BRACKETS.replace_all(s, " ")), " "), " ")) }
fn han(c: char) -> bool { ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{3400}'..='\u{9fff}').contains(&c) }
fn kana(s: &str) -> bool { s.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) }

/// The title in pieces, never cut inside a bracket. `bar` cuts at pipes, otherwise at dashes.
fn cut(s: &str, bar: bool) -> Vec<String> {
    let c: Vec<char> = s.chars().collect(); let (mut out, mut last, mut deep) = (vec![], 0usize, 0i32);
    for i in 0..c.len() {
        match c[i] { '(' | '（' | '[' | '［' | '【' | '「' | '『' | '《' | '〈' | '{' => deep += 1, ')' | '）' | ']' | '］' | '】' | '」' | '』' | '》' | '〉' | '}' => deep = (deep - 1).max(0), _ => {} }
        if deep > 0 { continue; }
        let (a, b) = (i.checked_sub(1).map(|k| c[k]).unwrap_or(' '), c.get(i + 1).copied().unwrap_or(' ')); let gap = a.is_whitespace() || b.is_whitespace();
        let hit = if bar { matches!(c[i], '|' | '｜') } else {
            match c[i] { '－' | '—' | '─' => true, '-' | '–' => gap || (han(a) && han(b)) || matches!(a, ')' | '）' | '】' | ']' | '》' | '」' | '』') || matches!(b, '《' | '「' | '『'), '_' => a.is_whitespace() && b.is_whitespace(), _ => false }
        };
        if hit { out.push(c[last..i].iter().collect()); last = i + 1; }
    }
    out.push(c[last..].iter().collect()); out.into_iter().filter(|s: &String| !s.trim().is_empty()).collect()
}

/// Whether a side names the channel, by any telling part of its name.
fn is_channel(side: &str, channel: &str) -> bool {
    const PLAIN: &[&str] = &["music", "official", "channel", "nightcore", "cover", "lyrics", "lyric", "records", "topic", "vevo", "audio", "studio", "song", "songs", "anime", "remix", "video", "音樂", "音乐", "官方", "頻道", "频道", "歌詞", "歌词", "中文", "視頻", "视频"];
    let s: String = norm(side).into_iter().collect(); if s.is_empty() || channel.is_empty() { return false; }
    let mut parts: Vec<String> = vec![String::new()]; let mut was = false;
    for c in channel.chars() { if !c.is_alphanumeric() { parts.push(String::new()); continue; } if han(c) != was { parts.push(String::new()); was = han(c); } parts.last_mut().unwrap().push(c); }
    parts.iter().any(|p| { let n: String = norm(p).into_iter().collect(); let k = n.chars().count(); let cjk = n.chars().next().is_some_and(han); !PLAIN.contains(&n.as_str()) && if cjk { k >= 2 && s.contains(&n) } else { k >= 5 && (s == n || side.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case(p))) } })
        || similar(side, channel) > 0.7
}
/// A Chinese name of three characters with a family name that is hardly ever a word.
fn is_person(s: &str) -> bool { let c: Vec<char> = s.chars().collect(); c.len() == 3 && c.iter().all(|c| han(*c)) && !kana(s) && "王李張张陳陈劉刘林黃黄吳吴周徐孫孙胡朱郭羅罗鄭郑梁謝谢宋許许鄧邓韓韩馮冯曹彭曾蕭萧蔡潘董袁呂吕魏蔣蒋沈姜范廖鄒邹薛閻阎詹黎顏颜邱賴赖".contains(c[0]) }

/// The song in one side: what stands before a quoted line, notes or upload words.
fn song(side: &str) -> String {
    let s = BRACKETS.replace(side, |c: &regex::Captures| if side.trim_start().starts_with(&c[0]) { " ".to_string() } else { c[0].to_string() }).into_owned();
    let s = unround(&s); let s = s.trim(); let end = ENDS.find_iter(s).map(|m| m.start()).find(|i| *i > 0 && !tidy(&s[..*i]).is_empty()).unwrap_or(s.len());
    let t = tidy(&s[..end]); if t.is_empty() { NAMED.captures(side).map(|c| edge(&c[1])).unwrap_or_default() } else { t }
}
/// A singer before a named work, without the words of praise around it.
fn singer(before: &str, channel: &str) -> String {
    if let Some(c) = SQUARE.captures(before) { if is_channel(&c[1], channel) && !UPLOAD.is_match(&c[1]) { return channel.to_string(); } }
    let s = tidy(before); let s = PURE.replace(&s, "").into_owned();
    if let Some(c) = INTRO.captures(&s) { let a = edge(&c[1]); if (2..=20).contains(&a.chars().count()) && !FANFARE.is_match(&a) { return a; } return String::new(); }
    if FANFARE.is_match(&s) || s.chars().count() > 42 { String::new() } else { s }
}
/// 《Song》 or Artist「Song」 in one piece, skipping films, shows and anything inside round brackets.
fn named(piece: &str, channel: &str) -> Option<Parsed> {
    let depth = |i: usize| piece[..i].chars().fold(0i32, |d, c| match c { '(' | '（' => d + 1, ')' | '）' => d - 1, _ => d }) > 0;
    for c in NAMED.captures_iter(piece) {
        let m = c.get(0).unwrap(); let quote = piece[m.start()..].starts_with(['「', '『']);
        let raw = c[1].trim(); let raw = raw.find(['(', '（']).filter(|i| *i > 0).map(|i| &raw[..i]).unwrap_or(raw); let t = edge(&raw.replace('#', "")); let n = t.chars().count();
        if n == 0 || n >= 40 || (quote && t.chars().map(|c| if han(c) { 2 } else { 1 }).sum::<usize>() > 28) || ABOUT.is_match(&piece[m.end()..]) || depth(m.start()) || UPLOAD.is_match(&t) || WORK.is_match(&piece[..m.start()]) || WORK.is_match(t.split_whitespace().next().unwrap_or("")) { continue; }
        return Some(Parsed { artist: singer(&piece[..m.start()], channel), title: t });
    }
    None
}

static SINGERS: std::sync::RwLock<Option<std::collections::HashSet<Vec<char>>>> = std::sync::RwLock::new(None);
/// Singers known from official releases.
pub fn meet(names: impl IntoIterator<Item = String>) { let mut s = std::collections::HashSet::new(); for n in names { for p in n.split(['、', ',', '&']) { let k = norm(p); if k.len() > 1 { s.insert(k); } } } if let Ok(mut w) = SINGERS.write() { *w = Some(s); } }
fn met(n: &str) -> bool { SINGERS.read().ok().is_some_and(|s| s.as_ref().is_some_and(|s| s.contains(&norm(n)))) }
pub fn parse(raw: &str) -> Parsed { parse_in(raw, "") }
/// The channel decides which side of a dash is the singer when it can.
pub fn parse_in(raw: &str, channel: &str) -> Parsed {
    let bars = cut(raw, true); let two = |p: &String| { let d = cut(p, false); d.len() >= 2 && !tidy(&d[0]).is_empty() && !song(&d[1]).is_empty() };
    let piece = bars.iter().find(|p| two(p)).or_else(|| bars.iter().find(|p| named(p, channel).is_some())).or_else(|| bars.iter().find(|p| !tidy(p).is_empty())).cloned().unwrap_or_else(|| raw.to_string());
    let d: Vec<String> = cut(&piece, false).into_iter().filter(|p| !tidy(p).is_empty() || named(p, channel).is_some()).collect();
    if d.len() >= 2 {
        let (l, r) = (tidy(&d[0]), song(&d[1])); let low = l.to_lowercase();
        // "Nightcore - Song" names a style, not an artist.
        if low.contains("nightcore") { return Parsed { artist: "Nightcore".into(), title: song(&d[1]) }; }
        // "Artist「Song」/ Artist - Song in English", and 《Song》 on either side.
        if let Some(p) = named(&d[0], channel).filter(|p| !p.title.is_empty()) { if d[0].contains('《') || d[0].contains(['/', '／']) || d[0].trim_start().starts_with(['「', '『']) { return p; } }
        if d[1].contains('《') { if let Some(p) = named(&d[1], channel) { return Parsed { artist: if p.artist.is_empty() { singer(&d[0], channel) } else { p.artist }, title: p.title }; } }
        if MIXES.is_match(&d[0]) && !is_channel(&l, channel) { return Parsed { artist: String::new(), title: l }; }
        let open = |s: &str| BRACKETS.replace_all(s, " ").into_owned(); let (cl, cr) = (is_channel(&open(&d[0]), channel), is_channel(&open(&d[1]), channel)); let lists = |s: &str| tidy(s).contains(['/', '／']);
        let (ml, mr) = (met(&l), met(&r)); let back = if cl != cr { cr } else if ml != mr { mr } else {
            TAGGED.is_match(raw) || (ABOUT_SONG.is_match(&d[0]) && !ABOUT_SONG.is_match(&d[1])) || (lists(&d[1]) && !lists(&d[0])) || (COVERING.is_match(&BRACKETS.replace_all(&d[1], " ")) && kana(&d[1])) || (is_person(&r) && !is_person(&l))
        };
        // A Japanese name with its English meaning behind it: both are the song.
        if !cl && !cr && kana(&d[0]) && !r.chars().any(han) && r.split_whitespace().count() >= 3 && r.split_whitespace().any(|w| ["of", "to", "the", "in", "for"].contains(&w)) && !channel.is_empty() { return Parsed { artist: String::new(), title: l }; }
        if back {
            let who = SUNG_BY.captures(&d[1]).map(|c| edge(&tidy(&c[2]))).filter(|s| !s.is_empty()).unwrap_or_else(|| if !channel.is_empty() && COVERING.is_match(&d[1]) && (cr || d[1].contains("てみた")) { channel.to_string() } else { r.clone() });
            let name = song(&d[0]); let name = if COVERING.is_match(&d[1]) { name.split([' ']).collect::<Vec<_>>().join(" ").split(" / ").next().unwrap_or("").to_string() } else { name };
            return Parsed { artist: who, title: if name.is_empty() { l } else { name } };
        }
        return Parsed { artist: if l.chars().count() > 60 { String::new() } else { l }, title: r };
    }
    if let Some(p) = named(&piece, channel) { return Parsed { artist: SUNG_BY.captures(raw).map(|c| edge(&tidy(&c[2]))).filter(|s| !s.is_empty() && is_channel(s, channel)).unwrap_or(p.artist), title: p.title }; }
    // "Artist / Song", or the other way round when the channel says so.
    let flat = tidy(&piece);
    if let Some((a, b)) = flat.split_once(" / ").or_else(|| flat.split_once("／")).map(|(a, b)| (edge(a), edge(b))).filter(|(a, b)| !a.is_empty() && !b.is_empty()) {
        // "Sparkle / スパークル": one name in two scripts, so the channel is the singer.
        if !channel.is_empty() && !is_channel(&a, channel) && !is_channel(&b, channel) && kana(&a) != kana(&b) { let (k, l) = if kana(&a) { (&a, &b) } else { (&b, &a) }; if l.is_ascii() && crate::names::alike(k, l) { return Parsed { artist: String::new(), title: k.clone() }; } }
        return if is_channel(&b, channel) && !is_channel(&a, channel) { Parsed { artist: b, title: a } } else { Parsed { artist: a, title: b } };
    }
    let whole = HAILED.replace(&piece, "").into_owned(); let whole = if tidy(&whole).is_empty() { piece.clone() } else { whole }; let bare = song(&whole);
    // "Artist [ Song ] Official Video"
    if let Some(c) = SQUARE.captures_iter(&piece).find(|c| !UPLOAD.is_match(&c[1]) && !c[1].contains(['|', '｜']) && c[1].chars().count() < 40) {
        let at = c.get(0).unwrap().start(); let a = singer(&piece[..at], channel); let mut left = piece.clone(); left.replace_range(c.get(0).unwrap().range(), " ");
        if at > 0 && !tidy(&piece[..at]).is_empty() || tidy(&left).is_empty() { return Parsed { artist: a, title: edge(&c[1]) }; }
    }
    if let Some(c) = SINGS.captures(&bare) { return Parsed { artist: edge(&c[2]), title: edge(&c[1]) }; }
    // "羅志祥 戀愛達人": a full name, perhaps a Latin one, then the song.
    let bare = match bare.find('《').filter(|i| *i > 0) { Some(i) => edge(&bare[..i]), None => bare }; let w: Vec<&str> = bare.split_whitespace().collect();
    if w.len() >= 2 && is_person(w[0]) { let k = w.iter().skip(1).position(|x| x.chars().any(han)).map(|k| k + 1); if let Some(k) = k { return Parsed { artist: w[..k].join(" "), title: w[k..].join(" ") }; } }
    Parsed { artist: String::new(), title: if !bare.chars().any(char::is_alphanumeric) { raw.trim().into() } else { bare } }
}

/// Traditional and Japanese forms mapped to simplified, sorted pairs.
static FOLD: LazyLock<Vec<(char, char)>> = LazyLock::new(|| { let c: Vec<char> = include_str!("fold.txt").chars().collect(); c.chunks_exact(2).map(|p| (p[0], p[1])).collect() });
fn fold(c: char) -> char { if (c as u32) < 0x4e00 { return c; } if c == '於' { return '于'; } FOLD.binary_search_by_key(&c, |p| p.0).map(|i| FOLD[i].1).unwrap_or(c) }
pub fn norm(s: &str) -> Vec<char> { s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).map(fold).collect() }

/// What to show for a track: the song, who sings it, which version, and the line quoted by the uploader.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Clean { pub name: String, pub by: String, pub note: String, pub verse: String }
static QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"[「『“]([^」』”]{6,60})[」』”]"));
static INNER: LazyLock<Regex> = LazyLock::new(|| pattern(r"[(（\[【]([^)）\]】]{2,40})[)）\]】]"));
static VERSION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)版|cover|翻唱|nightcore|remix|live|現場|acoustic|slowed|sped up|instrumental|伴奏|純音樂|\bver\b|version|feat|主題曲|主题曲|片頭曲|片尾曲|片头曲|插曲|推廣曲|推广曲|\bost\b|remaster"));
static HYPE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)完整版|歌詞版|official|高音質|無損|動態"));
pub fn clean(title: &str, channel: &str, video: bool) -> Clean {
    // Letters buried under stacks of marks are shown without them.
    let mark = |c: char| ('\u{300}'..='\u{36f}').contains(&c); let bare; let title = if title.chars().zip(title.chars().skip(1)).filter(|(a, b)| mark(*a) && mark(*b)).count() > 2 { bare = title.chars().filter(|c| !mark(*c)).collect::<String>(); bare.as_str() } else { title };
    // Some channels append a label after a middle dot.
    let (title, cover) = match title.find("· 翻唱") { Some(i) if video => (&title[..i], true), _ => (title, false) };
    let mut c = shown(title, channel, video); if cover && c.note.is_empty() { c.note = "翻唱".into(); } c
}
fn shown(title: &str, channel: &str, video: bool) -> Clean {
    let note = INNER.captures_iter(title).map(|c| c[1].trim().to_string()).find(|s| VERSION.is_match(s) && !HYPE.is_match(s)).unwrap_or_default();
    if !video {
        let title = &*CREDIT.replace_all(title, "");
        let name = title.find(['(', '（', '[']).filter(|i| *i > 0).map(|i| title[..i].trim()).filter(|s| !s.is_empty()).unwrap_or(title);
        return Clean { name: if note.is_empty() { title.into() } else { name.into() }, by: channel.into(), note, verse: String::new() };
    }
    let p = parse_in(title, channel);
    let verse = QUOTED.captures_iter(title).map(|c| c[1].trim().to_string()).find(|v| similar(v, &p.title) < 0.7 && !title.trim_start().starts_with(['「', '『'])).unwrap_or_default();
    let night = p.artist == "Nightcore";
    Clean { note: if night && note.is_empty() { "Nightcore".into() } else { note }, by: if p.artist.is_empty() || night { channel.into() } else { p.artist }, name: p.title, verse }
}

/// What kind of recording a title says it is. A plain original has none of these.
pub const BACKING: u8 = 1;
pub const COVER: u8 = 2;
pub const ALTERED: u8 = 4;
pub const WORDS: u8 = 8;
pub fn kind(title: &str) -> u8 {
    static R: LazyLock<[Regex; 4]> = LazyLock::new(|| [
        r"(?i)伴奏|karaoke|カラオケ|\binstrumental\b|\boff vocal\b|\bktv\b|音樂盒|音乐盒|八音盒|オルゴール|\bmusic box\b|\bpiano (cover|ver|tutorial|solo)|鋼琴(版|演奏)|钢琴(版|演奏)|純音樂|纯音乐|去人聲|去人声|練唱|练唱|\ba ?cap+ella\b|\bvocals? only\b|\b(piano|guitar) (cover|sheet)|\bsheet music\b|\bfingerstyle\b|楽譜|乐谱|樂譜|演奏してみた|\blullaby\b",
        r"(?i)翻唱|\bcover(ed)?\b|歌ってみた|[女男]生?版",
        r"(?i)\bremix\b|\bsped[ -]?up\b|\bslowed\b|\bnightcore\b|\b8d\b|\blive\b|現場|现场|演唱會|演唱会|ライブ|\bacoustic\b|\bdj\b|DJ ?版|抖音版|加速版|降調|\bmash-?up\b|\bmedley\b|串燒|串烧|\bparody\b|踊ってみた|\bline dance\b|\bshort ver",
        r"(?i)歌詞|歌词|\blyrics?\b|\bpinyin\b",
    ].map(pattern));
    R.iter().enumerate().map(|(i, r)| (r.is_match(title) as u8) << i).sum()
}

/// Whether two titles of one song may stand for the same recording: neither is a backing track, a cover, an edit or in another language while the other is not.
pub fn alike(a: &str, b: &str) -> bool { let k = |t: &str| kind(t) & (BACKING | COVER | ALTERED); k(a) == k(b) && tongues(a) == tongues(b) }

/// The languages a title says the song is sung in, one bit each. What it says about subtitles or printed words does not count.
pub fn tongues(title: &str) -> u8 {
    static R: LazyLock<(Regex, [Regex; 5])> = LazyLock::new(|| (pattern(r"(?i)[中國国華华英日韓韩粵粤漢汉文語语雙双/／&、 ]{0,8}(字幕|歌詞|歌词|翻譯|翻译|對照|对照)|\b(english|japanese|chinese|korean)[ /&+]*(sub\w*|lyrics?|translation)\b|\b(eng|jpn|chn|kor) ?sub\w*"), [
        r"(?i)[中國国華华][文語语](版|完整版|ver)|[(（\[【]\s*[中國国華华][文語语]\s*[)）\]】]|\b(chinese|mandarin) ver",
        r"(?i)日[文語语](版|完整版|ver)|日本語(版|ver)|[(（\[【]\s*(日[文語语]|日本語)\s*[)）\]】]|\bjapanese ver|\bjp ver",
        r"(?i)英[文語语](版|完整版|ver)|[(（\[【]\s*英[文語语]\s*[)）\]】]|\benglish ver",
        r"(?i)[粵粤][語语](版|完整版|ver)|廣東話版|广东话版|[(（\[【]\s*[粵粤][語语]\s*[)）\]】]|\bcantonese ver",
        r"(?i)[韓韩][文語语](版|完整版|ver)|[(（\[【]\s*[韓韩][文語语]\s*[)）\]】]|\bkorean ver",
    ].map(pattern)));
    let t = R.0.replace_all(title, " "); R.1.iter().enumerate().map(|(i, r)| (r.is_match(&t) as u8) << i).sum()
}

/// `clean` for a track, remembered: lists ask for the same names again and again.
pub fn shown_as(t: &crate::model::Track) -> Clean {
    use std::{collections::HashMap, hash::{BuildHasher, RandomState}}; static SEEN: LazyLock<(RandomState, parking_lot::Mutex<HashMap<u64, Clean>>)> = LazyLock::new(Default::default);
    let k = SEEN.0.hash_one((&t.title, &t.artist, t.video)); if let Some(c) = SEEN.1.lock().get(&k) { return c.clone(); }
    let c = clean(&t.title, &t.artist, t.video); let mut m = SEEN.1.lock(); if m.len() > 6000 { m.clear(); } m.insert(k, c.clone()); c
}

/// Dice similarity on character pairs, 0 to 1.
pub fn similar(a: &str, b: &str) -> f32 {
    let (a, b) = (norm(a), norm(b));
    if a.is_empty() || b.is_empty() { return 0.0; }
    if a == b { return 1.0; }
    if a.len() < 2 || b.len() < 2 { return 0.0; }
    let pairs = |v: &[char]| { let mut p: Vec<_> = v.windows(2).map(|w| (w[0], w[1])).collect(); p.sort_unstable(); p };
    let (x, y) = (pairs(&a), pairs(&b));
    let (mut i, mut j, mut hit) = (0, 0, 0);
    while i < x.len() && j < y.len() {
        match x[i].cmp(&y[j]) { std::cmp::Ordering::Equal => { hit += 1; i += 1; j += 1; } std::cmp::Ordering::Less => i += 1, _ => j += 1 }
    }
    2.0 * hit as f32 / (x.len() + y.len()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_singers() { meet(["Ed Sheeran".to_string(), "家家".to_string()]); assert_eq!(parse_in("Perfect - Ed Sheeran", "Bad Boy Edd"), Parsed { artist: "Ed Sheeran".into(), title: "Perfect".into() }); assert_eq!(parse_in("命运 - 家家", "x"), Parsed { artist: "家家".into(), title: "命运".into() }); assert_eq!(parse_in("Ed Sheeran - Perfect", "x").title, "Perfect"); }
    #[test]
    fn upload_titles() {
        for (raw, a, t) in [
            ("ロクデナシ「ただ声一つ」/ Rokudenashi - One Voice【Official Music Video】", "ロクデナシ", "ただ声一つ"),
            ("YOASOBI「群青」Official Music Video", "YOASOBI", "群青"),
            ("WITH YOU (X) [Lyrics]  - HOAPROX, NICK STRAND & MIO ♫", "HOAPROX, NICK STRAND & MIO", "WITH YOU"),
            ("Alan Walker - Faded", "Alan Walker", "Faded"),
            ("Nightcore - Hero (Lyrics)", "Nightcore", "Hero"),
            ("大籽 - 白月光與朱砂痣『白月光在照耀 你才想起她的好』【Lyrics Video】", "大籽", "白月光與朱砂痣"),
            ("薛之謙 Joker Xue《野心（電影《緝魂》推廣曲）》Official Music Video", "薛之謙 Joker Xue", "野心"),
        ] { assert_eq!(parse(raw), Parsed { artist: a.into(), title: t.into() }, "{raw}"); }
    }
    #[test]
    fn who_sings() {
        for (raw, ch, a, t) in [
            ("What I've Done (Official 4k Music Video) - Linkin Park", "Linkin Park", "Linkin Park", "What I've Done"),
            ("（JJ 林俊傑）背對背擁抱 - 胡斌", "胡斌", "胡斌", "背對背擁抱"),
            ("訣愛 (《蒼蘭訣》電視劇燃愛主題曲) - 詹雯婷『一句很長很長的歌詞在這裡』【動態歌詞】", "Dreamer Music", "詹雯婷", "訣愛"),
            ("起風了 (電視劇《加油, 你是最棒的》主題曲)", "吳青峰", "", "起風了"),
            ("陳亦洺 / 喔漏 - 海棠又落微雨時「一句很長很長的歌詞」【動態歌詞】♪", "ORT Music", "陳亦洺 / 喔漏", "海棠又落微雨時"),
            ("任然這首新歌《飛鳥和蟬》火速上榜，越聽越上癮！", "小宝音悦", "任然", "飛鳥和蟬"),
            ("【黃霄雲】全新OST《一路榮光》影視劇《雲秀行》片頭曲", "黃霄雲", "黃霄雲", "一路榮光"),
            ("Mili - world.execute(me);", "Mili", "Mili", "world.execute(me);"),
            ("【Playlist】Rock You Want to Replay | Female Vocals | Work BGM", "Geisha", "", "Rock You Want to Replay"),
            ("言葉の続き - Words to Follow", "Rokudenashi", "", "言葉の続き"),
            ("Cover | RENJUN - 认真的雪 (薛之谦)", "NCT", "RENJUN", "认真的雪"),
            ("[avex官方]羅志祥 戀愛達人 (MV完整版)", "愛貝克思 avex taiwan", "羅志祥", "戀愛達人"),
            ("阿某 - 青衣（新版）「一句很長很長的歌詞在這裡」【動態歌詞】♪", "4Leaf Music", "阿某", "青衣"),
        ] { assert_eq!(parse_in(raw, ch), Parsed { artist: a.into(), title: t.into() }, "{raw}"); }
    }
    #[test]
    fn display() {
        let c = clean("cici_ - 某首歌 (深情版)「這裡是上傳者引用的一句話」【動態歌詞】♪", "4Leaf Music", true);
        assert_eq!((c.name.as_str(), c.by.as_str(), c.note.as_str(), c.verse.as_str()), ("某首歌", "cici_", "深情版", "這裡是上傳者引用的一句話"));
        let c = clean("訣愛 (劇集《蒼蘭訣》片頭曲)", "詹雯婷", false); assert_eq!((c.name.as_str(), c.by.as_str()), ("訣愛", "詹雯婷"));
        assert!(similar("願你", "愿你") > 0.99);
    }
    #[test]
    fn similarity() { assert!(similar("Hello World", "hello world!") > 0.99); assert!(similar("abc", "xyz") < 0.1); }
}
