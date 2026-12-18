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
