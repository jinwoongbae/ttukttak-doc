//! The document as the editor sees it, whatever file it came from.
//!
//! Lengths are in points (1/72 inch). Character and paragraph shapes live
//! in tables on the document and runs refer to them by index, as in HWP:
//! that keeps the file formats' own style lists easy to write back.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    pub const BLACK: Color = Color(0, 0, 0);
    pub const WHITE: Color = Color(255, 255, 255);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Hwp,
    Hwpx,
    Docx,
}

impl Format {
    pub fn from_path(p: &std::path::Path) -> Option<Format> {
        match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "hwp" => Some(Format::Hwp),
            "hwpx" => Some(Format::Hwpx),
            "docx" => Some(Format::Docx),
            _ => None,
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Format::Hwp => "hwp",
            Format::Hwpx => "hwpx",
            Format::Docx => "docx",
        }
    }
}

pub use crate::shared::lib::script::Script;

#[derive(Clone, Debug, PartialEq)]
pub struct CharStyle {
    /// Font name for Hangul text; `latin` for Latin letters and digits.
    /// Other scripts use the Hangul font (HWP keeps seven; two cover most text).
    pub font: String,
    pub latin: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Color,
    pub highlight: Option<Color>,
    /// -1 subscript, 0 normal, 1 superscript.
    pub vert: i8,
    /// Width in percent (장평).
    pub ratio: f32,
    /// Extra spacing in percent of the size (자간).
    pub spacing: f32,
}

impl Default for CharStyle {
    fn default() -> Self {
        CharStyle {
            font: "맑은 고딕".into(),
            latin: "맑은 고딕".into(),
            size: 10.0,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            color: Color::BLACK,
            highlight: None,
            vert: 0,
            ratio: 100.0,
            spacing: 0.0,
        }
    }
}

