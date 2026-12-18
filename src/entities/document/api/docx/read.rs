//! Reading docx. Word resolves formatting in layers — document defaults,
//! table style, numbering level, paragraph style (with its `basedOn`
//! chain), character style, then direct formatting — so each layer is
//! parsed into a struct of optional values (`RPr`, `PPr`) and merged in
//! that order; only the merged result becomes a `CharStyle`/`ParaStyle`.
//!
//! What is approximated:
//! - Lists: the number or bullet is computed while reading and put at the
//!   start of the paragraph as plain text (the model has no numbering).
//!   With Word's usual tab after the number, the paragraph's tab interval
//!   is set to its hanging indent so the text after the number lines up
//!   with the following lines.
//! - Floating (anchored) pictures are put in the text like inline ones;
//!   text boxes become one-cell tables after their paragraph, as hwpx does.
//! - Fields show their last result as Word saved it; a page number field
//!   alone in a header/footer paragraph becomes the section's page number.

use std::collections::HashMap;
use std::io::Read as _;

use super::{HIGHLIGHTS, emu, twip};
use crate::entities::document::api::hwpx::{parse_color, solve_spans};
use crate::entities::document::model::*;
use crate::shared::lib::xml::{self, Elem};

/// An on/off property: present without `w:val`, or with a true value.
fn on(e: &Elem) -> bool {
    !matches!(e.attr("val"), Some("0" | "false" | "off" | "none"))
}

fn val<'a>(e: &'a Elem, name: &str) -> Option<&'a str> {
    e.child(name).and_then(|c| c.attr("val"))
}

/// Run properties of one layer; `None` means "not said here".
#[derive(Clone, Debug, Default)]
struct RPr {
    ea: Option<String>,
    latin: Option<String>,
    size: Option<f32>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    color: Option<Color>,
    highlight: Option<Option<Color>>,
    shade: Option<Option<Color>>,
    vert: Option<i8>,
    ratio: Option<f32>,
    /// Letter spacing in points (Word keeps an absolute amount).
    spacing: Option<f32>,
    hidden: Option<bool>,
}

macro_rules! over {
    ($a:ident, $b:ident, $($f:ident),*) => { $( if $b.$f.is_some() { $a.$f = $b.$f.clone(); } )* };
}

impl RPr {
    fn merge(&mut self, o: &RPr) {
        over!(self, o, ea, latin, size, bold, italic, underline, strike, color, highlight, shade, vert, ratio, spacing, hidden);
    }
    fn with(&self, o: &RPr) -> RPr {
        let mut r = self.clone();
        r.merge(o);
        r
    }
}

#[derive(Clone, Debug, Default)]
struct PPr {
    align: Option<Align>,
    /// Word's left indent (where lines other than a hanging first start).
    left: Option<f32>,
    right: Option<f32>,
    /// First line: + firstLine, − hanging.
    first: Option<f32>,
    before: Option<f32>,
    after: Option<f32>,
    line: Option<LineSpacing>,
    page_break: Option<bool>,
    keep_next: Option<bool>,
    word_wrap: Option<bool>,
    num_id: Option<String>,
    ilvl: Option<usize>,
    /// No space between paragraphs of the same style (lists use this).
    contextual: Option<bool>,
}

impl PPr {
    fn merge(&mut self, o: &PPr) {
        over!(self, o, align, left, right, first, before, after, line, page_break, keep_next, word_wrap, num_id, ilvl, contextual);
    }
}

/// Table-level borders and margins: top, left, bottom, right, insideH, insideV.
#[derive(Clone, Debug, Default)]
struct TblPr {
    borders: [Option<Border>; 6],
    /// Cell margins: left, right, top, bottom.
    mar: [Option<f32>; 4],
    shd: Option<Option<Color>>,
}

impl TblPr {
    fn merge(&mut self, o: &TblPr) {
        for i in 0..6 {
            if o.borders[i].is_some() {
                self.borders[i] = o.borders[i];
            }
        }
        for i in 0..4 {
            if o.mar[i].is_some() {
                self.mar[i] = o.mar[i];
            }
        }
        if o.shd.is_some() {
            self.shd = o.shd;
        }
    }
}

#[derive(Clone, Debug, Default)]
struct StyleDef {
    based: Option<String>,
    rpr: RPr,
    ppr: PPr,
    tbl: TblPr,
}

/// Theme fonts: (major, minor) Latin and East Asian faces.
#[derive(Clone, Debug, Default)]
struct Theme {
    major: (String, String),
    minor: (String, String),
}

#[derive(Clone, Debug, Default)]
struct Level {
    fmt: String,
    text: String,
    start: i64,
    suff: String,
    ppr: PPr,
    rpr: RPr,
}

#[derive(Default)]
struct Numbering {
    abs: HashMap<String, Vec<Level>>,
    /// numId -> (abstractNumId, level overrides, whether it restarts the count).
    nums: HashMap<String, (String, HashMap<usize, Level>, bool)>,
    counters: HashMap<String, [Option<i64>; 9]>,
}

/// An open complex field: whether we are past its `separate`, and its code.
struct Field {
    result: bool,
    instr: String,
}

struct Ctx {
    doc: Document,
    files: HashMap<String, Vec<u8>>,
    styles: HashMap<String, StyleDef>,
    default_para: Option<String>,
    default_table: Option<String>,
    dd_r: RPr,
    dd_p: PPr,
    theme: Theme,
    /// Script tag of the East Asian theme font (Hang, Jpan, Hans, Hant).
    ea_script: String,
    num: Numbering,
    /// Relationships of the part being read: id -> path in the zip.
    rels: HashMap<String, String>,
    images: HashMap<String, usize>,
    tab: f32,
    fields: Vec<Field>,
    /// Run and paragraph properties of the tables we are inside.
    table_style: Vec<(RPr, PPr)>,
    text_width: f32,
    /// Reading a header or footer: page number fields are looked for.
    in_hdr: bool,
    page_field: Option<Align>,
    /// Style of the paragraph just read, if it asked for contextual spacing.
    prev_contextual: Option<String>,
}

/// Paragraph being assembled.
struct PState {
    para: Para,
    after: Vec<Block>,
    base: RPr,
    page_field: bool,
}

