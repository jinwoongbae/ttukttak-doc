//! More editing commands: lists, paragraph styles, clearing formats,
//! searching backwards, merging table cells, picture size, headers and
//! footers.

use super::*;

/// Room the list mark takes: the text hangs this far in from it.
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
        } else if !english_only && crate::features::han_eng_fix::lib::is_hangul(last) {
            crate::features::han_eng_fix::lib::is_hangul
        } else {
            return None;
        };
        let start = (0..off).rev().take_while(|&i| same(chars[i])).last()?;
        Some((Pos { path: self.caret.path.clone(), off: start }, chars[start..off].iter().collect()))
    }

    /// 한/영 고침: the selection, or the word before the caret, typed in the
    /// wrong input mode, becomes what was meant. Whether anything changed.
    pub fn fix_input_mode(&mut self) -> bool {
        let Some((at, text)) = self.run_before_caret(false) else { return false };
        let fixed = crate::features::han_eng_fix::lib::fix(&text);
        if fixed == text {
            return false;
        }
        self.replace_text(&at, text.chars().count(), &fixed);
        true
    }

    /// English before the caret (or selected), as a 한자 변환 step: the Korean
    /// it was meant to be if typed in the wrong mode, and Korean words for it.
    fn english_job(&mut self) -> Option<HanjaJob> {
        let (at, text) = self.run_before_caret(true)?;
        if !text.chars().all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '\'' || c == '-') || !text.chars().any(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        let mut list: Vec<String> = crate::features::hanja::lib::english_candidates(&text).into_iter().map(String::from).collect();
        let typed = crate::features::han_eng_fix::lib::keys_to_hangul(&text);
        if crate::features::han_eng_fix::lib::whole_syllables(&typed.replace(' ', "")) && !list.contains(&typed) {
            // Keys that make real Hangul and no English word: most likely the wrong mode.
            if list.is_empty() { list.insert(0, typed) } else { list.push(typed) }
        }
        let len = text.chars().count();
        (!list.is_empty()).then(|| HanjaJob { end: at.off + len, at, len, list, word: true, english: true })
    }
}

/// A stretch of one paragraph to translate.
#[derive(Clone, Debug)]
pub struct Segment {
    pub path: ParaPath,
    pub from: usize,
    pub to: usize,
    pub text: String,
}

impl Editor {
    /// What to translate: the selected part of each paragraph, or (with
    /// nothing selected, or `whole`) every paragraph with text in it.
    pub fn translation_segments(&mut self, whole: bool) -> Vec<Segment> {
        let sel = if whole { None } else { self.selection() };
        let paths = self.paths().to_vec();
        let mut out = Vec::new();
        for p in paths {
            let Some(para) = self.doc.para(&p) else { continue };
            let n = para.len();
            let (from, to) = match &sel {
                None => (0, n),
                Some((a, b)) => {
                    let (ia, ib, ip) = (self.order.iter().position(|x| *x == a.path), self.order.iter().position(|x| *x == b.path), self.order.iter().position(|x| *x == p));
                    let (Some(ia), Some(ib), Some(ip)) = (ia, ib, ip) else { continue };
                    if ip < ia || ip > ib {
                        continue;
                    }
                    (if ip == ia { a.off } else { 0 }, if ip == ib { b.off.min(n) } else { n })
                }
            };
            let text: String = para.plain_text().chars().skip(from).take(to.saturating_sub(from)).collect();
            if !text.trim().is_empty() {
                out.push(Segment { path: p, from, to, text });
            }
        }
        out
    }

    /// Puts translations in, as one undo step: in place of the originals, or
    /// (`below`) as a new paragraph under each one.
    pub fn apply_translation(&mut self, done: &[(Segment, String)], below: bool) {
        if done.is_empty() {
            return;
        }
        self.begin(false);
        // From the end, so the places before stay where they are.
        for (seg, tr) in done.iter().rev() {
            let Some(p) = self.doc.para(&seg.path) else { continue };
            let n = p.len();
            if below {
                let cs = p.style_at(n).or_else(|| p.style_at(1)).unwrap_or(0);
                self.caret = Pos { path: seg.path.clone(), off: n };
                self.split_here();
                let at = self.caret.clone();
                if let Some(np) = self.doc.para_mut(&at.path) {
                    np.insert_text(0, tr, cs);
                }
            } else {
                let cs = p.style_at(seg.from + 1).unwrap_or(0);
                let p = self.doc.para_mut(&seg.path).unwrap();
                p.delete(seg.from, seg.to.min(n));
                p.insert_text(seg.from, tr, cs);
            }
        }
        self.anchor = None;
        let first = &done[0].0;
        self.caret = Pos { path: first.path.clone(), off: first.from };
        self.changed();
        self.refresh_order();
    }
}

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

