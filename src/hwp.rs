//! Reading HWP 5.0, Hancom's binary format ("한글 문서 파일 형식 5.0").
//!
//! The file is an OLE compound file. `FileHeader` says whether the other
//! streams are deflated; `DocInfo` holds the fonts and the character,
//! paragraph and border shapes; `BodyText/SectionN` hold the text; and
//! `BinData/BINxxxx.ext` the pictures. DocInfo and the sections are lists of
//! records, each a tag, a nesting level and a payload: a record's children
//! follow it with a level one deeper.
//!
//! The mapping onto the model mirrors the HWPX reader (`hwpx.rs`) field for
//! field, since HWPX is the same document model written as XML: the two
//! must give the same document for the same file.
//!
//! Distribution documents (배포용 문서) keep their text in `ViewText`
//! instead, encrypted; we decrypt it (see `decrypt_dist`). Password-locked
//! files cannot be read without the password.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use crate::hwpx::{hwpunit, solve_spans};
use crate::model::*;

// DocInfo tags (HWPTAG_BEGIN = 0x10).
const ID_MAPPINGS: u16 = 0x11;
const BIN_DATA: u16 = 0x12;
const FACE_NAME: u16 = 0x13;
const BORDER_FILL: u16 = 0x14;
const CHAR_SHAPE: u16 = 0x15;
const PARA_SHAPE: u16 = 0x19;

// BodyText tags.
const PARA_HEADER: u16 = 0x42;
const PARA_TEXT: u16 = 0x43;
const PARA_CHAR_SHAPE: u16 = 0x44;
const CTRL_HEADER: u16 = 0x47;
const LIST_HEADER: u16 = 0x48;
const PAGE_DEF: u16 = 0x49;
const SHAPE_COMPONENT: u16 = 0x4C;
const TABLE: u16 = 0x4D;
const SHAPE_COMPONENT_OLE: u16 = 0x54;
const SHAPE_COMPONENT_PICTURE: u16 = 0x55;
const SHAPE_COMPONENT_CONTAINER: u16 = 0x56;
const EQEDIT: u16 = 0x58;
const SHAPE_COMPONENT_TEXTART: u16 = 0x5A;
const VIDEO_DATA: u16 = 0x62;

/// Little-endian reads that give 0 past the end, so a short or damaged
/// record reads as defaults instead of failing.
fn u8_at(d: &[u8], o: usize) -> u8 {
    d.get(o).copied().unwrap_or(0)
}
fn u16_at(d: &[u8], o: usize) -> u16 {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0)
}
fn i16_at(d: &[u8], o: usize) -> i16 {
    u16_at(d, o) as i16
}
fn u32_at(d: &[u8], o: usize) -> u32 {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(0)
}
fn i32_at(d: &[u8], o: usize) -> i32 {
    u32_at(d, o) as i32
}

/// A length-prefixed UTF-16 string (u16 count of WCHARs, then the WCHARs);
/// returns it and the offset after it.
fn wstr_at(d: &[u8], o: usize) -> (String, usize) {
    let n = u16_at(d, o) as usize;
    let end = (o + 2 + n * 2).min(d.len());
    let units: Vec<u16> = d.get(o + 2..end).unwrap_or(&[]).as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    (String::from_utf16_lossy(&units), o + 2 + n * 2)
}

/// COLORREF is 0x00BBGGRR; a set high byte means "no colour".
fn colorref(v: u32) -> Option<Color> {
    if v >> 24 != 0 {
        return None;
    }
    Some(Color(v as u8, (v >> 8) as u8, (v >> 16) as u8))
}

/// A border line kind; the binary numbers start at "none" and follow the
/// order of HWPX's names (SOLID, DASH, DOT, DASH_DOT, DASH_DOT_DOT,
/// LONG_DASH, CIRCLE, DOUBLE_SLIM, SLIM_THICK, THICK_SLIM, SLIM_THICK_SLIM,
/// then waves and 3D lines, drawn solid as `hwpx::line_kind` does).
fn line_kind(t: u8) -> LineKind {
    match t {
        0 => LineKind::None,
        2 | 4 | 5 | 6 => LineKind::Dash,
        3 | 7 => LineKind::Dot,
        8..=11 => LineKind::Double,
        _ => LineKind::Solid,
    }
}

/// Border thickness codes, in millimetres.
fn border_width(code: u8) -> f32 {
    const MM: [f32; 16] = [0.1, 0.12, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0];
    MM.get(code as usize).copied().unwrap_or(0.1) * 72.0 / 25.4
}

struct Rec<'a> {
    tag: u16,
    level: u16,
    data: &'a [u8],
}

/// Splits a stream into records. A header is tag (10 bits), level (10 bits)
/// and size (12 bits, 0xFFF meaning a u32 size follows). A record cut short
/// by the end of the stream is dropped.
fn records(b: &[u8]) -> Vec<Rec<'_>> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 4 <= b.len() {
        let h = u32_at(b, p);
        p += 4;
        let mut size = (h >> 20) as usize;
        if size == 0xFFF {
            if p + 4 > b.len() {
                break;
            }
            size = u32_at(b, p) as usize;
            p += 4;
        }
        let Some(data) = b.get(p..p.saturating_add(size)) else { break };
        out.push(Rec { tag: (h & 0x3FF) as u16, level: ((h >> 10) & 0x3FF) as u16, data });
        p += size;
    }
    out
}