pub fn read(bytes: &[u8]) -> Result<Document, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("docx 압축을 풀 수 없습니다: {e}"))?;
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| format!("docx 압축을 풀 수 없습니다: {e}"))?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let mut v = Vec::new();
        f.read_to_end(&mut v).map_err(|e| format!("docx 압축을 풀 수 없습니다: {e}"))?;
        files.insert(name, v);
    }

    // The main part is named by the package relationships.
    let main = rels_of(&files, "")
        .into_iter()
        .find(|(_, t, _)| t.ends_with("/officeDocument"))
        .map(|(_, _, p)| p)
        .unwrap_or_else(|| "word/document.xml".into());
    let main_xml = file(&files, &main).ok_or("docx 안에 본문(word/document.xml)이 없습니다")?;
    let root = xml::parse(main_xml).map_err(|e| format!("docx 본문을 읽을 수 없습니다: {e}"))?;
    let doc_rels = rels_of(&files, &main);
    let part = |kind: &str| -> Option<Elem> {
        let p = doc_rels.iter().find(|(_, t, _)| t.ends_with(kind))?;
        xml::parse(file(&files, &p.2)?).ok()
    };
    let styles_xml = part("/styles");
    let numbering_xml = part("/numbering");
    let theme_xml = part("/theme");
    let settings_xml = part("/settings");

    let mut ctx = Ctx {
        doc: Document { format: Some(Format::Docx), ..Default::default() },
        files: HashMap::new(),
        styles: HashMap::new(),
        default_para: None,
        default_table: None,
        dd_r: RPr::default(),
        dd_p: PPr::default(),
        theme: Theme::default(),
        ea_script: "Hang".into(),
        num: Numbering::default(),
        rels: doc_rels.iter().map(|(id, _, p)| (id.clone(), p.clone())).collect(),
        images: HashMap::new(),
        tab: 36.0,
        fields: Vec::new(),
        table_style: Vec::new(),
        text_width: 468.0,
        in_hdr: false,
        page_field: None,
        prev_contextual: None,
    };
    if let Some(s) = &settings_xml {
        if let Some(t) = s.child("defaultTabStop").and_then(|t| t.attr_f("val")) {
            if t > 0.0 {
                ctx.tab = twip(t);
            }
        }
        if let Some(l) = s.child("themeFontLang").and_then(|t| t.attr("eastAsia")) {
            ctx.ea_script = match l.split('-').next().unwrap_or("") {
                "ja" => "Jpan",
                "zh" if l.ends_with("TW") || l.ends_with("HK") => "Hant",
                "zh" => "Hans",
                _ => "Hang",
            }
            .into();
        }
    }
    if let Some(t) = &theme_xml {
        ctx.theme(t);
    }
    if let Some(s) = &styles_xml {
        ctx.read_styles(s);
    }
    if let Some(n) = &numbering_xml {
        ctx.read_numbering(n);
    }
    ctx.files = files;

    // Style 0 is the default paragraph style, which empty paragraphs and
    // new text fall back on.
    let (r0, p0) = ctx.para_layers(None);
    let cs0 = ctx.char_style(&r0);
    let ps0 = ctx.para_style(&p0);
    ctx.doc.char_styles.push(cs0);
    ctx.doc.para_styles.push(ps0);
    ctx.doc.border_fills.push(BorderFill::default());

    let body = root.child("body").ok_or("docx 본문(w:body)이 비어 있습니다")?;
    ctx.body(body, &doc_rels);
    let mut doc = ctx.doc;
    doc.ensure_editable();
    Ok(doc)
}

/// A file by its zip path, ignoring case if need be (rels are not always
/// written with the same case as the zip entries).
fn file<'a>(files: &'a HashMap<String, Vec<u8>>, path: &str) -> Option<&'a Vec<u8>> {
    files.get(path).or_else(|| files.iter().find(|(k, _)| k.eq_ignore_ascii_case(path)).map(|(_, v)| v))
}

/// Relationships of `part` ("" for the package): (id, type, target path).
fn rels_of(files: &HashMap<String, Vec<u8>>, part: &str) -> Vec<(String, String, String)> {
    let (dir, name) = match part.rfind('/') {
        Some(i) => (&part[..i], &part[i + 1..]),
        None => ("", part),
    };
    let rels_path = if dir.is_empty() { format!("_rels/{name}.rels") } else { format!("{dir}/_rels/{name}.rels") };
    let Some(r) = file(files, &rels_path).and_then(|d| xml::parse(d).ok()) else { return Vec::new() };
    let mut out = Vec::new();
    for rel in r.children_named("Relationship") {
        if rel.attr("TargetMode") == Some("External") {
            continue;
        }
        let (Some(id), Some(t), Some(target)) = (rel.attr("Id"), rel.attr("Type"), rel.attr("Target")) else { continue };
        let target = target.replace("%20", " ");
        let joined = if let Some(abs) = target.strip_prefix('/') { abs.to_string() } else if dir.is_empty() { target } else { format!("{dir}/{target}") };
        // Fold "a/../b".
        let mut parts: Vec<&str> = Vec::new();
        for seg in joined.split('/') {
            match seg {
                ".." => {
                    parts.pop();
                }
                "." | "" => {}
                s => parts.push(s),
            }
        }
        out.push((id.to_string(), t.to_string(), parts.join("/")));
    }
    out
}

fn border(e: &Elem) -> Border {
    let v = e.attr("val").unwrap_or("single");
    let kind = match v {
        "nil" | "none" => LineKind::None,
        "double" | "triple" | "thinThickSmallGap" | "thickThinSmallGap" | "thinThickMediumGap" | "thickThinMediumGap" | "thinThickLargeGap" | "thickThinLargeGap" | "thinThickThinSmallGap" => LineKind::Double,
        "dotted" => LineKind::Dot,
        "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" | "dashDotStroked" => LineKind::Dash,
        _ => LineKind::Solid,
    };
    let width = e.attr_f("sz").map(|s| s / 8.0).unwrap_or(0.5).max(0.25);
    let color = e.attr("color").and_then(parse_color).unwrap_or(Color::BLACK);
    Border { kind, width, color }
}

/// Fill of a `w:shd`: the fill colour, or a solid pattern's colour.
fn shading(e: &Elem) -> Option<Color> {
    if let Some(c) = e.attr("fill").and_then(parse_color) {
        return Some(c);
    }
    if e.attr("val") == Some("solid") {
        return Some(e.attr("color").and_then(parse_color).unwrap_or(Color::BLACK));
    }
    None
}

/// A width in `w:tblW`/`w:tcW` form, given the text width for percentages.
fn width_of(e: &Elem, text_width: f32) -> Option<f32> {
    let w = e.attr("w")?;
    match e.attr("type").unwrap_or("dxa") {
        "pct" => {
            let pct = match w.strip_suffix('%') {
                Some(p) => p.trim().parse::<f32>().ok()?,
                None => w.trim().parse::<f32>().ok()? / 50.0,
            };
            Some(text_width * pct / 100.0).filter(|v| *v > 0.0)
        }
        "dxa" => w.trim().parse::<f32>().ok().map(twip).filter(|v| *v > 0.0),
        _ => None,
    }
}

/// A CSS-ish length from a VML style ("12.5pt", "1in", "40px").
fn css_len(s: &str) -> Option<f32> {
    let s = s.trim();
    let num: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    let v: f32 = num.parse().ok()?;
    let unit = &s[num.len()..];
    Some(match unit.trim() {
        "in" => v * 72.0,
        "cm" => v * 72.0 / 2.54,
        "mm" => v * 72.0 / 25.4,
        "px" => v * 0.75,
        "emu" => emu(v),
        _ => v,
    })
}

fn vml_size(e: &Elem) -> (f32, f32) {
    let style = e.attr("style").unwrap_or("");
    let mut w = 72.0;
    let mut h = 72.0;
    for kv in style.split(';') {
        let mut it = kv.splitn(2, ':');
        let (Some(k), Some(v)) = (it.next(), it.next()) else { continue };
        match k.trim() {
            "width" => w = css_len(v).unwrap_or(w),
            "height" => h = css_len(v).unwrap_or(h),
            _ => {}
        }
    }
    (w, h)
}

/// Symbol-font characters live in the private use area (U+F0xx); the
/// common bullets get their Unicode look-alikes.
fn map_symbol(c: u32) -> char {
    let low = if (0xF000..=0xF0FF).contains(&c) { c - 0xF000 } else { c };
    if (0xF000..=0xF0FF).contains(&c) || c < 0x100 && c != low {
        return match low {
            0xB7 | 0x9F | 0x6C => '•',
            0xA7 | 0x6E | 0xA8 => '▪',
            0x71 => '❑',
            0x76 => '❖',
            0xD8 | 0xE0 => '➢',
            0xFC => '✓',
            0xFB => '✗',
            0x6F => '□',
            0x2D => '–',
            l if (0x20..0x7F).contains(&l) => char::from_u32(l).unwrap_or('•'),
            _ => '•',
        };
    }
    char::from_u32(c).unwrap_or('•')
}

