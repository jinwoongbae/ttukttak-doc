//! 그림 넣기: reading a picture file and fitting it on the page.

use std::path::Path;

use crate::entities::document::model::Page;

/// A picture as it goes into the document.
pub struct Picture {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    /// Its size in pixels.
    pub size: (u32, u32),
}

/// Reads a png, jpg, bmp or gif; the error says why not, for the status bar.
pub fn read(path: &Path) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("그림을 읽지 못했습니다: {e}"))?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(|e| format!("그림을 읽지 못했습니다: {e}"))?;
    let ext = match reader.format() {
        Some(image::ImageFormat::Png) => "png",
        Some(image::ImageFormat::Jpeg) => "jpg",
        Some(image::ImageFormat::Bmp) => "bmp",
        Some(image::ImageFormat::Gif) => "gif",
        _ => return Err("png, jpg, bmp, gif 그림만 넣을 수 있습니다".into()),
    };
    let size = reader.into_dimensions().map_err(|_| "그림 크기를 알 수 없습니다".to_string())?;
    Ok(Picture { bytes, ext, size })
}

/// Its size on the page in points: pixels at 96 dpi, made smaller to fit
/// `room` (the text width here) and most of the page's height.
pub fn fit((pw, ph): (u32, u32), room: f32, page: &Page) -> (f32, f32) {
    let (w, h) = (pw as f32 * 0.75, ph as f32 * 0.75);
    let max_h = (page.height - page.top - page.bottom) * 0.8;
    let k = (room / w).min(max_h / h).min(1.0);
    ((w * k).max(1.0), (h * k).max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_pictures_fit_the_page() {
        let page = Page::default();
        // Small: as it is (96 dpi).
        assert_eq!(fit((100, 50), 400.0, &page), (75.0, 37.5));
        // Wider than the text: as wide as the text, shape kept.
        let (w, h) = fit((2000, 1000), 400.0, &page);
        assert!((w - 400.0).abs() < 0.01 && (h - 200.0).abs() < 0.01);
    }
}
