//! The 머리말·꼬리말 window.

use eframe::egui::{self, Color32, Key, Stroke};

use crate::entities::document::model::PageNumPos;
use crate::shared::ui::theme;

/// What is being edited: header, footer and where the page number goes.
pub struct Dialog {
    pub header: String,
    pub footer: String,
    pub num: PageNumPos,
}

/// Shows the window; Some(true) for 적용, Some(false) for 취소.
/// `many_sections` says it changes only the caret's section.
pub fn show(ctx: &egui::Context, dlg: &mut Dialog, many_sections: bool) -> Option<bool> {
    let mut done = None;
    egui::Modal::new(egui::Id::new("header-footer")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(egui::RichText::new("머리말·꼬리말").heading().color(theme::TEXT));
        ui.add_space(8.0);
        ui.label(egui::RichText::new("머리말 (쪽마다 맨 위)").color(theme::TEXT_DIM));
        ui.add(egui::TextEdit::multiline(&mut dlg.header).desired_rows(2).desired_width(f32::INFINITY).hint_text("예: 회사 이름, 문서 제목"));
        ui.add_space(6.0);
        ui.label(egui::RichText::new("꼬리말 (쪽마다 맨 아래)").color(theme::TEXT_DIM));
        ui.add(egui::TextEdit::multiline(&mut dlg.footer).desired_rows(2).desired_width(f32::INFINITY));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("쪽 번호").color(theme::TEXT_DIM));
            let places = [
                (PageNumPos::None, "넣지 않음"),
                (PageNumPos::BottomCenter, "아래 가운데"),
                (PageNumPos::BottomRight, "아래 오른쪽"),
                (PageNumPos::BottomLeft, "아래 왼쪽"),
                (PageNumPos::TopCenter, "위 가운데"),
                (PageNumPos::TopRight, "위 오른쪽"),
                (PageNumPos::TopLeft, "위 왼쪽"),
            ];
            let cur = places.iter().find(|p| p.0 == dlg.num).map(|p| p.1).unwrap_or("넣지 않음");
            egui::ComboBox::from_id_salt("pagenum").selected_text(cur).show_ui(ui, |ui| {
                for (pos, name) in places {
                    ui.selectable_value(&mut dlg.num, pos, name);
                }
            });
        });
        if many_sections {
            ui.label(egui::RichText::new("커서가 있는 구역에만 적용됩니다").size(11.0).color(theme::TEXT_DIM));
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("취소").min_size(egui::vec2(72.0, 30.0))).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                done = Some(false);
            }
            if ui.add(egui::Button::new(egui::RichText::new("적용").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(72.0, 30.0))).clicked() {
                done = Some(true);
            }
        });
    });
    done
}
