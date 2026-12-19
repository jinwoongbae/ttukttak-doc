//! Writing docx. Everything is written as direct formatting on each run
//! and paragraph, over document defaults made from character style 0, so
//! the file does not depend on Word's built-in styles.
//!
//! HWP's percent line spacing (`LineSpacing::Percent`, the line pitch as a
//! percentage of the font size) has no Word equivalent. It is written as
//! Word "multiple" spacing of `p / 100 × 0.85` lines: Word's single line is
//! about 1.15–1.3 times the font size for common Korean and Latin fonts, so
//! 0.85 brings 160% close to the HWP look, and unlike "exactly" it still
//! grows for a bigger letter or an inline picture instead of clipping it.

use std::fmt::Write as _;
use std::io::Write as _;

use super::HIGHLIGHTS;
use crate::entities::document::model::*;

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Text made safe for XML content and attribute values; characters XML
/// 1.0 cannot hold are dropped.
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => o.push(c),
        }
    }
    o
}

fn tw(pt: f32) -> i64 {
    (pt * 20.0).round() as i64
}

fn emu(pt: f32) -> i64 {
    (pt * 12700.0).round().max(1.0) as i64
}

fn hex(c: Color) -> String {
    format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

fn content_type(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "wmf" => "image/x-wmf",
        "emf" => "image/x-emf",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// An image extension safe to use as a zip name and content-type key.
fn clean_ext(ext: &str) -> String {
    let e: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    if e.is_empty() { "bin".into() } else { e }
}

/// One XML part's relationships, gathered as it is written.
#[derive(Default)]
struct Rels {
    list: Vec<(String, &'static str, String)>,
}

impl Rels {
    fn add(&mut self, kind: &'static str, target: String) -> String {
        if let Some(r) = self.list.iter().find(|r| r.1 == kind && r.2 == target) {
            return r.0.clone();
        }
        let id = format!("rId{}", self.list.len() + 1);
        self.list.push((id.clone(), kind, target));
        id
    }
    fn xml(&self) -> String {
        let mut s = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
        s.push_str(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
        for (id, kind, target) in &self.list {
            let _ = write!(s, r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{}"/>"#, esc(target));
        }
        s.push_str("</Relationships>");
        s
    }
}

struct W<'a> {
    doc: &'a Document,
    /// Drawing ids must be unique in the whole document.
    next_drawing: usize,
    used_images: Vec<bool>,
}

/// A font face to carry inside the document, as a TrueType file (already
/// cut down to the characters used).
pub struct EmbeddedFont {
    /// The family name the document's text names.
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    pub data: Vec<u8>,
}

pub fn write(doc: &Document) -> Result<Vec<u8>, String> {
    write_with_fonts(doc, &[])
}

/// A random font key in GUID form, `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
fn font_key(n: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut b = [0u8; 16];
    for (i, half) in b.chunks_mut(8).enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_usize(n * 2 + i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        half.copy_from_slice(&h.finish().to_be_bytes());
    }
    let x: String = b.iter().map(|v| format!("{v:02X}")).collect();
    format!("{{{}-{}-{}-{}-{}}}", &x[0..8], &x[8..12], &x[12..16], &x[16..20], &x[20..32])
}

/// Word's font obfuscation (ECMA-376 Part 1, 17.8.1): the first 32 bytes
/// XORed with the key's bytes, read from the end of its hex digits.
fn obfuscate(data: &[u8], key: &str) -> Vec<u8> {
    let hex: String = key.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let k: Vec<u8> = (0..16).map(|j| u8::from_str_radix(&hex[30 - 2 * j..32 - 2 * j], 16).unwrap_or(0)).collect();
    let mut out = data.to_vec();
    for (i, b) in out.iter_mut().take(32).enumerate() {
        *b ^= k[i % 16];
    }
    out
}

/// The font table, naming each embedded family with its obfuscated faces.
fn font_table(fonts: &[EmbeddedFont], rels: &mut Rels, parts: &mut Vec<(String, Vec<u8>)>) -> String {
    let mut s = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:fonts xmlns:w="{NS_W}" xmlns:r="{NS_R}">"#);
    let mut names: Vec<&str> = Vec::new();
    for f in fonts {
        if !names.contains(&f.name.as_str()) {
            names.push(&f.name);
        }
    }
    for name in names {
        let _ = write!(s, r#"<w:font w:name="{}"><w:charset w:val="81"/><w:family w:val="auto"/><w:pitch w:val="variable"/>"#, esc(name));
        // Word wants them in this order.
        for (bold, italic, tag) in [(false, false, "embedRegular"), (true, false, "embedBold"), (false, true, "embedItalic"), (true, true, "embedBoldItalic")] {
            let Some(f) = fonts.iter().find(|f| f.name == name && f.bold == bold && f.italic == italic) else { continue };
            let n = parts.iter().filter(|(p, _)| p.starts_with("word/fonts/")).count() + 1;
            let key = font_key(n);
            let target = format!("fonts/font{n}.odttf");
            parts.push((format!("word/{target}"), obfuscate(&f.data, &key)));
            let id = rels.add("font", target);
            let _ = write!(s, r#"<w:{tag} r:id="{id}" w:fontKey="{key}"/>"#);
        }
        s.push_str("</w:font>");
    }
    s.push_str("</w:fonts>");
    s
}

pub fn write_with_fonts(doc: &Document, fonts: &[EmbeddedFont]) -> Result<Vec<u8>, String> {
    let mut w = W { doc, next_drawing: 1, used_images: vec![false; doc.images.len()] };
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut overrides: Vec<(String, &str)> = Vec::new();

    let mut doc_rels = Rels::default();
    doc_rels.add("styles", "styles.xml".into());
    doc_rels.add("settings", "settings.xml".into());
    if !fonts.is_empty() {
        doc_rels.add("fontTable", "fontTable.xml".into());
        let mut font_rels = Rels::default();
        let table = font_table(fonts, &mut font_rels, &mut parts);
        parts.push(("word/fontTable.xml".into(), table.into_bytes()));
        parts.push(("word/_rels/fontTable.xml.rels".into(), font_rels.xml().into_bytes()));
        overrides.push(("/word/fontTable.xml".into(), "fontTable"));
    }

    // Headers and footers first, so the section properties can name them.
    let mut hf_ids: Vec<(Option<String>, Option<String>)> = Vec::new();
    let mut n_hf = 0;
    for sec in &doc.sections {
        let mut ids = (None, None);
        for header in [true, false] {
            let blocks = if header { &sec.header } else { &sec.footer };
            let page_num = page_num_here(sec.page_num, header);
            if blocks.is_empty() && !page_num {
                continue;
            }
            n_hf += 1;
            let kind = if header { "header" } else { "footer" };
            let name = format!("{kind}{n_hf}.xml");
            let mut rels = Rels::default();
            let mut body = String::new();
            w.blocks(blocks, &mut body, &mut rels);
            if page_num {
                page_num_para(sec.page_num, &mut body);
            }
            let root = if header { "hdr" } else { "ftr" };
            let xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{root} {}>{body}</w:{root}>"#, namespaces());
            if !rels.list.is_empty() {
                parts.push((format!("word/_rels/{name}.rels"), rels.xml().into_bytes()));
            }
            parts.push((format!("word/{name}"), xml.into_bytes()));
            overrides.push((format!("/word/{name}"), kind));
            let id = doc_rels.add(kind, name);
            if header { ids.0 = Some(id) } else { ids.1 = Some(id) }
        }
        hf_ids.push(ids);
    }

    let mut body = String::new();
    let n = doc.sections.len();
    for (si, sec) in doc.sections.iter().enumerate() {
        let sect = sect_pr(&sec.page, &hf_ids[si]);
        if si + 1 == n {
            w.blocks(&sec.blocks, &mut body, &mut doc_rels);
            body.push_str(&sect);
        } else {
            // A section ends with the paragraph that carries its properties.
            match sec.blocks.split_last() {
                Some((Block::Para(last), rest)) => {
                    w.blocks(rest, &mut body, &mut doc_rels);
                    w.para(last, &mut body, &mut doc_rels, Some(&sect));
                }
                _ => {
                    w.blocks(&sec.blocks, &mut body, &mut doc_rels);
                    let _ = write!(body, "<w:p><w:pPr>{sect}</w:pPr></w:p>");
                }
            }
        }
    }
    let document = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {}><w:body>{body}</w:body></w:document>"#, namespaces());

    // Media: each used image once, named by its index.
    let mut exts: Vec<String> = Vec::new();
    for (i, img) in doc.images.iter().enumerate() {
        if !w.used_images[i] {
            continue;
        }
        let ext = clean_ext(&img.ext);
        parts.push((format!("word/media/image{}.{ext}", i + 1), img.bytes.clone()));
        if !exts.contains(&ext) {
            exts.push(ext);
        }
    }

    let mut ct = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#);
    if !fonts.is_empty() {
        ct.push_str(r#"<Default Extension="odttf" ContentType="application/vnd.openxmlformats-officedocument.obfuscatedFont"/>"#);
    }
    for e in &exts {
        if e != "xml" && e != "rels" {
            let _ = write!(ct, r#"<Default Extension="{e}" ContentType="{}"/>"#, content_type(e));
        }
    }
    let wml = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let _ = write!(ct, r#"<Override PartName="/word/document.xml" ContentType="{wml}.document.main+xml"/>"#);
    let _ = write!(ct, r#"<Override PartName="/word/styles.xml" ContentType="{wml}.styles+xml"/>"#);
    let _ = write!(ct, r#"<Override PartName="/word/settings.xml" ContentType="{wml}.settings+xml"/>"#);
    for (p, k) in &overrides {
        let _ = write!(ct, r#"<Override PartName="{p}" ContentType="{wml}.{k}+xml"/>"#);
    }
    ct.push_str(r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/></Types>"#);

    let pkg_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#;
    let core = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"></cp:coreProperties>"#;
    let app = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>뚝딱문서</Application></Properties>"#;

    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), ct.into_bytes()),
        ("_rels/.rels".into(), pkg_rels.as_bytes().to_vec()),
        ("docProps/core.xml".into(), core.as_bytes().to_vec()),
        ("docProps/app.xml".into(), app.as_bytes().to_vec()),
        ("word/document.xml".into(), document.into_bytes()),
        ("word/_rels/document.xml.rels".into(), doc_rels.xml().into_bytes()),
        ("word/styles.xml".into(), styles(doc).into_bytes()),
        ("word/settings.xml".into(), settings(doc, !fonts.is_empty()).into_bytes()),
    ];
    files.extend(parts);

    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in files {
        zip.start_file(name, opts).map_err(|e| format!("docx를 만들 수 없습니다: {e}"))?;
        zip.write_all(&data).map_err(|e| format!("docx를 만들 수 없습니다: {e}"))?;
    }
    let cur = zip.finish().map_err(|e| format!("docx를 만들 수 없습니다: {e}"))?;
    Ok(cur.into_inner())
}

fn namespaces() -> String {
    format!(r#"xmlns:w="{NS_W}" xmlns:r="{NS_R}" xmlns:wp="{NS_WP}" xmlns:a="{NS_A}" xmlns:pic="{NS_PIC}""#)
}

fn page_num_here(pos: PageNumPos, header: bool) -> bool {
    match pos {
        PageNumPos::None => false,
        PageNumPos::TopCenter | PageNumPos::TopLeft | PageNumPos::TopRight => header,
        _ => !header,
    }
}

/// A paragraph with Word's page number field, as "- 1 -" like the model draws it.
fn page_num_para(pos: PageNumPos, out: &mut String) {
    let jc = match pos {
        PageNumPos::BottomLeft | PageNumPos::TopLeft => "left",
        PageNumPos::BottomRight | PageNumPos::TopRight => "right",
        _ => "center",
    };
    let _ = write!(
        out,
        r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0"/><w:jc w:val="{jc}"/></w:pPr><w:r><w:t xml:space="preserve">- </w:t></w:r><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t xml:space="preserve"> -</w:t></w:r></w:p>"#
    );
}

fn sect_pr(pg: &Page, hf: &(Option<String>, Option<String>)) -> String {
    let mut s = String::from("<w:sectPr>");
    if let Some(id) = &hf.0 {
        let _ = write!(s, r#"<w:headerReference w:type="default" r:id="{id}"/>"#);
    }
    if let Some(id) = &hf.1 {
        let _ = write!(s, r#"<w:footerReference w:type="default" r:id="{id}"/>"#);
    }
    let orient = if pg.width > pg.height { r#" w:orient="landscape""# } else { "" };
    let _ = write!(s, r#"<w:pgSz w:w="{}" w:h="{}"{orient}/>"#, tw(pg.width), tw(pg.height));
    let _ = write!(
        s,
        r#"<w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="0"/>"#,
        tw(pg.top),
        tw(pg.right),
        tw(pg.bottom),
        tw(pg.left),
        tw(pg.header),
        tw(pg.footer)
    );
    s.push_str(r#"<w:cols w:space="720"/></w:sectPr>"#);
    s
}

/// Run properties of `s` that differ from `base` (the document defaults).
fn rpr(s: &CharStyle, base: &CharStyle) -> String {
    let mut o = String::new();
    if s.font != base.font || s.latin != base.latin {
        let (l, f) = (esc(&s.latin), esc(&s.font));
        let _ = write!(o, r#"<w:rFonts w:ascii="{l}" w:hAnsi="{l}" w:eastAsia="{f}" w:cs="{l}"/>"#);
    }
    let flag = |o: &mut String, tag: &str, v: bool, b: bool| {
        if v != b {
            if v {
                let _ = write!(o, "<w:{tag}/>");
            } else {
                let _ = write!(o, r#"<w:{tag} w:val="0"/>"#);
            }
        }
    };
    flag(&mut o, "b", s.bold, base.bold);
    flag(&mut o, "bCs", s.bold, base.bold);
    flag(&mut o, "i", s.italic, base.italic);
    flag(&mut o, "iCs", s.italic, base.italic);
    flag(&mut o, "strike", s.strike, base.strike);
    if s.color != base.color {
        let _ = write!(o, r#"<w:color w:val="{}"/>"#, hex(s.color));
    }
    if s.spacing != base.spacing || s.size != base.size && s.spacing != 0.0 {
        let _ = write!(o, r#"<w:spacing w:val="{}"/>"#, tw(s.spacing * s.size / 100.0));
    }
    if s.ratio != base.ratio {
        let _ = write!(o, r#"<w:w w:val="{}"/>"#, s.ratio.round().clamp(1.0, 600.0) as i64);
    }
    if s.size != base.size {
        let hp = (s.size * 2.0).round().max(1.0) as i64;
        let _ = write!(o, r#"<w:sz w:val="{hp}"/><w:szCs w:val="{hp}"/>"#);
    }
    if s.highlight != base.highlight {
        match s.highlight {
            // A named colour becomes a real highlight; others are shading.
            Some(c) => match HIGHLIGHTS.iter().find(|(_, h)| *h == c) {
                Some((name, _)) => {
                    let _ = write!(o, r#"<w:highlight w:val="{name}"/>"#);
                }
                None => {
                    let _ = write!(o, r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#, hex(c));
                }
            },
            None => o.push_str(r#"<w:highlight w:val="none"/><w:shd w:val="clear" w:color="auto" w:fill="auto"/>"#),
        }
    }
    if s.underline != base.underline {
        let _ = write!(o, r#"<w:u w:val="{}"/>"#, if s.underline { "single" } else { "none" });
    }
    if s.vert != base.vert {
        let v = match s.vert {
            1 => "superscript",
            -1 => "subscript",
            _ => "baseline",
        };
        let _ = write!(o, r#"<w:vertAlign w:val="{v}"/>"#);
    }
    o
}

fn border_xml(tag: &str, b: &Border) -> String {
    if !b.visible() {
        return format!(r#"<w:{tag} w:val="nil"/>"#);
    }
    let v = match b.kind {
        LineKind::Dash => "dashed",
        LineKind::Dot => "dotted",
        LineKind::Double => "double",
        _ => "single",
    };
    let sz = (b.width * 8.0).round().clamp(2.0, 96.0) as i64;
    format!(r#"<w:{tag} w:val="{v}" w:sz="{sz}" w:space="0" w:color="{}"/>"#, hex(b.color))
}

fn styles(doc: &Document) -> String {
    let base = doc.char_styles.first().cloned().unwrap_or_default();
    // Against an empty style every property of style 0 is written.
    let mut r = rpr(&base, &CharStyle { font: String::new(), latin: String::new(), size: 0.0, ..CharStyle::default() });
    r.push_str(r#"<w:lang w:val="en-US" w:eastAsia="ko-KR"/>"#);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{NS_W}"><w:docDefaults><w:rPrDefault><w:rPr>{r}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/><w:unhideWhenUsed/></w:style><w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style><w:style w:type="numbering" w:default="1" w:styleId="NoList"><w:name w:val="No List"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/></w:style></w:styles>"#
    )
}

fn settings(doc: &Document, embeds: bool) -> String {
    let tab = doc.para_styles.first().map(|p| p.tab).unwrap_or(36.0).max(1.0);
    // Word keeps embedding the fonts when it saves the file again, and only
    // the characters used, as we did.
    let embed = if embeds { "<w:embedTrueTypeFonts/><w:saveSubsetFonts/>" } else { "" };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{NS_W}">{embed}<w:defaultTabStop w:val="{}"/><w:characterSpacingControl w:val="doNotCompress"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat><w:themeFontLang w:val="en-US" w:eastAsia="ko-KR"/></w:settings>"#,
        tw(tab)
    )
}

impl W<'_> {
    fn base(&self) -> CharStyle {
        self.doc.char_styles.first().cloned().unwrap_or_default()
    }

    fn cstyle(&self, cs: usize) -> CharStyle {
        self.doc.char_styles.get(cs).cloned().unwrap_or_else(|| self.base())
    }

    fn blocks(&mut self, blocks: &[Block], out: &mut String, rels: &mut Rels) {
        let mut prev_table = false;
        for b in blocks {
            match b {
                Block::Para(p) => {
                    self.para(p, out, rels, None);
                    prev_table = false;
                }
                Block::Table(t) => {
                    // Word joins tables that touch; keep them apart.
                    if prev_table {
                        out.push_str(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="20" w:lineRule="exact"/></w:pPr></w:p>"#);
                    }
                    self.table(t, out, rels);
                    prev_table = true;
                }
            }
        }
    }

    fn para(&mut self, p: &Para, out: &mut String, rels: &mut Rels, sect: Option<&str>) {
        let ps = self.doc.para_styles.get(p.ps).cloned().unwrap_or_default();
        out.push_str("<w:p><w:pPr>");
        if ps.keep_with_next {
            out.push_str("<w:keepNext/>");
        }
        if ps.page_break_before {
            out.push_str("<w:pageBreakBefore/>");
        }
        if !ps.keep_korean_words {
            out.push_str(r#"<w:wordWrap w:val="0"/>"#);
        }
        let (line, rule) = match ps.line {
            LineSpacing::Percent(pc) => ((pc / 100.0 * 240.0 * 0.85).round().max(12.0) as i64, "auto"),
            LineSpacing::Multiple(m) => ((m * 240.0).round().max(12.0) as i64, "auto"),
            LineSpacing::Exactly(v) => (tw(v).max(1), "exact"),
            LineSpacing::AtLeast(v) => (tw(v).max(0), "atLeast"),
        };
        let _ = write!(out, r#"<w:spacing w:before="{}" w:after="{}" w:line="{line}" w:lineRule="{rule}"/>"#, tw(ps.before), tw(ps.after));
        // The model hangs lines after the first from `left`; Word hangs the
        // first line back from its left indent.
        if ps.indent < 0.0 {
            let _ = write!(out, r#"<w:ind w:left="{}" w:right="{}" w:hanging="{}"/>"#, tw(ps.left - ps.indent), tw(ps.right), tw(-ps.indent));
        } else {
            let _ = write!(out, r#"<w:ind w:left="{}" w:right="{}" w:firstLine="{}"/>"#, tw(ps.left), tw(ps.right), tw(ps.indent));
        }
        let jc = match ps.align {
            Align::Justify => "both",
            Align::Left => "left",
            Align::Right => "right",
            Align::Center => "center",
            Align::Distribute => "distribute",
        };
        let _ = write!(out, r#"<w:jc w:val="{jc}"/>"#);
        let base = self.base();
        if let Some(r) = p.runs.first() {
            let m = rpr(&self.cstyle(r.cs), &base);
            if !m.is_empty() {
                let _ = write!(out, "<w:rPr>{m}</w:rPr>");
            }
        }
        if let Some(s) = sect {
            out.push_str(s);
        }
        out.push_str("</w:pPr>");
        for r in &p.runs {
            self.run(r, out, rels, &base);
        }
        out.push_str("</w:p>");
    }

    fn run(&mut self, r: &Run, out: &mut String, rels: &mut Rels, base: &CharStyle) {
        let props = rpr(&self.cstyle(r.cs), base);
        let open = if props.is_empty() { "<w:r>".to_string() } else { format!("<w:r><w:rPr>{props}</w:rPr>") };
        match &r.kind {
            RunKind::Text(t) => {
                if t.is_empty() {
                    return;
                }
                out.push_str(&open);
                // Tabs and newlines inside text become their own elements.
                let mut buf = String::new();
                let flush = |buf: &mut String, out: &mut String| {
                    if !buf.is_empty() {
                        let _ = write!(out, r#"<w:t xml:space="preserve">{}</w:t>"#, esc(buf));
                        buf.clear();
                    }
                };
                for c in t.chars() {
                    match c {
                        '\t' => {
                            flush(&mut buf, out);
                            out.push_str("<w:tab/>");
                        }
                        '\n' => {
                            flush(&mut buf, out);
                            out.push_str("<w:br/>");
                        }
                        '\r' => {}
                        c => buf.push(c),
                    }
                }
                flush(&mut buf, out);
                out.push_str("</w:r>");
            }
            RunKind::Tab => {
                let _ = write!(out, "{open}<w:tab/></w:r>");
            }
            RunKind::LineBreak => {
                let _ = write!(out, "{open}<w:br/></w:r>");
            }
            RunKind::Picture(pic) => {
                let Some(img) = self.doc.images.get(pic.image) else { return };
                self.used_images[pic.image] = true;
                let target = format!("media/image{}.{}", pic.image + 1, clean_ext(&img.ext));
                let rid = rels.add("image", target);
                let id = self.next_drawing;
                self.next_drawing += 1;
                let (cx, cy) = (emu(pic.width), emu(pic.height));
                let _ = write!(
                    out,
                    r#"{open}<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{id}" name="그림 {id}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="{NS_PIC}"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="image{}.{}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#,
                    pic.image + 1,
                    clean_ext(&img.ext)
                );
            }
            RunKind::Object { label, .. } => {
                // Kept visible as its label; Word has nothing to show instead.
                let _ = write!(out, r#"{open}<w:t xml:space="preserve">[{}]</w:t></w:r>"#, esc(label));
            }
        }
    }

    fn table(&mut self, t: &Table, out: &mut String, rels: &mut Rels) {
        let cols = t.col_widths.len().max(1);
        let rows = t.rows().max(1);
        out.push_str("<w:tbl><w:tblPr>");
        let _ = write!(out, r#"<w:tblW w:w="{}" w:type="dxa"/>"#, tw(t.width()));
        match t.align {
            Align::Center => out.push_str(r#"<w:jc w:val="center"/>"#),
            Align::Right => out.push_str(r#"<w:jc w:val="right"/>"#),
            _ => {
                if t.out_margin[0] > 0.0 {
                    let _ = write!(out, r#"<w:tblInd w:w="{}" w:type="dxa"/>"#, tw(t.out_margin[0]));
                }
            }
        }
        out.push_str(r#"<w:tblLayout w:type="fixed"/><w:tblLook w:val="0000" w:firstRow="0" w:lastRow="0" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="0"/></w:tblPr><w:tblGrid>"#);
        for w in &t.col_widths {
            let _ = write!(out, r#"<w:gridCol w:w="{}"/>"#, tw(*w).max(1));
        }
        if t.col_widths.is_empty() {
            out.push_str(r#"<w:gridCol w:w="1440"/>"#);
        }
        out.push_str("</w:tblGrid>");
        let colw = |c: usize, n: usize| -> f32 { t.col_widths.iter().skip(c).take(n).sum() };
        for r in 0..rows {
            out.push_str("<w:tr>");
            let h = t.row_heights.get(r).copied().unwrap_or(0.0);
            let header = t.repeat_header && r == 0;
            // Empty grid positions at the row's ends (Word's gridBefore /
            // gridAfter); holes in between get empty cells.
            let before = (0..cols).take_while(|&c| t.cell_at(r, c).is_none()).count();
            let after = if before == cols { 0 } else { (0..cols).rev().take_while(|&c| t.cell_at(r, c).is_none()).count() };
            if h > 0.0 || header || before > 0 || after > 0 {
                out.push_str("<w:trPr>");
                if before > 0 && before < cols {
                    let _ = write!(out, r#"<w:gridBefore w:val="{before}"/><w:wBefore w:w="{}" w:type="dxa"/>"#, tw(colw(0, before)));
                }
                if after > 0 {
                    let _ = write!(out, r#"<w:gridAfter w:val="{after}"/><w:wAfter w:w="{}" w:type="dxa"/>"#, tw(colw(cols - after, after)));
                }
                if h > 0.0 {
                    let _ = write!(out, r#"<w:trHeight w:val="{}" w:hRule="atLeast"/>"#, tw(h));
                }
                if header {
                    out.push_str("<w:tblHeader/>");
                }
                out.push_str("</w:trPr>");
            }
            if before == cols {
                // A row must hold a cell.
                let _ = write!(out, r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/><w:gridSpan w:val="{cols}"/></w:tcPr><w:p/></w:tc>"#, tw(colw(0, cols)));
            }
            let mut c = before;
            while c < cols - after {
                match t.cell_at(r, c) {
                    Some(ci) => {
                        let cell = &t.cells[ci];
                        // A cell spanning rows is written at its own column
                        // even if `cell_at` met it from a later column.
                        let span = (cell.col + cell.cols).min(cols).saturating_sub(c).max(1);
                        let first = cell.row == r;
                        self.cell(cell, first, span, colw(c, span), cell.rows > 1, out, rels);
                        c += span;
                    }
                    None => {
                        let _ = write!(out, r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/></w:tcPr><w:p/></w:tc>"#, tw(colw(c, 1)));
                        c += 1;
                    }
                }
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
    }

    #[allow(clippy::too_many_arguments)]
    fn cell(&mut self, cell: &Cell, first: bool, span: usize, width: f32, merged: bool, out: &mut String, rels: &mut Rels) {
        out.push_str("<w:tc><w:tcPr>");
        let _ = write!(out, r#"<w:tcW w:w="{}" w:type="dxa"/>"#, tw(width));
        if span > 1 {
            let _ = write!(out, r#"<w:gridSpan w:val="{span}"/>"#);
        }
        if merged {
            out.push_str(if first { r#"<w:vMerge w:val="restart"/>"# } else { "<w:vMerge/>" });
        }
        let bf = self.doc.border_fills.get(cell.bf).cloned().unwrap_or_default();
        out.push_str("<w:tcBorders>");
        out.push_str(&border_xml("top", &bf.top));
        out.push_str(&border_xml("left", &bf.left));
        out.push_str(&border_xml("bottom", &bf.bottom));
        out.push_str(&border_xml("right", &bf.right));
        out.push_str("</w:tcBorders>");
        if let Some(f) = bf.fill {
            let _ = write!(out, r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#, hex(f));
        }
        let m = cell.margin;
        let _ = write!(
            out,
            r#"<w:tcMar><w:top w:w="{}" w:type="dxa"/><w:left w:w="{}" w:type="dxa"/><w:bottom w:w="{}" w:type="dxa"/><w:right w:w="{}" w:type="dxa"/></w:tcMar>"#,
            tw(m[2]),
            tw(m[0]),
            tw(m[3]),
            tw(m[1])
        );
        match cell.valign {
            VAlign::Center => out.push_str(r#"<w:vAlign w:val="center"/>"#),
            VAlign::Bottom => out.push_str(r#"<w:vAlign w:val="bottom"/>"#),
            VAlign::Top => {}
        }
        out.push_str("</w:tcPr>");
        if first {
            self.blocks(&cell.blocks, out, rels);
        }
        // A cell must end with a paragraph.
        if !first || !matches!(cell.blocks.last(), Some(Block::Para(_))) {
            out.push_str("<w:p/>");
        }
        out.push_str("</w:tc>");
    }
}
