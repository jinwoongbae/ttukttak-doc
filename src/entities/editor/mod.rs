//! Editing: caret and selection, typing, deleting, styles, undo.

use crate::entities::document::model::*;

mod more;
pub use more::*;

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
    /// The document as opened or last saved, so that undoing or deleting
    /// back to it is not "changed".
    clean: Document,
    /// The last typing edit, for splitting typing into undo steps: by
    /// word, by pause, and between typing and deleting.
    last_edit: Option<(EditKind, std::time::Instant, Option<char>)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
}

/// A copy of selected content with its character styles, for pasting
/// within the program without losing bold, colours, sizes and so on.
#[derive(Clone, Debug, Default)]
pub struct RichClip {
    /// What went to the system clipboard; pasting that same text uses `paras`.
    pub text: String,
    pub paras: Vec<Vec<Run>>,
    pub styles: Vec<CharStyle>,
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
            clean: Document::default(),
            last_edit: None,
        };
        e.clean = e.doc.clone();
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
        self.dirty = !self.same_as_clean();
        self.version += 1;
    }

    /// Whether a typing edit of `kind` may join the undo step before it:
    /// not after a pause, not when switching between typing and deleting,
    /// and not when a new word starts after a space.
    fn joins(&mut self, kind: EditKind, first: Option<char>) -> bool {
        let now = std::time::Instant::now();
        let ok = self.typing
            && self.last_edit.is_some_and(|(k, t, last)| {
                k == kind
                    && now.duration_since(t) < std::time::Duration::from_millis(1500)
                    && !(kind == EditKind::Insert && last.is_some_and(char::is_whitespace) && first.is_some_and(|c| !c.is_whitespace()))
            });
        self.last_edit = Some((kind, now, if kind == EditKind::Insert { first } else { None }));
        ok
    }

    /// Starts an edit: one undo step, unless it continues typing.
    fn begin(&mut self, typing: bool) {
        // An empty selection (anchor on the caret) would outlive the edit at a stale place.
        if self.anchor.as_ref() == Some(&self.caret) {
            self.anchor = None;
        }
        if !(typing && self.typing) {
            self.snapshot();
        }
        self.typing = typing;
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        // A style made for the next typed letter may not exist in the restored document.
        self.pending_style = None;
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
        // A style made for the next typed letter may not exist in the restored document.
        self.pending_style = None;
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
        // A style picked for the next letter (font, size …) stays when the
        // caret is put back where it was, as when clicking into the page to
        // start typing after choosing a font.
        if extend || p != self.caret {
            self.pending_style = None;
        }
        self.caret = p;
        self.typing = false;
        self.clamp();
    }

    pub fn select_all(&mut self) {
        self.refresh_order();
        let (Some(first), Some(last)) = (self.order.first().cloned(), self.order.last().cloned()) else { return };
        let n = self.para_len(&last);
        self.anchor = Some(Pos { path: first, off: 0 });
        self.caret = Pos { path: last, off: n };
    }

    /// The start of the word before the caret (Ctrl+Left): spaces, then a
    /// word or a run of other marks; at a paragraph's start, the end of the one before.
    pub fn word_left_pos(&mut self) -> Pos {
        self.refresh_order();
        let p = self.caret.clone();
        if p.off == 0 {
            let i = self.index_of(&p.path);
            return if i > 0 { let prev = self.order[i - 1].clone(); Pos { off: self.para_len(&prev), path: prev } } else { p };
        }
        let chars: Vec<char> = self.doc.para(&p.path).map(|x| x.plain_text().chars().collect()).unwrap_or_default();
        let mut o = p.off.min(chars.len());
        while o > 0 && chars[o - 1].is_whitespace() {
            o -= 1;
        }
        if o > 0 {
            let k = word_class(chars[o - 1]);
            while o > 0 && word_class(chars[o - 1]) == k && !chars[o - 1].is_whitespace() {
                o -= 1;
            }
        }
        Pos { path: p.path, off: o }
    }

    /// The start of the next word (Ctrl+Right): past this word and the spaces after it.
    pub fn word_right_pos(&mut self) -> Pos {
        self.refresh_order();
        let p = self.caret.clone();
        let chars: Vec<char> = self.doc.para(&p.path).map(|x| x.plain_text().chars().collect()).unwrap_or_default();
        if p.off >= chars.len() {
            let i = self.index_of(&p.path);
            return if i + 1 < self.order.len() { Pos { path: self.order[i + 1].clone(), off: 0 } } else { p };
        }
        let mut o = p.off;
        if !chars[o].is_whitespace() {
            let k = word_class(chars[o]);
            while o < chars.len() && word_class(chars[o]) == k && !chars[o].is_whitespace() {
                o += 1;
            }
        }
        while o < chars.len() && chars[o].is_whitespace() {
            o += 1;
        }
        Pos { path: p.path, off: o }
    }

    pub fn word_left(&mut self, extend: bool) {
        let p = self.word_left_pos();
        self.set_caret(p, extend);
    }

    pub fn word_right(&mut self, extend: bool) {
        let p = self.word_right_pos();
        self.set_caret(p, extend);
    }

    /// Ctrl+Backspace / Ctrl+Delete: deletes to the start of this word or the next one.
    pub fn delete_word(&mut self, forward: bool) {
        if self.selection().is_some() {
            return self.delete_selection();
        }
        let to = if forward { self.word_right_pos() } else { self.word_left_pos() };
        if to.path != self.caret.path {
            return if forward { self.delete() } else { self.backspace() };
        }
        if to == self.caret {
            return;
        }
        self.anchor = Some(to);
        self.delete_selection();
    }

    /// The selection's content with its styles (text runs, tabs and line
    /// breaks; pictures and other objects make it plain text only).
    pub fn selected_rich(&mut self) -> Option<RichClip> {
        let (a, b) = self.selection()?;
        let text = self.selected_text();
        let (ia, ib) = (self.index_of(&a.path), self.index_of(&b.path));
        let mut paras = Vec::new();
        for i in ia..=ib {
            let p = self.order[i].clone();
            let para = self.doc.para(&p)?;
            let (from, to) = (if i == ia { a.off } else { 0 }, if i == ib { b.off } else { para.len() });
            let runs = para.slice(from, to.max(from));
            if runs.iter().any(|r| matches!(r.kind, RunKind::Picture(_) | RunKind::Object { .. })) {
                return None;
            }
            paras.push(runs);
        }
        Some(RichClip { text, paras, styles: self.doc.char_styles.clone() })
    }

    /// Pastes content copied with `selected_rich`, keeping its styles.
    pub fn insert_rich(&mut self, clip: &RichClip) {
        self.begin(false);
        self.delete_selection_inner();
        self.anchor = None;
        for (i, runs) in clip.paras.iter().enumerate() {
            if i > 0 {
                self.split_here();
            }
            for r in runs {
                let style = clip.styles.get(r.cs).cloned().unwrap_or_default();
                let cs = intern(&mut self.doc.char_styles, style);
                let n = r.len();
                if let Some(p) = self.doc.para_mut(&self.caret.path) {
                    p.insert_run(self.caret.off, Run { kind: r.kind.clone(), cs });
                    self.caret.off += n;
                }
            }
        }
        self.pending_style = None;
        self.changed();
        self.refresh_order();
    }

    /// Tab and Shift+Tab in a table: to the next or previous cell; Tab in
    /// the last cell adds a row. Returns false outside tables.
    pub fn next_cell(&mut self, back: bool) -> bool {
        let Some((tp, ci)) = self.table_here() else { return false };
        self.refresh_order();
        let in_cell = |p: &ParaPath, c: usize| p.0.len() > tp.len() + 1 && p.0[..tp.len()] == tp[..] && p.0[tp.len()] == c;
        let target = if back {
            if ci == 0 {
                return true;
            }
            self.order.iter().find(|p| in_cell(p, ci - 1)).cloned()
        } else {
            let n = self.table_mut(&tp).map(|t| t.cells.len()).unwrap_or(0);
            if ci + 1 >= n {
                self.add_row(true);
                self.refresh_order();
            }
            self.order.iter().find(|p| in_cell(p, ci + 1)).cloned()
        };
        if let Some(p) = target {
            let n = self.para_len(&p);
            self.anchor = Some(Pos { path: p.clone(), off: 0 });
            self.caret = Pos { path: p, off: n };
            if n == 0 {
                self.anchor = None;
            }
            self.typing = false;
            self.pending_style = None;
        }
        true
    }

    /// Whether the selection covers the whole document.
    fn selects_all(&mut self) -> bool {
        let Some((a, b)) = self.selection() else { return false };
        self.refresh_order();
        let (Some(first), Some(last)) = (self.order.first().cloned(), self.order.last().cloned()) else { return false };
        a.off == 0 && a.path == first && b.path == last && b.off == self.para_len(&last)
    }

    /// The character style shown for the caret: with a selection, its
    /// first letter's (whichever way it was made); otherwise what typing uses.
    pub fn style_shown(&self) -> usize {
        // Paths sort in reading order, so the earlier end needs no lookup.
        let sel = self.anchor.as_ref().filter(|a| **a != self.caret).map(|a| {
            let c = &self.caret;
            if (&a.path, a.off) <= (&c.path, c.off) { (a.clone(), c.clone()) } else { (c.clone(), a.clone()) }
        });
        if let Some((a, b)) = sel {
            if let Some(p) = self.doc.para(&a.path) {
                let at = if a.path == b.path || a.off < p.len() { a.off + 1 } else { a.off };
                if let Some(s) = p.style_at(at.min(p.len().max(1))) {
                    return s;
                }
            }
        }
        self.style_here()
    }

    /// The character style typed text gets at the caret.
    pub fn style_here(&self) -> usize {
        if let Some(s) = self.pending_style.filter(|s| *s < self.doc.char_styles.len()) {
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
        if self.selects_all() {
            // Everything goes, tables and all: one empty paragraph per section.
            let (a, _) = self.selection().unwrap();
            let ps = self.doc.para(&a.path).map(|p| p.ps).unwrap_or(0);
            let cs = self.doc.para(&a.path).and_then(|p| p.style_at(1)).unwrap_or(0);
            for sec in &mut self.doc.sections {
                sec.blocks = vec![Block::Para(Para::new(ps))];
            }
            self.anchor = None;
            self.caret = Pos { path: ParaPath(vec![0, 0]), off: 0 };
            self.pending_style = Some(cs);
            self.version += 1;
            self.refresh_order();
            return true;
        }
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
        if typing && !self.joins(EditKind::Insert, text.chars().next()) {
            self.typing = false;
        }
        if typing {
            // The step's last letter decides where the next word starts.
            if let Some((_, _, last)) = &mut self.last_edit {
                *last = text.chars().last();
            }
        }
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
        let ps = p.ps;
        // A new paragraph does not inherit "page break before".
        let mut style = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
        if style.page_break_before {
            style.page_break_before = false;
            let at_start = self.caret.off == 0;
            let plain = intern(&mut self.doc.para_styles, style);
            let p = self.doc.para_mut(&path).unwrap();
            // Enter at the very start pushes the text down: the break stays with the text.
            if at_start {
                p.ps = plain;
                tail.ps = ps;
            } else {
                tail.ps = plain;
            }
        } else {
            tail.ps = ps;
        }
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
        if !self.paragraph_above_table() && !self.list_enter() {
            self.split_here();
        }
        self.changed();
    }

    /// Enter at the very start of a table's first cell, when nothing comes
    /// before the table in its section or cell: a paragraph goes above the
    /// table, so text can be written there.
    fn paragraph_above_table(&mut self) -> bool {
        let Some((tp, ci)) = self.table_here() else { return false };
        let p = &self.caret.path.0;
        if ci != 0 || self.caret.off != 0 || p[p.len() - 1] != 0 || tp[tp.len() - 1] != 0 {
            return false;
        }
        let ps = self.para_style_here();
        let (last, parent) = tp.split_last().unwrap();
        let Some(blocks) = self.doc.blocks_at_mut(parent) else { return false };
        blocks.insert(*last, Block::Para(Para::new(ps)));
        let mut np = parent.to_vec();
        np.push(*last);
        self.caret = Pos { path: ParaPath(np), off: 0 };
        self.version += 1;
        self.refresh_order();
        true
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
            if !self.joins(EditKind::Delete, None) {
                self.typing = false;
            }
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
            // A table before: an empty paragraph here (not the last one) can be removed.
            let parent = path.0[..depth].to_vec();
            let last_in_parent = self.doc.blocks_at(&parent).map(|b| b.len()).unwrap_or(0) == path.0[depth] + 1;
            if self.para_len(&path) == 0 && !last_in_parent {
                self.refresh_order();
                // The paragraph before in reading order (the table's last cell);
                // earlier paths do not change when a later block goes.
                let i = self.index_of(&path);
                let before = if i > 0 { Some(self.order[i - 1].clone()) } else { None };
                self.begin(false);
                if let Some(b) = self.doc.blocks_at_mut(&parent) {
                    b.remove(path.0[depth]);
                }
                self.changed();
                self.refresh_order();
                let p = before.filter(|p| self.doc.para(p).is_some()).unwrap_or_else(|| path.clone());
                self.caret = Pos { off: self.para_len(&p), path: p };
                self.clamp();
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
            if !self.joins(EditKind::Delete, None) {
                self.typing = false;
            }
            self.begin(true);
            let off = self.caret.off;
            if let Some(p) = self.doc.para_mut(&self.caret.path) {
                p.delete(off, off + 1);
            }
            self.changed();
            return;
        }
        let path = self.caret.path.clone();
        let depth = path.0.len() - 1;
        let next_is_para = self.doc.blocks_at(&path.0[..depth]).is_some_and(|b| matches!(b.get(path.0[depth] + 1), Some(Block::Para(_))));
        if !next_is_para {
            return;
        }
        self.begin(false);
        self.join_next(&path);
        self.changed();
        self.refresh_order();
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
            // What is typed next starts a new undo step.
            self.typing = false;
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
        let q = fold(q);
        self.refresh_order();
        let n = self.order.len();
        let start = self.index_of(&self.caret.path.clone());
        let from_off = self.caret.off;
        for k in 0..=n {
            let i = (start + k) % n.max(1);
            let path = self.order[i].clone();
            let Some(p) = self.doc.para(&path) else { continue };
            let text = fold(&p.plain_text());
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
        if !q.is_empty() && fold(&self.selected_text()) == fold(q) {
            if with.is_empty() {
                self.delete_selection();
            } else {
                self.insert(with);
            }
        }
        self.find_next(q)
    }

    /// Replaces every occurrence; returns how many.
    pub fn replace_all(&mut self, q: &str, with: &str) -> usize {
        if q.is_empty() {
            return 0;
        }
        let ql = fold(q);
        self.refresh_order();
        // Nothing to do leaves the undo and redo history alone.
        let any = self.order.iter().any(|p| self.doc.para(p).is_some_and(|p| find_chars(&fold(&p.plain_text()), &ql, 0, usize::MAX).is_some()));
        if !any {
            return 0;
        }
        self.begin(false);
        let mut count = 0;
        for path in self.order.clone() {
            // Search on after each replacement, so a replacement that contains
            // the query is not found again.
            let mut from = 0;
            loop {
                let Some(p) = self.doc.para(&path) else { break };
                let text = fold(&p.plain_text());
                let Some(pos) = find_chars(&text, &ql, from, usize::MAX) else { break };
                let cs = p.style_at(pos + 1).unwrap_or(0);
                let p = self.doc.para_mut(&path).unwrap();
                p.delete(pos, pos + ql.len());
                from = pos + insert_with_breaks(p, pos, with, cs);
                count += 1;
            }
        }
        self.anchor = None;
        self.changed();
        self.clamp();
        count
    }

    /// The table the caret is in (innermost) and the caret's cell index.
    fn table_here(&self) -> Option<(Vec<usize>, usize)> {
        let p = &self.caret.path.0;
        if p.len() < 4 {
            return None;
        }
        let parent = &p[..p.len() - 1];
        Some((parent[..parent.len() - 1].to_vec(), parent[parent.len() - 1]))
    }

    fn table_mut(&mut self, tpath: &[usize]) -> Option<&mut Table> {
        let (last, parent) = tpath.split_last()?;
        match self.doc.blocks_at_mut(parent)?.get_mut(*last)? {
            Block::Table(t) => Some(t),
            _ => None,
        }
    }

    pub fn in_table(&self) -> bool {
        self.table_here().is_some()
    }

    /// Puts a picture at the caret (in place of the selection), as one character.
    /// Returns its index in `doc.images`.
    pub fn insert_picture(&mut self, bytes: Vec<u8>, ext: &str, width: f32, height: f32) -> usize {
        self.begin(false);
        self.delete_selection_inner();
        let style = self.style_here();
        let image = self.doc.images.len();
        self.doc.images.push(Image { bytes, ext: ext.to_string() });
        if let Some(p) = self.doc.para_mut(&self.caret.path) {
            p.insert_run(self.caret.off, Run { kind: RunKind::Picture(Picture { image, width, height }), cs: style });
            self.caret.off += 1;
        }
        self.anchor = None;
        self.changed();
        self.refresh_order();
        image
    }

    /// Room for a picture where the caret is: the text width (a cell's, in a table).
    pub fn room_here(&self) -> f32 {
        let p = &self.caret.path.0;
        if let Some((tp, _)) = self.table_here()
            && let Some((last, parent)) = tp.split_last()
            && let Some(Block::Table(t)) = self.doc.blocks_at(parent).and_then(|b| b.get(*last))
            && let Some(cell) = t.cells.get(p[p.len() - 2])
        {
            let w: f32 = t.col_widths.iter().skip(cell.col).take(cell.cols).sum();
            return (w - cell.margin[0] - cell.margin[1]).max(20.0);
        }
        self.doc.sections[p[0]].page.text_width()
    }

    /// Changes the paper and margins of the caret's section, or of every section.
    pub fn set_page(&mut self, page: Page, all: bool) {
        self.begin(false);
        let here = self.caret.path.0[0];
        for (i, sec) in self.doc.sections.iter_mut().enumerate() {
            if all || i == here {
                sec.page = page.clone();
            }
        }
        self.changed();
    }

    /// Starts a new page at the caret: what follows goes to the next page.
    /// Not inside a table; returns false there.
    pub fn page_break(&mut self) -> bool {
        if self.in_table() {
            return false;
        }
        self.begin(false);
        self.delete_selection_inner();
        self.split_here();
        let path = self.caret.path.clone();
        if let Some(ps) = self.doc.para(&path).map(|p| p.ps) {
            let mut style = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
            style.page_break_before = true;
            let ps = intern(&mut self.doc.para_styles, style);
            if let Some(p) = self.doc.para_mut(&path) {
                p.ps = ps;
            }
        }
        self.anchor = None;
        self.changed();
        self.refresh_order();
        true
    }

    /// Puts a new table after the caret's paragraph, as wide as the text.
    pub fn insert_table(&mut self, rows: usize, cols: usize) {
        let (rows, cols) = (rows.clamp(1, 200), cols.clamp(1, 60));
        self.begin(false);
        let path = self.caret.path.0.clone();
        let depth = path.len() - 1;
        let width = if path.len() >= 4 { 200.0 } else { self.doc.sections[path[0]].page.text_width() };
        let bf = intern(&mut self.doc.border_fills, BorderFill { left: Border::solid(0.4), right: Border::solid(0.4), top: Border::solid(0.4), bottom: Border::solid(0.4), fill: None });
        let ps = self.para_style_here();
        let mut cells = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                cells.push(Cell { row: r, col: c, rows: 1, cols: 1, blocks: vec![Block::Para(Para::new(ps))], bf, valign: VAlign::Center, margin: [1.4, 1.4, 1.4, 1.4] });
            }
        }
        let t = Table { col_widths: vec![width / cols as f32; cols], row_heights: vec![20.0; rows], cells, align: Align::Left, out_margin: [0.0, 0.0, 3.0, 3.0], repeat_header: false, inline: false };
        let parent = path[..depth].to_vec();
        let idx = path[depth];
        if let Some(blocks) = self.doc.blocks_at_mut(&parent) {
            blocks.insert(idx + 1, Block::Table(t));
            if !matches!(blocks.get(idx + 2), Some(Block::Para(_))) {
                blocks.insert(idx + 2, Block::Para(Para::new(ps)));
            }
        }
        let mut cp = parent.clone();
        cp.extend([idx + 1, 0, 0]);
        self.caret = Pos { path: ParaPath(cp), off: 0 };
        self.anchor = None;
        self.changed();
        self.refresh_order();
    }

    /// Puts the table's cells back in reading order (row, then column), moving
    /// the caret and anchor with their cells. New cells are added at the end,
    /// and both the caret's walk and saving follow this order.
    fn sort_cells(&mut self, tp: &[usize]) {
        let Some(t) = self.table_mut(tp) else { return };
        let mut order: Vec<usize> = (0..t.cells.len()).collect();
        order.sort_by_key(|&i| (t.cells[i].row, t.cells[i].col));
        let mut new_of = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            new_of[old] = new;
        }
        let mut cells: Vec<Option<Cell>> = std::mem::take(&mut t.cells).into_iter().map(Some).collect();
        t.cells = order.iter().map(|&i| cells[i].take().unwrap()).collect();
        let d = tp.len();
        let fix = |p: &mut Pos| {
            if p.path.0.len() > d && p.path.0[..d] == *tp {
                if let Some(&n) = new_of.get(p.path.0[d]) {
                    p.path.0[d] = n;
                }
            }
        };
        fix(&mut self.caret);
        if let Some(a) = &mut self.anchor {
            fix(a);
        }
    }

    /// Adds a row below (or above) the caret's cell.
    pub fn add_row(&mut self, below: bool) {
        let Some((tp, ci)) = self.table_here() else { return };
        self.begin(false);
        let ps = self.para_style_here();
        let Some(t) = self.table_mut(&tp) else { return };
        let c = t.cells[ci].clone();
        let at = if below { c.row + c.rows } else { c.row };
        let cols = t.col_widths.len();
        // Cells crossing the new row's line grow; others below move down.
        let mut covered = vec![false; cols];
        for cell in &mut t.cells {
            if cell.row >= at {
                cell.row += 1;
            } else if cell.row + cell.rows > at {
                cell.rows += 1;
                for k in cell.col..(cell.col + cell.cols).min(cols) {
                    covered[k] = true;
                }
            }
        }
        let template_row = if below { at.saturating_sub(1) } else { at + 1 };
        for col in 0..cols {
            if covered[col] {
                continue;
            }
            let like = t.cells.iter().find(|x| x.row <= template_row && template_row < x.row + x.rows && x.col <= col && col < x.col + x.cols).cloned();
            let (bf, valign, margin) = like.map(|l| (l.bf, l.valign, l.margin)).unwrap_or((c.bf, c.valign, c.margin));
            t.cells.push(Cell { row: at, col, rows: 1, cols: 1, blocks: vec![Block::Para(Para::new(ps))], bf, valign, margin });
        }
        let h = t.row_heights.get(c.row).copied().unwrap_or(20.0).min(30.0);
        t.row_heights.insert(at.min(t.row_heights.len()), h);
        self.sort_cells(&tp);
        self.changed();
        self.refresh_order();
        self.clamp();
    }

    /// Adds a column right (or left) of the caret's cell, taking its width from that column.
    pub fn add_col(&mut self, right: bool) {
        let Some((tp, ci)) = self.table_here() else { return };
        self.begin(false);
        let ps = self.para_style_here();
        let Some(t) = self.table_mut(&tp) else { return };
        let c = t.cells[ci].clone();
        let at = if right { c.col + c.cols } else { c.col };
        let rows = t.rows();
        let mut covered = vec![false; rows];
        for cell in &mut t.cells {
            if cell.col >= at {
                cell.col += 1;
            } else if cell.col + cell.cols > at {
                cell.cols += 1;
                for k in cell.row..(cell.row + cell.rows).min(rows) {
                    covered[k] = true;
                }
            }
        }
        for row in 0..rows {
            if !covered[row] {
                t.cells.push(Cell { row, col: at, rows: 1, cols: 1, blocks: vec![Block::Para(Para::new(ps))], bf: c.bf, valign: c.valign, margin: c.margin });
            }
        }
        // Split the source column's width so the table keeps its size.
        let src = c.col.min(t.col_widths.len() - 1);
        let half = t.col_widths[src] / 2.0;
        t.col_widths[src] = half;
        t.col_widths.insert(at.min(t.col_widths.len()), half);
        self.sort_cells(&tp);
        self.changed();
        self.refresh_order();
        self.clamp();
    }

    /// Deletes the caret's row (the whole table when it is the last one).
    pub fn delete_row(&mut self) {
        let Some((tp, ci)) = self.table_here() else { return };
        self.begin(false);
        let Some(t) = self.table_mut(&tp) else { return };
        let r = t.cells[ci].row;
        if t.rows() <= 1 {
            return self.delete_table_at(tp);
        }
        t.cells.retain(|c| !(c.row == r && c.rows == 1));
        for c in &mut t.cells {
            if c.row > r {
                c.row -= 1;
            } else if c.row + c.rows > r {
                c.rows -= 1;
            }
        }
        t.row_heights.remove(r);
        self.after_table_change(tp);
    }

    pub fn delete_col(&mut self) {
        let Some((tp, ci)) = self.table_here() else { return };
        self.begin(false);
        let Some(t) = self.table_mut(&tp) else { return };
        let col = t.cells[ci].col;
        if t.col_widths.len() <= 1 {
            return self.delete_table_at(tp);
        }
        t.cells.retain(|c| !(c.col == col && c.cols == 1));
        for c in &mut t.cells {
            if c.col > col {
                c.col -= 1;
            } else if c.col + c.cols > col {
                c.cols -= 1;
            }
        }
        t.col_widths.remove(col);
        self.after_table_change(tp);
    }

    pub fn delete_table(&mut self) {
        let Some((tp, _)) = self.table_here() else { return };
        self.begin(false);
        self.delete_table_at(tp);
    }

    fn delete_table_at(&mut self, tp: Vec<usize>) {
        let (last, parent) = tp.split_last().unwrap();
        if let Some(blocks) = self.doc.blocks_at_mut(parent) {
            blocks.remove(*last);
            if blocks.is_empty() || !matches!(blocks.get(*last), Some(Block::Para(_))) {
                blocks.insert(*last, Block::Para(Para::new(0)));
            }
        }
        let mut p = tp.clone();
        let n = p.len();
        p[n - 1] = *last;
        self.caret = Pos { path: ParaPath(p), off: 0 };
        self.anchor = None;
        self.changed();
        self.refresh_order();
        self.clamp();
    }

    fn after_table_change(&mut self, tp: Vec<usize>) {
        self.anchor = None;
        self.sort_cells(&tp);
        self.changed();
        self.refresh_order();
        if self.doc.para(&self.caret.path).is_none() {
            let first = self.order.iter().find(|p| p.0.starts_with(&tp)).cloned();
            if let Some(f) = first {
                self.caret = Pos { path: f, off: 0 };
            }
        }
        self.clamp();
    }

    /// Whether the document reads the same as when opened or saved. Styles
    /// are only ever added to the tables, so the same text pointing at the
    /// same entries of the old tables is the same document.
    fn same_as_clean(&self) -> bool {
        let (d, c) = (&self.doc, &self.clean);
        d.sections == c.sections
            && d.char_styles.starts_with(&c.char_styles)
            && d.para_styles.starts_with(&c.para_styles)
            && d.border_fills.starts_with(&c.border_fills)
            && d.images.starts_with(&c.images)
    }

    /// A document that has never been saved anywhere (a recovered copy):
    /// changed, whatever is done to it, until saved.
    pub fn mark_unsaved(&mut self) {
        self.clean = Document::default();
        self.dirty = true;
    }

    /// Marks the document as saved.
    pub fn saved(&mut self) {
        self.clean = self.doc.clone();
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

/// Letters and digits make words (Hangul included); other marks group by themselves.
fn word_class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

/// The first match of `q` in `text` starting at `from`, starting before `until`.
/// Case folding that keeps one char per char, so positions stay the same.
fn fold(s: &str) -> Vec<char> {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

/// Inserts `text` with tabs as tab runs and newlines as line breaks; returns its length.
fn insert_with_breaks(p: &mut Para, at: usize, text: &str, cs: usize) -> usize {
    let mut off = at;
    let mut piece = String::new();
    let flush = |p: &mut Para, off: &mut usize, piece: &mut String| {
        if !piece.is_empty() {
            p.insert_text(*off, piece, cs);
            *off += piece.chars().count();
            piece.clear();
        }
    };
    for c in text.chars() {
        match c {
            '\t' | '\n' => {
                flush(p, &mut off, &mut piece);
                p.insert_run(off, Run { kind: if c == '\t' { RunKind::Tab } else { RunKind::LineBreak }, cs });
                off += 1;
            }
            '\r' => {}
            _ => piece.push(c),
        }
    }
    flush(p, &mut off, &mut piece);
    off - at
}

fn find_chars(text: &[char], q: &[char], from: usize, until: usize) -> Option<usize> {
    let last = text.len().checked_sub(q.len())?;
    (from..=last).find(|&i| (i < until || until >= text.len()) && text[i..i + q.len()] == *q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_and_find_edge_cases() {
        let mut e = ed("a a a");
        assert_eq!(e.replace_all("a", "aa"), 3);
        assert_eq!(text(&e), "aa aa aa\n");
        let mut e = ed("ab ab");
        e.caret.off = 0;
        e.find_next("ab");
        e.replace_next("ab", "");
        assert_eq!(text(&e), " ab\n");
        let mut e = ed("İİİİ ab");
        e.caret.off = 0;
        assert!(e.find_next("ab"));
        assert_eq!((e.anchor.clone().unwrap().off, e.caret.off), (5, 7));
        // No match: redo survives.
        let mut e = ed("x");
        e.newline();
        e.undo();
        assert_eq!(e.replace_all("zz", "y"), 0);
        e.caret.off = 1;
        e.delete();
        assert!(e.redo());
    }

    /// A font chosen before typing is used for what is typed, also after
    /// clicking back into the page at the same place; moving elsewhere drops it.
    #[test]
    fn font_chosen_before_typing_sticks() {
        let mut e = Editor::new(Document::blank());
        let here = e.caret.clone();
        e.restyle(&|s| s.font = "뚝딱체".into());
        e.set_caret(here.clone(), false);
        e.insert("가");
        let font = |e: &Editor| e.doc.char_styles[e.style_here()].font.clone();
        assert_eq!(font(&e), "뚝딱체");
        let mut e = ed("ab");
        e.caret.off = 2;
        e.restyle(&|s| s.font = "뚝딱체".into());
        e.set_caret(Pos { path: e.caret.path.clone(), off: 0 }, false);
        assert_ne!(font(&e), "뚝딱체");
    }

    /// Typing and then deleting it all, or undoing it, leaves nothing to save.
    #[test]
    fn back_to_the_saved_text_is_not_a_change() {
        let mut e = Editor::new(Document::blank());
        e.insert("안녕");
        assert!(e.dirty);
        e.backspace();
        e.backspace();
        assert!(!e.dirty);
        e.insert("가");
        e.undo();
        assert!(!e.dirty);
        e.restyle(&|s| s.font = "뚝딱체".into());
        e.insert("나");
        e.saved();
        e.backspace();
        assert!(e.dirty);
    }

    #[test]
    fn enter_does_not_copy_page_break() {
        let mut e = ed("제목");
        e.restyle_paras(&|p| p.page_break_before = true);
        e.newline();
        let ps = |e: &Editor, i: usize| match &e.doc.sections[0].blocks[i] {
            Block::Para(p) => e.doc.para_styles[p.ps].page_break_before,
            _ => panic!(),
        };
        assert!(ps(&e, 0));
        assert!(!ps(&e, 1));
    }

    #[test]
    fn add_page_puts_an_empty_page_after_this_one() {
        let texts = |e: &Editor| e.doc.sections[0].blocks.iter().filter_map(|b| if let Block::Para(p) = b { Some((p.plain_text(), e.doc.para_styles[p.ps].page_break_before)) } else { None }).collect::<Vec<_>>();
        // Two pages; the caret on the first. The new page goes between them.
        let mut e = ed("첫쪽둘째쪽");
        e.set_caret(Pos { path: ParaPath(vec![0, 0]), off: 2 }, false);
        assert!(e.page_break());
        e.set_caret(Pos { path: ParaPath(vec![0, 0]), off: 1 }, false);
        assert!(e.add_page(Some(Pos { path: ParaPath(vec![0, 1]), off: 0 })));
        assert_eq!(texts(&e), vec![("첫쪽".to_string(), false), (String::new(), true), ("둘째쪽".to_string(), true)]);
        assert_eq!(e.caret.path.0, vec![0, 1]);
        // On the last page: one more at the end.
        e.set_caret(Pos { path: ParaPath(vec![0, 2]), off: 0 }, false);
        e.add_page(None);
        assert_eq!(texts(&e).len(), 4);
        assert_eq!(texts(&e)[3], (String::new(), true));
        assert_eq!(e.caret.path.0, vec![0, 3]);
        // A paragraph running onto the next page is cut where that page begins.
        let mut e = ed("가나다라마바");
        e.add_page(Some(Pos { path: ParaPath(vec![0, 0]), off: 4 }));
        assert_eq!(texts(&e), vec![("가나다라".to_string(), false), (String::new(), true), ("마바".to_string(), true)]);
        // One step back undoes it all.
        e.undo();
        assert_eq!(texts(&e), vec![("가나다라마바".to_string(), false)]);
    }

    #[test]
    fn page_break_and_picture_survive_saving() {
        let mut e = ed("앞쪽뒤쪽");
        e.set_caret(Pos { path: ParaPath(vec![0, 0]), off: 2 }, false);
        assert!(e.page_break());
        assert_eq!(e.caret.path.0, vec![0, 1]);
        // A tiny real png, 2x1 pixels.
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 1, image::Rgba([255, 0, 0, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        e.insert_picture(png, "png", 40.0, 20.0);
        let dir = std::env::temp_dir();
        for ext in ["hwpx", "docx"] {
            let path = dir.join(format!("tt-insert-test.{ext}"));
            crate::entities::document::api::save(&e.doc, &path).unwrap();
            let d = crate::entities::document::api::open(&path).unwrap();
            let paras: Vec<&Para> = d.sections[0].blocks.iter().filter_map(|b| if let Block::Para(p) = b { Some(p) } else { None }).collect();
            assert_eq!(paras.len(), 2, "{ext}");
            assert_eq!(paras[0].plain_text(), "앞쪽", "{ext}");
            assert!(d.para_styles[paras[1].ps].page_break_before, "{ext}: page break kept");
            assert!(paras[1].runs.iter().any(|r| matches!(r.kind, RunKind::Picture(_))), "{ext}: picture kept");
            assert_eq!(d.images.len(), 1, "{ext}");
            let _ = std::fs::remove_file(path);
        }
        // Not inside a table.
        e.insert_table(1, 1);
        assert!(!e.page_break());
    }

    #[test]
    fn page_setup_survives_saving() {
        let mut e = ed("여백");
        let mm = 72.0 / 25.4;
        let page = Page { width: 297.0 * mm, height: 210.0 * mm, left: 12.7 * mm, right: 12.7 * mm, top: 25.4 * mm, bottom: 25.4 * mm, header: 10.0 * mm, footer: 10.0 * mm };
        e.set_page(page.clone(), true);
        for ext in ["hwpx", "docx"] {
            let path = std::env::temp_dir().join(format!("tt-page-test.{ext}"));
            crate::entities::document::api::save(&e.doc, &path).unwrap();
            let d = crate::entities::document::api::open(&path).unwrap();
            let got = &d.sections[0].page;
            for (a, b, what) in [(got.width, page.width, "width"), (got.height, page.height, "height"), (got.left, page.left, "left"), (got.right, page.right, "right"), (got.top, page.top, "top"), (got.bottom, page.bottom, "bottom")] {
                assert!((a - b).abs() < 0.5, "{ext} {what}: {a} vs {b}");
            }
            let _ = std::fs::remove_file(path);
        }
        e.undo();
        assert!((e.doc.sections[0].page.width - Page::default().width).abs() < 0.01 || e.doc.sections[0].page.width != page.width);
    }

    #[test]
    fn backspace_after_table_goes_to_the_table() {
        let mut e = ed("first");
        e.insert_table(1, 1);
        e.insert("cell");
        // Caret to the empty paragraph after the table, then add text after it.
        let after = ParaPath(vec![0, 2]);
        e.set_caret(Pos { path: after.clone(), off: 0 }, false);
        e.newline();
        e.insert("last");
        e.set_caret(Pos { path: after, off: 0 }, false);
        e.backspace();
        assert_eq!(e.caret.path, ParaPath(vec![0, 1, 0, 0]));
        assert_eq!(e.caret.off, 4);
    }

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
        let j = e.hanja_target().unwrap();
        assert_eq!((j.at.off, j.len, j.word), (3, 1, false));
        assert_eq!(j.list[0], "學");
        e.replace_text(&j.at, 1, "學");
        assert_eq!(text(&e), "우리 學\n");
        let j = e.hanja_target().unwrap();
        assert_eq!(j.list, vec!["학"]);
        e.replace_text(&j.at, 1, &j.list[0]);
        assert_eq!(text(&e), "우리 학\n");
    }

    #[test]
    fn hanja_takes_the_word_before_the_caret() {
        let mut e = ed("우리 대학");
        let j = e.hanja_target().unwrap();
        assert_eq!((j.at.off, j.len, j.word), (3, 2, true));
        assert_eq!(j.list[0], "大學");
        e.replace_text(&j.at, j.len, "大學");
        assert_eq!(text(&e), "우리 大學\n");
        assert_eq!(e.caret.off, 5);
        // And back.
        let j = e.hanja_target().unwrap();
        assert_eq!(j.list, vec!["대학"]);
    }

    #[test]
    fn english_and_wrong_mode_before_the_caret() {
        // An English word: Korean words for it.
        let mut e = ed("우리 school");
        let j = e.hanja_target().unwrap();
        assert!(j.english);
        assert_eq!((j.at.off, j.len, j.list[0].as_str()), (3, 6, "학교"));
        // Keys typed in English mode: the Hangul they make.
        let mut e = ed("우리 eogkr");
        let j = e.hanja_target().unwrap();
        assert_eq!(j.list, vec!["대학"]);
        // 한/영 고침, both ways.
        assert!(e.fix_input_mode());
        assert_eq!(text(&e), "우리 대학\n");
        let mut e = ed("ㅗ디ㅣㅐ");
        assert!(e.fix_input_mode());
        assert_eq!(text(&e), "hello\n");
    }

    #[test]
    fn translations_go_in_place_or_below() {
        let mut e = ed("안녕\n\n반가워");
        let segs = e.translation_segments(true);
        assert_eq!(segs.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), vec!["안녕", "반가워"]);
        let done: Vec<_> = segs.iter().cloned().zip(["Hello".to_string(), "Nice to meet you".to_string()]).collect();
        let mut below = ed("안녕\n\n반가워");
        e.apply_translation(&done, false);
        assert_eq!(text(&e), "Hello\n\nNice to meet you\n");
        below.apply_translation(&done, true);
        assert_eq!(text(&below), "안녕\nHello\n\n반가워\nNice to meet you\n");
        // One undo step takes it all back.
        assert!(e.undo());
        assert_eq!(text(&e), "안녕\n\n반가워\n");
        // Part of a paragraph.
        let mut e = ed("나는 학생이다");
        let p = e.caret.path.clone();
        e.set_caret(Pos { path: p.clone(), off: 3 }, false);
        e.set_caret(Pos { path: p, off: 6 }, true);
        let segs = e.translation_segments(false);
        assert_eq!((segs.len(), segs[0].text.as_str()), (1, "학생이"));
        e.apply_translation(&[(segs[0].clone(), "student".into())], false);
        assert_eq!(text(&e), "나는 student다\n");
    }

    #[test]
    fn hanja_goes_through_the_selected_letters() {
        let mut e = ed("우리 대학");
        let p = e.caret.path.clone();
        e.set_caret(Pos { path: p.clone(), off: 2 }, false);
        e.set_caret(Pos { path: p.clone(), off: 5 }, true);
        // " 대학" is no word: letter by letter, passing over the space.
        let j = e.hanja_target().unwrap();
        assert_eq!((j.at.off, j.end, j.word), (3, 5, false));
        e.replace_text(&j.at, 1, "大");
        let j = e.hanja_next(&p, j.at.off + 1, j.end).unwrap();
        assert_eq!(j.at.off, 4);
        e.replace_text(&j.at, 1, "學");
        assert_eq!(text(&e), "우리 大學\n");
        assert!(e.hanja_next(&p, 5, 5).is_none());
        // Selecting just the word offers it whole.
        e.set_caret(Pos { path: p.clone(), off: 3 }, false);
        e.set_caret(Pos { path: p.clone(), off: 5 }, true);
        assert!(e.hanja_target().unwrap().word);
    }

    #[test]
    fn lists_continue_and_end_with_enter() {
        let mut e = ed("사과");
        e.toggle_list(ListKind::Number);
        assert_eq!(text(&e), "1. 사과\n");
        assert_eq!(e.caret.off, 5);
        e.newline();
        e.insert("배");
        assert_eq!(text(&e), "1. 사과\n2. 배\n");
        e.newline();
        e.newline(); // an empty item ends the list
        e.insert("끝");
        assert_eq!(text(&e), "1. 사과\n2. 배\n끝\n");
        // A new item in the middle renumbers the rest.
        e.caret = Pos { path: ParaPath(vec![0, 0]), off: 5 };
        e.newline();
        e.insert("귤");
        assert_eq!(text(&e), "1. 사과\n2. 귤\n3. 배\n끝\n");
        // Toggling again takes the marks off.
        e.select_all();
        e.caret = Pos { path: ParaPath(vec![0, 2]), off: 4 };
        e.toggle_list(ListKind::Number);
        assert_eq!(text(&e), "사과\n귤\n배\n끝\n");
        let mut b = ed("점");
        b.toggle_list(ListKind::Bullet);
        b.newline();
        assert_eq!(text(&b), "• 점\n• \n");
    }

    #[test]
    fn para_kinds_clear_format_and_find_prev() {
        let mut e = ed("제목\n본문 본문");
        e.caret = Pos { path: ParaPath(vec![0, 0]), off: 1 };
        e.set_para_kind(1);
        assert_eq!(e.para_kind_here(), Some(1));
        e.anchor = Some(Pos { path: ParaPath(vec![0, 0]), off: 0 });
        e.caret.off = 2;
        e.clear_format();
        assert_eq!(e.para_kind_here(), Some(0));
        e.caret = Pos { path: ParaPath(vec![0, 1]), off: 5 };
        e.anchor = None;
        assert!(e.find_prev("본문"));
        assert_eq!(e.selection().map(|(a, _)| a.off), Some(3));
        assert!(e.find_prev("본문"));
        assert_eq!(e.selection().map(|(a, _)| a.off), Some(0));
        assert!(e.find_prev("본문"), "wraps around");
        assert_eq!(e.selection().map(|(a, _)| a.off), Some(3));
    }

    #[test]
    fn merge_and_split_cells() {
        let mut e = Editor::new(Document::blank());
        e.insert_table(2, 2);
        e.insert("가");
        assert!(e.next_cell(false));
        e.insert("나");
        let tp = e.caret.path.0[..2].to_vec();
        let first = Pos { path: ParaPath([tp.clone(), vec![0, 0]].concat()), off: 0 };
        e.anchor = Some(first);
        assert!(e.merge_cells());
        let t = match &e.doc.sections[0].blocks[1] { Block::Table(t) => t.clone(), _ => panic!() };
        assert_eq!((t.cells.len(), t.cells[0].cols), (3, 2));
        assert!(e.doc.plain_text().contains("가") && e.doc.plain_text().contains("나"));
        assert!(e.split_cell());
        let t = match &e.doc.sections[0].blocks[1] { Block::Table(t) => t.clone(), _ => panic!() };
        assert_eq!(t.cells.len(), 4);
    }

    #[test]
    fn header_footer_and_letter_count() {
        let mut e = ed("x");
        e.set_header_footer("회사 문서", "", PageNumPos::BottomCenter);
        assert_eq!(e.header_footer(), ("회사 문서".into(), String::new(), PageNumPos::BottomCenter));
        assert!(e.dirty);
        assert_eq!(count_letters("가 나\n다"), (4, 3));
    }

    /// Typed text undoes word by word, and typing and deleting are separate steps.
    #[test]
    fn undo_goes_word_by_word() {
        let mut e = Editor::new(Document::blank());
        for c in "가나 다라 마".chars() {
            e.insert(&c.to_string());
        }
        e.backspace();
        e.undo();
        assert_eq!(text(&e), "가나 다라 마\n");
        e.undo();
        assert_eq!(text(&e), "가나 다라 \n");
        e.undo();
        assert_eq!(text(&e), "가나 \n");
        e.undo();
        assert_eq!(text(&e), "\n");
    }

    #[test]
    fn words_left_right_and_ctrl_backspace() {
        let mut e = ed("뚝딱 문서, 만들기");
        e.caret.off = 0;
        e.word_right(false);
        assert_eq!(e.caret.off, 3);
        e.word_right(false);
        assert_eq!(e.caret.off, 5);
        e.word_right(false);
        assert_eq!(e.caret.off, 7);
        e.word_left(false);
        assert_eq!(e.caret.off, 5);
        e.caret.off = 10;
        e.delete_word(false);
        assert_eq!(text(&e), "뚝딱 문서, \n");
        e.caret.off = 0;
        e.delete_word(true);
        assert_eq!(text(&e), "문서, \n");
    }

    #[test]
    fn tab_moves_through_cells_and_adds_a_row() {
        let mut e = Editor::new(Document::blank());
        e.insert_table(1, 2);
        e.insert("가");
        assert!(e.next_cell(false));
        assert_eq!(e.caret.path.0[2], 1);
        assert!(e.next_cell(false));
        assert_eq!(e.caret.path.0[2], 2, "a new row's first cell");
        assert!(e.next_cell(true));
        assert!(e.next_cell(true));
        assert_eq!((e.caret.path.0[2], e.selection().map(|(a, b)| (a.off, b.off))), (0, Some((0, 1))));
        let mut plain = ed("x");
        assert!(!plain.next_cell(false));
    }

    #[test]
    fn select_all_delete_leaves_one_empty_paragraph() {
        let mut e = ed("위");
        e.insert_table(2, 2);
        e.insert("칸");
        e.select_all();
        e.delete_selection();
        assert_eq!(e.doc.sections[0].blocks.len(), 1);
        assert_eq!(text(&e), "\n");
    }

    #[test]
    fn enter_before_a_leading_table_makes_room_above() {
        let mut e = Editor::new(Document::blank());
        e.insert_table(1, 1);
        e.doc.sections[0].blocks.remove(0);
        e.caret = Pos { path: ParaPath(vec![0, 0, 0, 0]), off: 0 };
        e.refresh_order();
        e.newline();
        assert!(matches!(e.doc.sections[0].blocks[0], Block::Para(_)));
        assert_eq!(e.caret.path, ParaPath(vec![0, 0]));
    }

    #[test]
    fn copy_paste_keeps_styles_and_backward_selection_shows_its_style() {
        let mut e = ed("보통 굵게");
        e.anchor = Some(Pos { path: e.caret.path.clone(), off: 3 });
        e.restyle(&|s| s.bold = true);
        // Selected right to left: the toolbar shows the selected letters' style.
        e.anchor = Some(Pos { path: e.caret.path.clone(), off: 5 });
        e.caret.off = 3;
        assert!(e.doc.char_styles[e.style_shown()].bold);
        let clip = e.selected_rich().unwrap();
        e.set_caret(Pos { path: e.caret.path.clone(), off: 0 }, false);
        e.insert_rich(&clip);
        assert_eq!(text(&e), "굵게보통 굵게\n");
        let p = e.doc.para(&e.caret.path).unwrap();
        assert!(e.doc.char_styles[p.style_at(1).unwrap()].bold);
        assert!(!e.doc.char_styles[p.style_at(3).unwrap()].bold);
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
    fn table_rows_and_columns() {
        let mut e = ed("앞");
        e.insert_table(2, 3);
        assert_eq!(e.caret.path, ParaPath(vec![0, 1, 0, 0]));
        e.insert("칸");
        let t = |e: &Editor| match &e.doc.sections[0].blocks[1] {
            Block::Table(t) => t.clone(),
            _ => panic!(),
        };
        assert_eq!((t(&e).rows(), t(&e).col_widths.len(), t(&e).cells.len()), (2, 3, 6));
        e.add_row(true);
        assert_eq!((t(&e).rows(), t(&e).cells.len()), (3, 9));
        e.add_col(true);
        assert_eq!((t(&e).col_widths.len(), t(&e).cells.len()), (4, 12));
        let w: f32 = t(&e).col_widths.iter().sum();
        assert!((w - e.doc.sections[0].page.text_width()).abs() < 0.1);
        e.delete_row();
        e.delete_col();
        assert_eq!((t(&e).rows(), t(&e).col_widths.len(), t(&e).cells.len()), (2, 3, 6));
        assert!(e.doc.para(&e.caret.path).is_some());
        e.delete_table();
        assert!(e.doc.sections[0].blocks.iter().all(|b| matches!(b, Block::Para(_))));
        assert_eq!(text(&e), "앞\n\n");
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
