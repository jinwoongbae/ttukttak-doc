//! "Recover the documents left unsaved last time?"

use std::path::PathBuf;

use eframe::egui::{self, Color32, Stroke};

use crate::shared::ui::theme;

#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    Later,
    Restore,
    Discard,
}

/// Asks about the recovery copies in `list` (copy, the file it was of).
pub fn ask(ctx: &egui::Context, list: &[(PathBuf, Option<PathBuf>)]) -> Option<Answer> {
    let mut answer = None;
    egui::Modal::new(egui::Id::new("recover")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.label(egui::RichText::new("저장하지 못한 문서가 있습니다").heading().color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(egui::RichText::new("지난번에 뚝딱문서가 저장하지 않은 채 꺼졌습니다. 그때 고치던 문서를 되살릴 수 있습니다.").color(theme::TEXT_DIM));
        ui.add_space(6.0);
        for (_, from) in list {
            let name = from.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into());
            ui.label(egui::RichText::new(format!("• {name}")).color(theme::TEXT));
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("나중에").min_size(egui::vec2(72.0, 30.0))).clicked() {
                answer = Some(Answer::Later);
            }
            if ui.add(egui::Button::new("버리기").min_size(egui::vec2(72.0, 30.0))).clicked() {
                answer = Some(Answer::Discard);
            }
            if ui.add(egui::Button::new(egui::RichText::new("되살리기").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(96.0, 30.0))).clicked() {
                answer = Some(Answer::Restore);
            }
        });
    });
    answer
}
