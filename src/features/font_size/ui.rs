//! 글자 크기: the box on the toolbar — type a size or pick one from its list.

use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke};

use crate::shared::lib::text::trim_num;
use crate::shared::ui::controls::BTN;
use crate::shared::ui::theme;

/// What is typed in the box while it has the keyboard.
#[derive(Default)]
pub struct SizeBox {
    text: String,
}

impl SizeBox {
    /// The size field and its list as one box: type a number, or ▾ for the list.
    /// The box: the size here (`current`), typed or picked from `sizes`.
    pub fn show(&mut self, ui: &mut egui::Ui, current: f32, sizes: &[f32], w: f32) -> Option<f32> {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, BTN.y), Sense::hover());
        let arrow = Rect::from_min_max(egui::pos2(rect.right() - 18.0, rect.top()), rect.max);
        let field = Rect::from_min_max(rect.min, egui::pos2(arrow.left(), rect.bottom()));
        let arrow_resp = ui.interact(arrow, egui::Id::new("size-arrow"), Sense::click());
        let editing = ui.memory(|m| m.has_focus(egui::Id::new("size")));
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Id::new("size-list"));
        let p = ui.painter();
        let field_hot = ui.rect_contains_pointer(field);
        p.rect_filled(rect, 4.0, if editing { theme::PANEL_DARK } else { ui.visuals().widgets.inactive.weak_bg_fill });
        let edge = if editing { theme::ACCENT } else if field_hot || arrow_resp.hovered() || open { Color32::from_rgb(72, 78, 88) } else { Color32::TRANSPARENT };
        p.rect_stroke(rect, 4.0, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        if arrow_resp.hovered() || open {
            p.rect_filled(arrow.shrink(1.0), egui::CornerRadius { nw: 0, sw: 0, ne: 3, se: 3 }, theme::HOVER);
        }
        p.vline(arrow.left(), rect.y_range().shrink(5.0), Stroke::new(1.0, Color32::from_rgb(64, 70, 80)));
        let c = arrow.center();
        p.add(egui::Shape::convex_polygon(vec![c + egui::vec2(-4.0, -2.0), c + egui::vec2(4.0, -2.0), c + egui::vec2(0.0, 3.0)], if arrow_resp.hovered() || open { Color32::WHITE } else { theme::TEXT_DIM }, Stroke::NONE));
        if !editing {
            self.text = trim_num(current);
        }
        // Its own child area, so the field can't take more room than the box gives it.
        let line = Rect::from_center_size(field.center() - egui::vec2(0.0, 4.0), egui::vec2(field.width() - 4.0, 18.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(line).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let r = child
            .add(egui::TextEdit::singleline(&mut self.text).id(egui::Id::new("size")).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(line.width()).horizontal_align(egui::Align::Center).font(egui::FontId::proportional(13.5)))
            .on_hover_text("글자 크기 (pt)");
        let mut pick = None;
        if r.lost_focus() {
            // Escape cancels; an unchanged number changes nothing.
            let escaped = ui.input(|i| i.key_pressed(Key::Escape));
            if let Ok(v) = self.text.trim().parse::<f32>()
                && !escaped
                && (v.clamp(1.0, 400.0) - current).abs() > 0.001
            {
                pick = Some(v.clamp(1.0, 400.0));
            }
            self.text = trim_num(current);
            // Back to typing in the document with the new size.
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                ui.memory_mut(|m| m.request_focus(egui::Id::new("document")));
            }
        }
        let arrow_resp = arrow_resp.on_hover_text("글자 크기 목록");
        egui::Popup::from_toggle_button_response(&arrow_resp).id(egui::Id::new("size-list")).align(egui::RectAlign::BOTTOM_START).show(|ui| {
            ui.set_width(w - 8.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for &v in sizes {
                    let (row, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), Sense::click());
                    let cur = (current - v).abs() < 0.05;
                    if cur {
                        ui.painter().rect_filled(row, 4.0, theme::ACCENT_DIM);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(row, 4.0, theme::HOVER);
                    }
                    ui.painter().text(row.center(), egui::Align2::CENTER_CENTER, trim_num(v), egui::FontId::proportional(13.0), if cur || resp.hovered() { Color32::WHITE } else { theme::TEXT });
                    if resp.clicked() {
                        pick = Some(v);
                        ui.close();
                    }
                }
            });
        });
        pick
    }
}