/// The looks offered as paragraph styles: name, letter size, bold, space
/// before and after.
pub const PARA_KINDS: &[(&str, f32, bool, f32, f32)] = &[
    ("본문", 10.0, false, 0.0, 0.0),
    ("제목 1", 20.0, true, 12.0, 6.0),
    ("제목 2", 16.0, true, 10.0, 4.0),
    ("제목 3", 13.0, true, 8.0, 2.0),
];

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

    /// Selects the previous occurrence of `q` before the selection or caret (wrapping around).
    pub fn find_prev(&mut self, q: &str) -> bool {
        if q.is_empty() {
            return false;
        }
        let q = fold(q);
        self.refresh_order();
        let n = self.order.len();
        if n == 0 {
            return false;
        }
        let here = self.selection().map(|(a, _)| a).unwrap_or_else(|| self.caret.clone());
        let start = self.index_of(&here.path);
        for k in 0..=n {
            let i = (start + n - k % n) % n;
            let path = self.order[i].clone();
            let Some(p) = self.doc.para(&path) else { continue };
            let text = fold(&p.plain_text());
            // Matches that start before `limit`.
            let limit = if k == 0 { here.off } else { text.len() + 1 };
            let mut found = None;
            let mut from = 0;
            while let Some(pos) = find_chars(&text, &q, from, usize::MAX) {
                if pos >= limit || (k == n && pos < here.off) {
                    break;
                }
                found = Some(pos);
                from = pos + 1;
            }
            if let Some(pos) = found {
                self.anchor = Some(Pos { path: path.clone(), off: pos });
                self.caret = Pos { path, off: pos + q.len() };
                self.typing = false;
                return true;
            }
        }
        false
    }

    /// The table both ends of the selection are in, with their cell indices.
    fn selected_cells(&self) -> Option<(Vec<usize>, usize, usize)> {
        let (tp, cb) = self.table_here()?;
        let a = self.anchor.as_ref()?;
        let ap = &a.path.0;
        if ap.len() < tp.len() + 2 || ap[..tp.len()] != tp[..] {
            return None;
        }
        let ca = ap[tp.len()];
        Some((tp, ca, cb))
    }

    /// 칸 합치기: the cells the selection spans become one; their text is kept,
    /// one after another. Returns false when there is nothing to merge.
    pub fn merge_cells(&mut self) -> bool {
        let Some((tp, ca, cb)) = self.selected_cells() else { return false };
        if ca == cb {
            return false;
        }
        let Some(t) = self.table_mut(&tp) else { return false };
        let (a, b) = (&t.cells[ca], &t.cells[cb]);
        let (mut r0, mut c0) = (a.row.min(b.row), a.col.min(b.col));
        let (mut r1, mut c1) = ((a.row + a.rows).max(b.row + b.rows), (a.col + a.cols).max(b.col + b.cols));
        // Grow over merged cells that stick out of the box.
        loop {
            let mut grew = false;
            for c in &t.cells {
                let inside = c.row < r1 && c.row + c.rows > r0 && c.col < c1 && c.col + c.cols > c0;
                if inside && (c.row < r0 || c.col < c0 || c.row + c.rows > r1 || c.col + c.cols > c1) {
                    r0 = r0.min(c.row);
                    c0 = c0.min(c.col);
                    r1 = r1.max(c.row + c.rows);
                    c1 = c1.max(c.col + c.cols);
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        self.begin(false);
        let t = self.table_mut(&tp).unwrap();
        let inside: Vec<usize> = (0..t.cells.len()).filter(|&i| {
            let c = &t.cells[i];
            c.row >= r0 && c.row < r1 && c.col >= c0 && c.col < c1
        }).collect();
        let Some(&keep) = inside.iter().find(|&&i| t.cells[i].row == r0 && t.cells[i].col == c0) else { return false };
        let mut blocks = Vec::new();
        for &i in &inside {
            for b in std::mem::take(&mut t.cells[i].blocks) {
                // Empty paragraphs of the other cells do not pile up.
                if blocks.is_empty() || !matches!(&b, Block::Para(p) if p.is_empty()) {
                    blocks.push(b);
                }
            }
        }
        if blocks.is_empty() {
            blocks.push(Block::Para(Para::new(0)));
        }
        let k = &mut t.cells[keep];
        k.rows = r1 - r0;
        k.cols = c1 - c0;
        k.blocks = blocks;
        let mut n = 0;
        t.cells.retain(|_| {
            let i = n;
            n += 1;
            i == keep || !inside.contains(&i)
        });
        let new_keep = keep - inside.iter().filter(|&&i| i < keep).count();
        let mut cp = tp.clone();
        cp.extend([new_keep, 0]);
        self.anchor = None;
        self.caret = Pos { path: ParaPath(cp), off: 0 };
        self.changed();
        self.refresh_order();
        self.clamp();
        true
    }

    /// 칸 나누기: a merged cell back into single cells (its text stays in the
    /// first). Returns false when the caret's cell is not merged.
    pub fn split_cell(&mut self) -> bool {
        let Some((tp, ci)) = self.table_here() else { return false };
        let ps = self.para_style_here();
        let Some(t) = self.table_mut(&tp) else { return false };
        let c = t.cells[ci].clone();
        if c.rows == 1 && c.cols == 1 {
            return false;
        }
        self.begin(false);
        let t = self.table_mut(&tp).unwrap();
        t.cells[ci].rows = 1;
        t.cells[ci].cols = 1;
        for r in c.row..c.row + c.rows {
            for col in c.col..c.col + c.cols {
                if (r, col) != (c.row, c.col) {
                    t.cells.push(Cell { row: r, col, rows: 1, cols: 1, blocks: vec![Block::Para(Para::new(ps))], ..c.clone() });
                }
            }
        }
        self.sort_cells(&tp);
        self.changed();
        self.refresh_order();
        self.clamp();
        true
    }

    /// The picture at `off` in paragraph `path`: its size.
    pub fn picture_at(&self, path: &ParaPath, off: usize) -> Option<(f32, f32)> {
        let para = self.doc.para(path)?;
        let mut pos = 0;
        for r in &para.runs {
            let n = r.len();
            if off >= pos && off < pos + n {
                return match &r.kind {
                    RunKind::Picture(p) => Some((p.width, p.height)),
                    _ => None,
                };
            }
            pos += n;
        }
        None
    }

    /// Resizes the picture at `off`; `first` starts an undo step (the first
    /// move of a drag), later moves join it.
    pub fn set_picture_size(&mut self, path: &ParaPath, off: usize, w: f32, h: f32, first: bool) {
        if first {
            self.begin(false);
        }
        let Some(para) = self.doc.para_mut(path) else { return };
        let mut pos = 0;
        for r in &mut para.runs {
            let n = r.len();
            if off >= pos && off < pos + n {
                if let RunKind::Picture(p) = &mut r.kind {
                    p.width = w.max(8.0);
                    p.height = h.max(8.0);
                }
                break;
            }
            pos += n;
        }
        self.changed();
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

impl Editor {
    /// Where 한자 변환 works, and the first thing to change there:
    /// - selected letters (in one paragraph): the whole of them as a word, if
    ///   the dictionary has it, or else letter by letter;
    /// - nothing selected: the longest word just before the caret, or else
    ///   the letter before it.
    pub fn hanja_target(&mut self) -> Option<HanjaJob> {
        if let Some(job) = self.english_job() {
            return Some(job);
        }
        if let Some((a, b)) = self.selection() {
            if a.path != b.path {
                return None;
            }
            let text: Vec<char> = self.doc.para(&a.path)?.plain_text().chars().collect();
            let word: String = text.get(a.off..b.off)?.iter().collect();
            if b.off - a.off >= 2 {
                let list = crate::features::hanja::lib::word_candidates(&word);
                if !list.is_empty() {
                    return Some(HanjaJob { at: a.clone(), len: b.off - a.off, list: list.into_iter().map(String::from).collect(), end: b.off, word: true, english: false });
                }
            }
            return self.hanja_next(&a.path, a.off, b.off);
        }
        let path = self.caret.path.clone();
        let off = self.caret.off;
        let text: Vec<char> = self.doc.para(&path)?.plain_text().chars().collect();
        for n in (2..=off.min(6)).rev() {
            let word: String = text[off - n..off].iter().collect();
            let list = crate::features::hanja::lib::word_candidates(&word);
            if !list.is_empty() {
                return Some(HanjaJob { at: Pos { path, off: off - n }, len: n, list: list.into_iter().map(String::from).collect(), end: off, word: true, english: false });
            }
        }
        self.hanja_next(&path, off.checked_sub(1)?, off)
    }

    /// The first letter in `from..to` of the paragraph that has 한자 (or a reading).
    pub fn hanja_next(&self, path: &ParaPath, from: usize, to: usize) -> Option<HanjaJob> {
        let text = self.doc.para(path)?.plain_text();
        text.chars().enumerate().skip(from).take(to.saturating_sub(from)).find_map(|(i, c)| {
            let list = crate::features::hanja::lib::candidates(c);
            (!list.is_empty()).then(|| HanjaJob { at: Pos { path: path.clone(), off: i }, len: 1, list: list.iter().map(|c| c.to_string()).collect(), end: to, word: false, english: false })
        })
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
