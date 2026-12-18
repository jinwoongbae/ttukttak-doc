//! Toolbar icons drawn with the egui painter (crisp at any DPI, no image files).

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    New,
    Open,
    Save,
    SaveAs,
    Pdf,
    Print,
    Undo,
    Redo,
    Find,
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignJustify,
    Table,
    Color,
    Minus,
    Plus,
    IndentLess,
    IndentMore,
    Picture,
    PageBreak,
    AddPage,
    Symbol,
    Date,
    PageSetup,
    Bullets,
    Numbering,
    Painter,
    ClearFormat,
    Recent,
    HeaderFooter,
    Hanja,
    HanEng,
    Translate,
}

/// Paint `icon` inside `r` (designed on a 24x24 grid). `accent` colours details.
pub fn paint(p: &Painter, r: Rect, icon: Icon, color: Color32, accent: Color32) {
    let s = r.width().min(r.height()) / 24.0;
    let o = r.center() - vec2(12.0, 12.0) * s;
    let at = |x: f32, y: f32| o + vec2(x, y) * s;
    let st = Stroke::new(1.6 * s.max(0.75), color);
    let thin = Stroke::new(1.1 * s.max(0.75), color.gamma_multiply(0.7));
    let line = |a: Pos2, b: Pos2, k: Stroke| {
        p.line_segment([a, b], k);
    };
    let poly = |pts: &[(f32, f32)], closed: bool, k: Stroke| {
        let pts: Vec<Pos2> = pts.iter().map(|(x, y)| at(*x, *y)).collect();
        p.add(if closed { Shape::closed_line(pts, k) } else { Shape::line(pts, k) });
    };
    let arrow_head = |tip: Pos2, dir: eframe::egui::Vec2, c: Color32| {
        let d = dir.normalized() * 3.6 * s;
        let n = vec2(-d.y, d.x) * 0.75;
        p.add(Shape::convex_polygon(vec![tip, tip - d + n, tip - d - n], c, Stroke::NONE));
    };
    let page = || {
        poly(&[(6.0, 3.0), (14.0, 3.0), (19.0, 8.0), (19.0, 21.0), (6.0, 21.0)], true, st);
        poly(&[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)], false, thin);
    };
    let bars = |xs: [(f32, f32); 4]| {
        for (i, (a, b)) in xs.iter().enumerate() {
            let y = 6.0 + i as f32 * 4.0;
            line(at(*a, y), at(*b, y), st);
        }
    };
    match icon {
        Icon::New => {
            page();
            line(at(12.5, 11.0), at(12.5, 18.0), Stroke::new(st.width, accent));
            line(at(9.0, 14.5), at(16.0, 14.5), Stroke::new(st.width, accent));
        }
        Icon::Open => {
            poly(&[(3.0, 6.0), (9.0, 6.0), (11.0, 8.0), (20.0, 8.0), (20.0, 19.0), (3.0, 19.0)], true, st);
            line(at(3.0, 11.0), at(20.0, 11.0), st);
        }
        Icon::Save | Icon::SaveAs => {
            poly(&[(4.0, 4.0), (17.0, 4.0), (20.0, 7.0), (20.0, 20.0), (4.0, 20.0)], true, st);
            poly(&[(8.0, 4.0), (8.0, 9.0), (15.0, 9.0), (15.0, 4.0)], false, thin);
            p.rect_stroke(Rect::from_min_max(at(7.5, 13.0), at(16.5, 20.0)), 0.0, thin, StrokeKind::Middle);
            if icon == Icon::SaveAs {
                let k = Stroke::new(st.width, accent);
                line(at(14.0, 22.0), at(22.0, 14.0), k);
                arrow_head(at(22.5, 13.5), vec2(1.0, -1.0), accent);
            }
        }
        Icon::Pdf => {
            page();
            let band = Rect::from_min_max(at(3.0, 12.0), at(17.0, 18.0));
            p.rect_filled(band, 1.5 * s, accent);
            p.text(band.center(), eframe::egui::Align2::CENTER_CENTER, "PDF", eframe::egui::FontId::proportional(5.6 * s), Color32::WHITE);
        }
        Icon::Print => {
            poly(&[(7.0, 9.0), (7.0, 3.0), (17.0, 3.0), (17.0, 9.0)], false, st);
            p.rect_stroke(Rect::from_min_max(at(3.0, 9.0), at(21.0, 17.0)), 2.0 * s, st, StrokeKind::Middle);
            poly(&[(7.0, 14.0), (17.0, 14.0), (17.0, 21.0), (7.0, 21.0)], true, st);
            p.circle_filled(at(18.0, 12.0), 1.0 * s, accent);
        }
        Icon::Undo | Icon::Redo => {
            let flip = icon == Icon::Redo;
            let fx = |x: f32| if flip { 24.0 - x } else { x };
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = -FRAC_PI_2 + PI * i as f32 / 20.0;
                    at(fx(12.0 + 6.5 * a.cos()), 12.5 + 6.5 * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, st));
            line(at(fx(12.0), 6.0), at(fx(7.0), 6.0), st);
            line(at(fx(12.0), 19.0), at(fx(6.0), 19.0), st);
            arrow_head(at(fx(4.5), 6.0), vec2(if flip { 1.0 } else { -1.0 }, 0.0), color);
        }
        Icon::Find => {
            p.circle_stroke(at(10.0, 10.0), 6.0 * s, st);
            line(at(14.5, 14.5), at(20.5, 20.5), Stroke::new(2.4 * s, accent));
        }
        Icon::Bullets | Icon::Numbering => {
            for (i, y) in [6.0f32, 12.0, 18.0].into_iter().enumerate() {
                line(at(10.0, y), at(21.0, y), st);
                if icon == Icon::Bullets {
                    p.circle_filled(at(5.0, y), 1.7 * s, accent);
                } else {
                    p.text(at(5.0, y), eframe::egui::Align2::CENTER_CENTER, format!("{}", i + 1), eframe::egui::FontId::proportional(7.0 * s), accent);
                }
            }
        }
        Icon::Painter => {
            // A paint roller.
            p.rect_stroke(Rect::from_min_max(at(4.0, 3.0), at(18.0, 9.0)), 2.0 * s, st, StrokeKind::Middle);
            p.rect_filled(Rect::from_min_max(at(5.5, 4.5), at(16.5, 7.5)), 1.0 * s, accent.gamma_multiply(0.7));
            poly(&[(18.0, 6.0), (21.0, 6.0), (21.0, 12.0), (12.0, 12.0), (12.0, 15.0)], false, st);
            line(at(12.0, 15.0), at(12.0, 21.0), Stroke::new(2.6 * s, color));
        }
        Icon::ClearFormat => {
            p.text(at(10.0, 11.0), eframe::egui::Align2::CENTER_CENTER, "가", eframe::egui::FontId::proportional(13.0 * s), color);
            let k = Stroke::new(st.width, accent);
            line(at(14.0, 15.0), at(21.0, 22.0), k);
            line(at(21.0, 15.0), at(14.0, 22.0), k);
        }
        Icon::Recent => {
            p.circle_stroke(at(12.0, 12.0), 8.0 * s, st);
            line(at(12.0, 12.0), at(12.0, 7.0), st);
            line(at(12.0, 12.0), at(16.0, 14.0), Stroke::new(st.width, accent));
        }
        Icon::HeaderFooter => {
            page();
            line(at(8.0, 6.0), at(13.0, 6.0), Stroke::new(st.width, accent));
            line(at(8.0, 18.0), at(17.0, 18.0), Stroke::new(st.width, accent));
            line(at(8.0, 11.0), at(17.0, 11.0), thin);
            line(at(8.0, 14.0), at(15.0, 14.0), thin);
        }
        Icon::Hanja => {
            p.text(at(12.0, 12.5), eframe::egui::Align2::CENTER_CENTER, "漢", eframe::egui::FontId::proportional(16.0 * s), color);
        }
        Icon::Translate => {
            // A globe.
            p.circle_stroke(at(12.0, 12.0), 8.0 * s, st);
            p.line_segment([at(4.0, 12.0), at(20.0, 12.0)], st);
            p.add(eframe::egui::Shape::ellipse_stroke(at(12.0, 12.0), vec2(3.6, 8.0) * s, st));
        }
        Icon::HanEng => {
            p.text(at(8.0, 10.0), eframe::egui::Align2::CENTER_CENTER, "가", eframe::egui::FontId::proportional(11.0 * s), color);
            p.text(at(16.5, 15.5), eframe::egui::Align2::CENTER_CENTER, "A", eframe::egui::FontId::proportional(11.0 * s), color);
            p.line_segment([at(17.0, 5.0), at(7.0, 20.0)], eframe::egui::Stroke::new(1.2 * s, color));
        }
        Icon::AlignLeft => bars([(4.0, 20.0), (4.0, 14.0), (4.0, 18.0), (4.0, 12.0)]),
        Icon::AlignCenter => bars([(4.0, 20.0), (7.0, 17.0), (5.0, 19.0), (8.0, 16.0)]),
        Icon::AlignRight => bars([(4.0, 20.0), (10.0, 20.0), (6.0, 20.0), (12.0, 20.0)]),
        Icon::AlignJustify => bars([(4.0, 20.0), (4.0, 20.0), (4.0, 20.0), (4.0, 14.0)]),
        Icon::Table => {
            let r = Rect::from_min_max(at(3.0, 4.0), at(21.0, 20.0));
            p.rect_filled(Rect::from_min_max(at(3.0, 4.0), at(21.0, 9.0)), 0.0, accent.gamma_multiply(0.55));
            p.rect_stroke(r, 1.5 * s, st, StrokeKind::Middle);
            line(at(3.0, 9.0), at(21.0, 9.0), thin);
            line(at(3.0, 14.5), at(21.0, 14.5), thin);
            line(at(9.0, 4.0), at(9.0, 20.0), thin);
            line(at(15.0, 4.0), at(15.0, 20.0), thin);
        }
        Icon::Color => {
            // A "가" sits above the colour bar painted by the caller.
            p.text(at(12.0, 10.0), eframe::egui::Align2::CENTER_CENTER, "가", eframe::egui::FontId::proportional(14.0 * s), color);
        }
        Icon::Minus => minus(p, r.center(), (6.0 * s).max(5.0), 2.0, color),
        Icon::IndentLess | Icon::IndentMore => {
            // Text lines, the middle ones pushed in, and an arrow showing the way.
            line(at(2.0, 3.5), at(22.0, 3.5), st);
            line(at(12.0, 9.5), at(22.0, 9.5), st);
            line(at(12.0, 14.5), at(22.0, 14.5), st);
            line(at(2.0, 20.5), at(22.0, 20.5), st);
            let k = Stroke::new(st.width * 1.2, accent);
            let tri = |tip: (f32, f32), dir: f32| {
                let pts = vec![at(tip.0, tip.1), at(tip.0 - 4.5 * dir, tip.1 - 4.0), at(tip.0 - 4.5 * dir, tip.1 + 4.0)];
                p.add(Shape::convex_polygon(pts, accent, Stroke::NONE));
            };
            if icon == Icon::IndentMore {
                line(at(2.0, 12.0), at(6.0, 12.0), k);
                tri((9.5, 12.0), 1.0);
            } else {
                line(at(9.5, 12.0), at(5.5, 12.0), k);
                tri((2.0, 12.0), -1.0);
            }
        }
        Icon::Picture => {
            let r = Rect::from_min_max(at(3.0, 5.0), at(21.0, 19.0));
            p.rect_stroke(r, 1.5 * s, st, StrokeKind::Middle);
            p.add(Shape::convex_polygon(vec![at(5.0, 17.0), at(10.0, 10.5), at(14.0, 17.0)], color.gamma_multiply(0.8), Stroke::NONE));
            p.add(Shape::convex_polygon(vec![at(11.0, 17.0), at(15.0, 12.5), at(19.0, 17.0)], accent, Stroke::NONE));
            p.circle_filled(at(16.5, 8.8), 1.7 * s, accent);
        }
        Icon::AddPage => {
            // A new sheet in front of the one behind, with a plus.
            poly(&[(8.0, 7.0), (8.0, 3.0), (20.0, 3.0), (20.0, 17.0), (16.0, 17.0)], false, thin);
            poly(&[(4.0, 7.0), (16.0, 7.0), (16.0, 21.0), (4.0, 21.0)], true, st);
            line(at(10.0, 10.5), at(10.0, 17.5), Stroke::new(st.width, accent));
            line(at(6.5, 14.0), at(13.5, 14.0), Stroke::new(st.width, accent));
        }
        Icon::PageBreak => {
            // The bottom of one page, a dashed cut, the top of the next.
            poly(&[(5.0, 2.0), (5.0, 8.5), (19.0, 8.5), (19.0, 2.0)], false, st);
            poly(&[(5.0, 22.0), (5.0, 15.5), (19.0, 15.5), (19.0, 22.0)], false, st);
            let k = Stroke::new(st.width, accent);
            for i in 0..5 {
                let x = 2.0 + i as f32 * 4.4;
                line(at(x, 12.0), at(x + 2.4, 12.0), k);
            }
        }
        Icon::Symbol => {
            // ※ drawn with the same pen as the other icons, its dots in the accent colour.
            line(at(6.5, 6.5), at(17.5, 17.5), st);
            line(at(17.5, 6.5), at(6.5, 17.5), st);
            for (x, y) in [(12.0, 4.0), (12.0, 20.0), (4.0, 12.0), (20.0, 12.0)] {
                p.circle_filled(at(x, y), 1.7 * s, accent);
            }
        }
        Icon::Date => {
            let r = Rect::from_min_max(at(3.5, 5.0), at(20.5, 20.0));
            p.rect_stroke(r, 1.5 * s, st, StrokeKind::Middle);
            p.rect_filled(Rect::from_min_max(at(3.5, 5.0), at(20.5, 9.5)), 0.0, accent.gamma_multiply(0.55));
            line(at(8.0, 3.0), at(8.0, 7.0), st);
            line(at(16.0, 3.0), at(16.0, 7.0), st);
            for (x, y) in [(7.5, 13.0), (12.0, 13.0), (16.5, 13.0), (7.5, 16.8), (12.0, 16.8)] {
                p.rect_filled(Rect::from_center_size(at(x, y), vec2(2.2, 2.0) * s), 0.0, color);
            }
            p.rect_filled(Rect::from_center_size(at(16.5, 16.8), vec2(2.2, 2.0) * s), 0.0, accent);
        }
        Icon::PageSetup => {
            // A sheet with its text area marked out by the margins.
            poly(&[(5.0, 2.5), (19.0, 2.5), (19.0, 21.5), (5.0, 21.5)], true, st);
            let k = Stroke::new(1.0 * s.max(0.75), accent);
            let r = [(8.5, 6.0), (15.5, 6.0), (15.5, 18.0), (8.5, 18.0)];
            for i in 0..4 {
                let (a, b) = (r[i], r[(i + 1) % 4]);
                // Dashed: three pieces per side.
                for j in 0..3 {
                    let t0 = j as f32 / 3.0 + 0.04;
                    let t1 = t0 + 0.2;
                    line(at(a.0 + (b.0 - a.0) * t0, a.1 + (b.1 - a.1) * t0), at(a.0 + (b.0 - a.0) * t1, a.1 + (b.1 - a.1) * t1), k);
                }
            }
            line(at(10.0, 10.0), at(14.0, 10.0), thin);
            line(at(10.0, 12.5), at(14.0, 12.5), thin);
            line(at(10.0, 15.0), at(13.0, 15.0), thin);
        }
        Icon::Plus => plus(p, r.center(), (6.0 * s).max(5.0), 2.0, color),
    }
    let _ = pos2;
}

