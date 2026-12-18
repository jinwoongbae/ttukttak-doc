//! Pages: adding an empty one, and each section's header and footer.

use super::*;

impl Editor {
    /// 쪽 추가: an empty page right after the caret's page, the caret on it;
    /// the page's own text stays where it is. `next` is where the following
    /// page's text begins (from the layout), None when there is none.
    pub fn add_page(&mut self, next: Option<Pos>) -> bool {
        let sec = self.caret.path.section();
        // Only body text at the top of the caret's section counts.
        let next = next.filter(|p| p.path.0.len() >= 2 && p.path.0[0] == sec).map(|p| {
            if p.path.0.len() > 2 { Pos { path: ParaPath(p.path.0[..2].to_vec()), off: 0 } } else { p }
        });
        self.begin(false);
        self.anchor = None;
        let base = self.para_style_here();
        let idx = match next {
            Some(p) => {
                let mut idx = p.path.0[1];
                // A paragraph running over onto that page is split where the page turns.
                if p.off > 0 && matches!(self.doc.sections[sec].blocks.get(idx), Some(Block::Para(_))) {
                    self.caret = p;
                    self.split_here();
                    idx = self.caret.path.0[1];
                }
                // What was on the next page keeps starting a page of its own.
                if let Some(Block::Para(q)) = self.doc.sections[sec].blocks.get(idx) {
                    let mut st = self.doc.para_styles.get(q.ps).cloned().unwrap_or_default();
                    st.page_break_before = true;
                    let ps = intern(&mut self.doc.para_styles, st);
                    if let Some(Block::Para(q)) = self.doc.sections[sec].blocks.get_mut(idx) {
                        q.ps = ps;
                    }
                } else {
                    // A table there: an empty line before it carries the break.
                    let mut st = self.doc.para_styles.get(base).cloned().unwrap_or_default();
                    st.page_break_before = true;
                    let ps = intern(&mut self.doc.para_styles, st);
                    self.doc.sections[sec].blocks.insert(idx, Block::Para(Para::new(ps)));
                }
                idx
            }
            None => self.doc.sections[sec].blocks.len(),
        };
        let mut st = self.doc.para_styles.get(base).cloned().unwrap_or_default();
        st.page_break_before = true;
        let ps = intern(&mut self.doc.para_styles, st);
        self.doc.sections[sec].blocks.insert(idx, Block::Para(Para::new(ps)));
        self.caret = Pos { path: ParaPath(vec![sec, idx]), off: 0 };
        self.changed();
        self.refresh_order();
        true
    }

    /// The caret's section's header and footer as plain text, and where
    /// its page number goes.
    pub fn header_footer(&self) -> (String, String, PageNumPos) {
        let sec = &self.doc.sections[self.caret.path.section()];
        let text = |blocks: &Vec<Block>| {
            blocks.iter().filter_map(|b| match b {
                Block::Para(p) => Some(p.plain_text().replace('\u{FFFC}', "")),
                _ => None,
            }).collect::<Vec<_>>().join("\n")
        };
        (text(&sec.header), text(&sec.footer), sec.page_num)
    }

    /// Sets the caret's section's header and footer text (an unchanged one
    /// keeps its own look) and page number.
    pub fn set_header_footer(&mut self, header: &str, footer: &str, num: PageNumPos) {
        let (h0, f0, n0) = self.header_footer();
        if (h0.as_str(), f0.as_str(), n0) == (header, footer, num) {
            return;
        }
        self.begin(false);
        let ps = self.para_style_here();
        let center = {
            let mut s = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
            s.align = Align::Center;
            s.before = 0.0;
            s.after = 0.0;
            s.indent = 0.0;
            s.left = 0.0;
            intern(&mut self.doc.para_styles, s)
        };
        let small = {
            let mut s = CharStyle::default();
            s.size = 9.0;
            intern(&mut self.doc.char_styles, s)
        };
        let blocks = |t: &str| -> Vec<Block> {
            if t.trim().is_empty() {
                return Vec::new();
            }
            t.lines().map(|l| {
                let mut p = Para::new(center);
                p.insert_text(0, l, small);
                Block::Para(p)
            }).collect()
        };
        let si = self.caret.path.section();
        if header != h0 {
            self.doc.sections[si].header = blocks(header);
        }
        if footer != f0 {
            self.doc.sections[si].footer = blocks(footer);
        }
        self.doc.sections[si].page_num = num;
        self.changed();
    }
}
