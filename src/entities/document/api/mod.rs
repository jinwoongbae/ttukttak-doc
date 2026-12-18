//! Opening and saving documents by file type.

pub mod docx;
pub mod hwp;
pub mod hwpx;
pub mod hwpx_write;
pub mod pdf;

use std::path::Path;

use crate::entities::document::model::{Document, Format};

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
    let bytes: Vec<u8> = match Format::from_path(path) {
        Some(Format::Hwpx) => crate::entities::document::api::hwpx_write::write(doc)?,
        Some(Format::Docx) => crate::entities::document::api::docx::write(doc)?,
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