impl CharStyle {
    pub fn font_for(&self, s: Script) -> &str {
        match s {
            Script::Latin => &self.latin,
            _ => &self.font,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Justify,
    Left,
    Right,
    Center,
    /// Spread every line, the last too (HWP 배분).
    Distribute,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineSpacing {
    /// HWP: the line pitch is the font size times this percentage.
    Percent(f32),
    /// Word: the font's own line height times this factor.
    Multiple(f32),
    Exactly(f32),
    AtLeast(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParaStyle {
    pub align: Align,
    pub left: f32,
    pub right: f32,
    /// First line: positive indents it, negative hangs it.
    pub indent: f32,
    pub before: f32,
    pub after: f32,
    pub line: LineSpacing,
    pub page_break_before: bool,
    pub keep_with_next: bool,
    /// Break Korean only between words (어절) instead of between letters.
    pub keep_korean_words: bool,
    /// Tab stop interval.
    pub tab: f32,
}

impl Default for ParaStyle {
    fn default() -> Self {
        ParaStyle {
            align: Align::Justify,
            left: 0.0,
            right: 0.0,
            indent: 0.0,
            before: 0.0,
            after: 0.0,
            line: LineSpacing::Percent(160.0),
            page_break_before: false,
            keep_with_next: false,
            keep_korean_words: false,
            tab: 40.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LineKind {
    #[default]
    None,
    Solid,
    Dash,
    Dot,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub kind: LineKind,
    pub width: f32,
    pub color: Color,
}

impl Default for Border {
    fn default() -> Self {
        Border { kind: LineKind::None, width: 0.5, color: Color::BLACK }
    }
}

impl Border {
    pub fn solid(width: f32) -> Border {
        Border { kind: LineKind::Solid, width, color: Color::BLACK }
    }
    pub fn visible(&self) -> bool {
        self.kind != LineKind::None && self.width > 0.0
    }
}

/// Cell and table borders and background.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BorderFill {
    pub left: Border,
    pub right: Border,
    pub top: Border,
    pub bottom: Border,
    pub fill: Option<Color>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunKind {
    Text(String),
    Tab,
    LineBreak,
    Picture(Picture),
    /// Something we keep but cannot show yet, like an equation: drawn as a
    /// labelled box of its size.
    Object { label: String, width: f32, height: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub kind: RunKind,
    /// Index into `Document::char_styles`.
    pub cs: usize,
}

impl Run {
    pub fn text(s: impl Into<String>, cs: usize) -> Run {
        Run { kind: RunKind::Text(s.into()), cs }
    }
    /// How many caret positions the run spans.
    pub fn len(&self) -> usize {
        match &self.kind {
            RunKind::Text(t) => t.chars().count(),
            _ => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Index into `Document::images`.
    pub image: usize,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Para {
    pub runs: Vec<Run>,
    /// Index into `Document::para_styles`.
    pub ps: usize,
}

impl Para {
    pub fn new(ps: usize) -> Para {
        Para { runs: Vec::new(), ps }
    }

    pub fn len(&self) -> usize {
        self.runs.iter().map(Run::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        for r in &self.runs {
            match &r.kind {
                RunKind::Text(t) => s.push_str(t),
                RunKind::Tab => s.push('\t'),
                RunKind::LineBreak => s.push('\n'),
                _ => s.push('\u{FFFC}'),
            }
        }
        s
    }

    /// The character style in effect just before `at` (or the first one).
    pub fn style_at(&self, at: usize) -> Option<usize> {
        let mut pos = 0;
        let mut last = None;
        for r in &self.runs {
            let n = r.len();
            if at <= pos + n && at > pos {
                return Some(r.cs);
            }
            if pos >= at {
                return last.or(Some(r.cs));
            }
            last = Some(r.cs);
            pos += n;
        }
        last
    }

    /// Splits the run holding `at` so that a run boundary falls on it, and
    /// returns the index of the first run at or after `at`.
    pub fn split_runs_at(&mut self, at: usize) -> usize {
        let mut pos = 0;
        for i in 0..self.runs.len() {
            let n = self.runs[i].len();
            if at == pos {
                return i;
            }
            if at < pos + n {
                if let RunKind::Text(t) = &self.runs[i].kind {
                    let b = byte_of(t, at - pos);
                    let tail = t[b..].to_string();
                    let head = t[..b].to_string();
                    let cs = self.runs[i].cs;
                    self.runs[i].kind = RunKind::Text(head);
                    self.runs.insert(i + 1, Run::text(tail, cs));
                    return i + 1;
                }
                return i + 1;
            }
            pos += n;
        }
        self.runs.len()
    }

    pub fn insert_text(&mut self, at: usize, text: &str, cs: usize) {
        if text.is_empty() {
            return;
        }
        let i = self.split_runs_at(at);
        self.runs.insert(i, Run::text(text, cs));
        self.normalize();
    }

    pub fn insert_run(&mut self, at: usize, run: Run) {
        let i = self.split_runs_at(at);
        self.runs.insert(i, run);
    }

    pub fn delete(&mut self, from: usize, to: usize) {
        if from >= to {
            return;
        }
        let a = self.split_runs_at(from);
        let b = self.split_runs_at(to);
        self.runs.drain(a..b);
        self.normalize();
    }

    /// Cuts the paragraph at `at`; returns the tail as a new paragraph.
    pub fn split_off(&mut self, at: usize) -> Para {
        let i = self.split_runs_at(at);
        let tail = self.runs.split_off(i);
        Para { runs: tail, ps: self.ps }
    }

    pub fn append(&mut self, other: Para) {
        self.runs.extend(other.runs);
        self.normalize();
    }

    /// Runs `[from, to)` cut out as their own list.
    pub fn slice(&self, from: usize, to: usize) -> Vec<Run> {
        let mut p = self.clone();
        let b = p.split_runs_at(to);
        p.runs.truncate(b);
        let a = p.split_runs_at(from);
        p.runs.drain(..a);
        p.runs
    }

    /// Sets the character style of `[from, to)` with `f`, adding styles to
    /// `styles` as needed.
    pub fn restyle(&mut self, from: usize, to: usize, styles: &mut Vec<CharStyle>, f: &dyn Fn(&mut CharStyle)) {
        if from >= to {
            return;
        }
        let a = self.split_runs_at(from);
        let b = self.split_runs_at(to);
        for r in &mut self.runs[a..b] {
            let mut s = styles[r.cs].clone();
            f(&mut s);
            r.cs = intern(styles, s);
        }
        self.normalize();
    }

    /// Merges neighbouring text runs of the same style and drops empty ones.
    pub fn normalize(&mut self) {
        let mut out: Vec<Run> = Vec::with_capacity(self.runs.len());
        for r in self.runs.drain(..) {
            if let RunKind::Text(t) = &r.kind {
                if t.is_empty() {
                    continue;
                }
                if let Some(last) = out.last_mut() {
                    if last.cs == r.cs {
                        if let RunKind::Text(lt) = &mut last.kind {
                            lt.push_str(t);
                            continue;
                        }
                    }
                }
            }
            out.push(r);
        }
        self.runs = out;
    }
}

pub fn byte_of(s: &str, ch: usize) -> usize {
    s.char_indices().nth(ch).map(|(b, _)| b).unwrap_or(s.len())
}

/// Finds `s` in `list` or adds it; returns its index.
pub fn intern<T: PartialEq>(list: &mut Vec<T>, s: T) -> usize {
    if let Some(i) = list.iter().position(|x| *x == s) {
        return i;
    }
    list.push(s);
    list.len() - 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
    pub blocks: Vec<Block>,
    /// Index into `Document::border_fills`.
    pub bf: usize,
    pub valign: VAlign,
    /// Inner margin: left, right, top, bottom.
    pub margin: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub col_widths: Vec<f32>,
    /// Smallest height of each row.
    pub row_heights: Vec<f32>,
    pub cells: Vec<Cell>,
    pub align: Align,
    /// Gap kept around the table: left, right, top, bottom.
    pub out_margin: [f32; 4],
    pub repeat_header: bool,
    /// Whether it sits in a line of text like a big letter (HWP 글자처럼).
    pub inline: bool,
}

impl Table {
    pub fn width(&self) -> f32 {
        self.col_widths.iter().sum()
    }
    pub fn rows(&self) -> usize {
        self.row_heights.len()
    }
    pub fn cell_at(&self, row: usize, col: usize) -> Option<usize> {
        self.cells.iter().position(|c| row >= c.row && row < c.row + c.rows && col >= c.col && col < c.col + c.cols)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Para),
    Table(Table),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// Distance from the paper edge to the header / footer text.
    pub header: f32,
    pub footer: f32,
}

impl Default for Page {
    /// A4 with HWP's usual margins (30 mm sides, 20 mm top, 15 mm bottom,
    /// 15 mm header and footer areas).
    fn default() -> Self {
        let mm = 72.0 / 25.4;
        Page {
            width: 210.0 * mm,
            height: 297.0 * mm,
            left: 30.0 * mm,
            right: 30.0 * mm,
            top: 20.0 * mm,
            bottom: 15.0 * mm,
            header: 15.0 * mm,
            footer: 15.0 * mm,
        }
    }
}

impl Page {
    pub fn text_width(&self) -> f32 {
        (self.width - self.left - self.right).max(36.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PageNumPos {
    #[default]
    None,
    BottomCenter,
    BottomRight,
    BottomLeft,
    TopCenter,
    TopRight,
    TopLeft,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Section {
    pub page: Page,
    pub blocks: Vec<Block>,
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
    pub page_num: PageNumPos,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub bytes: Vec<u8>,
    /// File extension as stored (png, jpg, bmp, gif, wmf, ...).
    pub ext: String,
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub sections: Vec<Section>,
    pub char_styles: Vec<CharStyle>,
    pub para_styles: Vec<ParaStyle>,
    pub border_fills: Vec<BorderFill>,
    pub images: Vec<Image>,
    pub path: Option<PathBuf>,
    pub format: Option<Format>,
    /// What could not be read, for telling the user (name, count).
    pub skipped: Vec<(String, usize)>,
}

impl Document {
    /// One empty A4 page.
    pub fn blank() -> Document {
        let mut d = Document {
            char_styles: vec![CharStyle::default()],
            para_styles: vec![ParaStyle::default()],
            border_fills: vec![BorderFill::default()],
            ..Default::default()
        };
        d.sections.push(Section { blocks: vec![Block::Para(Para::new(0))], ..Default::default() });
        d
    }

    /// Puts `other`'s body at the end of the first … last section, with its
    /// styles, borders and pictures taken over.
    pub fn append_document(&mut self, other: Document) {
        let cs: Vec<usize> = other.char_styles.iter().map(|c| intern(&mut self.char_styles, c.clone())).collect();
        let ps: Vec<usize> = other.para_styles.iter().map(|p| intern(&mut self.para_styles, p.clone())).collect();
        let bf: Vec<usize> = other.border_fills.iter().map(|b| intern(&mut self.border_fills, b.clone())).collect();
        let base = self.images.len();
        self.images.extend(other.images);
        fn remap(blocks: &mut [Block], cs: &[usize], ps: &[usize], bf: &[usize], base: usize) {
            for b in blocks {
                match b {
                    Block::Para(p) => {
                        p.ps = ps.get(p.ps).copied().unwrap_or(0);
                        for r in &mut p.runs {
                            r.cs = cs.get(r.cs).copied().unwrap_or(0);
                            if let RunKind::Picture(pic) = &mut r.kind {
                                pic.image += base;
                            }
                        }
                    }
                    Block::Table(t) => {
                        for c in &mut t.cells {
                            c.bf = bf.get(c.bf).copied().unwrap_or(0);
                            remap(&mut c.blocks, cs, ps, bf, base);
                        }
                    }
                }
            }
        }
        if self.sections.is_empty() {
            self.sections.push(Section::default());
        }
        let last = self.sections.last_mut().unwrap();
        // A lone empty paragraph (a blank document) gives way.
        if let [Block::Para(p)] = last.blocks.as_slice()
            && p.is_empty()
        {
            last.blocks.clear();
        }
        for mut s in other.sections {
            remap(&mut s.blocks, &cs, &ps, &bf, base);
            last.blocks.extend(s.blocks);
        }
    }

    /// Puts all text in the font `name` (Korean and Latin alike); text in
    /// a fixed-width font such as code keeps its Latin font.
    pub fn set_font_everywhere(&mut self, name: &str) {
        const FIXED: [&str; 6] = ["Consolas", "D2Coding", "Courier New", "Cascadia Mono", "Cascadia Code", "Lucida Console"];
        for cs in &mut self.char_styles {
            cs.font = name.to_string();
            if !FIXED.iter().any(|f| cs.latin.eq_ignore_ascii_case(f)) {
                cs.latin = name.to_string();
            }
        }
    }

    pub fn note_skipped(&mut self, what: &str) {
        if let Some(e) = self.skipped.iter_mut().find(|(n, _)| n == what) {
            e.1 += 1;
        } else {
            self.skipped.push((what.to_string(), 1));
        }
    }

    /// Makes sure every section has at least one paragraph and every cell
    /// too, so there is always somewhere to put the caret.
    pub fn ensure_editable(&mut self) {
        if self.char_styles.is_empty() {
            self.char_styles.push(CharStyle::default());
        }
        if self.para_styles.is_empty() {
            self.para_styles.push(ParaStyle::default());
        }
        if self.border_fills.is_empty() {
            self.border_fills.push(BorderFill::default());
        }
        if self.sections.is_empty() {
            self.sections.push(Section::default());
        }
        fn fix(blocks: &mut Vec<Block>) {
            for b in blocks.iter_mut() {
                if let Block::Table(t) = b {
                    for c in &mut t.cells {
                        fix(&mut c.blocks);
                    }
                }
            }
            if !matches!(blocks.last(), Some(Block::Para(_))) {
                blocks.push(Block::Para(Para::new(0)));
            }
        }
        for s in &mut self.sections {
            fix(&mut s.blocks);
        }
    }

    pub fn plain_text(&self) -> String {
        fn walk(blocks: &[Block], out: &mut String) {
            for b in blocks {
                match b {
                    Block::Para(p) => {
                        out.push_str(&p.plain_text());
                        out.push('\n');
                    }
                    Block::Table(t) => {
                        for c in &t.cells {
                            walk(&c.blocks, out);
                        }
                    }
                }
            }
        }
        let mut s = String::new();
        for sec in &self.sections {
            walk(&sec.blocks, &mut s);
        }
        s
    }
}

/// Where a paragraph sits: section, then block indices, stepping into a
/// table's cell as `[.., table block, cell, block in cell, ..]`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ParaPath(pub Vec<usize>);

impl ParaPath {
    pub fn section(&self) -> usize {
        self.0[0]
    }
}

impl Document {
    pub fn blocks_at(&self, path: &[usize]) -> Option<&Vec<Block>> {
        // path = [section, (block, cell)*]
        let mut blocks = &self.sections.get(path[0])?.blocks;
        let mut i = 1;
        while i + 1 < path.len() {
            match blocks.get(path[i])? {
                Block::Table(t) => blocks = &t.cells.get(path[i + 1])?.blocks,
                _ => return None,
            }
            i += 2;
        }
        Some(blocks)
    }

    pub fn blocks_at_mut(&mut self, path: &[usize]) -> Option<&mut Vec<Block>> {
        let mut blocks = &mut self.sections.get_mut(path[0])?.blocks;
        let mut i = 1;
        while i + 1 < path.len() {
            match blocks.get_mut(path[i])? {
                Block::Table(t) => blocks = &mut t.cells.get_mut(path[i + 1])?.blocks,
                _ => return None,
            }
            i += 2;
        }
        Some(blocks)
    }

    pub fn para(&self, p: &ParaPath) -> Option<&Para> {
        let (last, parent) = p.0.split_last()?;
        match self.blocks_at(parent)?.get(*last)? {
            Block::Para(p) => Some(p),
            _ => None,
        }
    }

    pub fn para_mut(&mut self, p: &ParaPath) -> Option<&mut Para> {
        let (last, parent) = p.0.split_last()?;
        match self.blocks_at_mut(parent)?.get_mut(*last)? {
            Block::Para(p) => Some(p),
            _ => None,
        }
    }

    /// All paragraph paths in reading order (cells row by row).
    pub fn para_paths(&self) -> Vec<ParaPath> {
        fn walk(blocks: &[Block], prefix: &mut Vec<usize>, out: &mut Vec<ParaPath>) {
            for (i, b) in blocks.iter().enumerate() {
                prefix.push(i);
                match b {
                    Block::Para(_) => out.push(ParaPath(prefix.clone())),
                    Block::Table(t) => {
                        let mut order: Vec<usize> = (0..t.cells.len()).collect();
                        order.sort_by_key(|&c| (t.cells[c].row, t.cells[c].col));
                        for c in order {
                            prefix.push(c);
                            walk(&t.cells[c].blocks, prefix, out);
                            prefix.pop();
                        }
                    }
                }
                prefix.pop();
            }
        }
        let mut out = Vec::new();
        for (s, sec) in self.sections.iter().enumerate() {
            let mut prefix = vec![s];
            walk(&sec.blocks, &mut prefix, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_runs() {
        let mut styles = vec![CharStyle::default()];
        let mut p = Para::new(0);
        p.insert_text(0, "안녕하세요", 0);
        p.insert_text(2, "!!", 0);
        assert_eq!(p.plain_text(), "안녕!!하세요");
        assert_eq!(p.runs.len(), 1);
        p.restyle(0, 2, &mut styles, &|s| s.bold = true);
        assert_eq!(p.runs.len(), 2);
        assert!(styles[p.runs[0].cs].bold);
        p.delete(1, 5);
        assert_eq!(p.plain_text(), "안세요");
        let tail = p.split_off(1);
        assert_eq!(p.plain_text(), "안");
        assert_eq!(tail.plain_text(), "세요");
        p.append(tail);
        assert_eq!(p.plain_text(), "안세요");
        assert_eq!(p.style_at(1), Some(p.runs[0].cs));
    }
}
