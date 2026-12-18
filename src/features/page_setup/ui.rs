//! 쪽 설정 window.

use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke};

use crate::shared::lib::text::trim_num;
use crate::shared::ui::controls::*;
use crate::shared::ui::theme;

use super::model::*;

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

/// The 쪽 설정 window; Some(true) for 적용, Some(false) for 취소.
/// `several`: the document has more than one section.
pub fn show(ctx: &egui::Context, dlg: &mut PageDlg, several: bool) -> Option<bool> {
    let mut done: Option<bool> = None;
    egui::Modal::new(egui::Id::new("page-setup")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.label(egui::RichText::new("쪽 설정").heading().color(theme::TEXT));
        ui.add_space(12.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            page_preview(ui, dlg);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                section_title(ui, "용지");
                ui.horizontal(|ui| {
                    let name = dlg.paper_name();
                    egui::ComboBox::from_id_salt("paper").width(150.0).selected_text(name.clone()).show_ui(ui, |ui| {
                        for (n, w, h) in PAPERS {
                            if ui.selectable_label(name == n, format!("{n}  ({} × {} mm)", trim_num(w), trim_num(h))).clicked() {
                                let land = dlg.w > dlg.h;
                                (dlg.w, dlg.h) = if land { (h, w) } else { (w, h) };
                            }
                        }
                    });
                    // 세로 / 가로 as a two-part switch.
                    for (land, label) in [(false, "세로"), (true, "가로")] {
                        let on = (dlg.w > dlg.h) == land;
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(48.0, 24.0), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(r, 4.0, if on { theme::ACCENT_DIM } else if resp.hovered() { theme::HOVER } else { Color32::from_rgb(40, 44, 51) });
                        if on {
                            p.rect_stroke(r, 4.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
                        }
                        p.text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.5), if on { Color32::WHITE } else { theme::TEXT });
                        if resp.clicked() && !on {
                            std::mem::swap(&mut dlg.w, &mut dlg.h);
                        }
                    }
                });
                ui.add_space(4.0);
                section_title(ui, "여백 (mm)");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (name, m) in MARGIN_PRESETS {
                        let on = dlg.margins() == m;
                        let resp = ui.add(egui::Button::new(egui::RichText::new(name).size(12.0).color(if on { Color32::WHITE } else { theme::TEXT })).fill(if on { theme::ACCENT_DIM } else { Color32::from_rgb(40, 44, 51) }).stroke(Stroke::new(1.0, if on { theme::ACCENT } else { theme::BORDER })).min_size(egui::vec2(0.0, 24.0)));
                        let resp = resp.on_hover_text(format!("위 {} · 아래 {} · 왼쪽 {} · 오른쪽 {}", trim_num(m[0]), trim_num(m[1]), trim_num(m[2]), trim_num(m[3])));
                        if resp.clicked() {
                            [dlg.top, dlg.bottom, dlg.left, dlg.right] = m;
                        }
                    }
                });
                egui::Grid::new("margins").num_columns(4).spacing(egui::vec2(8.0, 6.0)).show(ui, |ui| {
                    let mut field = |ui: &mut egui::Ui, label: &str, v: &mut f32, max: f32| {
                        ui.label(egui::RichText::new(label).color(theme::TEXT_DIM));
                        ui.add_sized([64.0, 22.0], egui::DragValue::new(v).range(0.0..=max).speed(0.5).max_decimals(1));
                    };
                    field(ui, "위", &mut dlg.top, dlg.h * 0.4);
                    field(ui, "아래", &mut dlg.bottom, dlg.h * 0.4);
                    ui.end_row();
                    field(ui, "왼쪽", &mut dlg.left, dlg.w * 0.4);
                    field(ui, "오른쪽", &mut dlg.right, dlg.w * 0.4);
                    ui.end_row();
                    field(ui, "머리말", &mut dlg.header, dlg.h * 0.3);
                    field(ui, "꼬리말", &mut dlg.footer, dlg.h * 0.3);
                    ui.end_row();
                });
                if several {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut dlg.all, false, "이 구역만");
                        ui.radio_value(&mut dlg.all, true, "문서 전체");
                    });
                }
            });
        });
        ui.add_space(16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let size = egui::vec2(88.0, 30.0);
            if ui.add(egui::Button::new("취소").min_size(size)).clicked() {
                done = Some(false);
            }
            if ui.add(egui::Button::new(egui::RichText::new("적용").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(size)).clicked() {
                done = Some(true);
            }
            ui.label(egui::RichText::new(format!("글 쓰는 폭 {} × {} mm", trim_num((dlg.w - dlg.left - dlg.right).max(0.0)), trim_num((dlg.h - dlg.top - dlg.bottom).max(0.0)))).size(11.5).color(theme::TEXT_DIM));
        });
    });
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        done = Some(false);
    }
    done
}