/// Indices of the direct children of record `i`.
fn children(recs: &[Rec], i: usize) -> Vec<usize> {
    let lv = recs[i].level;
    let mut out = Vec::new();
    for (j, r) in recs.iter().enumerate().skip(i + 1) {
        if r.level <= lv {
            break;
        }
        if r.level == lv + 1 {
            out.push(j);
        }
    }
    out
}

/// Whether record `i` has a descendant with tag `tag`.
fn has_descendant(recs: &[Rec], i: usize, tag: u16) -> bool {
    let lv = recs[i].level;
    recs.iter().skip(i + 1).take_while(|r| r.level > lv).any(|r| r.tag == tag)
}

/// A control's four-letter id ('secd', 'tbl ', 'gso ', ...), stored as a
/// little-endian u32 of the letters in reading order from the top byte.
fn ctrl_id(d: &[u8]) -> String {
    u32_at(d, 0).to_be_bytes().iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '?' }).collect()
}

fn inflate(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(b).read_to_end(&mut out).ok()?;
    Some(out)
}

type Cfb<'a> = cfb::CompoundFile<Cursor<&'a [u8]>>;

fn stream(cf: &mut Cfb, path: &str) -> Option<Vec<u8>> {
    let mut s = cf.open_stream(path).ok()?;
    let mut v = Vec::new();
    s.read_to_end(&mut v).ok()?;
    Some(v)
}

struct Ctx<'a> {
    doc: Document,
    cf: Cfb<'a>,
    compressed: bool,
    /// BIN_DATA records in order (item ids count from 1): (stream id, extension).
    bin: Vec<(u16, String)>,
    bin_loaded: HashMap<usize, usize>,
    /// How many lists deep we are (tables in cells in boxes ...): a damaged
    /// file could nest a thousand levels and run the stack out.
    depth: usize,
}

pub fn read(bytes: &[u8]) -> Result<Document, String> {
    let mut cf = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|e| format!("hwp 파일 구조를 읽을 수 없습니다: {e}"))?;
    let head = stream(&mut cf, "/FileHeader").ok_or("hwp 파일 머리(FileHeader)가 없습니다")?;
    if !head.starts_with(b"HWP Document File") {
        return Err("hwp 5.0 형식의 파일이 아닙니다".into());
    }
    let version = u32_at(&head, 32);
    let flags = u32_at(&head, 36);
    if flags & 2 != 0 {
        return Err("암호가 걸린 hwp 파일은 열 수 없습니다".into());
    }
    let compressed = flags & 1 != 0;
    let distribution = flags & 4 != 0;

    let mut ctx = Ctx { doc: Document { format: Some(Format::Hwp), ..Default::default() }, cf, compressed, bin: Vec::new(), bin_loaded: HashMap::new(), depth: 0 };
    let info = ctx.stream_data("/DocInfo").ok_or("hwp 문서 정보(DocInfo)를 읽을 수 없습니다")?;
    ctx.doc_info(&info, version);

    let body = if distribution { "/ViewText" } else { "/BodyText" };
    let mut n = 0;
    loop {
        let path = format!("{body}/Section{n}");
        if !ctx.cf.is_stream(&path) {
            break;
        }
        let data = if distribution {
            let raw = stream(&mut ctx.cf, &path).unwrap_or_default();
            let plain = decrypt_dist(&raw).ok_or("배포용 hwp 문서를 풀 수 없습니다")?;
            if compressed { inflate(&plain).ok_or("배포용 hwp 문서의 본문 압축을 풀 수 없습니다")? } else { plain }
        } else {
            ctx.stream_data(&path).ok_or_else(|| format!("hwp 본문 {}구역을 읽을 수 없습니다", n + 1))?
        };
        let recs = records(&data);
        let s = ctx.section(&recs);
        ctx.doc.sections.push(s);
        n += 1;
    }
    if n == 0 {
        return Err("hwp 안에 본문(BodyText)이 없습니다".into());
    }
    let mut doc = ctx.doc;
    doc.ensure_editable();
    Ok(doc)
}

