//! 한/영 고침: text typed with the wrong input mode on a 두벌식 keyboard,
//! turned into what was meant ("eogkr" → "대학", "ㅗ디ㅣㅐ" → "hello").

const CHO: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
const JUNG: [char; 21] = ['ㅏ', 'ㅐ', 'ㅑ', 'ㅒ', 'ㅓ', 'ㅔ', 'ㅕ', 'ㅖ', 'ㅗ', 'ㅘ', 'ㅙ', 'ㅚ', 'ㅛ', 'ㅜ', 'ㅝ', 'ㅞ', 'ㅟ', 'ㅠ', 'ㅡ', 'ㅢ', 'ㅣ'];
const JONG: [char; 28] = ['\0', 'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ', 'ㅀ', 'ㅁ', 'ㅂ', 'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
/// Two letters that make one: vowels, and consonants at a syllable's end.
const PAIRS: [(char, char, char); 18] = [
    ('ㅗ', 'ㅏ', 'ㅘ'),
    ('ㅗ', 'ㅐ', 'ㅙ'),
    ('ㅗ', 'ㅣ', 'ㅚ'),
    ('ㅜ', 'ㅓ', 'ㅝ'),
    ('ㅜ', 'ㅔ', 'ㅞ'),
    ('ㅜ', 'ㅣ', 'ㅟ'),
    ('ㅡ', 'ㅣ', 'ㅢ'),
    ('ㄱ', 'ㅅ', 'ㄳ'),
    ('ㄴ', 'ㅈ', 'ㄵ'),
    ('ㄴ', 'ㅎ', 'ㄶ'),
    ('ㄹ', 'ㄱ', 'ㄺ'),
    ('ㄹ', 'ㅁ', 'ㄻ'),
    ('ㄹ', 'ㅂ', 'ㄼ'),
    ('ㄹ', 'ㅅ', 'ㄽ'),
    ('ㄹ', 'ㅌ', 'ㄾ'),
    ('ㄹ', 'ㅍ', 'ㄿ'),
    ('ㄹ', 'ㅎ', 'ㅀ'),
    ('ㅂ', 'ㅅ', 'ㅄ'),
];

/// The 두벌식 letter on each key; shifted keys that differ are uppercase.
fn jamo_of(k: char) -> Option<char> {
    let shifted = match k {
        'Q' => Some('ㅃ'),
        'W' => Some('ㅉ'),
        'E' => Some('ㄸ'),
        'R' => Some('ㄲ'),
        'T' => Some('ㅆ'),
        'O' => Some('ㅒ'),
        'P' => Some('ㅖ'),
        _ => None,
    };
    if shifted.is_some() {
        return shifted;
    }
    Some(match k.to_ascii_lowercase() {
        'q' => 'ㅂ',
        'w' => 'ㅈ',
        'e' => 'ㄷ',
        'r' => 'ㄱ',
        't' => 'ㅅ',
        'y' => 'ㅛ',
        'u' => 'ㅕ',
        'i' => 'ㅑ',
        'o' => 'ㅐ',
        'p' => 'ㅔ',
        'a' => 'ㅁ',
        's' => 'ㄴ',
        'd' => 'ㅇ',
        'f' => 'ㄹ',
        'g' => 'ㅎ',
        'h' => 'ㅗ',
        'j' => 'ㅓ',
        'k' => 'ㅏ',
        'l' => 'ㅣ',
        'z' => 'ㅋ',
        'x' => 'ㅌ',
        'c' => 'ㅊ',
        'v' => 'ㅍ',
        'b' => 'ㅠ',
        'n' => 'ㅜ',
        'm' => 'ㅡ',
        _ => return None,
    })
}

fn key_of(j: char) -> Option<char> {
    "qwertyuiopasdfghjklzxcvbnmQWERTOP".chars().find(|&k| jamo_of(k) == Some(j) && (k.is_ascii_lowercase() || "QWERTOP".contains(k)))
}

fn is_vowel(j: char) -> bool {
    JUNG.contains(&j)
}

fn pair(a: char, b: char) -> Option<char> {
    PAIRS.iter().find(|p| p.0 == a && p.1 == b).map(|p| p.2)
}

fn split(c: char) -> Option<(char, char)> {
    PAIRS.iter().find(|p| p.2 == c).map(|p| (p.0, p.1))
}

#[derive(Default)]
struct Syl {
    cho: Option<char>,
    jung: Option<char>,
    jong: Option<char>,
}

impl Syl {
    fn flush(&mut self, out: &mut String) {
        let s = std::mem::take(self);
        match (s.cho, s.jung) {
            (Some(c), Some(v)) => {
                let ci = CHO.iter().position(|x| *x == c).unwrap_or(0) as u32;
                let vi = JUNG.iter().position(|x| *x == v).unwrap_or(0) as u32;
                let ji = s.jong.and_then(|j| JONG.iter().position(|x| *x == j)).unwrap_or(0) as u32;
                out.push(char::from_u32(0xAC00 + (ci * 21 + vi) * 28 + ji).unwrap_or(' '));
            }
            (Some(c), None) => out.push(c),
            (None, Some(v)) => out.push(v),
            (None, None) => {}
        }
    }
}

/// Keys typed in English mode, as the Hangul they would have made.
pub fn keys_to_hangul(s: &str) -> String {
    let mut out = String::new();
    let mut syl = Syl::default();
    for k in s.chars() {
        let Some(j) = jamo_of(k) else {
            syl.flush(&mut out);
            out.push(k);
            continue;
        };
        if is_vowel(j) {
            match (syl.cho, syl.jung, syl.jong) {
                (Some(_), None, _) => syl.jung = Some(j),
                (_, Some(v), None) if pair(v, j).is_some() => syl.jung = pair(v, j),
                (Some(_), Some(_), Some(f)) => {
                    // The last consonant starts the next syllable.
                    let (keep, moved) = match split(f) {
                        Some((a, b)) => (Some(a), b),
                        None => (None, f),
                    };
                    syl.jong = keep;
                    syl.flush(&mut out);
                    syl.cho = Some(moved);
                    syl.jung = Some(j);
                }
                _ => {
                    syl.flush(&mut out);
                    syl.jung = Some(j);
                }
            }
        } else {
            match (syl.cho, syl.jung, syl.jong) {
                (Some(_), Some(_), None) if JONG.contains(&j) => syl.jong = Some(j),
                (Some(_), Some(_), Some(f)) if pair(f, j).is_some() => syl.jong = pair(f, j),
                _ => {
                    syl.flush(&mut out);
                    syl.cho = Some(j);
                }
            }
        }
    }
    syl.flush(&mut out);
    out
}

/// Hangul typed in Korean mode, as the keys pressed (what was meant in English).
pub fn hangul_to_keys(s: &str) -> String {
    let mut out = String::new();
    let push = |j: char, out: &mut String| match split(j) {
        Some((a, b)) => {
            out.extend(key_of(a));
            out.extend(key_of(b));
        }
        None => out.extend(key_of(j)),
    };
    for c in s.chars() {
        let n = c as u32;
        if (0xAC00..=0xD7A3).contains(&n) {
            let i = n - 0xAC00;
            push(CHO[(i / 588) as usize], &mut out);
            push(JUNG[(i % 588 / 28) as usize], &mut out);
            if i % 28 != 0 {
                push(JONG[(i % 28) as usize], &mut out);
            }
        } else if key_of(c).is_some() || split(c).is_some() {
            push(c, &mut out);
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether `s` is all whole syllables (typed keys that made real Hangul).
pub fn whole_syllables(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| ('가'..='힣').contains(&c))
}

/// Hangul, or Hangul letters on their own.
pub fn is_hangul(c: char) -> bool {
    ('가'..='힣').contains(&c) || ('ㄱ'..='ㅣ').contains(&c)
}

/// Fixes text typed in the wrong mode: Hangul becomes the English keys,
/// English letters the Hangul they make.
pub fn fix(s: &str) -> String {
    if s.chars().any(is_hangul) { hangul_to_keys(s) } else { keys_to_hangul(s) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways() {
        assert_eq!(keys_to_hangul("eogkr"), "대학");
        assert_eq!(keys_to_hangul("dkssudgktpdy"), "안녕하세요");
        assert_eq!(keys_to_hangul("ehfrhk"), "돌과");
        assert_eq!(keys_to_hangul("dlfr"), "읽");
        assert_eq!(keys_to_hangul("dlfrdj"), "읽어");
        assert_eq!(keys_to_hangul("Rnf"), "꿀");
        assert_eq!(keys_to_hangul("rr"), "ㄱㄱ");
        assert_eq!(hangul_to_keys("ㅗ디ㅣㅐ"), "hello");
        assert_eq!(hangul_to_keys("대학"), "eogkr");
        assert_eq!(hangul_to_keys("읽어"), "dlfrdj");
        assert_eq!(hangul_to_keys("꽃"), "Rhc");
        assert_eq!(hangul_to_keys("과"), "rhk");
        assert_eq!(keys_to_hangul("Rhc"), "꽃");
        assert!(whole_syllables("대학") && !whole_syllables("ㄱㄱ"));
    }
}
