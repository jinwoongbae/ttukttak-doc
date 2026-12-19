//! Documents without a window: opening any file (Markdown and text
//! too), saving by extension and drawing pages. The command line and the
//! MCP server both work through these.

use crate::entities::document::api::{self as io, markdown};
use crate::entities::document::model::Document;
use crate::entities::document::{layout, render};
use crate::shared::lib::fonts::FontDb;
use std::path::Path;

/// The font, and for a document made from text the size, asked for.
#[derive(Default)]
pub struct Opts {
    pub font: Option<String>,
    pub size: Option<f32>,
}

/// A document file, or a new one made from Markdown or plain text, in
/// the font (and, when made, size) asked for.
pub fn open_any(path: &Path, o: &Opts) -> Result<Document, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "md" | "markdown" | "txt" => {
            let text = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = String::from_utf8_lossy(&text);
            let text = text.trim_start_matches('\u{feff}');
            Ok(from_markdown(text, ext == "txt", path.parent(), o))
        }
        _ => {
            if o.size.is_some() {
                return Err("--size는 .md .txt로 새 문서를 만들 때만 씁니다".into());
            }
            let mut d = io::open(path)?;
            if let Some(f) = &o.font {
                d.set_font_everywhere(f);
            }
            Ok(d)
        }
    }
}

/// A new document from Markdown (or plain text when `plain`).
pub fn from_markdown(text: &str, plain: bool, base: Option<&Path>, o: &Opts) -> Document {
    let mut style = markdown::Style::default();
    if let Some(f) = &o.font {
        style.font = f.clone();
    }
    if let Some(s) = o.size {
        style.size = s;
    }
    if plain { markdown::from_text(text, &style) } else { markdown::from_markdown(text, base, &style) }
}

/// A line to add when the font is not on this PC.
pub fn font_warning(o: &Opts) -> Option<String> {
    let f = o.font.as_ref()?;
    (!FontDb::system().has_family(f)).then(|| format!("주의: 이 PC에 '{f}' 글꼴이 없어 다른 글꼴로 보입니다 (설치된 글꼴 이름은 --fonts나 list_fonts로)"))
}

/// Saves by the extension: hwpx, docx (carrying fonts its reader may lack)
/// or pdf. Returns a line saying what was written.
pub fn save_any(doc: &Document, path: &Path) -> Result<String, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut fonts = FontDb::system();
    match ext.as_str() {
        "pdf" => {
            let lay = layout::Layouter::run(doc, &mut fonts);
            let bytes = io::pdf::write(doc, &lay, &fonts)?;
            std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(format!("저장: {} (PDF {}쪽)", path.display(), lay.pages.len()))
        }
        "hwpx" | "docx" => {
            io::save_with_fonts(doc, path, (ext == "docx").then_some(&fonts))?;
            let mut msg = format!("저장: {}", path.display());
            let format = crate::entities::document::model::Format::from_path(path).unwrap();
            let left = io::fonts_left_out(doc, &fonts, format);
            if !left.is_empty() {
                msg.push_str(&format!("\n주의: 받는 쪽에 없을 수 있는 글꼴 (다른 글꼴로 보일 수 있음): {}", left.join(", ")));
            }
            Ok(msg)
        }
        _ => Err(format!("저장할 수 있는 형식은 .hwpx .docx .pdf입니다: {}", path.display())),
    }
}

/// A page as PNG, at `dpi`; also how many pages there are.
pub fn page_png(doc: &Document, fonts: &mut FontDb, page: usize, dpi: f32) -> Result<(Vec<u8>, usize), String> {
    let lay = layout::Layouter::run(doc, fonts);
    let total = lay.pages.len();
    let p = lay.pages.get(page.max(1) - 1).ok_or_else(|| format!("{page}쪽이 없습니다 (전체 {total}쪽)"))?;
    let pm = render::Renderer::default().page(doc, fonts, p, dpi / 72.0);
    Ok((pm.encode_png().map_err(|e| e.to_string())?, total))
}

pub fn shot(path: &Path, out: &Path, page: usize) -> Result<String, String> {
    let t = std::time::Instant::now();
    let doc = open_any(path, &Opts::default())?;
    let t_read = t.elapsed();
    let mut fonts = FontDb::system();
    let t_fonts = t.elapsed();
    let lay = layout::Layouter::run(&doc, &mut fonts);
    let t_lay = t.elapsed();
    let p = lay.pages.get(page.saturating_sub(1)).ok_or_else(|| format!("{}쪽이 없습니다 (전체 {}쪽)", page, lay.pages.len()))?;
    let mut r = render::Renderer::default();
    let pm = r.page(&doc, &fonts, p, 150.0 / 72.0);
    pm.save_png(out).map_err(|e| e.to_string())?;
    let skipped: Vec<String> = doc.skipped.iter().map(|(n, c)| format!("{n} {c}")).collect();
    Ok(format!(
        "pages: {}, paragraphs: {}, read {:?}, fonts {:?}, layout {:?}, total {:?}, skipped: [{}]",
        lay.pages.len(),
        doc.para_paths().len(),
        t_read,
        t_fonts - t_read,
        t_lay - t_fonts,
        t.elapsed(),
        skipped.join(", ")
    ))
}
