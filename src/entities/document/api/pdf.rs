//! Saving as PDF: each page drawn at print resolution and stored as a
//! JPEG image in its own PDF page of the right paper size. Looks the same
//! everywhere and prints the same; the text is not selectable.

use std::fmt::Write as _;

use crate::shared::lib::fonts::FontDb;
use crate::entities::document::layout::Layout;
use crate::entities::document::model::Document;
use crate::entities::document::render::Renderer;

/// Pixels per point: 200 dpi.
const SCALE: f32 = 200.0 / 72.0;

pub fn write(doc: &Document, layout: &Layout, fonts: &FontDb) -> Result<Vec<u8>, String> {
    let mut r = Renderer::default();
    let mut objs: Vec<Vec<u8>> = Vec::new(); // object n+1 at index n
    let n = layout.pages.len();
    // 1: catalog, 2: pages, then per page: page, content, image.
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: String = (0..n).map(|i| format!("{} 0 R ", 3 + i * 3)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{kids}] /Count {n} >>").into_bytes());
    for (i, page) in layout.pages.iter().enumerate() {
        let pm = r.page(doc, fonts, page, SCALE);
        let (w, h) = (pm.width(), pm.height());
        let rgb: Vec<u8> = pm.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut jpg = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88);
        enc.encode(&rgb, w, h, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
        let (pw, ph) = (page.width, page.height);
        let (po, co, io) = (3 + i * 3, 4 + i * 3, 5 + i * 3);
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /P{i} {io} 0 R >> >> /Contents {co} 0 R >>").into_bytes());
        let content = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /P{i} Do Q");
        objs.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).into_bytes());
        let mut img = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpg.len()).into_bytes();
        img.extend_from_slice(&jpg);
        img.extend_from_slice(b"\nendstream");
        objs.push(img);
        let _ = po;
    }
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::with_capacity(objs.len());
    for (k, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for o in offsets {
        let _ = writeln!(x, "{o:010} 00000 n ");
    }
    let _ = write!(x, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
    out.extend_from_slice(x.as_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_a_pdf_per_page() {
        let mut fonts = FontDb::system();
        if fonts.get("맑은 고딕", false, false).is_none() {
            return;
        }
        let mut d = crate::entities::document::model::Document::blank();
        if let crate::entities::document::model::Block::Para(p) = &mut d.sections[0].blocks[0] {
            p.insert_text(0, "PDF 시험", 0);
        }
        let l = crate::entities::document::layout::Layouter::run(&d, &mut fonts);
        let pdf = super::write(&d, &l, &fonts).unwrap();
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.contains("/Count 1"));
        assert!(s.trim_end().ends_with("%%EOF"));
    }
    use crate::shared::lib::fonts::FontDb;
}
