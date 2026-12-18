//! 표: the menu under the 표 button — make a table by picking its size on a
//! grid (or typing it), and add, delete, merge and split rows and cells.

use eframe::egui::{self, Color32, Rect, Sense, Stroke};

use crate::entities::editor::Editor;
use crate::shared::ui::controls::section_title;
use crate::shared::ui::theme;

/// The menu's state: the size typed for a table bigger than the grid.
pub struct TableMenu {
    size: (usize, usize),
}

impl Default for TableMenu {
    fn default() -> Self {
        TableMenu { size: (3, 3) }
    }
}

pub enum Done {
    /// A table was made.
    Made,
    /// The table the caret is in was changed.
    Changed,
}

impl TableMenu {
    /// The menu's contents (inside its popup).
    pub fn menu(&mut self, ui: &mut egui::Ui, ed: &mut Editor) -> Option<Done> {
        let mut done = None;
            const CELL: f32 = 22.0;
            let (rows, cols) = (8usize, 10usize);
            let width = cols as f32 * CELL;
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 6.0;
            section_title(ui, "표 만들기");
            // Hover a size on the grid, click to make it.
            let (rect, gr) = ui.allocate_exact_size(egui::vec2(width, rows as f32 * CELL), Sense::click());
            let hover = gr.hover_pos().map(|p| ((((p.y - rect.top()) / CELL) as usize + 1).min(rows), (((p.x - rect.left()) / CELL) as usize + 1).min(cols)));
            let p = ui.painter();
            for r in 0..rows {
                for c in 0..cols {
                    let cr = Rect::from_min_size(rect.min + egui::vec2(c as f32 * CELL, r as f32 * CELL), egui::vec2(CELL, CELL)).shrink(2.0);
                    let on = hover.is_some_and(|(hr, hc)| r < hr && c < hc);
                    p.rect_filled(cr, 3.0, if on { theme::ACCENT_DIM } else { Color32::from_rgb(42, 46, 53) });
                    p.rect_stroke(cr, 3.0, Stroke::new(1.0, if on { theme::ACCENT } else { Color32::from_rgb(56, 61, 70) }), egui::StrokeKind::Inside);
                }
            }
            let label = match hover {
                Some((hr, hc)) => format!("{hr} 줄 × {hc} 칸"),
                None => "칸 위에 마우스를 올려 크기 고르기".into(),
            };
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(label).size(13.0).color(if hover.is_some() { Color32::WHITE } else { theme::TEXT_DIM }));
            });
            if gr.clicked()
                && let Some((hr, hc)) = hover
            {
                ed.insert_table(hr, hc);
                done = Some(Done::Made);
                ui.close();
            }
            // Bigger than the grid: type the size.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_sized([58.0, 26.0], egui::DragValue::new(&mut self.size.0).range(1..=200).suffix(" 줄"));
                ui.label(egui::RichText::new("×").color(theme::TEXT_DIM));
                ui.add_sized([58.0, 26.0], egui::DragValue::new(&mut self.size.1).range(1..=60).suffix(" 칸"));
                let w = ui.available_width();
                if ui.add_sized([w, 26.0], egui::Button::new(egui::RichText::new("만들기").color(Color32::WHITE)).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT))).clicked() {
                    ed.insert_table(self.size.0, self.size.1);
                    done = Some(Done::Made);
                    ui.close();
                }
            });
            ui.separator();
            section_title(ui, "표 고치기");
            let inside = ed.in_table();
        let mut changed = false;
            let mut act = |ui: &mut egui::Ui, label: &str, danger: bool, f: fn(&mut Editor)| {
                let (r, resp) = ui.allocate_exact_size(egui::vec2((width - 4.0) / 2.0, 26.0), if inside { Sense::click() } else { Sense::hover() });
                let p = ui.painter();
                if inside && resp.hovered() {
                    p.rect_filled(r, 4.0, if danger { Color32::from_rgb(92, 40, 44) } else { theme::HOVER });
                }
                let col = if !inside {
                    Color32::from_rgb(92, 98, 108)
                } else if danger {
                    Color32::from_rgb(240, 130, 130)
                } else {
                    theme::TEXT
                };
                p.text(egui::pos2(r.left() + 8.0, r.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.5), col);
                if inside && resp.clicked() {
                    f(ed);
                    changed = true;
                    ui.close();
                }
            };
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
            for (l, r) in [
                (("위에 줄 넣기", false, (|e| e.add_row(false)) as fn(&mut Editor)), ("왼쪽에 칸 넣기", false, (|e| e.add_col(false)) as fn(&mut Editor))),
                (("아래에 줄 넣기", false, |e| e.add_row(true)), ("오른쪽에 칸 넣기", false, |e| e.add_col(true))),
                (("줄 지우기", true, |e| e.delete_row()), ("칸 지우기", true, |e| e.delete_col())),
            ] {
                ui.horizontal(|ui| {
                    act(ui, l.0, l.1, l.2);
                    act(ui, r.0, r.1, r.2);
                });
            }
            ui.horizontal(|ui| {
                act(ui, "칸 합치기", false, |e| {
                    e.merge_cells();
                });
                act(ui, "칸 나누기", false, |e| {
                    e.split_cell();
                });
            });
            ui.horizontal(|ui| act(ui, "표 지우기", true, |e| e.delete_table()));
            if !inside {
                ui.add_space(2.0);
                ui.label(egui::RichText::new("표 안을 누른 뒤 열면 고칠 수 있습니다").size(11.0).color(theme::TEXT_DIM));
            }
        if changed {
            done = Some(Done::Changed);
        }
        done
    }
}
