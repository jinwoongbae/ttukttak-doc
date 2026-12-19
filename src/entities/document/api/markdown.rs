//! Making a document from Markdown (or plain text), so a document can be
//! written as text and saved as hwpx, docx or PDF.
//!
//! Understood: `#`…`######` headings, paragraphs (lines joined; two spaces
//! or `\` at a line's end break it), `**진하게**`, `*기울임*`, `~~취소선~~`,
//! `` `코드` ``, `[글](주소)` (the text), `- ` / `* ` / `1. ` lists (nested
//! by indenting), `> ` quotes, ``` code blocks, `| 표 |` tables, images on
//! a line of their own (`![설명](그림.png)`), and `\newpage` or
//! `<!-- pagebreak -->` for a new page.

use crate::entities::document::model::*;
use std::path::Path;

/// How to write Markdown for this reader, for people and AI tools.
pub const GUIDE: &str = "# 제목 1 … ###### 제목 6     크고 진한 제목
빈 줄로 문단을 나눕니다. 이어진 줄은 한 문단으로 붙고, 줄 끝에 공백 두 개나 \\ 를 두면 그 자리에서 줄을 바꿉니다.
**진하게**  *기울임*  ~~취소선~~  `코드`  [글](주소)는 글만
- 글머리표 (* + 도 됨), 1. 번호 목록, 두 칸 들여 쓰면 안쪽 목록
> 인용 (회색 기울임, 들여씀)
```로 감싼 줄은 코드 (고정폭 글꼴)
| 이름 | 값 |       표: 둘째 줄이 |---|:---:|---:| 이면 표 (: 로 왼쪽·가운데·오른쪽 정렬)
|---|---:|          첫 줄은 머리 줄 (진하게, 회색 바탕, 쪽마다 반복)
| 가 | 1 |
![설명](그림.png)    한 줄에 그림만 있으면 그림 (경로는 .md 파일 기준, 글 너비에 맞춤)
\\newpage 또는 <!-- pagebreak -->    새 쪽
글꼴은 맑은 고딕 10pt가 기본이고 (바꿀 수 있음), 쪽은 A4 (한글 기본 여백)입니다.";

/// Heading sizes for 10 pt text; other text sizes scale them.
const HEADING_SIZE: [f32; 6] = [20.0, 16.0, 13.0, 11.5, 10.5, 10.0];
const LIST_HANG: f32 = 18.0;
const CODE_FONT: &str = "Consolas";

/// The look of the text made: its font and size (headings scale with it).
#[derive(Clone, Debug)]
pub struct Style {
    pub font: String,
    pub size: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style { font: CharStyle::default().font, size: 10.0 }
    }
}

/// Plain text: every line a paragraph.
pub fn from_text(text: &str, style: &Style) -> Document {
    let mut b = Builder::new(None, style);
    for line in text.lines() {
        let ps = b.ps(&ParaStyle::default());
        b.para(vec![(line.to_string(), Look::default())], ps);
    }
    b.finish()
}

/// `base` is the folder images are looked for in.
pub fn from_markdown(text: &str, base: Option<&Path>, style: &Style) -> Document {
    let mut b = Builder::new(base, style);
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut para: Vec<String> = Vec::new();
    while i < lines.len() {
        let raw = lines[i];
        let line = raw.trim_end();
        let t = line.trim_start();
        let indent = line.len() - t.len();
        // A block that is not a run of paragraph lines ends the paragraph.
        let starts_block = t.is_empty()
            || heading(t).is_some()
            || t.starts_with("```")
            || t.starts_with('>')
            || list_item(t).is_some()
            || is_page_break(t)
            || is_rule(t)
            || (t.starts_with('|') && lines.get(i + 1).is_some_and(|n| is_table_rule(n.trim())))
            || image_line(t).is_some();
        if starts_block && !para.is_empty() {
            b.text_para(&std::mem::take(&mut para), Kind::Body);
        }
        if t.is_empty() || is_rule(t) {
            i += 1;
            continue;
        }
        if is_page_break(t) {
            b.page_break = true;
            i += 1;
            continue;
        }
        if let Some((level, body)) = heading(t) {
            b.text_para(&[body.to_string()], Kind::Heading(level));
            i += 1;
            continue;
        }
        if let Some(fence) = t.strip_prefix("```") {
            let _lang = fence;
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                b.code_line(lines[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        if t.starts_with('>') {
            let mut q = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let body = lines[i].trim_start()[1..].trim();
                if body.is_empty() {
                    if !q.is_empty() {
                        b.text_para(&std::mem::take(&mut q), Kind::Quote);
                    }
                } else {
                    q.push(body.to_string());
                }
                i += 1;
            }
            if !q.is_empty() {
                b.text_para(&q, Kind::Quote);
            }
            continue;
        }
        if let Some((mark, body)) = list_item(t) {
            let level = indent / 2;
            b.text_para(&[format!("{mark}{body}")], Kind::List(level.min(6)));
            i += 1;
            continue;
        }
        if t.starts_with('|') && lines.get(i + 1).is_some_and(|n| is_table_rule(n.trim())) {
            let head = cells(t);
            let aligns: Vec<Align> = cells(lines[i + 1].trim()).iter().map(|c| column_align(c)).collect();
            let mut rows = vec![head];
            i += 2;
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                rows.push(cells(lines[i].trim()));
                i += 1;
            }
            b.table(&rows, &aligns);
            continue;
        }
        if let Some((alt, src)) = image_line(t) {
            b.image(alt, src);
            i += 1;
            continue;
        }
        para.push(line.trim_start().to_string());
        i += 1;
    }
    if !para.is_empty() {
        b.text_para(&para, Kind::Body);
    }
    b.finish()
}

