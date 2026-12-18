//! Paragraph kinds (본문, 제목 …), clearing formats, copying a look.

use super::*;


/// The looks offered as paragraph styles: name, letter size, bold, space
/// before and after.
pub const PARA_KINDS: &[(&str, f32, bool, f32, f32)] = &[
    ("본문", 10.0, false, 0.0, 0.0),
    ("제목 1", 20.0, true, 12.0, 6.0),
    ("제목 2", 16.0, true, 10.0, 4.0),
    ("제목 3", 13.0, true, 8.0, 2.0),
];

impl Editor {
    /// Applies one of `PARA_KINDS` to the selected paragraphs: letter size
    /// and weight for all their text, and the space around them.
    pub fn set_para_kind(&mut self, k: usize) {
        let Some(&(_, size, bold, before, after)) = PARA_KINDS.get(k) else { return };
        let paras = self.selected_paras();
        self.begin(false);
        for p in &paras {
            let mut styles = std::mem::take(&mut self.doc.char_styles);
            let Some(para) = self.doc.para_mut(p) else {
                self.doc.char_styles = styles;
                continue;
            };
            let n = para.len();
            if n > 0 {
                para.restyle(0, n, &mut styles, &|s| {
                    s.size = size;
                    s.bold = bold;
                });
            }
            let ps = para.ps;
            self.doc.char_styles = styles;
            let mut s = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
            s.before = before;
            s.after = after;
            s.keep_with_next = k > 0;
            let i = intern(&mut self.doc.para_styles, s);
            if let Some(para) = self.doc.para_mut(p) {
                para.ps = i;
            }
        }
        // Typing in an empty paragraph uses the new look too.
        let mut s = self.doc.char_styles[self.style_here()].clone();
        s.size = size;
        s.bold = bold;
        self.pending_style = Some(intern(&mut self.doc.char_styles, s));
        self.typing = false;
        self.changed();
    }

    /// Which of `PARA_KINDS` the caret's paragraph looks like, if any.
    pub fn para_kind_here(&self) -> Option<usize> {
        let cs = &self.doc.char_styles[self.style_shown()];
        PARA_KINDS.iter().position(|&(_, size, bold, _, _)| (cs.size - size).abs() < 0.01 && cs.bold == bold)
    }

    /// 서식 지우기: the selection (or what is typed next) back to plain letters,
    /// keeping only the font.
    pub fn clear_format(&mut self) {
        let base = CharStyle::default();
        self.restyle(&|s| {
            let (font, latin) = (s.font.clone(), s.latin.clone());
            *s = base.clone();
            s.font = font;
            s.latin = latin;
        });
    }

    /// Applies a whole character style to the selection (모양 복사).
    pub fn paint_style(&mut self, style: &CharStyle) {
        let st = style.clone();
        self.restyle(&|s| *s = st.clone());
    }
}
