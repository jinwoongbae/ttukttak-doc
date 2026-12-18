//! 모양 복사: pick up the look of the letters here, then put it on the
//! next letters selected.

use crate::entities::document::model::CharStyle;
use crate::entities::editor::Editor;

#[derive(Default)]
pub struct FormatPainter {
    style: Option<CharStyle>,
}

impl FormatPainter {
    /// A look is picked up, waiting for a selection.
    pub fn is_on(&self) -> bool {
        self.style.is_some()
    }

    /// The button: picks up the look here, or (when on) stops.
    pub fn toggle(&mut self, ed: &Editor) {
        self.style = if self.is_on() { None } else { Some(ed.doc.char_styles[ed.style_shown()].clone()) };
    }

    pub fn cancel(&mut self) {
        self.style = None;
    }

    /// Puts the look on the selection, once; whether it did.
    pub fn apply(&mut self, ed: &mut Editor) -> bool {
        match self.style.take() {
            Some(st) => {
                ed.paint_style(&st);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::document::model::Document;

    #[test]
    fn the_look_goes_on_once() {
        let mut ed = Editor::new(Document::blank());
        let mut p = FormatPainter::default();
        p.toggle(&ed);
        assert!(p.is_on());
        ed.insert("가나");
        assert!(p.apply(&mut ed));
        assert!(!p.is_on());
        assert!(!p.apply(&mut ed));
        p.toggle(&ed);
        p.toggle(&ed);
        assert!(!p.is_on());
    }
}
