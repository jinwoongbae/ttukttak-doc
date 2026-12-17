//! Editing: caret and selection, typing, deleting, styles, undo.

use crate::model::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pos {
    pub path: ParaPath,
    pub off: usize,
}

struct Snap {
    doc: Document,
    caret: Pos,
}

pub struct Editor {
    pub doc: Document,
    pub caret: Pos,
    /// The other end of the selection, when there is one.
    pub anchor: Option<Pos>,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    /// Changed since opened or saved.
    pub dirty: bool,
    /// Goes up on every change, for knowing when to lay out again.
    pub version: u64,
    /// Typing joins the previous undo step while this is set.
    typing: bool,
    /// Style for the next typed text, set by toggling bold etc. with no selection.
    pub pending_style: Option<usize>,
    order: Vec<ParaPath>,
    order_version: u64,
}

const UNDO_LIMIT: usize = 200;

impl Editor {
    pub fn new(mut doc: Document) -> Editor {
        doc.ensure_editable();
        let first = doc.para_paths().into_iter().next().unwrap_or(ParaPath(vec![0, 0]));
        let mut e = Editor {
            doc,
            caret: Pos { path: first, off: 0 },
            anchor: None,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: false,
            version: 1,
            typing: false,
            pending_style: None,
            order: Vec::new(),
            order_version: 0,
        };
        e.refresh_order();
        e
    }

    fn refresh_order(&mut self) {
        if self.order_version != self.version {
            self.order = self.doc.para_paths();
            self.order_version = self.version;
        }
    }

    pub fn paths(&mut self) -> &[ParaPath] {
        self.refresh_order();
        &self.order
    }

    fn index_of(&mut self, p: &ParaPath) -> usize {
        self.refresh_order();
        self.order.iter().position(|x| x == p).unwrap_or(0)
    }

    fn key(&mut self, p: &Pos) -> (usize, usize) {
        (self.index_of(&p.path), p.off)
    }

    /// The selection in reading order, if any text is selected.
    pub fn selection(&mut self) -> Option<(Pos, Pos)> {
        let a = self.anchor.clone()?;
        let c = self.caret.clone();
        if a == c {
            return None;
        }
        if self.key(&a) <= self.key(&c) { Some((a, c)) } else { Some((c, a)) }
    }

    fn para_len(&self, p: &ParaPath) -> usize {
        self.doc.para(p).map(Para::len).unwrap_or(0)
    }

    fn snapshot(&mut self) {
        self.undo.push(Snap { doc: self.doc.clone(), caret: self.caret.clone() });
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.version += 1;
    }

    /// Starts an edit: one undo step, unless it continues typing.
    fn begin(&mut self, typing: bool) {
        if !(typing && self.typing) {
            self.snapshot();
        }
        self.typing = typing;
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(Snap { doc: std::mem::replace(&mut self.doc, s.doc), caret: self.caret.clone() });
        self.caret = s.caret;
        self.anchor = None;
        self.typing = false;
        self.changed();
        self.clamp();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(Snap { doc: std::mem::replace(&mut self.doc, s.doc), caret: self.caret.clone() });
        self.caret = s.caret;
        self.anchor = None;
        self.typing = false;
        self.changed();
        self.clamp();
        true
    }

    /// Keeps the caret on an existing paragraph and offset.
    pub fn clamp(&mut self) {
        if self.doc.para(&self.caret.path).is_none() {
            self.refresh_order();
            self.caret = Pos { path: self.order.first().cloned().unwrap_or(ParaPath(vec![0, 0])), off: 0 };
        }
        self.caret.off = self.caret.off.min(self.para_len(&self.caret.path));
        if let Some(a) = &self.anchor {
            if self.doc.para(&a.path).is_none() {
                self.anchor = None;
            }
        }
    }