fn heading(t: &str) -> Option<(usize, &str)> {
    let n = t.chars().take_while(|c| *c == '#').count();
    ((1..=6).contains(&n) && t[n..].starts_with(' ')).then(|| (n, t[n..].trim().trim_end_matches('#').trim_end()))
}

fn is_page_break(t: &str) -> bool {
    matches!(t, "\\newpage" | "\\pagebreak" | "<!-- pagebreak -->" | "<!--pagebreak-->")
}

fn is_rule(t: &str) -> bool {
    let c: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    c.len() >= 3 && (c.chars().all(|x| x == '-') || c.chars().all(|x| x == '*') || c.chars().all(|x| x == '_'))
}

/// "- 글" → ("• ", "글"); "3. 글" → ("3. ", "글").
fn list_item(t: &str) -> Option<(String, &str)> {
    for m in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(m) {
            return Some(("• ".into(), rest.trim()));
        }
    }
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() && digits.len() <= 4 {
        let rest = &t[digits.len()..];
        if let Some(body) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((format!("{digits}. "), body.trim()));
        }
    }
    None
}

fn is_table_rule(t: &str) -> bool {
    t.starts_with('|') && t.contains('-') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn cells(t: &str) -> Vec<String> {
    let t = t.trim().trim_start_matches('|');
    let t = t.strip_suffix('|').unwrap_or(t);
    // A `\|` is a bar inside a cell.
    let mut out = vec![String::new()];
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => out.last_mut().unwrap().push(chars.next().unwrap()),
            '|' => out.push(String::new()),
            _ => out.last_mut().unwrap().push(c),
        }
    }
    out.into_iter().map(|c| c.trim().to_string()).collect()
}

fn column_align(c: &str) -> Align {
    match (c.starts_with(':'), c.ends_with(':')) {
        (true, true) => Align::Center,
        (false, true) => Align::Right,
        _ => Align::Left,
    }
}

