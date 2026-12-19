//! Draws laid-out pages into pixel images (for the screen and for PNG).

use std::collections::HashMap;

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, StrokeDash, Transform};

use crate::shared::lib::fonts::FontDb;
use crate::entities::document::layout::{Item, PageBox};
use crate::entities::document::model::{Color, Document, LineKind};

/// How far a made-up bold is widened sideways, as a share of the text size.
const BOLD_WIDEN: f32 = 0.045;

#[derive(Default)]
pub struct Renderer {
    glyphs: HashMap<(usize, u16), Option<tiny_skia::Path>>,
    images: HashMap<usize, Option<Pixmap>>,
}

struct Outline(PathBuilder);

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, -y1, x, -y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, -y1, x2, -y2, x, -y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, 255);
    p.anti_alias = true;
    p
}

impl Renderer {
    /// Forgets decoded images (after the document changed them).
    pub fn clear_images(&mut self) {
        self.images.clear();
    }

    fn glyph(&mut self, fonts: &FontDb, font: usize, g: u16) -> Option<&tiny_skia::Path> {
        self.glyphs
            .entry((font, g))
            .or_insert_with(|| {
                let mut b = Outline(PathBuilder::new());
                fonts.fonts[font].face.outline_glyph(ttf_parser::GlyphId(g), &mut b)?;
                b.0.finish()
            })
            .as_ref()
    }

    /// Drops a decoded picture so the next draw decodes it again.
    pub fn forget_image(&mut self, i: usize) {
        self.images.remove(&i);
    }

    fn image(&mut self, doc: &Document, i: usize) -> Option<&Pixmap> {
        self.images
            .entry(i)
            .or_insert_with(|| {
                let img = doc.images.get(i)?;
                let dec = image::load_from_memory(&img.bytes).ok()?.to_rgba8();
                let (w, h) = dec.dimensions();
                let mut data = dec.into_raw();
                // tiny-skia wants premultiplied alpha.
                for px in data.chunks_exact_mut(4) {
                    let a = px[3] as u16;
                    for c in &mut px[..3] {
                        *c = ((*c as u16 * a + 127) / 255) as u8;
                    }
                }
                Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
            })
            .as_ref()
    }

    /// The page at `scale` pixels per point.
    pub fn page(&mut self, doc: &Document, fonts: &FontDb, page: &PageBox, scale: f32) -> Pixmap {
        let w = (page.width * scale).ceil().max(1.0) as u32;
        let h = (page.height * scale).ceil().max(1.0) as u32;
        let mut pm = Pixmap::new(w, h).expect("page size");
        pm.fill(tiny_skia::Color::WHITE);
        let base = Transform::from_scale(scale, scale);
        for item in &page.items {
            self.item(doc, fonts, &mut pm, item, base, scale);
        }
        pm
    }

    fn item(&mut self, doc: &Document, fonts: &FontDb, pm: &mut Pixmap, item: &Item, base: Transform, scale: f32) {
        match item {
            Item::Glyphs { font, size, color, x, y, glyphs, fake_bold, fake_italic, scale_x } => {
                let f = &fonts.fonts[*font];
                let k = size / f.upem;
                let p = paint(*color);
                for &(g, dx, dy) in glyphs {
                    let Some(path) = self.glyph(fonts, *font, g).cloned() else { continue };
                    let mut t = Transform::from_row(k * scale_x, 0.0, 0.0, k, x + dx, y - dy);
                    if *fake_italic {
                        t = t.pre_concat(Transform::from_row(1.0, 0.0, -0.2, 1.0, 0.0, 0.0));
                    }
                    pm.fill_path(&path, &p, FillRule::Winding, t.post_concat(base), None);
                    if *fake_bold {
                        // Overstruck sideways, as word processors make bold
                        // from a face that has none: upright strokes thicken
                        // and level ones stay thin, so a serif face (바탕)
                        // keeps its look instead of turning blocky.
                        for step in 1..=3 {
                            let o = t.post_concat(Transform::from_translate(size * BOLD_WIDEN * step as f32 / 3.0, 0.0));
                            pm.fill_path(&path, &p, FillRule::Winding, o.post_concat(base), None);
                        }
                    }
                }
            }
            Item::Rect { x, y, w, h, color } => {
                if let Some(r) = Rect::from_xywh(*x, *y, *w, *h) {
                    pm.fill_rect(r, &paint(*color), base, None);
                }
            }
            Item::Line { x1, y1, x2, y2, width, color, kind } => {
                let mut pb = PathBuilder::new();
                pb.move_to(*x1, *y1);
                pb.line_to(*x2, *y2);
                let Some(path) = pb.finish() else { return };
                // At least one pixel wide so thin borders stay visible.
                let wpt = width.max(1.0 / scale);
                let mut s = Stroke { width: wpt, ..Default::default() };
                match kind {
                    LineKind::Dash => s.dash = StrokeDash::new(vec![wpt * 4.0, wpt * 2.0], 0.0),
                    LineKind::Dot => s.dash = StrokeDash::new(vec![wpt, wpt * 1.5], 0.0),
                    _ => {}
                }
                let mut p = paint(*color);
                p.anti_alias = false;
                if *kind == LineKind::Double {
                    let (dx, dy) = if (y2 - y1).abs() < 0.01 { (0.0, wpt) } else { (wpt, 0.0) };
                    for sgn in [-1.0f32, 1.0] {
                        let t = Transform::from_translate(dx * sgn, dy * sgn).post_concat(base);
                        pm.stroke_path(&path, &p, &s, t, None);
                    }
                } else {
                    pm.stroke_path(&path, &p, &s, base, None);
                }
            }
            Item::Image { image, x, y, w, h } => {
                let (sw, sh) = match self.image(doc, *image) {
                    Some(img) => (img.width() as f32, img.height() as f32),
                    None => {
                        let ext = doc.images.get(*image).map(|i| i.ext.clone()).unwrap_or_default();
                        let label = format!("그림 ({ext})");
                        self.item(doc, fonts, pm, &Item::Placeholder { x: *x, y: *y, w: *w, h: *h, label }, base, scale);
                        return;
                    }
                };
                let img = self.images[image].as_ref().unwrap().clone();
                let t = Transform::from_row(w / sw, 0.0, 0.0, h / sh, *x, *y).post_concat(base);
                let pp = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
                pm.draw_pixmap(0, 0, img.as_ref(), &pp, t, None);
            }
            Item::Placeholder { x, y, w, h, label: _ } => {
                if let Some(r) = Rect::from_xywh(*x, *y, w.max(1.0), h.max(1.0)) {
                    pm.fill_rect(r, &paint(Color(240, 240, 240)), base, None);
                    let path = PathBuilder::from_rect(r);
                    let s = Stroke { width: 1.0 / scale, ..Default::default() };
                    pm.stroke_path(&path, &paint(Color(160, 160, 160)), &s, base, None);
                }
            }
        }
    }
}
