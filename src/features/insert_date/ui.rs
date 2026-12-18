//! 날짜·시각 넣기: today's date and the time in a few ways.

use eframe::egui::{self, Color32, Rect, Sense, Stroke};

use crate::shared::ui::controls::*;
use crate::shared::ui::theme;

use super::lib::local_now;

/// The 날짜 panel: today's date and the time in a few common forms.
pub fn date_panel(ui: &mut egui::Ui) -> Option<String> {
    let (y, mo, d, wd, h, mi) = local_now();
    let day = ["일", "월", "화", "수", "목", "금", "토"][wd as usize % 7];
    let (ampm, h12) = (if h < 12 { "오전" } else { "오후" }, if h % 12 == 0 { 12 } else { h % 12 });
    let forms = [
        format!("{y}년 {mo}월 {d}일"),
        format!("{y}년 {mo}월 {d}일 {day}요일"),
        format!("{y}. {mo}. {d}."),
        format!("{y}-{mo:02}-{d:02}"),
        format!("{y}/{mo:02}/{d:02}"),
        format!("{ampm} {h12}:{mi:02}"),
        format!("{h:02}:{mi:02}"),
        format!("{y}년 {mo}월 {d}일 {ampm} {h12}:{mi:02}"),
    ];
    ui.set_width(250.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.label(egui::RichText::new("누르면 커서 자리에 넣습니다").size(11.5).color(theme::TEXT_DIM));
    ui.add_space(4.0);
    let mut out = None;
    for (i, f) in forms.iter().enumerate() {
        if i == 5 {
            ui.add_space(3.0);
            ui.separator();
            ui.add_space(3.0);
        }
        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, theme::HOVER);
        }
        ui.painter().text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, f, egui::FontId::proportional(13.5), if resp.hovered() { Color32::WHITE } else { theme::TEXT });
        if resp.clicked() {
            out = Some(f.clone());
        }
    }
    out
}