    pub fn set_caret(&mut self, p: Pos, extend: bool) {
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.caret.clone());
            }
        } else {
            self.anchor = None;
        }
        self.caret = p;
        self.typing = false;
        self.pending_style = None;
        self.clamp();
    }

    pub fn select_all(&mut self) {
        self.refresh_order();
        let (Some(first), Some(last)) = (self.order.first().cloned(), self.order.last().cloned()) else { return };
        let n = self.para_len(&last);
        self.anchor = Some(Pos { path: first, off: 0 });
        self.caret = Pos { path: last, off: n };
    }

    /// The character style typed text gets at the caret.
    pub fn style_here(&self) -> usize {
        if let Some(s) = self.pending_style {
            return s;
        }
        self.doc.para(&self.caret.path).and_then(|p| p.style_at(self.caret.off)).unwrap_or(0)
    }

    pub fn para_style_here(&self) -> usize {
        self.doc.para(&self.caret.path).map(|p| p.ps).unwrap_or(0)
    }

    pub fn left(&mut self, extend: bool) {
        if !extend {
            if let Some((a, _)) = self.selection() {
                self.set_caret(a, false);
                return;
            }
        }
        let mut p = self.caret.clone();
        if p.off > 0 {
            p.off -= 1;
        } else {
            let i = self.index_of(&p.path);
            if i > 0 {
                let prev = self.order[i - 1].clone();
                p = Pos { off: self.para_len(&prev), path: prev };
            }
        }
        self.set_caret(p, extend);
    }

    pub fn right(&mut self, extend: bool) {
        if !extend {
            if let Some((_, b)) = self.selection() {
                self.set_caret(b, false);
                return;
            }
        }
        let mut p = self.caret.clone();
        if p.off < self.para_len(&p.path) {
            p.off += 1;
        } else {
            let i = self.index_of(&p.path);
            if i + 1 < self.order.len() {
                p = Pos { path: self.order[i + 1].clone(), off: 0 };
            }
        }
        self.set_caret(p, extend);
    }

    /// Removes the selected content; the caret ends at its start.
    fn delete_selection_inner(&mut self) -> bool {
        let Some((a, b)) = self.selection() else { return false };
        self.anchor = None;
        if a.path == b.path {
            if let Some(p) = self.doc.para_mut(&a.path) {
                p.delete(a.off, b.off);
            }
            self.caret = a;
            return true;
        }
        let (ia, ib) = (self.index_of(&a.path), self.index_of(&b.path));
        let same_parent = a.path.0.len() == b.path.0.len() && a.path.0[..a.path.0.len() - 1] == b.path.0[..b.path.0.len() - 1];
        if same_parent {
            // Cut the tail of a, the head of b, drop every block between, join.
            let depth = a.path.0.len() - 1;
            let (ba, bb) = (a.path.0[depth], b.path.0[depth]);
            let parent = a.path.0[..depth].to_vec();
            let tail = {
                let pb = self.doc.para_mut(&b.path).unwrap();
                pb.delete(0, b.off);
                pb.clone()
            };
            if let Some(pa) = self.doc.para_mut(&a.path) {
                let n = pa.len();
                pa.delete(a.off, n);
                pa.append(tail);
            }
            if let Some(blocks) = self.doc.blocks_at_mut(&parent) {
                blocks.drain(ba + 1..=bb);
            }
        } else {
            // Across a table edge: clear the text in each paragraph, keep the structure.
            let paths: Vec<ParaPath> = self.order[ia..=ib].to_vec();
            for (k, p) in paths.iter().enumerate() {
                let n = self.para_len(p);
                let (from, to) = (if k == 0 { a.off } else { 0 }, if k + 1 == paths.len() { b.off } else { n });
                if let Some(pp) = self.doc.para_mut(p) {
                    pp.delete(from, to);
                }
            }
        }
        self.caret = a;
        true
    }

    pub fn delete_selection(&mut self) {
        if self.selection().is_some() {
            self.begin(false);
            self.delete_selection_inner();
            self.changed();
        }
    }

    /// Types text at the caret (replacing the selection); newlines split paragraphs.
    pub fn insert(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let typing = !text.contains('\n') && text.chars().count() <= 2 && self.selection().is_none();
        self.begin(typing);
        let style = self.style_here();
        self.delete_selection_inner();
        let mut first = true;
        for line in text.split('\n') {
            let line = line.trim_end_matches('\r');
            if !first {
                self.split_here();
            }
            first = false;
            // Tabs become tab runs.
            for (i, piece) in line.split('\t').enumerate() {
                if i > 0 {
                    if let Some(p) = self.doc.para_mut(&self.caret.path) {
                        p.insert_run(self.caret.off, Run { kind: RunKind::Tab, cs: style });
                        self.caret.off += 1;
                    }
                }
                if let Some(p) = self.doc.para_mut(&self.caret.path) {
                    p.insert_text(self.caret.off, piece, style);
                    self.caret.off += piece.chars().count();
                }
            }
        }
        self.pending_style = if typing { self.pending_style } else { None };
        self.changed();
        self.refresh_order();
    }

    fn split_here(&mut self) {
        let path = self.caret.path.clone();
        let depth = path.0.len() - 1;
        let parent = path.0[..depth].to_vec();
        let idx = path.0[depth];
        let Some(p) = self.doc.para_mut(&path) else { return };
        let mut tail = p.split_off(self.caret.off);
        // A new paragraph does not inherit "page break before".
        tail.ps = p.ps;
        if let Some(blocks) = self.doc.blocks_at_mut(&parent) {
            blocks.insert(idx + 1, Block::Para(tail));
        }
        let mut np = path.0.clone();
        np[depth] = idx + 1;
        self.caret = Pos { path: ParaPath(np), off: 0 };
        self.version += 1;
        self.refresh_order();
    }

    pub fn newline(&mut self) {
        self.begin(false);
        self.delete_selection_inner();
        self.split_here();
        self.changed();
    }

    /// Joins the paragraph after `path` into it, if they share a parent.
    fn join_next(&mut self, path: &ParaPath) -> bool {
        let depth = path.0.len() - 1;
        let parent = path.0[..depth].to_vec();
        let idx = path.0[depth];
        let Some(blocks) = self.doc.blocks_at_mut(&parent) else { return false };
        match blocks.get(idx + 1) {
            Some(Block::Para(_)) => {
                let Block::Para(next) = blocks.remove(idx + 1) else { unreachable!() };
                if let Some(Block::Para(p)) = blocks.get_mut(idx) {
                    p.append(next);
                }
                true
            }
            _ => false,
        }
    }

    pub fn backspace(&mut self) {
        if self.selection().is_some() {
            return self.delete_selection();
        }
        if self.caret.off > 0 {
            self.begin(true);
            let off = self.caret.off;
            if let Some(p) = self.doc.para_mut(&self.caret.path) {
                p.delete(off - 1, off);
            }
            self.caret.off -= 1;
            self.changed();
            return;
        }
        // At the start: join with the paragraph before, if it is a sibling.
        let path = self.caret.path.clone();
        let depth = path.0.len() - 1;
        if path.0[depth] == 0 {
            return;
        }
        let mut prev = path.0.clone();
        prev[depth] -= 1;
        let prev = ParaPath(prev);
        if self.doc.para(&prev).is_none() {
            // A table before: an empty paragraph here can be removed.
            if self.para_len(&path) == 0 {
                self.begin(false);
                let parent = path.0[..depth].to_vec();
                let last_in_parent = self.doc.blocks_at(&parent).map(|b| b.len()).unwrap_or(0) == path.0[depth] + 1;
                if !last_in_parent {
                    if let Some(b) = self.doc.blocks_at_mut(&parent) {
                        b.remove(path.0[depth]);
                    }
                    self.changed();
                    self.refresh_order();
                    let i = self.order.iter().position(|p| *p > path).unwrap_or(0).saturating_sub(1);
                    let p = self.order[i].clone();
                    self.caret = Pos { off: self.para_len(&p), path: p };
                }
            }
            return;
        }
        self.begin(false);
        let n = self.para_len(&prev);
        self.join_next(&prev);
        self.caret = Pos { path: prev, off: n };
        self.changed();
        self.refresh_order();
    }

    pub fn delete(&mut self) {
        if self.selection().is_some() {
            return self.delete_selection();
        }
        let n = self.para_len(&self.caret.path);
        if self.caret.off < n {
            self.begin(true);
            let off = self.caret.off;
            if let Some(p) = self.doc.para_mut(&self.caret.path) {
                p.delete(off, off + 1);
            }
            self.changed();
            return;
        }
        self.begin(false);
        let path = self.caret.path.clone();
        if self.join_next(&path) {
            self.changed();
            self.refresh_order();
        } else {
            self.undo.pop();
        }
    }

    pub fn selected_text(&mut self) -> String {
        let Some((a, b)) = self.selection() else { return String::new() };
        let (ia, ib) = (self.index_of(&a.path), self.index_of(&b.path));
        let mut out = String::new();
        for i in ia..=ib {
            let p = self.order[i].clone();
            let Some(para) = self.doc.para(&p) else { continue };
            let n = para.len();
            let (from, to) = (if i == ia { a.off } else { 0 }, if i == ib { b.off } else { n });
            let t: String = para.plain_text().chars().skip(from).take(to.saturating_sub(from)).collect();
            out.push_str(&t.replace('\u{FFFC}', ""));
            if i != ib {
                out.push('\n');
            }
        }
        out
    }

    /// Changes the character style of the selection, or of what is typed next.
    pub fn restyle(&mut self, f: &dyn Fn(&mut CharStyle)) {
        let Some((a, b)) = self.selection() else {
            let mut s = self.doc.char_styles[self.style_here()].clone();
            f(&mut s);
            self.pending_style = Some(intern(&mut self.doc.char_styles, s));
            return;
        };
        self.begin(false);
        let (ia, ib) = (self.index_of(&a.path), self.index_of(&b.path));
        for i in ia..=ib {
            let p = self.order[i].clone();
            let n = self.para_len(&p);
            let (from, to) = (if i == ia { a.off } else { 0 }, if i == ib { b.off } else { n });
            let mut styles = std::mem::take(&mut self.doc.char_styles);
            if let Some(para) = self.doc.para_mut(&p) {
                para.restyle(from, to, &mut styles, f);
            }
            self.doc.char_styles = styles;
        }
        self.changed();
    }

    /// Changes the paragraph style of every paragraph touched by the selection.
    pub fn restyle_paras(&mut self, f: &dyn Fn(&mut ParaStyle)) {
        self.begin(false);
        let (ia, ib) = match self.selection() {
            Some((a, b)) => (self.index_of(&a.path), self.index_of(&b.path)),
            None => {
                let i = self.index_of(&self.caret.path.clone());
                (i, i)
            }
        };
        for i in ia..=ib {
            let p = self.order[i].clone();
            let Some(ps) = self.doc.para(&p).map(|x| x.ps) else { continue };
            let mut s = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
            f(&mut s);
            let n = intern(&mut self.doc.para_styles, s);
            if let Some(para) = self.doc.para_mut(&p) {
                para.ps = n;
            }
        }
        self.changed();
    }

    /// Selects the next occurrence of `q` after the caret (wrapping around).
    pub fn find_next(&mut self, q: &str) -> bool {
        if q.is_empty() {
            return false;
        }
        let q: Vec<char> = q.to_lowercase().chars().collect();
        self.refresh_order();
        let n = self.order.len();
        let start = self.index_of(&self.caret.path.clone());
        let from_off = self.caret.off;
        for k in 0..=n {
            let i = (start + k) % n.max(1);
            let path = self.order[i].clone();
            let Some(p) = self.doc.para(&path) else { continue };
            let text: Vec<char> = p.plain_text().to_lowercase().chars().collect();
            let begin = if k == 0 { from_off } else { 0 };
            let end_limit = if k == n { from_off } else { text.len() };
            if let Some(pos) = find_chars(&text, &q, begin, end_limit) {
                self.anchor = Some(Pos { path: path.clone(), off: pos });
                self.caret = Pos { path, off: pos + q.len() };
                self.typing = false;
                return true;
            }
        }
        false
    }

    /// Replaces the selection if it is `q`, then finds the next one.
    pub fn replace_next(&mut self, q: &str, with: &str) -> bool {
        if !q.is_empty() && self.selected_text().to_lowercase() == q.to_lowercase() {
            self.insert(with);
        }
        self.find_next(q)
    }

    /// Replaces every occurrence; returns how many.
    pub fn replace_all(&mut self, q: &str, with: &str) -> usize {
        if q.is_empty() {
            return 0;
        }
        let ql: Vec<char> = q.to_lowercase().chars().collect();
        self.begin(false);
        self.refresh_order();
        let mut count = 0;
        for path in self.order.clone() {
            loop {
                let Some(p) = self.doc.para(&path) else { break };
                let text: Vec<char> = p.plain_text().to_lowercase().chars().collect();
                let Some(pos) = find_chars(&text, &ql, 0, text.len()) else { break };
                let cs = p.style_at(pos + 1).unwrap_or(0);
                let p = self.doc.para_mut(&path).unwrap();
                p.delete(pos, pos + ql.len());
                p.insert_text(pos, with, cs);
                count += 1;
                if with.to_lowercase().contains(&q.to_lowercase()) || count > 100_000 {
                    break;
                }
            }
        }
        if count > 0 {
            self.anchor = None;
            self.changed();
            self.clamp();
        } else {
            self.undo.pop();
        }
        count
    }

    /// Marks the document as saved.
    pub fn saved(&mut self) {
        self.dirty = false;
        self.typing = false;
    }

    /// A copy of the document with `preedit` (text being composed by the
    /// input method) shown at the caret, underlined.
    pub fn with_preedit(&self, preedit: &str) -> Document {
        let mut d = self.doc.clone();
        let mut s = d.char_styles[self.style_here()].clone();
        s.underline = true;
        let cs = intern(&mut d.char_styles, s);
        if let Some(p) = d.para_mut(&self.caret.path) {
            p.insert_text(self.caret.off, preedit, cs);
        }
        d
    }
}

