//! The row of document tabs.

use std::path::PathBuf;

use eframe::egui::{self, Color32, Rect, Sense, Stroke};

use crate::entities::document::model::Format;
use crate::shared::ui::{icons, theme};

/// One tab as shown.
#[derive(Clone)]
pub struct Tab {
    pub name: String,
    pub dirty: bool,
    pub path: Option<PathBuf>,
    pub format: Option<Format>,
}

pub enum Action {
    Switch(usize),
    Close(usize),
    New,
}

/// The row of document tabs.
/// The tabs, `active` the one shown; what was clicked.
pub fn show(ui: &mut egui::Ui, tabs: &[Tab], active: usize) -> Option<Action> {
    let mut action = None;
    egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(8.0);
            let mut rects = Vec::new();
            let mut hov = None;
            for (i, t) in tabs.iter().enumerate() {
                let (rect, hovered, act) = tab(ui, i, t, i == active);
                rects.push(rect);
                if hovered {
                    hov = Some(i);
                }
                if act.is_some() {
                    action = act;
                }
            }
            // Thin dividers between tabs, hidden beside the active or pointed one.
            dividers(ui, &rects, active, hov);
            ui.add_space(6.0);
            if new_button(ui) {
                action = Some(Action::New);
            }
        });
    });
    action
}

/// One tab: the file kind, the name (cut with "…"), and the close button
/// (a dot while unsaved and not pointed at). Its place, whether it is
/// pointed at, and what was clicked.
fn tab(ui: &mut egui::Ui, i: usize, t: &Tab, active: bool) -> (Rect, bool, Option<Action>) {
    let Tab { name, dirty, path, format } = t.clone();
    let mut action = None;
    let (outer, resp) = ui.allocate_exact_size(egui::vec2(196.0, 34.0), Sense::click());
    let rect = outer.shrink2(egui::vec2(3.0, 4.0));
    let hovered = resp.hovered();
    let x_rect = Rect::from_center_size(egui::pos2(rect.right() - 15.0, rect.center().y), egui::vec2(18.0, 18.0));
    let x_resp = ui.interact(x_rect, ui.scope_id().with(("tab-x", i)), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect.translate(egui::vec2(0.0, 1.0)), 8.0, Color32::from_black_alpha(60));
        p.rect_filled(rect, 8.0, Color32::from_rgb(50, 55, 63));
        p.rect_stroke(rect, 8.0, Stroke::new(1.0, Color32::from_rgb(68, 74, 84)), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 8.0, Color32::from_rgb(40, 44, 50));
    }
    let faded = if active || resp.hovered() { 1.0 } else { 0.7 };
    let badge = kind_badge(p, rect, format, faded);
    // Name, cut with "…" when long.
    let text_col = if active { Color32::WHITE } else if resp.hovered() { theme::TEXT } else { theme::TEXT_DIM };
    let max_w = x_rect.left() - badge.right() - 12.0;
    let mut job = egui::text::LayoutJob::single_section(name.clone(), egui::TextFormat { font_id: egui::FontId::proportional(12.5), color: text_col, ..Default::default() });
    job.wrap = egui::text::TextWrapping { max_width: max_w, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    p.galley(egui::pos2(badge.right() + 8.0, rect.center().y - galley.size().y / 2.0), galley, text_col);
    // Close button; a dot instead while unsaved and not pointed at.
    if dirty && !resp.hovered() && !x_resp.hovered() {
        p.circle_filled(x_rect.center(), 3.5, theme::ACCENT);
    } else if active || resp.hovered() || x_resp.hovered() {
        if x_resp.hovered() {
            p.circle_filled(x_rect.center(), 9.0, Color32::from_rgb(78, 84, 94));
        }
        let c = x_rect.center();
        let k = Stroke::new(1.3, if x_resp.hovered() { Color32::WHITE } else { theme::TEXT_DIM });
        p.line_segment([c - egui::vec2(3.5, 3.5), c + egui::vec2(3.5, 3.5)], k);
        p.line_segment([c + egui::vec2(-3.5, 3.5), c + egui::vec2(3.5, -3.5)], k);
    }
    if x_resp.clicked() || resp.middle_clicked() {
        action = Some(Action::Close(i));
    } else if resp.clicked() {
        action = Some(Action::Switch(i));
    }
    let tip = path.map(|p| p.display().to_string()).unwrap_or_else(|| "저장하지 않은 새 문서".into());
    resp.on_hover_text(if dirty { format!("{tip}\n고친 내용을 아직 저장하지 않았습니다") } else { tip });
    x_resp.on_hover_text("닫기 (Ctrl+W)");
    (outer, hovered, action)
}

/// The file kind at the tab's left: W, 한, or a blank sheet for a new document.
fn kind_badge(p: &egui::Painter, rect: Rect, format: Option<Format>, faded: f32) -> Rect {
    let badge = Rect::from_center_size(egui::pos2(rect.left() + 17.0, rect.center().y), egui::vec2(16.0, 16.0));
    let (letter, col) = match format {
        Some(Format::Docx) => ("W", Color32::from_rgb(52, 112, 220)),
        Some(Format::Hwp | Format::Hwpx) => ("한", Color32::from_rgb(28, 150, 190)),
        None => ("", Color32::from_rgb(96, 104, 116)),
    };
        if letter.is_empty() {
        // A new document: a blank sheet with a folded corner.
        let o = badge.left_top();
        let pt = |x: f32, y: f32| o + egui::vec2(x, y);
        let k = Stroke::new(1.2, theme::TEXT_DIM.gamma_multiply(faded));
        p.add(egui::Shape::closed_line(vec![pt(3.0, 1.0), pt(10.0, 1.0), pt(13.5, 4.5), pt(13.5, 15.0), pt(3.0, 15.0)], k));
        p.add(egui::Shape::line(vec![pt(10.0, 1.0), pt(10.0, 4.5), pt(13.5, 4.5)], k));
    } else {
        p.rect_filled(badge, 4.0, col.gamma_multiply(faded));
        p.text(badge.center() + egui::vec2(0.0, 0.5), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(10.5), Color32::WHITE);
    }
    badge
}

/// Lines between tabs, not beside the active one or the one pointed at.
fn dividers(ui: &egui::Ui, rects: &[Rect], active: usize, hov: Option<usize>) {
    for i in 1..rects.len() {
        let near = |j: usize| j == active || Some(j) == hov;
        if !near(i) && !near(i - 1) {
            let x = rects[i].left();
            ui.painter().vline(x, rects[i].y_range().shrink(10.0), Stroke::new(1.0, theme::BORDER));
        }
    }
}

/// The new tab button, as tall as the tabs, its "+" drawn crisp; true when clicked.
fn new_button(ui: &mut egui::Ui) -> bool {
    let (outer, resp) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::click());
    let r = outer.shrink2(egui::vec2(3.0, 4.0));
    let p = ui.painter();
    let (fill, line, plus) = if resp.is_pointer_button_down_on() {
        (theme::ACCENT_DIM, theme::ACCENT, Color32::WHITE)
    } else if resp.hovered() {
        (Color32::from_rgb(50, 55, 63), Color32::from_rgb(68, 74, 84), Color32::WHITE)
    } else {
        (Color32::from_rgb(36, 40, 46), theme::BORDER, theme::TEXT)
    };
    p.rect_filled(r, 8.0, fill);
    p.rect_stroke(r, 8.0, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    icons::plus(p, r.center(), 6.0, 2.0, plus);
    resp.on_hover_text("새 문서 (Ctrl+N)").clicked()
}
