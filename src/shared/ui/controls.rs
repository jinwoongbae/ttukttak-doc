//! Small pieces the screens are built from: toolbar groups and buttons,
//! section titles.

use eframe::egui::{self, Color32, Rect, Sense, Stroke};

use super::icons::{self, Icon};
use super::theme;

/// A ribbon group: its tools, a caption underneath, a divider after.
pub fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    // A group that will not fit goes whole to the next row (its width as last drawn).
    let id = egui::Id::new(("toolbar-group", title));
    let room = ui.max_rect().right() - ui.cursor().left();
    if let Some(w) = ui.data(|d| d.get_temp::<f32>(id))
        && w > room
        && ui.cursor().left() > ui.max_rect().left() + 10.0
    {
        ui.end_row();
    }
    let known = ui.data(|d| d.get_temp::<f32>(id)).is_some();
    let w = group_body(ui, title, add);
    ui.data_mut(|d| d.insert_temp(id, w));
    if !known {
        // Width not known yet: this frame's rows may be wrong, so draw it again
        // before anything shows.
        ui.ctx().request_discard("toolbar group measured");
    }
}

/// Draws a group; how wide it came out, with its divider.
pub fn group_body(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) -> f32 {
    let body = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            ui.set_min_height(56.0);
            add(ui);
        });
        let (r, _) = ui.allocate_exact_size(egui::vec2(row.response.rect.width(), 16.0), Sense::hover());
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, title, egui::FontId::proportional(11.0), theme::TEXT_DIM);
    });
    ui.add_space(5.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(1.0, 66.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, theme::BORDER));
    ui.add_space(5.0);
    // The group and its divider (measured apart: the divider may have wrapped).
    body.response.rect.width() + 11.0
}

pub fn tool_button(ui: &mut egui::Ui, icon: Icon, label: &str, tip: &str) -> egui::Response {
    // As wide as its name needs, never narrower than 46, so short names sit closer.
    let text_w = ui.fonts_mut(|f| f.layout_no_wrap(label.to_string(), egui::FontId::proportional(11.5), Color32::WHITE).size().x);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2((text_w + 10.0).max(42.0).round(), 56.0), Sense::click());
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, 6.0, theme::ACCENT_DIM);
    } else if resp.hovered() {
        p.rect_filled(rect, 6.0, theme::HOVER);
    }
    let col = if resp.hovered() { Color32::from_rgb(240, 244, 250) } else { theme::TEXT };
    let ir = Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 19.0), egui::vec2(24.0, 24.0));
    icons::paint(p, ir, icon, col, theme::ACCENT);
    p.text(egui::pos2(rect.center().x, rect.bottom() - 10.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.5), if resp.hovered() { theme::TEXT } else { theme::TEXT_DIM });
    resp.on_hover_text(tip)
}

pub fn small_frame(ui: &egui::Ui, rect: Rect, resp: &egui::Response, on: bool) {
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 4.0, theme::ACCENT_DIM);
        p.rect_stroke(rect, 4.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, theme::HOVER);
    }
}

/// The size of the ribbon's small buttons; every row of them shares it.
pub const BTN: egui::Vec2 = egui::vec2(26.0, 26.0);

/// The 글자 색 / 형광펜 split buttons.
pub const COLOR_W: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Deco {
    Bold,
    Italic,
    Underline,
    Strike,
    Sup,
    Sub,
}

/// B I U S x² x₂, drawn by hand so every letter sits on the same line and the
/// marks (underline, strike, the small 2) land in the same place.
pub fn deco_button(ui: &mut egui::Ui, deco: Deco, on: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(BTN, Sense::click());
    small_frame(ui, rect, &resp, on);
    let col = if on || resp.hovered() { Color32::WHITE } else { theme::TEXT };
    let p = ui.painter();
    let c = rect.center();
    let font = egui::FontId::proportional(14.0);
    let snap = |v: f32| (v * p.pixels_per_point()).round() / p.pixels_per_point();
    match deco {
        Deco::Bold => {
            // Fake bold: the letter twice, a hair apart.
            p.text(c + egui::vec2(-0.4, 0.0), egui::Align2::CENTER_CENTER, "B", font.clone(), col);
            p.text(c + egui::vec2(0.4, 0.0), egui::Align2::CENTER_CENTER, "B", font, col);
        }
        Deco::Italic => {
            let job = egui::text::LayoutJob::simple_singleline("I".into(), font, col);
            let mut job = job;
            job.sections[0].format.italics = true;
            let g = ui.fonts_mut(|f| f.layout_job(job));
            p.galley(c - g.size() / 2.0, g, col);
        }
        Deco::Underline | Deco::Strike => {
            p.text(c, egui::Align2::CENTER_CENTER, if deco == Deco::Underline { "U" } else { "S" }, font, col);
            let y = snap(if deco == Deco::Underline { c.y + 7.5 } else { c.y + 0.5 });
            let k = Rect::from_min_max(egui::pos2(c.x - 5.5, y - 0.6), egui::pos2(c.x + 5.5, y + 0.6));
            p.rect_filled(k, 0.0, col);
        }
        Deco::Sup | Deco::Sub => {
            p.text(c + egui::vec2(-2.5, 0.5), egui::Align2::CENTER_CENTER, "x", egui::FontId::proportional(14.0), col);
            let dy = if deco == Deco::Sup { -4.5 } else { 5.0 };
            p.text(c + egui::vec2(4.5, dy), egui::Align2::CENTER_CENTER, "2", egui::FontId::proportional(9.0), if on { Color32::WHITE } else { theme::ACCENT });
        }
    }
    resp.on_hover_text(tip)
}

/// 가+ / 가-: the letter with a small crisp + or − beside it.
pub fn size_step_button(ui: &mut egui::Ui, up: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(BTN, Sense::click());
    small_frame(ui, rect, &resp, false);
    let col = if resp.hovered() { Color32::WHITE } else { theme::TEXT };
    let p = ui.painter();
    let c = rect.center();
    p.text(c + egui::vec2(-2.5, 0.5), egui::Align2::CENTER_CENTER, "가", egui::FontId::proportional(if up { 14.0 } else { 11.5 }), col);
    let m = c + egui::vec2(7.0, -5.0);
    if up {
        icons::plus(p, m, 3.0, 1.5, theme::ACCENT);
    } else {
        icons::minus(p, m, 3.0, 1.5, theme::ACCENT);
    }
    resp.on_hover_text(tip)
}

pub fn small_icon(ui: &mut egui::Ui, icon: Icon, on: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(BTN, Sense::click());
    small_frame(ui, rect, &resp, on);
    let col = if on || resp.hovered() { Color32::WHITE } else { theme::TEXT };
    icons::paint(ui.painter(), rect.shrink2(egui::vec2(5.0, 3.5)), icon, col, theme::ACCENT);
    resp.on_hover_text(tip)
}

pub fn section_title(ui: &mut egui::Ui, t: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(t).size(11.5).color(theme::TEXT_DIM));
}
