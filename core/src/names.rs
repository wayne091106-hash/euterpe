//! Finding names by how they sound: zhuyin, pinyin and romaji, whole or half typed.
use crate::titles::norm;
use pinyin::ToPinyinMulti;

const HEAD: [(&str, char); 21] = [("zh", 'ㄓ'), ("ch", 'ㄔ'), ("sh", 'ㄕ'), ("b", 'ㄅ'), ("p", 'ㄆ'), ("m", 'ㄇ'), ("f", 'ㄈ'), ("d", 'ㄉ'), ("t", 'ㄊ'), ("n", 'ㄋ'), ("l", 'ㄌ'), ("g", 'ㄍ'), ("k", 'ㄎ'), ("h", 'ㄏ'), ("j", 'ㄐ'), ("q", 'ㄑ'), ("x", 'ㄒ'), ("r", 'ㄖ'), ("z", 'ㄗ'), ("c", 'ㄘ'), ("s", 'ㄙ')];
const TAIL: [(&str, &str); 38] = [("a", "ㄚ"), ("o", "ㄛ"), ("e", "ㄜ"), ("ê", "ㄝ"), ("ai", "ㄞ"), ("ei", "ㄟ"), ("ao", "ㄠ"), ("ou", "ㄡ"), ("an", "ㄢ"), ("en", "ㄣ"), ("ang", "ㄤ"), ("eng", "ㄥ"), ("er", "ㄦ"), ("i", "ㄧ"), ("ia", "ㄧㄚ"), ("io", "ㄧㄛ"), ("ie", "ㄧㄝ"), ("iao", "ㄧㄠ"), ("iu", "ㄧㄡ"), ("ian", "ㄧㄢ"), ("in", "ㄧㄣ"), ("iang", "ㄧㄤ"), ("ing", "ㄧㄥ"), ("u", "ㄨ"), ("ua", "ㄨㄚ"), ("uo", "ㄨㄛ"), ("uai", "ㄨㄞ"), ("ui", "ㄨㄟ"), ("uan", "ㄨㄢ"), ("un", "ㄨㄣ"), ("uang", "ㄨㄤ"), ("ong", "ㄨㄥ"), ("ü", "ㄩ"), ("üe", "ㄩㄝ"), ("üan", "ㄩㄢ"), ("ün", "ㄩㄣ"), ("iong", "ㄩㄥ"), ("ueng", "ㄨㄥ")];
/// Zhuyin for one toneless pinyin syllable.
pub fn zhuyin(py: &str) -> String {
    let py = py.replace('v', "ü"); let tail = |t: &str| TAIL.iter().find(|x| x.0 == t).map(|x| x.1).unwrap_or("");
    if let Some(r) = py.strip_prefix('y') { return tail(&match r { "i" | "in" | "ing" => r.to_string(), "u" | "ue" | "uan" | "un" => r.replacen('u', "ü", 1), "ou" => "iu".into(), "ong" => "iong".into(), r => format!("i{r}") }).into(); }
    if let Some(r) = py.strip_prefix('w') { return tail(&match r { "u" => "u".into(), "ei" => "ui".into(), "en" => "un".into(), "eng" => "ueng".into(), r => format!("u{r}") }).into(); }
    let Some((h, z)) = HEAD.iter().find(|x| py.starts_with(x.0)) else { return tail(&py).into() }; let r = &py[h.len()..];
    let r = if matches!(*h, "zh" | "ch" | "sh" | "r" | "z" | "c" | "s") && r == "i" { String::new() } else if matches!(*h, "j" | "q" | "x") && r.starts_with('u') { r.replacen('u', "ü", 1) } else { r.to_string() };
    format!("{z}{}", tail(&r))
}
const KANA: [(&str, &str); 82] = [("あ", "a"), ("い", "i"), ("う", "u"), ("え", "e"), ("お", "o"), ("か", "ka"), ("き", "ki"), ("く", "ku"), ("け", "ke"), ("こ", "ko"), ("さ", "sa"), ("し", "shi"), ("す", "su"), ("せ", "se"), ("そ", "so"), ("た", "ta"), ("ち", "chi"), ("つ", "tsu"), ("て", "te"), ("と", "to"), ("な", "na"), ("に", "ni"), ("ぬ", "nu"), ("ね", "ne"), ("の", "no"), ("は", "ha"), ("ひ", "hi"), ("ふ", "fu"), ("へ", "he"), ("ほ", "ho"), ("ま", "ma"), ("み", "mi"), ("む", "mu"), ("め", "me"), ("も", "mo"), ("や", "ya"), ("ゆ", "yu"), ("よ", "yo"), ("ら", "ra"), ("り", "ri"), ("る", "ru"), ("れ", "re"), ("ろ", "ro"), ("わ", "wa"), ("を", "o"), ("ん", "n"), ("が", "ga"), ("ぎ", "gi"), ("ぐ", "gu"), ("げ", "ge"), ("ご", "go"), ("ざ", "za"), ("じ", "ji"), ("ず", "zu"), ("ぜ", "ze"), ("ぞ", "zo"), ("だ", "da"), ("ぢ", "ji"), ("づ", "zu"), ("で", "de"), ("ど", "do"), ("ば", "ba"), ("び", "bi"), ("ぶ", "bu"), ("べ", "be"), ("ぼ", "bo"), ("ぱ", "pa"), ("ぴ", "pi"), ("ぷ", "pu"), ("ぺ", "pe"), ("ぽ", "po"), ("ゔ", "vu"), ("ぁ", "a"), ("ぃ", "i"), ("ぅ", "u"), ("ぇ", "e"), ("ぉ", "o"), ("ゃ", "ya"), ("ゅ", "yu"), ("ょ", "yo"), ("っ", ""), ("ー", "")];
fn hira(c: char) -> char { if ('ァ'..='ヶ').contains(&c) { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c } }

