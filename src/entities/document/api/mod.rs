//! Opening and saving documents by file type.

pub mod docx;
pub mod hwp;
pub mod hwpx;
pub mod hwpx_write;
pub mod markdown;
pub mod pdf;

use std::path::Path;

use crate::entities::document::model::{Block, Document, Format, RunKind};
use crate::shared::lib::fonts::FontDb;

pub fn open(path: &Path) -> Result<Document, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut doc = match sniff(&bytes).or_else(|| Format::from_path(path)) {
        Some(Format::Hwpx) => crate::entities::document::api::hwpx::read(&bytes)?,
        Some(Format::Hwp) => crate::entities::document::api::hwp::read(&bytes)?,
        Some(Format::Docx) => crate::entities::document::api::docx::read(&bytes)?,
        None => return Err("지원하지 않는 파일입니다 (hwp, hwpx, docx)".into()),
    };
    doc.path = Some(path.to_path_buf());
    Ok(doc)
}

/// The format from the file's first bytes: HWP is an OLE compound file;
/// hwpx and docx are zips told apart by their parts.
fn sniff(b: &[u8]) -> Option<Format> {
    if b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Some(Format::Hwp);
    }
    if b.starts_with(b"PK") {
        let z = zip::ZipArchive::new(std::io::Cursor::new(b)).ok()?;
        let names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if names.iter().any(|n| n.starts_with("word/")) {
            return Some(Format::Docx);
        }
        if names.iter().any(|n| n.starts_with("Contents/") || *n == "mimetype") {
            return Some(Format::Hwpx);
        }
    }
    None
}

/// Whether `path` is a type we can write.
pub fn can_save(path: &Path) -> bool {
    matches!(Format::from_path(path), Some(Format::Hwpx | Format::Docx))
}

pub fn save(doc: &Document, path: &Path) -> Result<(), String> {
    save_with_fonts(doc, path, None)
}

/// Every (style index, characters) the text of `blocks` uses.
fn used_styles(blocks: &[Block], styles: &mut Vec<usize>, chars: &mut std::collections::BTreeSet<char>) {
    for b in blocks {
        match b {
            Block::Para(p) => {
                for r in &p.runs {
                    if !styles.contains(&r.cs) {
                        styles.push(r.cs);
                    }
                    if let RunKind::Text(t) = &r.kind {
                        chars.extend(t.chars());
                    }
                }
            }
            Block::Table(t) => {
                for c in &t.cells {
                    used_styles(&c.blocks, styles, chars);
                }
            }
        }
    }
}

/// The families the text uses, with the styles each is used in, and every
/// character the text has.
fn used_fonts(doc: &Document) -> (Vec<(String, bool, bool)>, std::collections::BTreeSet<char>) {
    let mut styles = Vec::new();
    let mut chars = std::collections::BTreeSet::new();
    for s in &doc.sections {
        for blocks in [&s.blocks, &s.header, &s.footer] {
            used_styles(blocks, &mut styles, &mut chars);
        }
    }
    let mut wanted: Vec<(String, bool, bool)> = Vec::new();
    for &i in &styles {
        let Some(cs) = doc.char_styles.get(i) else { continue };
        for name in [&cs.font, &cs.latin] {
            let k = (name.trim().to_string(), cs.bold, cs.italic);
            if !k.0.is_empty() && !wanted.contains(&k) {
                wanted.push(k);
            }
        }
    }
    (wanted, chars)
}

/// The face to embed for `name` in a style; a family without that style is
/// drawn by faking, in Word as here, from the regular face.
fn face_for(fonts: &FontDb, name: &str, bold: bool, italic: bool) -> Option<crate::shared::lib::fonts::FaceFile> {
    let faces = fonts.faces_to_embed(name);
    faces.iter().find(|f| f.bold == bold && f.italic == italic).or_else(|| faces.iter().find(|f| !f.bold && !f.italic)).cloned()
}

/// The fonts a docx should carry: families the text uses that this PC has
/// but Windows does not come with (the program's own fonts, ones the user
/// added), each face used, cut down to the characters the document has
/// plus the printable ASCII ones, so small edits still show in the font.
/// A face that may not be embedded is left out (see [`fonts_left_out`]).
pub fn fonts_to_embed(doc: &Document, fonts: &FontDb) -> Vec<docx::EmbeddedFont> {
    let (wanted, mut chars) = used_fonts(doc);
    chars.extend((0x20u8..0x7F).map(char::from));
    let mut out: Vec<docx::EmbeddedFont> = Vec::new();
    let mut cache: Vec<(std::path::PathBuf, u32, Option<Vec<u8>>)> = Vec::new();
    for (name, bold, italic) in wanted {
        let Some(face) = face_for(fonts, &name, bold, italic) else { continue };
        if out.iter().any(|o| o.name == name && o.bold == face.bold && o.italic == face.italic) {
            continue;
        }
        let data = match cache.iter().find(|(p, i, _)| *p == face.path && *i == face.index) {
            Some((_, _, d)) => d.clone(),
            None => {
                let d = std::fs::read(&face.path).ok().and_then(|raw| crate::shared::lib::font_embed::subset(&raw, face.index, chars.iter().copied()).ok());
                cache.push((face.path.clone(), face.index, d.clone()));
                d
            }
        };
        if let Some(data) = data {
            out.push(docx::EmbeddedFont { name: name.clone(), bold: face.bold, italic: face.italic, data });
        }
    }
    out
}