impl Ctx<'_> {
    /// A stream, inflated when the document says streams are compressed.
    fn stream_data(&mut self, path: &str) -> Option<Vec<u8>> {
        let raw = stream(&mut self.cf, path)?;
        if self.compressed { inflate(&raw) } else { Some(raw) }
    }

    fn doc_info(&mut self, data: &[u8], version: u32) {
        let recs = records(data);
        // Face names come as one list, grouped by language in the order of
        // the seven counts in ID_MAPPINGS (Hangul, Latin, Hanja, ...).
        let mut face_counts = [0usize; 7];
        let mut faces: Vec<String> = Vec::new();
        for r in &recs {
            match r.tag {
                ID_MAPPINGS => {
                    for (k, c) in face_counts.iter_mut().enumerate() {
                        *c = i32_at(r.data, 4 + k * 4).max(0) as usize;
                    }
                }
                BIN_DATA => {
                    let props = u16_at(r.data, 0);
                    // 0 link (a file outside, which we cannot follow), 1 embedded, 2 OLE storage.
                    if props & 0xF == 0 {
                        self.bin.push((0, String::new()));
                    } else {
                        let id = u16_at(r.data, 2);
                        let ext = if props & 0xF == 1 { wstr_at(r.data, 4).0 } else { "ole".into() };
                        self.bin.push((id, ext.to_ascii_lowercase()));
                    }
                }
                FACE_NAME => faces.push(wstr_at(r.data, 1).0),
                _ => {}
            }
        }
        let font = |lang: usize, id: u16| -> String {
            let start: usize = face_counts[..lang].iter().sum();
            let id = id as usize;
            if id >= face_counts[lang] && face_counts.iter().sum::<usize>() > 0 {
                return "함초롬바탕".into();
            }
            faces.get(start + id).cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "함초롬바탕".into())
        };

        for r in &recs {
            match r.tag {
                BORDER_FILL => {
                    let d = r.data;
                    // Four sides (left, right, top, bottom), each kind,
                    // thickness and colour; then the diagonal; then the fill.
                    let side = |k: usize| {
                        let o = 2 + k * 6;
                        Border { kind: line_kind(u8_at(d, o)), width: border_width(u8_at(d, o + 1)), color: colorref(u32_at(d, o + 2)).unwrap_or(Color::BLACK) }
                    };
                    let fill_type = u32_at(d, 32);
                    let fill = if fill_type & 1 != 0 { colorref(u32_at(d, 36)) } else { None };
                    self.doc.border_fills.push(BorderFill { left: side(0), right: side(1), top: side(2), bottom: side(3), fill });
                }
                CHAR_SHAPE => {
                    let d = r.data;
                    // 7 face ids, 7 ratios, 7 spacings, 7 relative sizes and
                    // 7 offsets, one per language; index 0 is Hangul, 1 Latin.
                    let props = u32_at(d, 46);
                    let mut s = CharStyle {
                        font: font(0, u16_at(d, 0)),
                        latin: font(1, u16_at(d, 2)),
                        size: hwpunit(i32_at(d, 42) as f32),
                        color: colorref(u32_at(d, 52)).unwrap_or(Color::BLACK),
                        ..Default::default()
                    };
                    if d.len() < 46 {
                        s.size = 10.0;
                    }
                    s.highlight = colorref(u32_at(d, 60)).filter(|c| *c != Color::WHITE);
                    s.italic = props & 1 != 0;
                    s.bold = props & 2 != 0;
                    s.underline = (props >> 2) & 3 != 0;
                    s.strike = (props >> 18) & 7 != 0;
                    s.vert = if props & (1 << 15) != 0 {
                        1
                    } else if props & (1 << 16) != 0 {
                        -1
                    } else {
                        0
                    };
                    s.ratio = u8_at(d, 14) as f32;
                    if s.ratio <= 0.0 {
                        s.ratio = 100.0;
                    }
                    s.spacing = u8_at(d, 21) as i8 as f32;
                    let rel = u8_at(d, 28) as f32;
                    if rel > 0.0 && rel != 100.0 {
                        s.size *= rel / 100.0;
                    }
                    self.doc.char_styles.push(s);
                }
                PARA_SHAPE => {
                    let d = r.data;
                    let p1 = u32_at(d, 0);
                    let mut s = ParaStyle {
                        align: match (p1 >> 2) & 7 {
                            1 => Align::Left,
                            2 => Align::Right,
                            3 => Align::Center,
                            4 | 5 => Align::Distribute,
                            _ => Align::Justify,
                        },
                        // Bit 7 set keeps Korean words (어절) whole; the same
                        // template read from hwp and hwpx agrees on this.
                        keep_korean_words: p1 & (1 << 7) != 0,
                        keep_with_next: p1 & (1 << 17) != 0,
                        page_break_before: p1 & (1 << 19) != 0,
                        // The binary holds the same numbers as the default
                        // branch of HWPX's paraPr (checked with the blank
                        // template saved both ways), so they are read the
                        // same way as the HWPX reader does. Those numbers look
                        // doubled: 개요 1 reads as 20 pt where Hangul shows
                        // 10 pt, and hanging indents land twice as far as the
                        // text they hang under. Halving would have to change
                        // both readers together.
                        left: hwpunit(i32_at(d, 4) as f32),
                        right: hwpunit(i32_at(d, 8) as f32),
                        indent: hwpunit(i32_at(d, 12) as f32),
                        before: hwpunit(i32_at(d, 16) as f32),
                        after: hwpunit(i32_at(d, 20) as f32),
                        ..Default::default()
                    };
                    // From 5.0.2.5 the spacing kind and value moved to the
                    // end of the record (kind in properties 3); before that
                    // the kind is in bits 0-1 of properties 1.
                    let (kind, v) = if version >= 0x0500_0205 && d.len() >= 54 { (u32_at(d, 46) & 0x1F, i32_at(d, 50)) } else { (p1 & 3, i32_at(d, 24)) };
                    let v = v as f32;
                    s.line = match kind {
                        1 => LineSpacing::Exactly(hwpunit(v)),
                        2 => LineSpacing::Percent(100.0 + hwpunit(v) * 10.0),
                        3 => LineSpacing::AtLeast(hwpunit(v)),
                        _ => LineSpacing::Percent(if v > 0.0 { v } else { 160.0 }),
                    };
                    self.doc.para_styles.push(s);
                }
                _ => {}
            }
        }
    }

    fn image(&mut self, item: usize) -> Option<usize> {
        if let Some(&i) = self.bin_loaded.get(&item) {
            return Some(i);
        }
        let (id, ext) = self.bin.get(item.checked_sub(1)?).cloned().unwrap_or((item as u16, String::new()));
        if id == 0 {
            return None;
        }
        // Stream names are "BIN" and the id in four upper-case hex digits.
        let stem = format!("BIN{id:04X}");
        let name = self
            .cf
            .read_storage("/BinData")
            .ok()?
            .map(|e| e.name().to_string())
            .find(|n| n.split('.').next().is_some_and(|s| s.eq_ignore_ascii_case(&stem)))?;
        let raw = stream(&mut self.cf, &format!("/BinData/{name}"))?;
        // Pictures are deflated with the rest unless their own flag says
        // otherwise; trying is simpler than trusting the flag.
        let bytes = if self.compressed { inflate(&raw).filter(|b| !b.is_empty()).unwrap_or(raw) } else { raw };
        let ext = if ext.is_empty() { name.rsplit('.').next().unwrap_or("").to_ascii_lowercase() } else { ext };
        self.doc.images.push(Image { bytes, ext });
        let i = self.doc.images.len() - 1;
        self.bin_loaded.insert(item, i);
        Some(i)
    }

    fn section(&mut self, recs: &[Rec]) -> Section {
        let mut s = Section::default();
        let mut blocks = Vec::new();
        for i in 0..recs.len() {
            if recs[i].level == 0 && recs[i].tag == PARA_HEADER {
                self.para(recs, i, &mut blocks, Some(&mut s));
            }
        }
        s.blocks = blocks;
        s
    }

    /// The paragraphs of a list (cell, header, text box): the PARA_HEADER
    /// siblings that follow a LIST_HEADER among `kids`.
    fn list(&mut self, recs: &[Rec], kids: &[usize], from: usize) -> Vec<Block> {
        let mut blocks = Vec::new();
        if self.depth > 40 {
            self.doc.note_skipped("너무 깊이 겹친 개체");
            return blocks;
        }
        self.depth += 1;
        for &k in kids.iter().skip(from) {
            if recs[k].tag != PARA_HEADER {
                break;
            }
            self.para(recs, k, &mut blocks, None);
        }
        self.depth -= 1;
        blocks
    }

    /// The paragraphs after the first LIST_HEADER among the children of `i`.
    fn sublist(&mut self, recs: &[Rec], i: usize) -> Option<(usize, Vec<Block>)> {
        let kids = children(recs, i);
        let at = kids.iter().position(|&k| recs[k].tag == LIST_HEADER)?;
        Some((kids[at], self.list(recs, &kids, at + 1)))
    }

    fn cs_of(&self, id: u32) -> usize {
        let id = id as usize;
        if id < self.doc.char_styles.len() { id } else { 0 }
    }

    /// Reads a paragraph; tables and text boxes anchored in it follow it as blocks.
    fn para(&mut self, recs: &[Rec], i: usize, out: &mut Vec<Block>, mut sec: Option<&mut Section>) {
        let h = recs[i].data;
        let mut ps = u16_at(h, 8) as usize;
        if ps >= self.doc.para_styles.len() {
            ps = 0;
        }
        // Break kinds: 1 section, 2 columns, 4 page, 8 column.
        if u8_at(h, 11) & 4 != 0 {
            let mut st = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
            if !st.page_break_before {
                st.page_break_before = true;
                ps = intern(&mut self.doc.para_styles, st);
            }
        }
        let kids = children(recs, i);
        let mut text: Vec<u16> = Vec::new();
        let mut shapes: Vec<(u32, u32)> = Vec::new();
        let mut ctrls: Vec<usize> = Vec::new();
        for &k in &kids {
            let d = recs[k].data;
            match recs[k].tag {
                PARA_TEXT => text = d.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect(),
                PARA_CHAR_SHAPE => shapes = d.as_chunks::<8>().0.iter().map(|c| (u32_at(c, 0), u32_at(c, 4))).collect(),
                CTRL_HEADER => ctrls.push(k),
                _ => {}
            }
        }
        // Positions count WCHARs, the eight-wide controls included.
        let cs_at = |pos: usize| shapes.iter().take_while(|(p, _)| *p as usize <= pos).last().or(shapes.first()).map(|s| s.1).unwrap_or(0);

        let mut para = Para::new(ps);
        let mut after: Vec<Block> = Vec::new();
        let mut next_ctrl = 0;
        let mut buf: Vec<u16> = Vec::new();
        let mut buf_cs = 0;
        let flush = |buf: &mut Vec<u16>, para: &mut Para, cs: usize| {
            if !buf.is_empty() {
                para.runs.push(Run::text(String::from_utf16_lossy(buf), cs));
                buf.clear();
            }
        };
        let mut pos = 0;
        while pos < text.len() {
            let c = text[pos];
            let cs = self.cs_of(cs_at(pos));
            if c >= 32 {
                if cs != buf_cs {
                    flush(&mut buf, &mut para, buf_cs);
                    buf_cs = cs;
                }
                buf.push(c);
                pos += 1;
                continue;
            }
            flush(&mut buf, &mut para, buf_cs);
            match c {
                13 => break,
                10 => para.runs.push(Run { kind: RunKind::LineBreak, cs }),
                24 => para.runs.push(Run::text("-", cs)),
                30 => para.runs.push(Run::text("\u{a0}", cs)),
                31 => para.runs.push(Run::text("\u{3000}", cs)),
                9 => para.runs.push(Run { kind: RunKind::Tab, cs }),
                // Extended controls: each has a CTRL_HEADER, in the same order.
                1 | 2 | 3 | 11 | 12 | 14 | 15 | 16 | 17 | 18 | 21 | 22 | 23 => {
                    if let Some(&k) = ctrls.get(next_ctrl) {
                        next_ctrl += 1;
                        self.ctrl(recs, k, &mut para, &mut after, sec.as_deref_mut(), cs);
                    }
                }
                _ => {}
            }
            // Character controls take one WCHAR; inline and extended ones eight.
            pos += if matches!(c, 0 | 10 | 13 | 24..=31) { 1 } else { 8 };
        }
        flush(&mut buf, &mut para, buf_cs);
        // Controls the text did not mark (a damaged or unusual file) still count.
        let base = self.cs_of(cs_at(0));
        for &k in ctrls.iter().skip(next_ctrl) {
            self.ctrl(recs, k, &mut para, &mut after, sec.as_deref_mut(), base);
        }
        para.normalize();
        // A paragraph that only anchors tables or boxes does not get its own line.
        if !(para.is_empty() && !after.is_empty()) {
            out.push(Block::Para(para));
        }
        out.extend(after);
    }

    fn ctrl(&mut self, recs: &[Rec], k: usize, para: &mut Para, after: &mut Vec<Block>, sec: Option<&mut Section>, cs: usize) {
        let d = recs[k].data;
        let id = ctrl_id(d);
        match id.as_str() {
            "secd" => {
                let Some(s) = sec else { return };
                let Some(pd) = children(recs, k).into_iter().find(|&c| recs[c].tag == PAGE_DEF) else { return };
                let p = recs[pd].data;
                let v = |n: usize| hwpunit(u32_at(p, n * 4) as f32);
                let (mut w, mut h) = (v(0), v(1));
                if w <= 0.0 || h <= 0.0 {
                    let d = Page::default();
                    (w, h) = (d.width, d.height);
                }
                if u32_at(p, 36) & 1 != 0 && w < h {
                    std::mem::swap(&mut w, &mut h);
                }
                let (left, right, top, bottom, header, footer, gutter) = (v(2), v(3), v(4), v(5), v(6), v(7), v(8));
                // HWP's top margin is to the header; the text starts below header + top.
                s.page = Page { width: w, height: h, left: left + gutter, right, top: top + header, bottom: bottom + footer, header: top, footer: bottom };
            }
            "head" | "foot" => {
                let blocks = self.sublist(recs, k).map(|(_, b)| b).unwrap_or_default();
                if let Some(s) = sec {
                    if id == "head" { s.header = blocks } else { s.footer = blocks }
                }
            }
            "pgnp" => {
                if let Some(s) = sec {
                    s.page_num = match (u32_at(d, 4) >> 8) & 0xF {
                        1 | 9 => PageNumPos::TopLeft,
                        2 => PageNumPos::TopCenter,
                        3 | 7 => PageNumPos::TopRight,
                        4 | 10 => PageNumPos::BottomLeft,
                        5 => PageNumPos::BottomCenter,
                        6 | 8 => PageNumPos::BottomRight,
                        _ => PageNumPos::None,
                    };
                }
            }
            "tbl " => {
                if let Some(t) = self.table(recs, k) {
                    after.push(Block::Table(t));
                }
            }
            "gso " => self.shape(recs, k, para, after, cs),
            "eqed" => {
                let (w, h) = obj_size(d);
                let script = children(recs, k).into_iter().find(|&c| recs[c].tag == EQEDIT).map(|c| wstr_at(recs[c].data, 4).0).unwrap_or_default();
                self.doc.note_skipped("수식 (모양만 표시)");
                para.runs.push(Run { kind: RunKind::Object { label: format!("수식: {script}"), width: w.max(10.0), height: h.max(10.0) }, cs });
            }
            "fn  " | "en  " => self.doc.note_skipped("각주·미주"),
            // 덧말 and 글자 겹침: keep the main text.
            "tdut" => {
                let t = wstr_at(d, 4).0;
                para.runs.push(Run::text(t, cs));
            }
            "tcps" => {
                let t = wstr_at(d, 4).0;
                para.runs.push(Run::text(t, cs));
            }
            // Column layout, fields, bookmarks, numbering, page hiding and
            // control, index marks and hidden comments change nothing we show.
            "cold" | "bokm" | "nwno" | "pghd" | "atno" | "pgct" | "idxm" | "tcmt" => {}
            s if s.starts_with('%') => {}
            "form" => {
                let (w, h) = obj_size(d);
                self.doc.note_skipped("양식 개체");
                para.runs.push(Run { kind: RunKind::Object { label: "양식 개체".into(), width: w, height: h }, cs });
            }
            other => self.doc.note_skipped(&format!("조판 부호 {}", other.trim_end())),
        }
    }

    /// A drawing object: a picture, a text box, or a shape we only outline.
    fn shape(&mut self, recs: &[Rec], k: usize, para: &mut Para, after: &mut Vec<Block>, cs: usize) {
        let (w, h) = obj_size(recs[k].data);
        let Some(sc) = children(recs, k).into_iter().find(|&c| recs[c].tag == SHAPE_COMPONENT) else {
            self.doc.note_skipped("그리기 개체");
            para.runs.push(Run { kind: RunKind::Object { label: "그리기 개체".into(), width: w, height: h }, cs });
            return;
        };
        let kids = children(recs, sc);
        let has = |tag: u16| kids.iter().any(|&c| recs[c].tag == tag);
        if let Some(&pic) = kids.iter().find(|&&c| recs[c].tag == SHAPE_COMPONENT_PICTURE) {
            // Border colour, thickness and kind; the image's corners; crop;
            // inner margins; brightness, contrast, effect; then the item id.
            let item = u16_at(recs[pic].data, 71) as usize;
            match self.image(item) {
                Some(img) => para.runs.push(Run { kind: RunKind::Picture(Picture { image: img, width: w, height: h }), cs }),
                None => {
                    self.doc.note_skipped("찾을 수 없는 그림");
                    para.runs.push(Run { kind: RunKind::Object { label: "그림".into(), width: w, height: h }, cs });
                }
            }
            return;
        }
        let label = if has(SHAPE_COMPONENT_CONTAINER) || has(SHAPE_COMPONENT) {
            "묶음 개체"
        } else if has(SHAPE_COMPONENT_OLE) {
            "OLE 개체"
        } else if has(SHAPE_COMPONENT_TEXTART) {
            "글맵시"
        } else if has_descendant(recs, k, VIDEO_DATA) {
            "동영상"
        } else if let Some((lh, blocks)) = self.sublist(recs, sc) {
            // A text box: a one-cell table, so its text shows and can be edited.
            let d = recs[sc].data;
            let b = shape_line(d);
            let fill = shape_fill(d);
            let bf = intern(&mut self.doc.border_fills, BorderFill { left: b, right: b, top: b, bottom: b, fill });
            let m = recs[lh].data;
            let mm = |n: usize| if m.len() >= 16 { hwpunit(i16_at(m, 8 + n * 2) as f32) } else { 1.4 };
            after.push(Block::Table(Table {
                col_widths: vec![w],
                row_heights: vec![h],
                cells: vec![Cell { row: 0, col: 0, rows: 1, cols: 1, blocks, bf, valign: VAlign::Top, margin: [mm(0), mm(1), mm(2), mm(3)] }],
                align: Align::Left,
                out_margin: [0.0; 4],
                repeat_header: false,
                inline: false,
            }));
            return;
        } else {
            "그리기 개체"
        };
        self.doc.note_skipped(label);
        para.runs.push(Run { kind: RunKind::Object { label: label.into(), width: w, height: h }, cs });
    }

    fn table(&mut self, recs: &[Rec], k: usize) -> Option<Table> {
        let kids = children(recs, k);
        // A caption, if any, is a list before the TABLE record; the cells follow it.
        let ti = kids.iter().position(|&c| recs[c].tag == TABLE)?;
        let t = recs[kids[ti]].data;
        let rows = (u16_at(t, 4) as usize).max(1);
        let cols = (u16_at(t, 6) as usize).max(1);
        let im = |n: usize| hwpunit(i16_at(t, 10 + n * 2) as f32);
        let mut cells = Vec::new();
        let mut spans: Vec<(usize, usize, f32)> = Vec::new();
        let mut rspans: Vec<(usize, usize, f32)> = Vec::new();
        for (at, &c) in kids.iter().enumerate().skip(ti + 1) {
            if recs[c].tag != LIST_HEADER {
                continue;
            }
            let l = recs[c].data;
            // The list header (paragraph count, properties), then the
            // cell's address, span, size, margins and border/fill.
            let props = u32_at(l, 4);
            let (col, row) = (u16_at(l, 8) as usize, u16_at(l, 10) as usize);
            let (cspan, rspan) = ((u16_at(l, 12) as usize).max(1), (u16_at(l, 14) as usize).max(1));
            let (w, h) = (hwpunit(u32_at(l, 16) as f32), hwpunit(u32_at(l, 20) as f32));
            spans.push((col, cspan, w));
            rspans.push((row, rspan, h));
            let m = |n: usize| hwpunit(u16_at(l, 24 + n * 2) as f32);
            let margin = if l.len() >= 32 { [m(0), m(1), m(2), m(3)] } else { [im(0), im(1), im(2), im(3)] };
            let valign = match (props >> 5) & 3 {
                1 => VAlign::Center,
                2 => VAlign::Bottom,
                _ => VAlign::Top,
            };
            let bf = (u16_at(l, 32) as usize).saturating_sub(1).min(self.doc.border_fills.len().saturating_sub(1));
            let blocks = self.list(recs, &kids, at + 1);
            cells.push(Cell { row, col, rows: rspan, cols: cspan, blocks, bf, valign, margin });
        }
        let d = recs[k].data;
        let props = u32_at(d, 4);
        let total_w = obj_size(d).0;
        let col_widths = solve_spans(cols, &spans, total_w);
        let row_heights: Vec<f32> = solve_spans(rows, &rspans, 0.0).into_iter().map(|h| h.max(0.0)).collect();
        let align = match (props >> 10) & 7 {
            1 => Align::Center,
            2 => Align::Right,
            _ => Align::Left,
        };
        let o = |n: usize| hwpunit(i16_at(d, 28 + n * 2) as f32);
        Some(Table {
            col_widths,
            row_heights,
            cells,
            align,
            out_margin: [o(0), o(1), o(2), o(3)],
            repeat_header: u32_at(t, 0) & 4 != 0,
            inline: props & 1 != 0,
        })
    }
}

