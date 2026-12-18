//! 한자 변환: Han characters and words for Hangul, and back, with meanings.
//! The tables come from Unicode's Unihan and libhangul's dictionary; see
//! scripts/make_hanja.py and THIRD_PARTY_NOTICES.md.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

const LETTERS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/hanja.txt"));
const WORDS: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/hanja_words.txt.gz"));
const ENGLISH: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/en_ko.txt.gz"));

struct Letters {
    hanja: HashMap<char, Vec<char>>,
    hangul: HashMap<char, Vec<char>>,
    meaning: HashMap<char, &'static str>,
}

fn letters() -> &'static Letters {
    static T: OnceLock<Letters> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Letters { hanja: HashMap::new(), hangul: HashMap::new(), meaning: HashMap::new() };
        for line in LETTERS.lines().filter(|l| !l.starts_with('#')) {
            let mut f = line.split('\t');
            let (Some(r), Some(c)) = (f.next().and_then(|s| s.chars().next()), f.next().and_then(|s| s.chars().next())) else { continue };
            t.hanja.entry(r).or_default().push(c);
            let back = t.hangul.entry(c).or_default();
            if !back.contains(&r) {
                back.push(r);
            }
            if let Some(m) = f.next().filter(|m| !m.is_empty()) {
                t.meaning.entry(c).or_insert(m);
            }
        }
        t
    })
}

struct Words {
    hanja: HashMap<&'static str, Vec<&'static str>>,
    hangul: HashMap<&'static str, &'static str>,
}

fn words() -> &'static Words {
    static T: OnceLock<Words> = OnceLock::new();
    T.get_or_init(|| {
        let mut text = String::new();
        let _ = flate2::read::GzDecoder::new(WORDS).read_to_string(&mut text);
        let text: &'static str = Box::leak(text.into_boxed_str());
        let mut t = Words { hanja: HashMap::new(), hangul: HashMap::new() };
        for line in text.lines() {
            let Some((w, all)) = line.split_once('\t') else { continue };
            // The spellings run together, each as long as the word.
            let n = w.chars().count();
            let idx: Vec<usize> = all.char_indices().map(|(i, _)| i).chain([all.len()]).collect();
            let v: Vec<&'static str> = (0..idx.len() / n).map(|k| &all[idx[k * n]..idx[(k + 1) * n]]).collect();
            for h in &v {
                t.hangul.entry(h).or_insert(w);
            }
            t.hanja.insert(w, v);
        }
        t
    })
}

fn english() -> &'static HashMap<&'static str, Vec<&'static str>> {
    static T: OnceLock<HashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    T.get_or_init(|| {
        let mut text = String::new();
        let _ = flate2::read::GzDecoder::new(ENGLISH).read_to_string(&mut text);
        let text: &'static str = Box::leak(text.into_boxed_str());
        text.lines().filter_map(|l| l.split_once('\t')).map(|(en, ko)| (en, ko.split('\t').collect())).collect()
    })
}

/// Korean words for an English word or phrase, best first (from kengdic).
pub fn english_candidates(w: &str) -> Vec<&'static str> {
    let w = w.trim().to_lowercase();
    let t = english();
    if let Some(v) = t.get(w.as_str()) {
        return v.clone();
    }
    // Plurals and the like: books → book, studies → study.
    for (cut, add) in [("ies", "y"), ("es", ""), ("s", ""), ("ed", ""), ("ing", "")] {
        if let Some(stem) = w.strip_suffix(cut)
            && let Some(v) = t.get(format!("{stem}{add}").as_str())
        {
            return v.clone();
        }
    }
    Vec::new()
}

/// Starts reading the tables, so the first 한자 key press is quick.
pub fn warm_up() {
    std::thread::spawn(|| {
        letters();
        words();
        english();
    });
}

/// What `c` can turn into: Han characters for a Hangul syllable (commonest
/// first), or the Hangul reading(s) of a Han character.
pub fn candidates(c: char) -> &'static [char] {
    let t = letters();
    t.hanja.get(&c).or_else(|| t.hangul.get(&c)).map(Vec::as_slice).unwrap_or(&[])
}

/// What a word of two letters or more can turn into: its Han spellings, or
/// for a Han word its Hangul.
pub fn word_candidates(w: &str) -> Vec<&'static str> {
    let t = words();
    if let Some(v) = t.hanja.get(w) {
        return v.clone();
    }
    t.hangul.get(w).map(|h| vec![*h]).unwrap_or_default()
}

/// What a Han character means, as 훈음 ("배울 학").
pub fn meaning(c: char) -> Option<&'static str> {
    letters().meaning.get(&c).copied()
}

/// What a candidate (a letter or a word) means: its letters' 훈음 in turn.
pub fn gloss(s: &str) -> String {
    let parts: Vec<&str> = s.chars().filter_map(meaning).map(|m| m.split(',').next().unwrap_or(m).trim()).collect();
    parts.join(" · ")
}

/// Whether `c` reads some way (is a Han character the table knows).
pub fn reading(c: char) -> Option<char> {
    letters().hangul.get(&c).and_then(|v| v.first().copied())
}

#[cfg(test)]
mod tests {
    #[test]
    fn both_ways() {
        let h = super::candidates('학');
        assert_eq!(h[0], '學');
        assert_eq!(super::candidates('學'), &['학']);
        assert!(super::candidates('a').is_empty());
        assert_eq!(super::meaning('學'), Some("배울 학"));
    }

    #[test]
    fn english_words() {
        assert_eq!(super::english_candidates("school")[0], "학교");
        assert_eq!(super::english_candidates("Universities")[0], "대학");
        assert!(super::english_candidates("eogkr").is_empty());
    }

    #[test]
    fn words_both_ways() {
        let w = super::word_candidates("대학");
        assert_eq!(w[0], "大學");
        assert_eq!(super::word_candidates("大學"), vec!["대학"]);
        assert!(super::word_candidates("학교").contains(&"學校"));
        assert_eq!(super::gloss("大學"), "클 대 · 배울 학");
    }
}