/// `![설명](경로)` alone on its line.
fn image_line(t: &str) -> Option<(&str, &str)> {
    let rest = t.strip_prefix("![")?;
    let (alt, rest) = rest.split_once("](")?;
    let src = rest.strip_suffix(')')?;
    Some((alt, src.split_whitespace().next().unwrap_or("")))
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

/// Inline marks: text pieces with their look. A mark with no closing one
/// after it is kept as text.
fn inline(s: &str, base: Look) -> Vec<(String, Look)> {
    let mut out: Vec<(String, Look)> = Vec::new();
    let mut look = base;
    let mut cur = String::new();
    let push = |out: &mut Vec<(String, Look)>, cur: &mut String, look: Look| {
        if !cur.is_empty() {
            out.push((std::mem::take(cur), look));
        }
    };
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap();
        if look.code {
            if c == '`' {
                push(&mut out, &mut cur, look);
                look.code = false;
            } else {
                cur.push(c);
            }
            i += c.len_utf8();
            continue;
        }
        if c == '\\'
            && let Some(n) = rest[1..].chars().next()
            && n.is_ascii_punctuation()
        {
            cur.push(n);
            i += 1 + n.len_utf8();
            continue;
        }
        let toggle = |m: &str, on: bool| rest.starts_with(m) && (on || rest[m.len()..].contains(m));
        if toggle("**", look.bold) || toggle("__", look.bold) {
            push(&mut out, &mut cur, look);
            look.bold = !look.bold;
            i += 2;
            continue;
        }
        if toggle("~~", look.strike) {
            push(&mut out, &mut cur, look);
            look.strike = !look.strike;
            i += 2;
            continue;
        }
        if c == '*' && toggle("*", look.italic) {
            push(&mut out, &mut cur, look);
            look.italic = !look.italic;
            i += 1;
            continue;
        }
        if c == '`' && rest[1..].contains('`') {
            push(&mut out, &mut cur, look);
            look.code = true;
            i += 1;
            continue;
        }
        // [글](주소): the text only.
        if c == '['
            && let Some(close) = rest.find("](")
            && let Some(end) = rest[close + 2..].find(')')
        {
            let text = &rest[1..close];
            push(&mut out, &mut cur, look);
            out.extend(inline(text, look));
            i += close + 2 + end + 1;
            continue;
        }
        cur.push(c);
        i += c.len_utf8();
    }
    push(&mut out, &mut cur, look);
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Body,
    Heading(usize),
    List(usize),
    Quote,
}

struct Builder<'a> {
    doc: Document,
    blocks: Vec<Block>,
    base: Option<&'a Path>,
    style: &'a Style,
    page_break: bool,
}

impl<'a> Builder<'a> {
    fn new(base: Option<&'a Path>, style: &'a Style) -> Self {
        let mut doc = Document::blank();
        doc.sections[0].blocks.clear();
        Builder { doc, blocks: Vec::new(), base, style, page_break: false }
    }

    /// `size` is for 10 pt text: it scales with the chosen size.
    fn cs(&mut self, look: Look, size: f32, gray: bool) -> usize {
        let size = (size * self.style.size / 10.0 * 2.0).round() / 2.0;
        let font = self.style.font.clone();
        let mut cs = CharStyle { font: font.clone(), latin: font, size, bold: look.bold, italic: look.italic, strike: look.strike, ..Default::default() };
        if look.code {
            cs.latin = CODE_FONT.into();
            cs.highlight = Some(Color(240, 240, 240));
        }
        if gray {
            cs.color = Color(90, 90, 90);
        }
        intern(&mut self.doc.char_styles, cs)
    }

    fn ps(&mut self, s: &ParaStyle) -> usize {
        let mut s = s.clone();
        if std::mem::take(&mut self.page_break) {
            s.page_break_before = true;
        }
        intern(&mut self.doc.para_styles, s)
    }

    fn para(&mut self, pieces: Vec<(String, Look)>, ps: usize) {
        let mut p = Para::new(ps);
        for (text, look) in pieces {
            let cs = self.cs(look, 10.0, false);
            p.runs.push(Run::text(text, cs));
        }
        self.blocks.push(Block::Para(p));
    }

    /// Lines of one paragraph: joined by spaces, or broken where a line
    /// ends in two spaces or a backslash.
    fn text_para(&mut self, lines: &[String], kind: Kind) {
        let (size, base, gray) = match kind {
            Kind::Heading(l) => (HEADING_SIZE[l - 1], Look { bold: true, ..Default::default() }, false),
            Kind::Quote => (10.0, Look { italic: true, ..Default::default() }, true),
            _ => (10.0, Look::default(), false),
        };
        let mut style = ParaStyle { after: 6.0, keep_korean_words: true, ..Default::default() };
        match kind {
            Kind::Heading(l) => {
                style.align = Align::Left;
                style.before = if l <= 2 { 14.0 } else { 10.0 };
                style.after = 6.0;
                style.keep_with_next = true;
            }
            Kind::List(level) => {
                style.left = LIST_HANG * (level + 1) as f32;
                style.indent = -LIST_HANG;
                style.after = 2.0;
            }
            Kind::Quote => {
                style.left = 20.0;
                style.before = 4.0;
            }
            Kind::Body => {}
        }
        let ps = self.ps(&style);
        let mut p = Para::new(ps);
        for (k, line) in lines.iter().enumerate() {
            let broken = line.ends_with("  ") || line.ends_with('\\');
            let body = line.trim_end().trim_end_matches('\\');
            for (text, look) in inline(body, base) {
                let cs = self.cs(look, size, gray);
                p.runs.push(Run::text(text, cs));
            }
            if k + 1 < lines.len() {
                if broken {
                    let cs = self.cs(base, size, gray);
                    p.runs.push(Run { kind: RunKind::LineBreak, cs });
                } else {
                    let cs = self.cs(base, size, gray);
                    p.runs.push(Run::text(" ", cs));
                }
            }
        }
        if p.runs.is_empty() {
            let cs = self.cs(base, size, gray);
            p.runs.push(Run::text("", cs));
        }
        p.normalize();
        self.blocks.push(Block::Para(p));
    }