/// A distribution document's (배포용 문서) section: a DISTRIBUTE_DOC_DATA
/// record, then the section's records encrypted with AES-128 in ECB mode.
/// The record's 256 bytes are scrambled with Visual C's `rand()` seeded by
/// their first four; unscrambled, they hold at `4 + (seed & 15)` the key
/// (the first 16 bytes of a password hash). Returns the plain section, still
/// deflated if the document is compressed.
fn decrypt_dist(raw: &[u8]) -> Option<Vec<u8>> {
    let recs = records(raw.get(..260)?);
    let head = recs.first().filter(|r| r.tag == 0x1C && r.data.len() == 256)?;
    let mut data = head.data.to_vec();
    let seed = u32_at(&data, 0);
    let mut state = seed;
    let mut rand = || {
        state = state.wrapping_mul(214013).wrapping_add(2531011);
        (state >> 16) & 0x7FFF
    };
    let (mut key, mut left) = (0u8, 0u32);
    for b in data.iter_mut() {
        if left == 0 {
            key = rand() as u8;
            left = (rand() & 0xF) + 1;
        }
        *b ^= key;
        left -= 1;
    }
    let at = 4 + (seed & 0xF) as usize;
    let key: [u8; 16] = data.get(at..at + 16)?.try_into().ok()?;
    let body = raw.get(260..)?;
    let aes = aes::Aes128::new(&key);
    let mut out = Vec::with_capacity(body.len());
    for chunk in body.as_chunks::<16>().0 {
        let mut block = *chunk;
        aes.decrypt(&mut block);
        out.extend_from_slice(&block);
    }
    Some(out)
}

