//! Plain-text helpers for features: the run before the caret, putting
//! text in place of other text, counting letters.

use super::*;

impl Editor {
    /// The letters 한/영 고침 and English lookups work on: the selection (in
    /// one paragraph), or the run before the caret of English letters, or of
    /// Hangul, whichever comes right before it.
    pub fn run_before_caret(&mut self, english_only: bool) -> Option<(Pos, String)> {
        if let Some((a, b)) = self.selection() {
            if a.path != b.path {
                return None;
            }
            let text: String = self.doc.para(&a.path)?.plain_text().chars().skip(a.off).take(b.off - a.off).collect();
            return Some((a, text));
        }
        let chars: Vec<char> = self.doc.para(&self.caret.path)?.plain_text().chars().collect();
        let off = self.caret.off.min(chars.len());
        let last = *chars.get(off.checked_sub(1)?)?;
        let same: fn(char) -> bool = if last.is_ascii_alphabetic() || last == '\'' {
            |c| c.is_ascii_alphabetic() || c == '\''
        } else if !english_only && crate::shared::lib::keymap::is_hangul(last) {
            crate::shared::lib::keymap::is_hangul
        } else {
            return None;
        };
        let start = (0..off).rev().take_while(|&i| same(chars[i])).last()?;
        Some((Pos { path: self.caret.path.clone(), off: start }, chars[start..off].iter().collect()))
    }

    /// Puts `s` in place of the `len` letters at `at`, keeping their look;
    /// the caret goes after it.
    pub fn replace_text(&mut self, at: &Pos, len: usize, s: &str) {
        self.begin(false);
        let Some(p) = self.doc.para_mut(&at.path) else { return };
        let cs = p.style_at(at.off + 1).unwrap_or(0);
        p.delete(at.off, at.off + len);
        p.insert_text(at.off, s, cs);
        self.anchor = None;
        self.caret = Pos { path: at.path.clone(), off: at.off + s.chars().count() };
        self.changed();
    }
}

/// Letters in `text`: with spaces, and without spaces and line ends.
pub fn count_letters(text: &str) -> (usize, usize) {
    let all = text.chars().filter(|&c| c != '\n' && c != '\u{FFFC}').count();
    let no_space = text.chars().filter(|c| !c.is_whitespace() && *c != '\u{FFFC}').count();
    (all, no_space)
}