/// One sound of a name and every way of writing it.
#[derive(Clone, Debug)]
struct Sound(Vec<Vec<char>>);
#[derive(Clone, Debug, Default)]
pub struct Key(Vec<Sound>);
fn plain(c: char) -> Vec<String> { let mut v = vec![]; if let Some(m) = c.to_pinyin_multi() { for p in m { let s = p.plain().to_string(); if !v.contains(&s) { v.push(s); } } } v }
pub fn key(s: &str) -> Key {
    let l = norm(s); let mut out: Vec<Sound> = vec![]; let kana = |c: char| { let h = hira(c).to_string(); KANA.iter().find(|x| x.0 == h).map(|x| x.1) };
    for (i, &c) in l.iter().enumerate() {
        let mut a = vec![vec![c]];
        if let Some(r) = kana(c) {
            if hira(c) != c { a.push(vec![hira(c)]); }
            // Small ya, yu, yo join the sound before them.
            if matches!(hira(c), 'ゃ' | 'ゅ' | 'ょ') && i > 0 { if let Some(p) = kana(l[i - 1]).and_then(|p| p.strip_suffix('i')) { if let Some(Sound(b)) = out.last_mut() { let v = r.trim_start_matches('y'); let mid = if matches!(p, "sh" | "ch" | "j") { "" } else { "y" }; b.push(format!("{p}{mid}{v}").chars().collect()); b.push(vec![l[i - 1], c]); } a.push(vec![]); out.push(Sound(a)); continue; } }
            a.push(r.chars().collect());
        }
        for p in plain(c) { a.push(zhuyin(&p).chars().collect()); a.push(p.replace('ü', "v").chars().collect()); }
        out.push(Sound(a));
    }
    Key(out)
}
fn eat(q: &[char], k: &[Sound], cost: u32) -> Option<u32> {
    if q.is_empty() { return Some(cost); } let (s, rest) = k.split_first()?; let mut best: Option<u32> = None;
    for (n, a) in s.0.iter().enumerate() {
        let same = a.iter().zip(q).take_while(|(x, y)| x == y).count(); let c = cost + (n > 0) as u32;
        let r = if same == q.len() { Some(c + (same < a.len()) as u32) } else if same == a.len() { eat(&q[same..], rest, c) } else if same > 0 && n > 0 { eat(&q[1..], rest, c + 2) } else { None };
        if let Some(r) = r { best = Some(best.map_or(r, |b| b.min(r))); }
    }
    best
}
impl Key {
    /// How far a query is from this name; lower is better, none when it does not match.
    pub fn find(&self, q: &[char]) -> Option<u32> { if q.is_empty() { return None; } (0..self.0.len()).filter_map(|i| eat(q, &self.0[i..], 0).map(|c| c * 3 + if i > 0 { 4 + i.min(12) as u32 } else { 0 })).min() }
}
/// Bring what was typed into the form names are compared in. Tone marks are dropped.
pub fn typed(q: &str) -> Vec<char> { norm(&q.chars().filter(|c| !matches!(c, 'ˊ' | 'ˇ' | 'ˋ' | '˙')).collect::<String>()) }