/// AES-128 decryption, only as much as distribution documents need. The
/// tables are built at start from the field arithmetic, as in FIPS-197.
mod aes {
    fn xtime(a: u8) -> u8 {
        (a << 1) ^ if a & 0x80 != 0 { 0x1B } else { 0 }
    }

    fn mul(mut a: u8, mut b: u8) -> u8 {
        let mut p = 0;
        while b != 0 {
            if b & 1 != 0 {
                p ^= a;
            }
            a = xtime(a);
            b >>= 1;
        }
        p
    }

    /// The S-box and its inverse.
    fn sboxes() -> ([u8; 256], [u8; 256]) {
        let mut s = [0u8; 256];
        let mut inv = [0u8; 256];
        for (x, sx) in s.iter_mut().enumerate() {
            // Multiplicative inverse (0 maps to 0), then the affine map.
            let b = if x == 0 { 0 } else { (1..=255u8).find(|&y| mul(x as u8, y) == 1).unwrap_or(0) };
            let v = b ^ b.rotate_left(1) ^ b.rotate_left(2) ^ b.rotate_left(3) ^ b.rotate_left(4) ^ 0x63;
            *sx = v;
            inv[v as usize] = x as u8;
        }
        (s, inv)
    }

    pub struct Aes128 {
        round_keys: [[u8; 16]; 11],
        inv: [u8; 256],
    }

