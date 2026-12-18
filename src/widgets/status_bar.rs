//! The bar at the bottom.

use eframe::egui;

use crate::entities::document::layout::Layout;
use crate::entities::editor::{Editor, Pos};
use crate::shared::ui::controls::small_icon;
use crate::shared::ui::icons::Icon;
use crate::shared::ui::theme;

pub struct StatusBar {
    /// Letter count, kept until the text or selection changes.
    count: (u64, Option<(Pos, Pos)>, String),
}

impl Default for StatusBar {
    fn default() -> Self {
        StatusBar { count: (u64::MAX, None, String::new()) }
    }
}

impl StatusBar {
    /// Page, file kind, unsaved mark, letter count, the status line, zoom.
    pub fn show(&mut self, ui: &mut egui::Ui, ed: &mut Editor, layout: &Layout, status: &str, zoom: &mut f32) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let page = layout.caret(&ed.caret.path, ed.caret.off).map(|c| c.0 + 1).unwrap_or(1);
            ui.label(egui::RichText::new(format!("{} / {}쪽", page, layout.pages.len())).color(theme::TEXT));
            let fmt = ed.doc.path.as_ref().and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "새 문서".into());
            ui.label(egui::RichText::new(fmt).color(theme::TEXT_DIM));
            if ed.dirty {
                ui.label(egui::RichText::new("● 고침").color(theme::ACCENT)).on_hover_text("저장하지 않은 내용이 있습니다");
            }
            let count = self.letter_count(ed);
            ui.label(egui::RichText::new(count).color(theme::TEXT_DIM));
            if !status.is_empty() {
                ui.label(egui::RichText::new(status).color(theme::WARN));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if small_icon(ui, Icon::Plus, false, "확대 (Ctrl++)").clicked() {
                    *zoom = (*zoom * 1.1).min(5.0);
                }
                let mut pct = *zoom * 100.0;
                if ui.add(egui::Slider::new(&mut pct, 25.0..=500.0).logarithmic(true).show_value(false).trailing_fill(true)).changed() {
                    *zoom = pct / 100.0;
                }
                if small_icon(ui, Icon::Minus, false, "축소 (Ctrl+-)").clicked() {
                    *zoom = (*zoom / 1.1).max(0.25);
                }
                if ui.add(egui::Button::new(format!("{:.0}%", *zoom * 100.0)).frame(false).min_size(egui::vec2(44.0, 0.0))).on_hover_text("100%로").clicked() {
                    *zoom = 1.0;
                }
            });
        });
    }

    /// The letter count shown in the status bar: the selection's, or the whole document's.
    fn letter_count(&mut self, ed: &mut Editor) -> String {
        let sel = ed.selection();
        if self.count.0 != ed.version || self.count.1 != sel {
            let (text, what) = if sel.is_some() { (ed.selected_text(), "선택") } else { (ed.doc.plain_text(), "글자") };
            let (all, no_space) = crate::entities::editor::count_letters(&text);
            self.count = (ed.version, sel, format!("{what} {all}자 (공백 빼고 {no_space}자)"));
        }
        self.count.2.clone()
    }
}