/// Fonts that come with 한컴오피스 (or with Windows under another name),
/// by how their names start: 함초롬·한컴 fonts, the HY and 한양 sets, 휴먼
/// and 양재 fonts, and the '#'-named older ones.
const HANCOM_FONTS: &[&str] = &["함초롬", "한컴", "hcr ", "hy", "한양", "휴먼", "양재", "#", "-윤", "신명", "펜흘림", "태 "];

/// Families the text uses that the reader of a file of `format` will
/// likely not see: fonts this PC has but Windows does not come with, so
/// someone else's PC most likely lacks them too. In hwpx nothing is carried
/// (Hancom Office does not take fonts from the file), so all of them that
/// 한컴오피스 does not come with; in docx those that could not be embedded
/// (PostScript outlines, or a font whose maker forbids it). Fonts this PC
/// does not have came with the document, and are left alone.
pub fn fonts_left_out(doc: &Document, fonts: &FontDb, format: Format) -> Vec<String> {
    let (wanted, _) = used_fonts(doc);
    let mut out: Vec<String> = Vec::new();
    for (name, bold, italic) in wanted {
        if out.contains(&name) {
            continue;
        }
        let Some(face) = face_for(fonts, &name, bold, italic) else { continue };
        let missing = match format {
            Format::Docx => std::fs::read(&face.path).ok().is_none_or(|raw| crate::shared::lib::font_embed::embeddable(&raw, face.index).is_err()),
            _ => {
                let n = name.to_lowercase();
                !HANCOM_FONTS.iter().any(|p| n.starts_with(p))
            }
        };
        if missing {
            out.push(name);
        }
    }
    out
}

/// Saves by the file's extension; with `fonts`, a docx carries the fonts
/// its reader may not have (see [`fonts_to_embed`]).
pub fn save_with_fonts(doc: &Document, path: &Path, fonts: Option<&FontDb>) -> Result<(), String> {
    let bytes: Vec<u8> = match Format::from_path(path) {
        Some(Format::Hwpx) => crate::entities::document::api::hwpx_write::write(doc)?,
        Some(Format::Docx) => {
            let embed = fonts.map(|f| fonts_to_embed(doc, f)).unwrap_or_default();
            crate::entities::document::api::docx::write_with_fonts(doc, &embed)?
        }
        _ => return Err("hwpx 또는 docx로 저장할 수 있습니다".into()),
    };
    // Written beside the file first and then put in its place, so a failure
    // halfway (a full disk, a crash) leaves the old file as it was.
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.ttukttak-tmp"));
    std::fs::write(&tmp, bytes).map_err(err)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::document::model::{intern, CharStyle, Para};

    fn doc_with(fonts: &[&str]) -> Document {
        let mut d = Document::blank();
        let mut p = Para::new(0);
        for f in fonts {
            let cs = intern(&mut d.char_styles, CharStyle { font: f.to_string(), latin: f.to_string(), ..Default::default() });
            p.insert_text(p.len(), "가A", cs);
        }
        d.sections[0].blocks = vec![Block::Para(p)];
        d
    }

    #[test]
    fn tells_which_fonts_the_reader_lacks() {
        let db = FontDb::system();
        if !db.has_family("Black Han Sans") || !db.has_family("맑은 고딕") {
            return;
        }
        let d = doc_with(&["Black Han Sans", "맑은 고딕", "함초롬바탕", "Noto Sans KR"]);
        // 한글: the program's own fonts; not Windows' nor ones this PC lacks
        // (함초롬바탕 came with the document).
        let hwpx = fonts_left_out(&d, &db, Format::Hwpx);
        assert!(hwpx.contains(&"Black Han Sans".to_string()), "{hwpx:?}");
        assert!(!hwpx.iter().any(|f| f == "맑은 고딕" || f == "함초롬바탕"), "{hwpx:?}");
        // Word: Black Han Sans goes in the file; the program's Noto Sans KR
        // (.otf) cannot, unless Windows has its own (Windows 11 does).
        let docx = fonts_left_out(&d, &db, Format::Docx);
        assert!(!docx.contains(&"Black Han Sans".to_string()), "{docx:?}");
        if !db.faces_to_embed("Noto Sans KR").is_empty() {
            assert!(docx.contains(&"Noto Sans KR".to_string()), "{docx:?}");
        }
        assert!(fonts_to_embed(&d, &db).iter().any(|f| f.name == "Black Han Sans"));
    }
}