    impl Aes128 {
        pub fn new(key: &[u8; 16]) -> Aes128 {
            let (s, inv) = sboxes();
            let mut w = [[0u8; 4]; 44];
            for i in 0..4 {
                w[i].copy_from_slice(&key[i * 4..i * 4 + 4]);
            }
            let mut rcon = 1u8;
            for i in 4..44 {
                let mut t = w[i - 1];
                if i % 4 == 0 {
                    t = [s[t[1] as usize] ^ rcon, s[t[2] as usize], s[t[3] as usize], s[t[0] as usize]];
                    rcon = xtime(rcon);
                }
                for j in 0..4 {
                    w[i][j] = w[i - 4][j] ^ t[j];
                }
            }
            let mut round_keys = [[0u8; 16]; 11];
            for (r, rk) in round_keys.iter_mut().enumerate() {
                for c in 0..4 {
                    rk[c * 4..c * 4 + 4].copy_from_slice(&w[r * 4 + c]);
                }
            }
            Aes128 { round_keys, inv }
        }

        /// Decrypts one block in place; bytes are column by column.
        pub fn decrypt(&self, b: &mut [u8; 16]) {
            let add = |b: &mut [u8; 16], k: &[u8; 16]| b.iter_mut().zip(k).for_each(|(x, y)| *x ^= y);
            let inv_shift_sub = |b: &mut [u8; 16]| {
                let t = *b;
                for c in 0..4 {
                    for r in 0..4 {
                        // Row r moves right by r columns.
                        b[((c + r) % 4) * 4 + r] = self.inv[t[c * 4 + r] as usize];
                    }
                }
            };
            add(b, &self.round_keys[10]);
            for round in (1..10).rev() {
                inv_shift_sub(b);
                add(b, &self.round_keys[round]);
                for c in 0..4 {
                    let a = [b[c * 4], b[c * 4 + 1], b[c * 4 + 2], b[c * 4 + 3]];
                    for r in 0..4 {
                        b[c * 4 + r] = mul(a[r], 14) ^ mul(a[(r + 1) % 4], 11) ^ mul(a[(r + 2) % 4], 13) ^ mul(a[(r + 3) % 4], 9);
                    }
                }
            }
            inv_shift_sub(b);
            add(b, &self.round_keys[0]);
        }
    }
}

