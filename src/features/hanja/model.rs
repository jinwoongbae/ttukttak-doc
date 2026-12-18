//! 한자 변환 on the document: what to change, and to what.

use crate::entities::document::model::ParaPath;
use crate::entities::editor::{Editor, Pos};
use crate::shared::lib::keymap;

use super::lib as dict;

/// One step of 한자 변환: `len` letters at `at` and what they can become;
/// the stretch being changed ends at `end`.
#[derive(Clone, Debug)]
pub struct HanjaJob {
    pub at: Pos,
    pub len: usize,
    pub list: Vec<String>,
    pub end: usize,
    /// A whole word (else one letter).
    pub word: bool,
    /// English (or keys typed in the wrong mode) into Korean.
    pub english: bool,
}

/// Where 한자 변환 works, and the first thing to change there:
/// - selected letters (in one paragraph): the whole of them as a word, if
///   the dictionary has it, or else letter by letter;
/// - nothing selected: the longest word just before the caret, or else
///   the letter before it.
pub fn target(ed: &mut Editor) -> Option<HanjaJob> {
    if let Some(job) = english_job(ed) {
        return Some(job);
    }
    if let Some((a, b)) = ed.selection() {
        if a.path != b.path {
            return None;
        }
        let text: Vec<char> = ed.doc.para(&a.path)?.plain_text().chars().collect();
        let word: String = text.get(a.off..b.off)?.iter().collect();
        if b.off - a.off >= 2 {
            let list = dict::word_candidates(&word);
            if !list.is_empty() {
                return Some(HanjaJob { at: a.clone(), len: b.off - a.off, list: list.into_iter().map(String::from).collect(), end: b.off, word: true, english: false });
            }
        }
        return next(ed, &a.path, a.off, b.off);
    }
    let path = ed.caret.path.clone();
    let off = ed.caret.off;
    let text: Vec<char> = ed.doc.para(&path)?.plain_text().chars().collect();
    for n in (2..=off.min(6)).rev() {
        let word: String = text[off - n..off].iter().collect();
        let list = dict::word_candidates(&word);
        if !list.is_empty() {
            return Some(HanjaJob { at: Pos { path, off: off - n }, len: n, list: list.into_iter().map(String::from).collect(), end: off, word: true, english: false });
        }
    }
    next(ed, &path, off.checked_sub(1)?, off)
}

/// The first letter in `from..to` of the paragraph that has 한자 (or a reading).
pub fn next(ed: &Editor, path: &ParaPath, from: usize, to: usize) -> Option<HanjaJob> {
    let text = ed.doc.para(path)?.plain_text();
    text.chars().enumerate().skip(from).take(to.saturating_sub(from)).find_map(|(i, c)| {
        let list = dict::candidates(c);
        (!list.is_empty()).then(|| HanjaJob { at: Pos { path: path.clone(), off: i }, len: 1, list: list.iter().map(|c| c.to_string()).collect(), end: to, word: false, english: false })
    })
}

/// English before the caret (or selected), as a 한자 변환 step: the Korean
/// it was meant to be if typed in the wrong mode, and Korean words for it.
fn english_job(ed: &mut Editor) -> Option<HanjaJob> {
    let (at, text) = ed.run_before_caret(true)?;
    if !text.chars().all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '\'' || c == '-') || !text.chars().any(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut list: Vec<String> = dict::english_candidates(&text).into_iter().map(String::from).collect();
    let typed = keymap::keys_to_hangul(&text);
    if keymap::whole_syllables(&typed.replace(' ', "")) && !list.contains(&typed) {
        // Keys that make real Hangul and no English word: most likely the wrong mode.
        if list.is_empty() { list.insert(0, typed) } else { list.push(typed) }
    }
    let len = text.chars().count();
    (!list.is_empty()).then(|| HanjaJob { end: at.off + len, at, len, list, word: true, english: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::document::model::Document;

    fn ed(text: &str) -> Editor {
        let mut e = Editor::new(Document::blank());
        e.insert(text);
        e
    }

    fn text(e: &Editor) -> String {
        e.doc.plain_text()
    }

    #[test]
    fn hanja_turns_the_letter_before_the_caret() {
        let mut e = ed("우리 학");
        let j = target(&mut e).unwrap();
        assert_eq!((j.at.off, j.len, j.word), (3, 1, false));
        assert_eq!(j.list[0], "學");
        e.replace_text(&j.at, 1, "學");
        assert_eq!(text(&e), "우리 學\n");
        let j = target(&mut e).unwrap();
        assert_eq!(j.list, vec!["학"]);
        e.replace_text(&j.at, 1, &j.list[0]);
        assert_eq!(text(&e), "우리 학\n");
    }

    #[test]
    fn hanja_takes_the_word_before_the_caret() {
        let mut e = ed("우리 대학");
        let j = target(&mut e).unwrap();
        assert_eq!((j.at.off, j.len, j.word), (3, 2, true));
        assert_eq!(j.list[0], "大學");
        e.replace_text(&j.at, j.len, "大學");
        assert_eq!(text(&e), "우리 大學\n");
        assert_eq!(e.caret.off, 5);
        // And back.
        let j = target(&mut e).unwrap();
        assert_eq!(j.list, vec!["대학"]);
    }

    #[test]
    fn english_and_wrong_mode_before_the_caret() {
        // An English word: Korean words for it.
        let mut e = ed("우리 school");
        let j = target(&mut e).unwrap();
        assert!(j.english);
        assert_eq!((j.at.off, j.len, j.list[0].as_str()), (3, 6, "학교"));
        // Keys typed in English mode: the Hangul they make.
        let mut e = ed("우리 eogkr");
        let j = target(&mut e).unwrap();
        assert_eq!(j.list, vec!["대학"]);
        // 한/영 고침, both ways.
        assert!(crate::features::han_eng_fix::model::fix_input_mode(&mut e));
        assert_eq!(text(&e), "우리 대학\n");
        let mut e = ed("ㅗ디ㅣㅐ");
        assert!(crate::features::han_eng_fix::model::fix_input_mode(&mut e));
        assert_eq!(text(&e), "hello\n");
    }

    #[test]
    fn hanja_goes_through_the_selected_letters() {
        let mut e = ed("우리 대학");
        let p = e.caret.path.clone();
        e.set_caret(Pos { path: p.clone(), off: 2 }, false);
        e.set_caret(Pos { path: p.clone(), off: 5 }, true);
        // " 대학" is no word: letter by letter, passing over the space.
        let j = target(&mut e).unwrap();
        assert_eq!((j.at.off, j.end, j.word), (3, 5, false));
        e.replace_text(&j.at, 1, "大");
        let j = next(&e, &p, j.at.off + 1, j.end).unwrap();
        assert_eq!(j.at.off, 4);
        e.replace_text(&j.at, 1, "學");
        assert_eq!(text(&e), "우리 大學\n");
        assert!(next(&e, &p, 5, 5).is_none());
        // Selecting just the word offers it whole.
        e.set_caret(Pos { path: p.clone(), off: 3 }, false);
        e.set_caret(Pos { path: p.clone(), off: 5 }, true);
        assert!(target(&mut e).unwrap().word);
    }
}