/// Whether a Latin word is the same name as one in kana, going by the consonants: Sparkle and スパークル.
pub fn alike(kana: &str, latin: &str) -> bool {
    let bare = |s: &str| { let mut o: Vec<char> = vec![]; for c in s.to_lowercase().replace("ph", "f").replace("ck", "k").replace("ch", "t").replace("sh", "s").replace("ts", "t").replace("th", "s").chars() { let c = match c { 'l' => 'r', 'v' => 'b', 'c' | 'q' | 'g' => 'k', 'z' | 'x' | 'j' => 's', 'd' => 't', 'f' => 'h', 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'w' | 'n' => continue, c if c.is_ascii_alphabetic() => c, _ => continue }; if o.last() != Some(&c) { o.push(c); } } o };
    let read: String = kana.chars().filter_map(|c| { let h = hira(c).to_string(); KANA.iter().find(|x| x.0 == h).map(|x| x.1) }).collect(); let (a, b) = (bare(&read), bare(latin)); let whole = kana.chars().filter(|c| c.is_alphanumeric()).all(|c| ('\u{3040}'..='\u{30ff}').contains(&c));
    // Kanji are not read here, so with them the kana only have to appear in order.
    if a.len() < 2 || b.len() < 2 { return false; } let mut it = b.iter(); let within = a.iter().all(|x| it.any(|y| x == y)); let mut jt = a.iter(); let back = b.iter().all(|x| jt.any(|y| x == y)); if whole { (within || back) && a.len().abs_diff(b.len()) <= 1 } else { within && a.len() >= 3 && b.len() <= a.len() + 3 }
}

/// The sounds a name can begin and end with, for the game where each name starts on the last sound.
pub fn ends(name: &str) -> Option<(Vec<String>, Vec<String>)> {
    // The tables list readings nobody uses any more. Only these characters are really said in two ways.
    const TWO: &str = "樂乐行長长重了著着還还都得地的和會会曾調调傳传彈弹朝降角覺觉說说差藏單单血落露薄色參参那誰谁什綠绿嬤嬷";
    let l = norm(name); let of = |c: char| { let mut p = plain(c); if !TWO.contains(c) { p.truncate(1); } if !p.is_empty() { p } else { let h = hira(c).to_string(); KANA.iter().find(|x| x.0 == h && !x.1.is_empty()).map(|x| vec![x.1.to_string()]).unwrap_or_else(|| vec![c.to_string()]) } };
    Some((of(*l.first()?), of(*l.iter().rev().find(|c| **c != 'ー')?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn syllables() { for (p, z) in [("zhong", "ㄓㄨㄥ"), ("yu", "ㄩ"), ("xue", "ㄒㄩㄝ"), ("wo", "ㄨㄛ"), ("shi", "ㄕ"), ("you", "ㄧㄡ"), ("liu", "ㄌㄧㄡ"), ("lü", "ㄌㄩ"), ("wen", "ㄨㄣ"), ("er", "ㄦ"), ("ying", "ㄧㄥ"), ("yong", "ㄩㄥ"), ("jun", "ㄐㄩㄣ"), ("ai", "ㄞ"), ("ye", "ㄧㄝ"), ("wai", "ㄨㄞ")] { assert_eq!(zhuyin(p), z, "{p}"); } }
    #[test]
    fn ends_as_spoken() { for (n, a, b) in [("叹云兮", "tan", "xi"), ("半個朋友", "ban", "you"), ("替我忘了吧", "ti", "ba"), ("涼城", "liang", "cheng")] { let e = ends(n).unwrap(); assert_eq!(e, (vec![a.to_string()], vec![b.to_string()]), "{n}"); } assert!(ends("快樂").unwrap().1.len() == 2); }
    #[test]
    fn half_typed() {
        let hit = |n: &str, q: &str| key(n).find(&typed(q));
        for q in ["ㄩ", "ㄩㄞ", "ㄩˇㄞˋ", "yuai", "ya", "雨", "愛", "爱", "yu"] { assert!(hit("雨愛", q).is_some(), "{q}"); }
        for (n, q) in [("ただ声一つ", "tada"), ("ありがとう", "arigatou"), ("シャルル", "sharuru"), ("Broken Strings", "strings"), ("追光者", "ㄓㄍㄓ"), ("追光者", "zgz"), ("音樂", "yinyue"), ("音樂", "yinle")] { assert!(hit(n, q).is_some(), "{n} {q}"); }
        assert!(hit("雨愛", "zhong").is_none()); assert!(hit("Faded", "yu").is_none()); assert!(hit("雨愛", "雨") < hit("下雨天", "雨"));
    }
    #[test]
    fn two_scripts() {
        for (k, l) in [("スパークル", "Sparkle"), ("すずめ", "Suzume"), ("プロポーズ", "Propose"), ("好きだから。", "Sukidakara")] { assert!(alike(k, l), "{k} {l}"); }
        for (k, l) in [("うっせぇわ", "Ado"), ("アイドル", "YOASOBI"), ("紅蓮華", "LiSA"), ("マリーゴールド", "Aimyon"), ("ドライフラワー", "Yuuri"), ("プリテンダー", "Official HIGE DANdism")] { assert!(!alike(k, l), "{k} {l}"); }
    }
    #[test]
    fn links() { let (_, a) = ends("海底").unwrap(); let (b, _) = ends("敵人").unwrap(); assert!(a.iter().any(|x| b.contains(x))); }
}