/// Snaps a bar of `thick` points to whole screen pixels: returns the pixel
/// count and where the bar's centre must sit so its edges fall on pixel lines.
fn snap(p: &Painter, centre: f32, thick: f32) -> (f32, f32) {
    let ppp = p.pixels_per_point();
    let px = (thick * ppp).round().max(1.0);
    let c = centre * ppp;
    // Odd widths centre on a pixel's middle, even ones on a pixel edge.
    let c = if px as i32 % 2 == 1 { c.floor() + 0.5 } else { c.round() };
    (px / ppp, c / ppp)
}

/// A crisp "+": two filled bars on whole pixels, arms of equal length.
pub fn plus(p: &Painter, centre: Pos2, arm: f32, thick: f32, color: Color32) {
    let (t, cx) = snap(p, centre.x, thick);
    let (_, cy) = snap(p, centre.y, thick);
    let ppp = p.pixels_per_point();
    // Arm measured from the bar's edge, a whole number of pixels.
    let a = ((arm - t / 2.0) * ppp).round().max(1.0) / ppp + t / 2.0;
    p.rect_filled(Rect::from_center_size(pos2(cx, cy), vec2(2.0 * a, t)), 0.0, color);
    p.rect_filled(Rect::from_center_size(pos2(cx, cy - (a + t / 2.0) / 2.0), vec2(t, a - t / 2.0)), 0.0, color);
    p.rect_filled(Rect::from_center_size(pos2(cx, cy + (a + t / 2.0) / 2.0), vec2(t, a - t / 2.0)), 0.0, color);
}

/// The matching crisp "−".
pub fn minus(p: &Painter, centre: Pos2, arm: f32, thick: f32, color: Color32) {
    let (t, cx) = snap(p, centre.x, thick);
    let (_, cy) = snap(p, centre.y, thick);
    let ppp = p.pixels_per_point();
    let a = ((arm - t / 2.0) * ppp).round().max(1.0) / ppp + t / 2.0;
    p.rect_filled(Rect::from_center_size(pos2(cx, cy), vec2(2.0 * a, t)), 0.0, color);
}