/// The first match of `q` in `text` starting at `from`, starting before `until`.
fn find_chars(text: &[char], q: &[char], from: usize, until: usize) -> Option<usize> {
    let last = text.len().checked_sub(q.len())?;
    (from..=last).find(|&i| (i < until || until >= text.len()) && text[i..i + q.len()] == *q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(text: &str) -> Editor {
        let mut e = Editor::new(Document::blank());
        e.insert(text);
        e
    }

    fn text(e: &Editor) -> String {
        e.doc.plain_text()
    }

    #[test]
    fn typing_enter_backspace_undo() {
        let mut e = ed("가나다");
        assert_eq!(text(&e), "가나다\n");
        e.caret.off = 1;
        e.newline();
        assert_eq!(text(&e), "가\n나다\n");
        assert_eq!(e.caret, Pos { path: ParaPath(vec![0, 1]), off: 0 });
        e.backspace();
        assert_eq!(text(&e), "가나다\n");
        assert_eq!(e.caret.off, 1);
        e.insert("abc");
        assert_eq!(text(&e), "가abc나다\n");
        e.undo();
        assert_eq!(text(&e), "가나다\n");
        e.redo();
        assert_eq!(text(&e), "가abc나다\n");
    }

    #[test]
    fn selection_across_paragraphs() {
        let mut e = ed("하나\n둘\n셋");
        assert_eq!(text(&e), "하나\n둘\n셋\n");
        e.anchor = Some(Pos { path: ParaPath(vec![0, 0]), off: 1 });
        e.caret = Pos { path: ParaPath(vec![0, 2]), off: 0 };
        assert_eq!(e.selected_text(), "나\n둘\n");
        e.insert("X");
        assert_eq!(text(&e), "하X셋\n");
        e.select_all();
        e.restyle(&|s| s.bold = true);
        let p = e.doc.para(&ParaPath(vec![0, 0])).unwrap();
        assert!(p.runs.iter().all(|r| e.doc.char_styles[r.cs].bold));
        e.restyle_paras(&|p| p.align = Align::Center);
        assert_eq!(e.doc.para_styles[e.doc.para(&ParaPath(vec![0, 0])).unwrap().ps].align, Align::Center);
    }

    #[test]
    fn find_and_replace() {
        let mut e = ed("사과 배 사과\n포도 사과");
        e.caret = Pos { path: ParaPath(vec![0, 0]), off: 0 };
        assert!(e.find_next("사과"));
        assert_eq!(e.selection().unwrap().0.off, 0);
        assert!(e.find_next("사과"));
        assert_eq!(e.selection().unwrap().0.off, 5);
        assert!(e.find_next("사과"));
        assert_eq!(e.caret.path, ParaPath(vec![0, 1]));
        assert!(e.find_next("사과"));
        assert_eq!((e.caret.path.clone(), e.selection().unwrap().0.off), (ParaPath(vec![0, 0]), 0));
        assert_eq!(e.replace_all("사과", "감"), 3);
        assert_eq!(text(&e), "감 배 감\n포도 감\n");
        e.undo();
        assert_eq!(text(&e), "사과 배 사과\n포도 사과\n");
        assert!(!e.find_next("없음"));
    }

    #[test]
    fn arrows_cross_paragraphs() {
        let mut e = ed("ab\ncd");
        e.caret = Pos { path: ParaPath(vec![0, 1]), off: 0 };
        e.left(false);
        assert_eq!(e.caret, Pos { path: ParaPath(vec![0, 0]), off: 2 });
        e.right(true);
        assert_eq!(e.caret, Pos { path: ParaPath(vec![0, 1]), off: 0 });
        assert!(e.selection().is_some());
    }
}
