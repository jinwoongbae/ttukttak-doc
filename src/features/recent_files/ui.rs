//! The 최근 menu's list.

use std::path::PathBuf;

use eframe::egui;

use crate::shared::ui::controls::section_title;
use crate::shared::ui::theme;

use super::model::RecentFiles;

/// The files still there, newest first; the one clicked, to open.
pub fn list(ui: &mut egui::Ui, recent: &RecentFiles) -> Option<PathBuf> {
    section_title(ui, "최근 문서");
    let list = recent.existing();
    if list.is_empty() {
        ui.label(egui::RichText::new("아직 연 문서가 없습니다").color(theme::TEXT_DIM));
    }
    let mut pick = None;
    for p in list {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let dir = p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        if ui.add(egui::Button::new(egui::RichText::new(name).color(theme::TEXT)).frame(false)).on_hover_text(&dir).clicked() {
            pick = Some(p.clone());
        }
    }
    pick
}
