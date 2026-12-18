//! 쪽 설정 window.

use eframe::egui::{self, Color32, Rect, Sense, Stroke};

use crate::shared::ui::theme;

use super::model::PageDlg;

/// A small picture of the page: the paper, its margins, lines of text.
pub fn page_preview(ui: &mut egui::Ui, d: &PageDlg) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(170.0, 230.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(area, 8.0, theme::PANEL_DARK);
    let k = (150.0 / d.w).min(210.0 / d.h);
    let paper = Rect::from_center_size(area.center(), egui::vec2(d.w * k, d.h * k));
    p.rect_filled(paper.translate(egui::vec2(2.0, 3.0)), 1.0, Color32::from_black_alpha(90));
    p.rect_filled(paper, 1.0, Color32::from_rgb(250, 250, 248));
    let text = Rect::from_min_max(paper.min + egui::vec2(d.left * k, d.top * k), paper.max - egui::vec2(d.right * k, d.bottom * k));
    if text.width() > 2.0 && text.height() > 2.0 {
        p.rect_filled(text, 0.0, Color32::from_rgb(232, 245, 238));
        let mut y = text.top() + 4.0;
        let mut i = 0;
        while y + 2.0 < text.bottom() - 2.0 {
            let w = if i % 5 == 4 { 0.55 } else { 0.92 };
            p.rect_filled(Rect::from_min_size(egui::pos2(text.left() + 3.0, y), egui::vec2((text.width() - 6.0) * w, 2.0)), 0.0, Color32::from_rgb(170, 180, 175));
            y += 6.0;
            i += 1;
        }
        p.rect_stroke(text, 0.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Outside);
    }
}
