//! 한자 변환: the Han characters read as a Hangul syllable, and back.
//! The table (src/hanja.txt) comes from the Unicode Character Database's
//! kHangul readings; see scripts/make_hanja.py.

use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("hanja.txt");

struct Tables {
    hanja: HashMap<char, Vec<char>>,
    hangul: HashMap<char, Vec<char>>,
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let (mut hanja, mut hangul) = (HashMap::new(), HashMap::<char, Vec<char>>::new());
        for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
            let Some((r, chars)) = line.split_once('\t') else { continue };
            let Some(r) = r.chars().next() else { continue };
            let v: Vec<char> = chars.chars().collect();
            for &c in &v {
                let e = hangul.entry(c).or_default();
                if !e.contains(&r) {
                    e.push(r);
                }
            }
            hanja.insert(r, v);
        }
        Tables { hanja, hangul }
    })
}

/// What `c` can turn into: Han characters for a Hangul syllable (commonest
/// first), or the Hangul reading(s) of a Han character.
pub fn candidates(c: char) -> &'static [char] {
    let t = tables();
    t.hanja.get(&c).or_else(|| t.hangul.get(&c)).map(Vec::as_slice).unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    #[test]
    fn both_ways() {
        let h = super::candidates('학');
        assert!(h.contains(&'學'));
        assert_eq!(super::candidates('學'), &['학']);
        assert!(super::candidates('a').is_empty());
    }
}