/// An object's size from the common part of its CTRL_HEADER: id,
/// properties, vertical and horizontal offsets, then width and height.
fn obj_size(d: &[u8]) -> (f32, f32) {
    let w = if d.len() >= 24 { u32_at(d, 16) as f32 } else { 2000.0 };
    let h = if d.len() >= 24 { u32_at(d, 20) as f32 } else { 2000.0 };
    (hwpunit(w), hwpunit(h))
}

/// Where a SHAPE_COMPONENT's line and fill start: after the ids, offsets,
/// sizes, rotation and the transformation matrices (a translation, then a
/// scale and a rotation per group level, six f64 each).
fn shape_line_at(d: &[u8]) -> usize {
    // The top shape repeats its id.
    let start = if u32_at(d, 0) == u32_at(d, 4) { 8 } else { 4 };
    let n = u16_at(d, start + 42) as usize;
    start + 44 + 48 + n * 96
}

fn shape_line(d: &[u8]) -> Border {
    let o = shape_line_at(d);
    if d.len() < o + 13 {
        return Border::default();
    }
    let kind = line_kind((u32_at(d, o + 8) & 0x3F) as u8);
    Border { kind, width: hwpunit(i32_at(d, o + 4) as f32).max(0.1), color: colorref(u32_at(d, o)).unwrap_or(Color::BLACK) }
}

