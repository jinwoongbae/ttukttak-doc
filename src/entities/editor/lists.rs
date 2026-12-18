//! 글머리표 and 문단 번호: the marks at the start of paragraphs, kept in
//! the text, and Enter going on with the list.

use super::*;

/// Room the list mark takes: the text hangs this far in from it.
pub const LIST_HANG: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    Number,
}

pub const BULLET: &str = "• ";

/// A list mark at the start of a paragraph's text: its kind, number and
/// length in characters ("• " or "12. ").
pub fn list_mark(text: &str) -> Option<(ListKind, usize, usize)> {
    if text.starts_with(BULLET) {
        return Some((ListKind::Bullet, 0, BULLET.chars().count()));
    }
    let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() && digits.len() <= 4 && text[digits.len()..].starts_with(". ") {
        return Some((ListKind::Number, digits.parse().ok()?, digits.len() + 2));
    }
    None
}

impl Editor {
    /// The paragraphs the selection touches (or the caret's), in reading order.
    pub(super) fn selected_paras(&mut self) -> Vec<ParaPath> {
        self.refresh_order();
        match self.selection() {
            Some((a, b)) => {
                let (ia, ib) = (self.index_of(&a.path), self.index_of(&b.path));
                self.order[ia..=ib].to_vec()
            }
            None => vec![self.caret.path.clone()],
        }
    }

    fn mark_of(&self, p: &ParaPath) -> Option<(ListKind, usize, usize)> {
        list_mark(&self.doc.para(p)?.plain_text())
    }

    /// Moves the caret and anchor in paragraph `p` by `d` characters at or after `from`.
    fn shift_positions(&mut self, p: &ParaPath, from: usize, d: isize) {
        for pos in std::iter::once(&mut self.caret).chain(self.anchor.as_mut()) {
            if &pos.path == p && pos.off >= from {
                pos.off = (pos.off as isize + d).max(from as isize) as usize;
            }
        }
    }

    fn set_mark(&mut self, p: &ParaPath, mark: Option<String>) {
        let old = self.mark_of(p).map(|m| m.2).unwrap_or(0);
        let Some(para) = self.doc.para_mut(p) else { return };
        let cs = para.style_at(old + 1).or_else(|| para.style_at(1)).unwrap_or(0);
        para.delete(0, old);
        let new = mark.as_ref().map(|m| m.chars().count()).unwrap_or(0);
        if let Some(m) = &mark {
            para.insert_text(0, m, cs);
        }
        let ps = para.ps;
        self.shift_positions(p, old.min(1), new as isize - old as isize);
        // The text hangs from the mark.
        let mut s = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
        let had = old > 0;
        if mark.is_some() && !had {
            s.left += LIST_HANG;
            s.indent = -LIST_HANG;
        } else if mark.is_none() && had {
            s.left = (s.left - LIST_HANG).max(0.0);
            s.indent = 0.0;
        }
        let n = intern(&mut self.doc.para_styles, s);
        if let Some(para) = self.doc.para_mut(p) {
            para.ps = n;
        }
    }

    /// Numbers the run of numbered paragraphs that `p` is in, from its start.
    fn renumber_from(&mut self, p: &ParaPath) {
        self.refresh_order();
        let mut i = self.index_of(p);
        let same_parent = |a: &ParaPath, b: &ParaPath| a.0.len() == b.0.len() && a.0[..a.0.len() - 1] == b.0[..b.0.len() - 1];
        while i > 0 && same_parent(&self.order[i - 1], p) && self.mark_of(&self.order[i - 1]).is_some_and(|m| m.0 == ListKind::Number) {
            i -= 1;
        }
        let mut n = 1;
        while i < self.order.len() && same_parent(&self.order[i], p) {
            let q = self.order[i].clone();
            match self.mark_of(&q) {
                Some((ListKind::Number, k, _)) => {
                    if k != n {
                        self.set_mark(&q, Some(format!("{n}. ")));
                    }
                }
                _ => break,
            }
            n += 1;
            i += 1;
        }
    }

    /// The 글머리표 / 문단 번호 buttons: puts the mark on the selected
    /// paragraphs, or takes it off when they all have it already.
    pub fn toggle_list(&mut self, kind: ListKind) {
        let paras = self.selected_paras();
        self.begin(false);
        let all = paras.iter().all(|p| self.mark_of(p).is_some_and(|m| m.0 == kind));
        for p in &paras {
            let mark = if all {
                None
            } else {
                Some(match kind {
                    ListKind::Bullet => BULLET.to_string(),
                    ListKind::Number => "1. ".to_string(),
                })
            };
            self.set_mark(p, mark);
        }
        if let Some(first) = paras.first() {
            self.renumber_from(&first.clone());
        }
        if let Some(last) = paras.last() {
            // Numbers after the change follow on.
            self.refresh_order();
            let i = self.index_of(last);
            if let Some(next) = self.order.get(i + 1).cloned() {
                self.renumber_from(&next);
            }
        }
        self.changed();
    }

    /// Enter in a list: an empty item ends the list; otherwise the new
    /// paragraph gets the next mark. Returns true when it handled the Enter.
    pub(super) fn list_enter(&mut self) -> bool {
        let p = self.caret.path.clone();
        let Some((kind, n, len)) = self.mark_of(&p) else { return false };
        if self.para_len(&p) == len {
            self.set_mark(&p, None);
            return true;
        }
        if self.caret.off < len {
            return false;
        }
        self.split_here();
        let next = self.caret.path.clone();
        let mark = match kind {
            ListKind::Bullet => BULLET.to_string(),
            ListKind::Number => format!("{}. ", n + 1),
        };
        // The new paragraph already hangs like the one it came from.
        let cs = self.doc.para(&p).and_then(|x| x.style_at(1)).unwrap_or(0);
        if let Some(para) = self.doc.para_mut(&next) {
            para.insert_text(0, &mark, cs);
        }
        self.caret.off = mark.chars().count();
        if kind == ListKind::Number {
            self.renumber_from(&next);
        }
        true
    }
}