    fn code_line(&mut self, line: &str) {
        let style = ParaStyle { align: Align::Left, left: 10.0, line: LineSpacing::Percent(130.0), ..Default::default() };
        let ps = self.ps(&style);
        let cs = self.cs(Look { code: true, ..Default::default() }, 9.0, false);
        let mut p = Para::new(ps);
        p.runs.push(Run::text(line.replace('\t', "    "), cs));
        self.blocks.push(Block::Para(p));
    }

    fn table(&mut self, rows: &[Vec<String>], aligns: &[Align]) {
        let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let width = self.doc.sections[0].page.text_width();
        let line = Border::solid(0.4);
        let plain = intern(&mut self.doc.border_fills, BorderFill { left: line, right: line, top: line, bottom: line, fill: None });
        let head = intern(&mut self.doc.border_fills, BorderFill { left: line, right: line, top: line, bottom: line, fill: Some(Color(242, 242, 242)) });
        let mut cells = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            for c in 0..cols {
                let align = if r == 0 { Align::Center } else { aligns.get(c).copied().unwrap_or(Align::Left) };
                let ps = intern(&mut self.doc.para_styles, ParaStyle { align, keep_korean_words: true, line: LineSpacing::Percent(140.0), ..Default::default() });
                let base = Look { bold: r == 0, ..Default::default() };
                let mut p = Para::new(ps);
                for (text, look) in inline(row.get(c).map(String::as_str).unwrap_or(""), base) {
                    let cs = self.cs(look, 10.0, false);
                    p.runs.push(Run::text(text, cs));
                }
                if p.runs.is_empty() {
                    let cs = self.cs(base, 10.0, false);
                    p.runs.push(Run::text("", cs));
                }
                cells.push(Cell { row: r, col: c, rows: 1, cols: 1, blocks: vec![Block::Para(p)], bf: if r == 0 { head } else { plain }, valign: VAlign::Center, margin: [5.0, 5.0, 2.0, 2.0] });
            }
        }
        let t = Table { col_widths: vec![width / cols as f32; cols], row_heights: vec![20.0; rows.len()], cells, align: Align::Left, out_margin: [0.0, 0.0, 3.0, 3.0], repeat_header: true, inline: false };
        if std::mem::take(&mut self.page_break) {
            let ps = intern(&mut self.doc.para_styles, ParaStyle { page_break_before: true, ..Default::default() });
            self.blocks.push(Block::Para(Para::new(ps)));
        }
        self.blocks.push(Block::Table(t));
        // A table is followed by a paragraph, as the editor makes them.
        let ps = intern(&mut self.doc.para_styles, ParaStyle { after: 6.0, ..Default::default() });
        self.blocks.push(Block::Para(Para::new(ps)));
    }

    /// A picture as wide as it is (at 96 dpi), but no wider than the text.
    fn image(&mut self, alt: &str, src: &str) {
        let path = match self.base {
            Some(b) if Path::new(src).is_relative() => b.join(src),
            _ => Path::new(src).to_path_buf(),
        };
        let loaded = std::fs::read(&path).ok().and_then(|bytes| {
            let (w, h) = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
            Some((bytes, w, h, ext))
        });
        let Some((bytes, w, h, ext)) = loaded else {
            // Missing: say so where it would be.
            let text = format!("[그림 없음: {}]", if alt.is_empty() { src } else { alt });
            let ps = self.ps(&ParaStyle::default());
            self.para(vec![(text, Look { italic: true, ..Default::default() })], ps);
            self.doc.note_skipped("그림");
            return;
        };
        let max = self.doc.sections[0].page.text_width();
        let (mut pw, mut ph) = (w as f32 * 0.75, h as f32 * 0.75);
        if pw > max {
            ph *= max / pw;
            pw = max;
        }
        self.doc.images.push(Image { bytes, ext });
        let image = self.doc.images.len() - 1;
        let ps = self.ps(&ParaStyle { align: Align::Center, after: 6.0, ..Default::default() });
        let cs = self.cs(Look::default(), 10.0, false);
        let mut p = Para::new(ps);
        p.runs.push(Run { kind: RunKind::Picture(Picture { image, width: pw, height: ph }), cs });
        self.blocks.push(Block::Para(p));
    }

    fn finish(mut self) -> Document {
        if self.blocks.is_empty() {
            self.blocks.push(Block::Para(Para::new(0)));
        }
        self.doc.sections[0].blocks = self.blocks;
        self.doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_markdown_default(t: &str, base: Option<&Path>) -> Document {
        from_markdown(t, base, &Style::default())
    }

    #[test]
    fn the_chosen_font_and_size() {
        let d = from_markdown("# 제목\n\n본문 `code`", None, &Style { font: "나눔고딕".into(), size: 12.0 });
        let sizes: Vec<(String, String, f32)> = d.sections[0].blocks.iter().filter_map(|b| if let Block::Para(p) = b { Some(p) } else { None }).flat_map(|p| p.runs.iter().map(|r| &d.char_styles[r.cs])).map(|c| (c.font.clone(), c.latin.clone(), c.size)).collect();
        assert_eq!(sizes[0], ("나눔고딕".into(), "나눔고딕".into(), 24.0));
        assert_eq!(sizes[1], ("나눔고딕".into(), "나눔고딕".into(), 12.0));
        // Code keeps its fixed-width Latin font.
        assert_eq!(sizes[2].1, CODE_FONT);
    }

    fn texts(d: &Document) -> Vec<String> {
        d.sections[0].blocks.iter().filter_map(|b| if let Block::Para(p) = b { Some(p.plain_text()) } else { None }).collect()
    }

    #[test]
    fn headings_paragraphs_and_lists() {
        let d = from_markdown_default("# 제목\n\n첫 줄\n이어지는 줄\n\n- 하나\n- 둘\n  - 안쪽\n1. 첫째\n\n> 인용\n", None);
        assert_eq!(texts(&d), ["제목", "첫 줄 이어지는 줄", "• 하나", "• 둘", "• 안쪽", "1. 첫째", "인용"]);
        let Block::Para(h) = &d.sections[0].blocks[0] else { panic!() };
        let cs = &d.char_styles[h.runs[0].cs];
        assert!(cs.bold && cs.size == 20.0);
        let Block::Para(inner) = &d.sections[0].blocks[4] else { panic!() };
        assert_eq!(d.para_styles[inner.ps].left, LIST_HANG * 2.0);
    }

    #[test]
    fn inline_marks() {
        let v = inline("보통 **진하게** *기울임* ~~취소~~ `코드` [링크](http://x) 2*3", Look::default());
        let find = |t: &str| v.iter().find(|(s, _)| s == t).map(|(_, l)| *l).unwrap();
        assert!(find("진하게").bold);
        assert!(find("기울임").italic);
        assert!(find("취소").strike);
        assert!(find("코드").code);
        assert!(!find("링크").bold);
        // A lone star is just a star.
        assert!(v.iter().map(|(s, _)| s.as_str()).collect::<String>().ends_with("2*3"));
    }

    #[test]
    fn tables_and_page_breaks() {
        let d = from_markdown_default("앞\n\n| 이름 | 값 |\n|---|---:|\n| 가 | 1 |\n| 나 | 2 |\n\n\\newpage\n\n뒤", None);
        let t = d.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap();
        assert_eq!((t.rows(), t.col_widths.len()), (3, 2));
        let Block::Para(v) = &t.cells[t.cell_at(1, 1).unwrap()].blocks[0] else { panic!() };
        assert_eq!(d.para_styles[v.ps].align, Align::Right);
        let last = d.sections[0].blocks.last().unwrap();
        let Block::Para(p) = last else { panic!() };
        assert_eq!(p.plain_text(), "뒤");
        assert!(d.para_styles[p.ps].page_break_before);
    }

    #[test]
    fn a_missing_picture_is_noted() {
        let d = from_markdown_default("![로고](없는그림.png)", None);
        assert_eq!(texts(&d), ["[그림 없음: 로고]"]);
        assert_eq!(d.skipped, vec![("그림".to_string(), 1)]);
    }
}