fn roman(mut n: i64, upper: bool) -> String {
    if n <= 0 || n >= 4000 {
        return n.to_string();
    }
    let table = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let mut s = String::new();
    for (v, r) in table {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    if upper { s.to_uppercase() } else { s }
}

fn letters(n: i64, upper: bool) -> String {
    if n <= 0 {
        return n.to_string();
    }
    // Word repeats the letter: a..z, aa..zz, ...
    let c = (b'a' + ((n - 1) % 26) as u8) as char;
    let s: String = std::iter::repeat_n(c, ((n - 1) / 26 + 1) as usize).collect();
    if upper { s.to_uppercase() } else { s }
}

fn cycle(n: i64, list: &[&str]) -> String {
    if n <= 0 {
        return n.to_string();
    }
    list[((n - 1) as usize) % list.len()].to_string()
}

fn format_num(n: i64, fmt: &str) -> String {
    match fmt {
        "upperRoman" => roman(n, true),
        "lowerRoman" => roman(n, false),
        "upperLetter" => letters(n, true),
        "lowerLetter" => letters(n, false),
        "decimalZero" => format!("{n:02}"),
        "ganada" => cycle(n, &["가", "나", "다", "라", "마", "바", "사", "아", "자", "차", "카", "타", "파", "하"]),
        "chosung" => cycle(n, &["ㄱ", "ㄴ", "ㄷ", "ㄹ", "ㅁ", "ㅂ", "ㅅ", "ㅇ", "ㅈ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ"]),
        "koreanDigital" | "koreanDigital2" => cycle(n, &["일", "이", "삼", "사", "오", "육", "칠", "팔", "구", "십"]),
        "koreanCounting" => cycle(n, &["하나", "둘", "셋", "넷", "다섯", "여섯", "일곱", "여덟", "아홉", "열"]),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" if (1..=20).contains(&n) => char::from_u32(0x2460 + n as u32 - 1).unwrap().to_string(),
        "decimalFullWidth" | "decimalFullWidth2" => n.to_string().chars().map(|c| char::from_u32(c as u32 - '0' as u32 + 0xFF10).unwrap_or(c)).collect(),
        "none" => String::new(),
        _ => n.to_string(),
    }
}

impl Ctx {
    fn theme(&mut self, t: &Elem) {
        let Some(fs) = t.find("fontScheme") else { return };
        let script = self.ea_script.clone();
        let group = |name: &str| -> (String, String) {
            let Some(g) = fs.child(name) else { return Default::default() };
            let latin = g.child("latin").and_then(|l| l.attr("typeface")).unwrap_or("").to_string();
            let mut ea = g.child("ea").and_then(|l| l.attr("typeface")).unwrap_or("").to_string();
            if ea.is_empty() {
                ea = g.children_named("font").find(|f| f.attr("script") == Some(script.as_str())).and_then(|f| f.attr("typeface")).unwrap_or("").to_string();
            }
            (latin, ea)
        };
        self.theme.major = group("majorFont");
        self.theme.minor = group("minorFont");
    }

    fn theme_font(&self, name: &str) -> Option<String> {
        let g = if name.starts_with("major") { &self.theme.major } else { &self.theme.minor };
        let f = if name.ends_with("EastAsia") { &g.1 } else { &g.0 };
        Some(f.clone()).filter(|f| !f.is_empty())
    }

    fn rpr(&self, e: Option<&Elem>) -> RPr {
        let mut r = RPr::default();
        let Some(e) = e else { return r };
        for c in e.elems() {
            match c.name.as_str() {
                "rFonts" => {
                    let latin = c.attr("asciiTheme").and_then(|t| self.theme_font(t)).or_else(|| c.attr("ascii").or(c.attr("hAnsi")).map(String::from));
                    let ea = c.attr("eastAsiaTheme").and_then(|t| self.theme_font(t)).or_else(|| c.attr("eastAsia").map(String::from));
                    if latin.is_some() {
                        r.latin = latin;
                    }
                    if ea.is_some() {
                        r.ea = ea;
                    }
                }
                "sz" => r.size = c.attr_f("val").map(|v| v / 2.0).filter(|v| *v > 0.0),
                "b" => r.bold = Some(on(c)),
                "i" => r.italic = Some(on(c)),
                "u" => r.underline = Some(on(c)),
                "strike" | "dstrike" => r.strike = Some(on(c)),
                "color" => r.color = Some(c.attr("val").and_then(parse_color).unwrap_or(Color::BLACK)),
                "highlight" => r.highlight = Some(c.attr("val").and_then(|v| HIGHLIGHTS.iter().find(|(n, _)| *n == v)).map(|(_, c)| *c)),
                "shd" => r.shade = Some(shading(c)),
                "vertAlign" => {
                    r.vert = Some(match c.attr("val") {
                        Some("superscript") => 1,
                        Some("subscript") => -1,
                        _ => 0,
                    })
                }
                "w" => r.ratio = c.attr_f("val").filter(|v| *v > 0.0),
                "spacing" => r.spacing = c.attr_f("val").map(twip),
                "vanish" => r.hidden = Some(on(c)),
                _ => {}
            }
        }
        r
    }

    fn ppr(&self, e: Option<&Elem>) -> PPr {
        let mut p = PPr::default();
        let Some(e) = e else { return p };
        for c in e.elems() {
            match c.name.as_str() {
                "jc" => {
                    p.align = Some(match c.attr("val").unwrap_or("left") {
                        "center" => Align::Center,
                        "right" | "end" => Align::Right,
                        "both" | "lowKashida" | "mediumKashida" | "highKashida" => Align::Justify,
                        "distribute" | "thaiDistribute" => Align::Distribute,
                        _ => Align::Left,
                    })
                }
                "ind" => {
                    if let Some(v) = c.attr_f("left").or(c.attr_f("start")) {
                        p.left = Some(twip(v));
                    }
                    if let Some(v) = c.attr_f("right").or(c.attr_f("end")) {
                        p.right = Some(twip(v));
                    }
                    if let Some(v) = c.attr_f("firstLine") {
                        p.first = Some(twip(v));
                    }
                    if let Some(v) = c.attr_f("hanging") {
                        p.first = Some(-twip(v));
                    }
                }
                "spacing" => {
                    if let Some(v) = c.attr_f("before") {
                        p.before = Some(twip(v));
                    }
                    if c.attr("beforeAutospacing").is_some_and(|v| v == "1" || v == "true" || v == "on") {
                        p.before = Some(14.0);
                    }
                    if let Some(v) = c.attr_f("after") {
                        p.after = Some(twip(v));
                    }
                    if c.attr("afterAutospacing").is_some_and(|v| v == "1" || v == "true" || v == "on") {
                        p.after = Some(14.0);
                    }
                    if let Some(v) = c.attr_f("line") {
                        p.line = Some(match c.attr("lineRule").unwrap_or("auto") {
                            "exact" => LineSpacing::Exactly(twip(v.abs())),
                            "atLeast" => LineSpacing::AtLeast(twip(v)),
                            _ => LineSpacing::Multiple((v / 240.0).max(0.06)),
                        });
                    }
                }
                "pageBreakBefore" => p.page_break = Some(on(c)),
                "keepNext" => p.keep_next = Some(on(c)),
                "contextualSpacing" => p.contextual = Some(on(c)),
                "wordWrap" => p.word_wrap = Some(on(c)),
                "numPr" => {
                    if let Some(n) = val(c, "numId") {
                        p.num_id = Some(n.to_string());
                    }
                    if let Some(l) = val(c, "ilvl").and_then(|v| v.parse().ok()) {
                        p.ilvl = Some(l);
                    }
                }
                _ => {}
            }
        }
        p
    }

    fn tblpr(&self, e: Option<&Elem>) -> TblPr {
        let mut t = TblPr::default();
        let Some(e) = e else { return t };
        if let Some(b) = e.child("tblBorders") {
            for (i, names) in [["top", "top"], ["left", "start"], ["bottom", "bottom"], ["right", "end"], ["insideH", "insideH"], ["insideV", "insideV"]].iter().enumerate() {
                if let Some(s) = b.child(names[0]).or_else(|| b.child(names[1])) {
                    t.borders[i] = Some(border(s));
                }
            }
        }
        if let Some(m) = e.child("tblCellMar") {
            for (i, names) in [["left", "start"], ["right", "end"], ["top", "top"], ["bottom", "bottom"]].iter().enumerate() {
                if let Some(s) = m.child(names[0]).or_else(|| m.child(names[1])) {
                    t.mar[i] = s.attr_f("w").map(twip);
                }
            }
        }
        if let Some(s) = e.child("shd") {
            t.shd = Some(shading(s));
        }
        t
    }

    fn read_styles(&mut self, s: &Elem) {
        if let Some(dd) = s.child("docDefaults") {
            self.dd_r = self.rpr(dd.child("rPrDefault").and_then(|r| r.child("rPr")));
            self.dd_p = self.ppr(dd.child("pPrDefault").and_then(|r| r.child("pPr")));
        }
        for st in s.children_named("style") {
            let Some(id) = st.attr("styleId") else { continue };
            let kind = st.attr("type").unwrap_or("paragraph");
            if st.attr("default").is_some_and(|d| d == "1" || d == "true") {
                match kind {
                    "paragraph" => self.default_para = Some(id.to_string()),
                    "table" => self.default_table = Some(id.to_string()),
                    _ => {}
                }
            }
            let def = StyleDef {
                based: val(st, "basedOn").map(String::from),
                rpr: self.rpr(st.child("rPr")),
                ppr: self.ppr(st.child("pPr")),
                tbl: self.tblpr(st.child("tblPr")),
            };
            self.styles.insert(id.to_string(), def);
        }
    }

    fn read_numbering(&mut self, n: &Elem) {
        let level = |ctx: &Ctx, l: &Elem| Level {
            fmt: val(l, "numFmt").unwrap_or("decimal").to_string(),
            text: val(l, "lvlText").unwrap_or("").to_string(),
            start: val(l, "start").and_then(|v| v.parse().ok()).unwrap_or(1),
            suff: val(l, "suff").unwrap_or("tab").to_string(),
            ppr: ctx.ppr(l.child("pPr")),
            rpr: ctx.rpr(l.child("rPr")),
        };
        for a in n.children_named("abstractNum") {
            let Some(id) = a.attr("abstractNumId") else { continue };
            let mut levels = vec![Level::default(); 9];
            for l in a.children_named("lvl") {
                let i = l.attr_i("ilvl").unwrap_or(0).clamp(0, 8) as usize;
                levels[i] = level(self, l);
            }
            self.num.abs.insert(id.to_string(), levels);
        }
        for m in n.children_named("num") {
            let (Some(id), Some(abs)) = (m.attr("numId"), val(m, "abstractNumId")) else { continue };
            let mut over = HashMap::new();
            let mut restart = false;
            for o in m.children_named("lvlOverride") {
                let i = o.attr_i("ilvl").unwrap_or(0).clamp(0, 8) as usize;
                let mut l = o.child("lvl").map(|l| level(self, l)).or_else(|| self.num.abs.get(abs).map(|v| v[i].clone())).unwrap_or_default();
                if let Some(s) = val(o, "startOverride").and_then(|v| v.parse().ok()) {
                    l.start = s;
                    restart = true;
                }
                over.insert(i, l);
            }
            self.num.nums.insert(id.to_string(), (abs.to_string(), over, restart));
        }
    }

    /// The `basedOn` chain of a style, root first.
    fn chain(&self, id: &str) -> Vec<&StyleDef> {
        let mut v = Vec::new();
        let mut cur = Some(id.to_string());
        while let Some(c) = cur {
            if v.len() > 20 {
                break;
            }
            let Some(s) = self.styles.get(&c) else { break };
            v.push(s);
            cur = s.based.clone();
        }
        v.reverse();
        v
    }

    /// Run and paragraph layers of a paragraph style (or the default one),
    /// over the document defaults and the enclosing table's style.
    fn para_layers(&self, style: Option<&str>) -> (RPr, PPr) {
        self.para_layers_with(style, None)
    }

    fn para_layers_with(&self, style: Option<&str>, level: Option<&PPr>) -> (RPr, PPr) {
        let mut r = self.dd_r.clone();
        let mut p = self.dd_p.clone();
        if let Some((tr, tp)) = self.table_style.last() {
            r.merge(tr);
            p.merge(tp);
        }
        if let Some(l) = level {
            p.merge(l);
        }
        let id = style.map(String::from).or_else(|| self.default_para.clone());
        if let Some(id) = id {
            for s in self.chain(&id) {
                r.merge(&s.rpr);
                p.merge(&s.ppr);
            }
        }
        (r, p)
    }

    fn char_style(&self, r: &RPr) -> CharStyle {
        let latin = r.latin.clone().or_else(|| r.ea.clone()).unwrap_or_else(|| "Times New Roman".into());
        let font = r.ea.clone().unwrap_or_else(|| latin.clone());
        let size = r.size.unwrap_or(10.0);
        CharStyle {
            font,
            latin,
            size,
            bold: r.bold.unwrap_or(false),
            italic: r.italic.unwrap_or(false),
            underline: r.underline.unwrap_or(false),
            strike: r.strike.unwrap_or(false),
            color: r.color.unwrap_or(Color::BLACK),
            // A highlight wins over shading; "none" hides it.
            highlight: match r.highlight {
                Some(h) => h,
                None => r.shade.flatten(),
            },
            vert: r.vert.unwrap_or(0),
            ratio: r.ratio.unwrap_or(100.0),
            spacing: r.spacing.map(|s| s / size * 100.0).unwrap_or(0.0),
        }
    }

    fn para_style(&self, p: &PPr) -> ParaStyle {
        let left = p.left.unwrap_or(0.0);
        let first = p.first.unwrap_or(0.0);
        ParaStyle {
            align: p.align.unwrap_or(Align::Left),
            // The model hangs from `left`; Word hangs back from it.
            left: if first < 0.0 { left + first } else { left },
            right: p.right.unwrap_or(0.0),
            indent: first,
            before: p.before.unwrap_or(0.0),
            after: p.after.unwrap_or(0.0),
            line: p.line.unwrap_or(LineSpacing::Multiple(1.0)),
            page_break_before: p.page_break.unwrap_or(false),
            keep_with_next: p.keep_next.unwrap_or(false),
            // Word keeps Korean words whole unless "wordWrap" is turned off.
            keep_korean_words: p.word_wrap.unwrap_or(true),
            tab: self.tab,
        }
    }

    fn cs(&mut self, r: &RPr) -> usize {
        let s = self.char_style(r);
        intern(&mut self.doc.char_styles, s)
    }

    fn image(&mut self, rid: &str) -> Option<usize> {
        let path = self.rels.get(rid)?.clone();
        if let Some(&i) = self.images.get(&path) {
            return Some(i);
        }
        let bytes = file(&self.files, &path)?.clone();
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        self.doc.images.push(Image { bytes, ext });
        let i = self.doc.images.len() - 1;
        self.images.insert(path, i);
        Some(i)
    }

    fn page_of(&self, sp: Option<&Elem>) -> Page {
        let sz = sp.and_then(|s| s.child("pgSz"));
        let m = sp.and_then(|s| s.child("pgMar"));
        let mv = |n: &str, d: f32| m.and_then(|m| m.attr_f(n)).map(|v| twip(v.abs())).unwrap_or(d);
        let mut w = sz.and_then(|s| s.attr_f("w")).map(twip).unwrap_or(612.0);
        let mut h = sz.and_then(|s| s.attr_f("h")).map(twip).unwrap_or(792.0);
        if sz.and_then(|s| s.attr("orient")) == Some("landscape") && w < h {
            std::mem::swap(&mut w, &mut h);
        }
        // Word's top/bottom margins already run to the body text, and its
        // header/footer distances are from the paper edge, as in the model.
        Page {
            width: w,
            height: h,
            left: mv("left", 72.0) + mv("gutter", 0.0),
            right: mv("right", 72.0),
            top: mv("top", 72.0),
            bottom: mv("bottom", 72.0),
            header: mv("header", 36.0),
            footer: mv("footer", 36.0),
        }
    }

    /// The body, cut into sections at each `w:sectPr`.
    fn body(&mut self, body: &Elem, doc_rels: &[(String, String, String)]) {
        let mut sect_prs = Vec::new();
        body.find_all("sectPr", &mut sect_prs);
        let mut k = 0;
        let mut blocks = Vec::new();
        let mut hdr: (Vec<Block>, PageNumPos) = (Vec::new(), PageNumPos::None);
        let mut ftr: (Vec<Block>, PageNumPos) = (Vec::new(), PageNumPos::None);
        self.text_width = self.page_of(sect_prs.first().copied()).text_width();
        let children: Vec<&Elem> = body.elems().collect();
        for (i, e) in children.iter().enumerate() {
            let sect = match e.name.as_str() {
                "sectPr" => Some(*e),
                "p" => {
                    self.para(e, &mut blocks);
                    e.child("pPr").and_then(|p| p.child("sectPr"))
                }
                _ => {
                    self.block(e, &mut blocks);
                    None
                }
            };
            let last = i + 1 == children.len();
            if sect.is_none() && !last {
                continue;
            }
            let page = self.page_of(sect);
            self.drop_spacers(&mut blocks);
            let mut s = Section { page, blocks: std::mem::take(&mut blocks), ..Default::default() };
            if let Some(sp) = sect {
                // Headers and footers carry over from the section before
                // unless this one names its own.
                for r in sp.children_named("headerReference").chain(sp.children_named("footerReference")) {
                    if r.attr("type").unwrap_or("default") != "default" {
                        continue;
                    }
                    let Some(rid) = r.attr("id") else { continue };
                    let Some(path) = doc_rels.iter().find(|x| x.0 == rid).map(|x| x.2.clone()) else { continue };
                    let is_header = r.name == "headerReference";
                    let (b, pos) = self.hdrftr(&path, is_header);
                    if is_header { hdr = (b, pos) } else { ftr = (b, pos) }
                }
            }
            s.header = hdr.0.clone();
            s.footer = ftr.0.clone();
            s.page_num = if ftr.1 != PageNumPos::None { ftr.1 } else { hdr.1 };
            self.doc.sections.push(s);
            k += 1;
            if let Some(next) = sect_prs.get(k) {
                self.text_width = self.page_of(Some(next)).text_width();
            }
            if sect.is_none() {
                break;
            }
        }
        // Content after the last sectPr (unusual) goes to the last section.
        if !blocks.is_empty() {
            if let Some(s) = self.doc.sections.last_mut() {
                s.blocks.extend(blocks);
            }
        }
    }

    fn hdrftr(&mut self, path: &str, header: bool) -> (Vec<Block>, PageNumPos) {
        let Some(root) = file(&self.files, path).and_then(|d| xml::parse(d).ok()) else { return (Vec::new(), PageNumPos::None) };
        let rels: HashMap<String, String> = rels_of(&self.files, path).into_iter().map(|(id, _, p)| (id, p)).collect();
        let saved = std::mem::replace(&mut self.rels, rels);
        self.in_hdr = true;
        self.page_field = None;
        let mut blocks = Vec::new();
        self.blocks(&root, &mut blocks);
        self.in_hdr = false;
        self.rels = saved;
        self.fields.clear();
        let pos = match (self.page_field.take(), header) {
            (None, _) => PageNumPos::None,
            (Some(Align::Center), true) => PageNumPos::TopCenter,
            (Some(Align::Right), true) => PageNumPos::TopRight,
            (Some(_), true) => PageNumPos::TopLeft,
            (Some(Align::Center), false) => PageNumPos::BottomCenter,
            (Some(Align::Right), false) => PageNumPos::BottomRight,
            (Some(_), false) => PageNumPos::BottomLeft,
        };
        // A header that only held the page number is empty now.
        if blocks.iter().all(|b| matches!(b, Block::Para(p) if p.plain_text().trim().is_empty())) {
            blocks.clear();
        }
        (blocks, pos)
    }

    /// Block-level content of a body, cell, text box, header or footer.
    fn blocks(&mut self, parent: &Elem, out: &mut Vec<Block>) {
        for e in parent.elems() {
            if e.name == "p" {
                self.para(e, out);
            } else {
                self.block(e, out);
            }
        }
        self.drop_spacers(out);
    }

    /// Removes the 1 pt empty paragraphs our writer puts between two
    /// tables (Word would join touching tables into one), so that a saved
    /// and reopened document has the same paragraphs.
    fn drop_spacers(&self, blocks: &mut Vec<Block>) {
        let mut i = 1;
        while i + 1 < blocks.len() {
            let spacer = matches!(&blocks[i], Block::Para(p) if p.plain_text().is_empty() && self.doc.para_styles[p.ps].line == LineSpacing::Exactly(1.0));
            if spacer && matches!(blocks[i - 1], Block::Table(_)) && matches!(blocks[i + 1], Block::Table(_)) {
                blocks.remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn block(&mut self, e: &Elem, out: &mut Vec<Block>) {
        match e.name.as_str() {
            "p" => self.para(e, out),
            "tbl" => {
                let t = self.table(e);
                out.push(Block::Table(t));
                self.prev_contextual = None;
            }
            "sdt" => {
                if let Some(c) = e.child("sdtContent") {
                    self.blocks(c, out);
                }
            }
            "customXml" | "ins" | "moveTo" | "txbxContent" => self.blocks(e, out),
            "AlternateContent" => {
                if let Some(c) = e.child("Choice").or_else(|| e.child("Fallback")) {
                    self.blocks(c, out);
                }
            }
            "altChunk" => self.doc.note_skipped("끼워 넣은 문서(altChunk)"),
            "bookmarkStart" | "bookmarkEnd" | "sectPr" | "proofErr" | "permStart" | "permEnd" | "commentRangeStart" | "commentRangeEnd" | "del" | "moveFrom" | "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd" | "sdtPr" | "sdtEndPr" | "tcPr" => {}
            other => self.doc.note_skipped(&format!("알 수 없는 요소 {other}")),
        }
    }

    fn para(&mut self, p: &Elem, out: &mut Vec<Block>) {
        let ppr_e = p.child("pPr");
        let direct = self.ppr(ppr_e);
        let style = ppr_e.and_then(|e| val(e, "pStyle"));
        let (base_r, mut pp) = self.para_layers(style);
        pp.merge(&direct);

        // Numbering: the level's indents sit between the table style and the
        // paragraph style, so the style and direct formatting win over them.
        let mut prefix: Option<(String, RPr, String)> = None;
        if let Some(id) = pp.num_id.clone().filter(|n| n != "0") {
            let ilvl = pp.ilvl.unwrap_or(0).min(8);
            if let Some((text, lvl)) = self.number(&id, ilvl) {
                pp = self.para_layers_with(style, Some(&lvl.ppr)).1;
                pp.merge(&direct);
                prefix = Some((text, base_r.with(&lvl.rpr), lvl.suff));
            }
        }
        let mut ps_v = self.para_style(&pp);
        if let Some((_, _, suff)) = &prefix {
            if suff == "tab" && ps_v.indent < 0.0 {
                ps_v.tab = -ps_v.indent;
            }
        }
        // Contextual spacing is settled here, as the model has no such flag:
        // between two paragraphs of the same style the space goes.
        let style_key = style.map(String::from).or_else(|| self.default_para.clone()).unwrap_or_default();
        let contextual = pp.contextual.unwrap_or(false);
        if contextual && self.prev_contextual.as_deref() == Some(style_key.as_str()) {
            if let Some(Block::Para(prev)) = out.last_mut() {
                let mut st = self.doc.para_styles[prev.ps].clone();
                st.after = 0.0;
                prev.ps = intern(&mut self.doc.para_styles, st);
                ps_v.before = 0.0;
            }
        }
        self.prev_contextual = contextual.then_some(style_key);
        let ps = intern(&mut self.doc.para_styles, ps_v);
        let mark = base_r.with(&self.rpr(ppr_e.and_then(|e| e.child("rPr"))));
        let mut st = PState { para: Para::new(ps), after: Vec::new(), base: base_r, page_field: false };
        if let Some((text, r, suff)) = prefix {
            let cs = self.cs(&r);
            if !text.is_empty() {
                st.para.runs.push(Run::text(text, cs));
            }
            match suff.as_str() {
                "space" => st.para.runs.push(Run::text(" ", cs)),
                "nothing" => {}
                _ => st.para.runs.push(Run { kind: RunKind::Tab, cs }),
            }
        }
        self.inline(p, &mut st, out);

        let mut para = st.para;
        para.normalize();
        if self.in_hdr && st.page_field && para.plain_text().chars().all(|c| c.is_ascii_digit() || c.is_whitespace() || "-–—.()|/페이지쪽Page".contains(c)) {
            // A page number paragraph: the section draws page numbers itself.
            self.page_field = Some(self.doc.para_styles[para.ps].align);
            out.extend(st.after);
            return;
        }
        if para.runs.is_empty() {
            // The paragraph mark's style sets the empty line's height.
            let cs = self.cs(&mark);
            para.runs.push(Run::text("", cs));
        }
        if !(para.plain_text().is_empty() && !st.after.is_empty()) {
            out.push(Block::Para(para));
        }
        out.extend(st.after);
    }

    /// The text of the next number in list `id` at level `ilvl`.
    fn number(&mut self, id: &str, ilvl: usize) -> Option<(String, Level)> {
        let (abs, over, restart) = self.num.nums.get(id)?.clone();
        let levels = self.num.abs.get(&abs)?.clone();
        let lvl_of = |i: usize| over.get(&i).cloned().unwrap_or_else(|| levels[i].clone());
        let key = if restart { format!("n{id}") } else { format!("a{abs}") };
        let counters = self.num.counters.entry(key).or_insert([None; 9]);
        let lvl = lvl_of(ilvl);
        counters[ilvl] = Some(counters[ilvl].map_or(lvl.start, |c| c + 1));
        for c in counters.iter_mut().skip(ilvl + 1) {
            *c = None;
        }
        let counters = *counters;
        let text = if lvl.fmt == "bullet" {
            lvl.text.chars().map(|c| map_symbol(c as u32)).collect()
        } else {
            let mut s = String::new();
            let mut it = lvl.text.chars().peekable();
            while let Some(c) = it.next() {
                if c == '%' {
                    if let Some(d) = it.peek().and_then(|d| d.to_digit(10)) {
                        it.next();
                        let k = (d as usize).saturating_sub(1).min(8);
                        let l = lvl_of(k);
                        let n = counters[k].unwrap_or(l.start);
                        s.push_str(&format_num(n, if k == ilvl { &lvl.fmt } else { &l.fmt }));
                        continue;
                    }
                }
                s.push(c);
            }
            s
        };
        Some((text, lvl))
    }

    fn visible(&self) -> bool {
        self.fields.iter().all(|f| f.result)
    }

    /// Paragraph content: runs and the containers that hold runs.
    fn inline(&mut self, e: &Elem, st: &mut PState, out: &mut Vec<Block>) {
        for c in e.elems() {
            match c.name.as_str() {
                "r" => self.run(c, st, out),
                "hyperlink" | "smartTag" | "customXml" | "ins" | "moveTo" | "dir" | "bdo" | "rubyBase" => self.inline(c, st, out),
                "fldSimple" => {
                    if self.in_hdr && c.attr("instr").is_some_and(|i| i.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case("PAGE"))) {
                        st.page_field = true;
                    }
                    self.inline(c, st, out);
                }
                "sdt" => {
                    if let Some(sc) = c.child("sdtContent") {
                        self.inline(sc, st, out);
                    }
                }
                "AlternateContent" => {
                    if let Some(ch) = c.child("Choice").or_else(|| c.child("Fallback")) {
                        self.inline(ch, st, out);
                    }
                }
                "oMath" | "oMathPara" => {
                    let mut ts = Vec::new();
                    c.find_all("t", &mut ts);
                    let s: String = ts.iter().map(|t| t.text()).collect();
                    if !s.is_empty() && self.visible() {
                        let cs = self.cs(&st.base.clone());
                        st.para.insert_text(st.para.len(), &s, cs);
                    }
                    self.doc.note_skipped("수식 (글자로만 표시)");
                }
                "ruby" => {
                    if let Some(b) = c.child("rubyBase") {
                        self.inline(b, st, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn run(&mut self, r: &Elem, st: &mut PState, out: &mut Vec<Block>) {
        let rpr_e = r.child("rPr");
        let mut rp = st.base.clone();
        if let Some(id) = rpr_e.and_then(|e| val(e, "rStyle")) {
            for s in self.chain(id) {
                rp.merge(&s.rpr);
            }
        }
        rp.merge(&self.rpr(rpr_e));
        let hidden = rp.hidden.unwrap_or(false);
        let cs = self.cs(&rp);
        for c in r.elems() {
            self.run_child(c, cs, hidden, st, out);
        }
    }

    fn push(&self, st: &mut PState, kind: RunKind, cs: usize) {
        st.para.runs.push(Run { kind, cs });
    }

    fn run_child(&mut self, c: &Elem, cs: usize, hidden: bool, st: &mut PState, out: &mut Vec<Block>) {
        match c.name.as_str() {
            "fldChar" => match c.attr("fldCharType") {
                Some("begin") => self.fields.push(Field { result: false, instr: String::new() }),
                Some("separate") => {
                    if let Some(f) = self.fields.last_mut() {
                        f.result = true;
                        if self.in_hdr && f.instr.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case("PAGE")) {
                            st.page_field = true;
                        }
                    }
                }
                Some("end") => {
                    self.fields.pop();
                }
                _ => {}
            },
            "instrText" => {
                if let Some(f) = self.fields.last_mut() {
                    f.instr.push_str(&c.text());
                }
            }
            _ if hidden || !self.visible() => {}
            "t" => {
                let t = c.text();
                st.para.insert_text(st.para.len(), &t, cs);
            }
            "tab" | "ptab" => self.push(st, RunKind::Tab, cs),
            "br" => match c.attr("type") {
                Some("page") => self.page_break(st, out),
                _ => self.push(st, RunKind::LineBreak, cs),
            },
            "cr" => self.push(st, RunKind::LineBreak, cs),
            "noBreakHyphen" => st.para.insert_text(st.para.len(), "-", cs),
            "sym" => {
                let ch = c.attr("char").and_then(|h| u32::from_str_radix(h, 16).ok()).map(map_symbol).unwrap_or('•');
                st.para.insert_text(st.para.len(), &ch.to_string(), cs);
            }
            "drawing" => self.drawing(c, cs, st),
            "pict" | "object" => self.vml(c, cs, st),
            "AlternateContent" => {
                if let Some(ch) = c.child("Choice").or_else(|| c.child("Fallback")) {
                    for e in ch.elems() {
                        self.run_child(e, cs, hidden, st, out);
                    }
                }
            }
            "footnoteReference" | "endnoteReference" => self.doc.note_skipped("각주·미주"),
            "ruby" => {
                if let Some(b) = c.child("rubyBase") {
                    self.inline(b, st, out);
                }
            }
            "rPr" | "delText" | "delInstrText" | "softHyphen" | "lastRenderedPageBreak" | "commentReference" | "annotationRef" | "separator" | "continuationSeparator" | "footnoteRef" | "endnoteRef" | "pgNum" | "dayShort" | "monthShort" | "yearShort" | "dayLong" | "monthLong" | "yearLong" => {}
            other => self.doc.note_skipped(&format!("알 수 없는 요소 {other}")),
        }
    }

    /// A page break inside a paragraph: what came before stays, the rest
    /// starts a new paragraph on the next page.
    fn page_break(&mut self, st: &mut PState, out: &mut Vec<Block>) {
        let mut ps = self.doc.para_styles[st.para.ps].clone();
        ps.page_break_before = true;
        let ps = intern(&mut self.doc.para_styles, ps);
        if !st.para.runs.is_empty() || !st.after.is_empty() {
            let mut done = std::mem::replace(&mut st.para, Para::new(ps));
            done.normalize();
            if !done.runs.is_empty() || st.after.is_empty() {
                out.push(Block::Para(done));
            }
            out.append(&mut st.after);
        } else {
            st.para.ps = ps;
        }
    }

    fn picture_or_box(&mut self, rid: Option<&str>, w: f32, h: f32, cs: usize, st: &mut PState) {
        match rid.and_then(|r| self.image(r)) {
            Some(img) => self.push(st, RunKind::Picture(Picture { image: img, width: w, height: h }), cs),
            None => {
                self.doc.note_skipped("찾을 수 없는 그림");
                self.push(st, RunKind::Object { label: "그림".into(), width: w, height: h }, cs);
            }
        }
    }

    /// A text box as a one-cell table after the paragraph.
    fn text_box(&mut self, content: &Elem, w: f32, h: f32, bf: BorderFill, margin: [f32; 4], st: &mut PState) {
        let saved_fields = std::mem::take(&mut self.fields);
        let saved_tw = self.text_width;
        self.text_width = (w - margin[0] - margin[1]).max(10.0);
        let mut blocks = Vec::new();
        self.blocks(content, &mut blocks);
        self.text_width = saved_tw;
        self.fields = saved_fields;
        let bf = intern(&mut self.doc.border_fills, bf);
        st.after.push(Block::Table(Table {
            col_widths: vec![w],
            row_heights: vec![h],
            cells: vec![Cell { row: 0, col: 0, rows: 1, cols: 1, blocks, bf, valign: VAlign::Top, margin }],
            align: Align::Left,
            out_margin: [0.0; 4],
            repeat_header: false,
            inline: false,
        }));
    }

    fn drawing(&mut self, d: &Elem, cs: usize, st: &mut PState) {
        let Some(frame) = d.child("inline").or_else(|| d.child("anchor")) else { return };
        if frame.name == "anchor" {
            self.doc.note_skipped("떠 있는 그림·개체 (글자처럼 넣음)");
        }
        let ext = frame.child("extent");
        let w = ext.and_then(|e| e.attr_f("cx")).map(emu).unwrap_or(72.0).max(1.0);
        let h = ext.and_then(|e| e.attr_f("cy")).map(emu).unwrap_or(72.0).max(1.0);
        if let Some(tb) = frame.find("txbx") {
            let content = tb.child("txbxContent").unwrap_or(tb);
            let sp = frame.find("spPr");
            let ln = sp.and_then(|s| s.child("ln"));
            let b = match ln {
                Some(l) if l.child("noFill").is_some() => Border::default(),
                Some(l) => Border {
                    kind: LineKind::Solid,
                    width: l.attr_f("w").map(emu).unwrap_or(0.75).max(0.25),
                    color: l.find("srgbClr").and_then(|c| c.attr("val")).and_then(parse_color).unwrap_or(Color::BLACK),
                },
                None => Border::default(),
            };
            let fill = sp.and_then(|s| s.child("solidFill")).and_then(|f| f.find("srgbClr")).and_then(|c| c.attr("val")).and_then(parse_color);
            let body = frame.find("bodyPr");
            let ins = |n: &str, d: f32| body.and_then(|b| b.attr_f(n)).map(emu).unwrap_or(d);
            let margin = [ins("lIns", 7.2), ins("rIns", 7.2), ins("tIns", 3.6), ins("bIns", 3.6)];
            self.text_box(content, w, h, BorderFill { left: b, right: b, top: b, bottom: b, fill }, margin, st);
            return;
        }
        if let Some(blip) = frame.find("blip") {
            let rid = blip.attr("embed").map(String::from);
            self.picture_or_box(rid.as_deref(), w, h, cs, st);
            return;
        }
        let label = if frame.find("chart").is_some() {
            "차트"
        } else if frame.find("wgp").is_some() {
            "묶음 개체"
        } else {
            "그리기 개체"
        };
        self.doc.note_skipped(label);
        self.push(st, RunKind::Object { label: label.into(), width: w, height: h }, cs);
    }

    /// Old-style (VML) pictures, text boxes and OLE previews.
    fn vml(&mut self, e: &Elem, cs: usize, st: &mut PState) {
        let shape = e.elems().find(|s| s.attr("style").is_some()).or_else(|| e.find("shape"));
        let (w, h) = shape.map(vml_size).unwrap_or((72.0, 72.0));
        if let Some(tb) = e.find("textbox") {
            let content = tb.child("txbxContent").unwrap_or(tb);
            let stroked = shape.and_then(|s| s.attr("stroked")).is_none_or(|v| v != "f" && v != "false");
            let b = if stroked { Border::solid(0.75) } else { Border::default() };
            let fill = shape.and_then(|s| s.attr("fillcolor")).and_then(parse_color);
            self.text_box(content, w, h, BorderFill { left: b, right: b, top: b, bottom: b, fill }, [7.2, 7.2, 3.6, 3.6], st);
            return;
        }
        if e.name == "object" {
            self.doc.note_skipped("OLE 개체 (미리 보기 그림)");
        }
        if let Some(img) = e.find("imagedata") {
            let rid = img.attr("id").map(String::from);
            self.picture_or_box(rid.as_deref(), w, h, cs, st);
            return;
        }
        self.doc.note_skipped("그리기 개체");
        self.push(st, RunKind::Object { label: "그리기 개체".into(), width: w, height: h }, cs);
    }

    fn table(&mut self, t: &Elem) -> Table {
        let tpr = t.child("tblPr");
        let style = tpr.and_then(|p| val(p, "tblStyle")).map(String::from).or_else(|| self.default_table.clone());
        let mut props = TblPr::default();
        let mut srun = RPr::default();
        let mut spara = PPr::default();
        // Word's built-in "Normal Table" cell margins when nothing says otherwise.
        props.mar = [Some(5.4), Some(5.4), Some(0.0), Some(0.0)];
        if let Some(id) = &style {
            for s in self.chain(id) {
                props.merge(&s.tbl);
                srun.merge(&s.rpr);
                spara.merge(&s.ppr);
            }
        }
        props.merge(&self.tblpr(tpr));
        let text_width = self.text_width;

        let mut grid: Vec<f32> = Vec::new();
        if let Some(g) = t.child("tblGrid") {
            grid = g.children_named("gridCol").map(|c| c.attr_f("w").map(twip).unwrap_or(0.0)).collect();
        }
        let mut rows: Vec<&Elem> = Vec::new();
        collect(t, "tr", &mut rows);

        struct Raw {
            cell: Cell,
            borders: [Option<Border>; 4],
            fill: Option<Option<Color>>,
        }
        let mut raws: Vec<Raw> = Vec::new();
        let mut spans: Vec<(usize, usize, f32)> = Vec::new();
        let mut heights = vec![0.0; rows.len()];
        let mut repeat_header = false;
        let mut ncols = grid.len();
        self.table_style.push((srun, spara));
        for (r, tr) in rows.iter().enumerate() {
            let trpr = tr.child("trPr");
            if let Some(h) = trpr.and_then(|p| p.child("trHeight")).and_then(|h| h.attr_f("val")) {
                heights[r] = twip(h);
            }
            if r == 0 && trpr.and_then(|p| p.child("tblHeader")).is_some_and(on) {
                repeat_header = true;
            }
            let mut col = trpr.and_then(|p| val(p, "gridBefore")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            let mut tcs: Vec<&Elem> = Vec::new();
            collect(tr, "tc", &mut tcs);
            for tc in tcs {
                let tcpr = tc.child("tcPr");
                let span = tcpr.and_then(|p| val(p, "gridSpan")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
                let vmerge = tcpr.and_then(|p| p.child("vMerge")).map(|v| v.attr("val").unwrap_or("continue"));
                if vmerge == Some("continue") {
                    if let Some(above) = raws.iter_mut().rev().find(|x| x.cell.col == col && x.cell.row + x.cell.rows == r) {
                        above.cell.rows += 1;
                        // Its bottom border is the merged cell's bottom.
                        if let Some(b) = tcpr.and_then(|p| p.child("tcBorders")).and_then(|b| b.child("bottom")) {
                            above.borders[2] = Some(border(b));
                        }
                        col += span;
                        ncols = ncols.max(col);
                        continue;
                    }
                }
                let w = tcpr.and_then(|p| p.child("tcW")).and_then(|w| width_of(w, text_width)).unwrap_or(0.0);
                spans.push((col, span, w));
                let mut borders = [None; 4];
                if let Some(b) = tcpr.and_then(|p| p.child("tcBorders")) {
                    for (i, names) in [["top", "top"], ["left", "start"], ["bottom", "bottom"], ["right", "end"]].iter().enumerate() {
                        if let Some(s) = b.child(names[0]).or_else(|| b.child(names[1])) {
                            borders[i] = Some(border(s));
                        }
                    }
                }
                let fill = tcpr.and_then(|p| p.child("shd")).map(shading);
                let mut margin = [props.mar[0].unwrap_or(5.4), props.mar[1].unwrap_or(5.4), props.mar[2].unwrap_or(0.0), props.mar[3].unwrap_or(0.0)];
                if let Some(m) = tcpr.and_then(|p| p.child("tcMar")) {
                    for (i, names) in [["left", "start"], ["right", "end"], ["top", "top"], ["bottom", "bottom"]].iter().enumerate() {
                        if let Some(v) = m.child(names[0]).or_else(|| m.child(names[1])).and_then(|s| s.attr_f("w")) {
                            margin[i] = twip(v);
                        }
                    }
                }
                let valign = match tcpr.and_then(|p| val(p, "vAlign")) {
                    Some("center" | "both") => VAlign::Center,
                    Some("bottom") => VAlign::Bottom,
                    _ => VAlign::Top,
                };
                let saved_tw = self.text_width;
                self.text_width = (w - margin[0] - margin[1]).max(20.0);
                let mut blocks = Vec::new();
                self.blocks(tc, &mut blocks);
                self.text_width = saved_tw;
                raws.push(Raw { cell: Cell { row: r, col, rows: 1, cols: span, blocks, bf: 0, valign, margin }, borders, fill });
                col += span;
                ncols = ncols.max(col);
            }
        }
        self.table_style.pop();
        let nrows = rows.len().max(1);
        let ncols = ncols.max(1);

        let col_widths = if grid.len() >= ncols && grid.iter().take(ncols).all(|w| *w > 0.0) {
            grid[..ncols].to_vec()
        } else {
            let mut sp = spans.clone();
            for (i, w) in grid.iter().enumerate() {
                if *w > 0.0 {
                    sp.push((i, 1, *w));
                }
            }
            let total = tpr.and_then(|p| p.child("tblW")).and_then(|w| width_of(w, text_width)).unwrap_or(text_width);
            solve_spans(ncols, &sp, total)
        };

        let tb = props.borders;
        let mut cells = Vec::with_capacity(raws.len());
        for raw in raws {
            let c = &raw.cell;
            let pick = |own: Option<Border>, edge: bool, outer: usize, inner: usize| own.or(if edge { tb[outer] } else { tb[inner] }).unwrap_or_default();
            let bf = BorderFill {
                top: pick(raw.borders[0], c.row == 0, 0, 4),
                left: pick(raw.borders[1], c.col == 0, 1, 5),
                bottom: pick(raw.borders[2], c.row + c.rows >= nrows, 2, 4),
                right: pick(raw.borders[3], c.col + c.cols >= ncols, 3, 5),
                fill: raw.fill.unwrap_or(props.shd.flatten()),
            };
            let mut cell = raw.cell;
            cell.bf = intern(&mut self.doc.border_fills, bf);
            cells.push(cell);
        }
        let tind = tpr.and_then(|p| p.child("tblInd")).and_then(|w| width_of(w, text_width)).unwrap_or(0.0);
        let align = match tpr.and_then(|p| val(p, "jc")) {
            Some("center") => Align::Center,
            Some("right" | "end") => Align::Right,
            _ => Align::Left,
        };
        heights.resize(nrows, 0.0);
        Table { col_widths, row_heights: heights, cells, align, out_margin: [tind.max(0.0), 0.0, 0.0, 0.0], repeat_header, inline: false }
    }
}

/// Children named `name`, looking through content controls and custom XML
/// that may wrap table rows and cells.
fn collect<'a>(e: &'a Elem, name: &str, out: &mut Vec<&'a Elem>) {
    for c in e.elems() {
        if c.name == name {
            out.push(c);
        } else if matches!(c.name.as_str(), "sdt" | "sdtContent" | "customXml" | "ins" | "moveTo") {
            collect(c, name, out);
        }
    }
}
