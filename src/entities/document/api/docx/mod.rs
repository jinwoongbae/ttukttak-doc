//! Microsoft Word documents (Office Open XML, .docx): a zip of XML parts
//! tied together by relationship files. `read` turns one into the editor's
//! model; `write` makes a plain, self-contained docx back from the model.
//!
//! Word measures in twips (1/20 pt), half-points for font sizes, eighths of
//! a point for borders and EMUs (1/12700 pt) for drawings; the model keeps
//! points throughout.

mod read;
mod write;

pub use read::read;
pub use write::{write, write_with_fonts, EmbeddedFont};

#[cfg(test)]
mod tests;

/// Twips to points.
fn twip(v: f32) -> f32 {
    v / 20.0
}

/// EMUs (drawing units) to points.
fn emu(v: f32) -> f32 {
    v / 12700.0
}

/// Word's named highlight colors, which are all `w:highlight` can hold.
const HIGHLIGHTS: [(&str, crate::entities::document::model::Color); 16] = {
    use crate::entities::document::model::Color;
    [
        ("yellow", Color(255, 255, 0)),
        ("green", Color(0, 255, 0)),
        ("cyan", Color(0, 255, 255)),
        ("magenta", Color(255, 0, 255)),
        ("blue", Color(0, 0, 255)),
        ("red", Color(255, 0, 0)),
        ("darkBlue", Color(0, 0, 128)),
        ("darkCyan", Color(0, 128, 128)),
        ("darkGreen", Color(0, 128, 0)),
        ("darkMagenta", Color(128, 0, 128)),
        ("darkRed", Color(128, 0, 0)),
        ("darkYellow", Color(128, 128, 0)),
        ("darkGray", Color(128, 128, 128)),
        ("lightGray", Color(192, 192, 192)),
        ("black", Color(0, 0, 0)),
        ("white", Color(255, 255, 255)),
    ]
};