fn shape_fill(d: &[u8]) -> Option<Color> {
    let o = shape_line_at(d) + 13;
    if u32_at(d, o) & 1 != 0 { colorref(u32_at(d, o + 4)) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Option<Vec<u8>> {
        let dir = std::env::var("TT_SAMPLES").ok()?;
        std::fs::read(std::path::Path::new(&dir).join(name)).ok()
    }

    #[test]
    fn record_headers() {
        // Tag 0x42, level 1, size 3; then a long record with a u32 size.
        let mut b = vec![];
        b.extend_from_slice(&(0x42u32 | 1 << 10 | 3 << 20).to_le_bytes());
        b.extend_from_slice(&[1, 2, 3]);
        b.extend_from_slice(&(0x43u32 | 0xFFF << 20).to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&[9, 9]);
        let r = records(&b);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].tag, r[0].level, r[0].data), (0x42, 1, &[1u8, 2, 3][..]));
        assert_eq!((r[1].tag, r[1].data.len()), (0x43, 2));
        // Cut short: dropped, no panic.
        assert_eq!(records(&b[..b.len() - 1]).len(), 1);
        assert_eq!(ctrl_id(&u32::from_be_bytes(*b"tbl ").to_le_bytes()), "tbl ");
    }

    #[test]
    fn aes_known_answer() {
        // FIPS-197 appendix C.1.
        let key: [u8; 16] = std::array::from_fn(|i| i as u8);
        let mut b: [u8; 16] = [0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a];
        aes::Aes128::new(&key).decrypt(&mut b);
        let want: [u8; 16] = std::array::from_fn(|i| (i as u8) * 0x11);
        assert_eq!(b, want);
    }

    #[test]
    fn reads_sample_table() {
        let Some(b) = sample("hwplib/sample_hwp/basic/표.hwp") else { return };
        let d = read(&b).unwrap();
        let t = d.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("table");
        assert!(t.cells.len() > 1);
        assert!(!d.plain_text().trim().is_empty());
    }

    /// The blank template saved as hwp and as hwpx must read the same.
    #[test]
    fn blank_matches_hwpx() {
        let (Some(a), Some(b)) = (sample("hwplib/sample_hwp/blank.hwp"), sample("hwpxlib/testFile/tool/blank.hwpx")) else { return };
        let (a, b) = (read(&a).unwrap(), crate::hwpx::read(&b).unwrap());
        // The hwpx template is newer and has a few more styles at the end.
        assert!(a.para_styles.len() >= 12 && a.char_styles.len() >= 5);
        assert_eq!(a.para_styles[..12], b.para_styles[..12]);
        assert_eq!(a.char_styles[..5], b.char_styles[..5]);
        assert_eq!(a.border_fills[..2], b.border_fills[..2]);
        assert_eq!(a.sections[0].page, b.sections[0].page);
    }

    #[test]
    fn reads_distribution_document() {
        let Some(b) = sample("hwplib/sample_hwp/distribution.hwp") else { return };
        let d = read(&b).unwrap();
        assert!(d.plain_text().contains("입찰공고"));
    }

    #[test]
    fn reads_picture_and_text_box() {
        if let Some(b) = sample("hwplib/sample_hwp/basic/그림.hwp") {
            let d = read(&b).unwrap();
            assert!(!d.images.is_empty());
            let p = d.para(&d.para_paths()[0]).unwrap();
            assert!(p.runs.iter().any(|r| matches!(r.kind, RunKind::Picture(_))));
        }
        if let Some(b) = sample("hwplib/sample_hwp/basic/글상자.hwp") {
            let d = read(&b).unwrap();
            assert!(d.sections[0].blocks.iter().any(|b| matches!(b, Block::Table(t) if t.cells.len() == 1)));
        }
    }

    /// Damaged records read as something or nothing, never a panic.
    #[test]
    fn damaged_records_do_not_panic() {
        let Some(b) = sample("hwplib/sample_hwp/basic/표.hwp") else { return };
        let mut ctx = Ctx { doc: Document::default(), cf: cfb::CompoundFile::open(Cursor::new(&b[..])).unwrap(), compressed: true, bin: Vec::new(), bin_loaded: HashMap::new(), depth: 0 };
        ctx.compressed = u32_at(&stream(&mut ctx.cf, "/FileHeader").unwrap(), 36) & 1 != 0;
        let info = ctx.stream_data("/DocInfo").unwrap();
        ctx.doc_info(&info, 0x0500_0000);
        let data = ctx.stream_data("/BodyText/Section0").unwrap();
        let mut seed = 1u32;
        for _ in 0..300 {
            let mut d = data.clone();
            for _ in 0..8 {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let i = (seed >> 8) as usize % d.len();
                d[i] = (seed >> 3) as u8;
            }
            let recs = records(&d);
            let _ = ctx.section(&recs);
        }
    }

    /// Every sample opens or fails with a message, and a cut-off file too.
    #[test]
    fn samples_do_not_panic() {
        let Ok(dir) = std::env::var("TT_SAMPLES") else { return };
        let mut stack = vec![std::path::PathBuf::from(dir).join("hwplib")];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "hwp") {
                    let b = std::fs::read(&p).unwrap();
                    let _ = read(&b);
                    let _ = read(&b[..b.len() / 2]);
                }
            }
        }
    }
}
