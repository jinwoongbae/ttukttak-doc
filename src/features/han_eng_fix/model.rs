//! 한/영 고침 on the document.

use crate::entities::editor::Editor;
use crate::shared::lib::keymap;

/// 한/영 고침: the selection, or the word before the caret, typed in the
/// wrong input mode, becomes what was meant. Whether anything changed.
pub fn fix_input_mode(ed: &mut Editor) -> bool {
    let Some((at, text)) = ed.run_before_caret(false) else { return false };
    let fixed = keymap::fix(&text);
    if fixed == text {
        return false;
    }
    ed.replace_text(&at, text.chars().count(), &fixed);
    true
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

    #[test]
    fn wrong_mode_is_fixed_both_ways() {
        let mut e = ed("우리 eogkr");
        assert!(fix_input_mode(&mut e));
        assert_eq!(e.doc.plain_text(), "우리 대학\n");
        let mut e = ed("ㅗ디ㅣㅐ");
        assert!(fix_input_mode(&mut e));
        assert_eq!(e.doc.plain_text(), "hello\n");
        let mut e = ed("우리 ");
        assert!(!fix_input_mode(&mut e));
    }
}
