//! The find bar: 찾기, 바꾸기.

use eframe::egui::{self, Key, Sense};

use crate::entities::editor::Editor;
use crate::shared::ui::icons::{self, Icon};
use crate::shared::ui::theme;

/// What is searched for and what it becomes; `focus` puts the keyboard in the bar.
#[derive(Default)]
pub struct FindBar {
    pub query: String,
    pub with: String,
    pub focus: bool,
}

/// What a frame of the bar did.
#[derive(Default)]
pub struct Done {
    /// A new status line (empty: clear it).
    pub status: Option<String>,
    pub scroll: bool,
    pub closed: bool,
}

impl FindBar {
    /// The bar; `esc_ok` says Esc is not meant for something else on screen.
    pub fn show(&mut self, ui: &mut egui::Ui, ed: &mut Editor, esc_ok: bool) -> Done {
        let mut done = Done::default();
        let (mut q, mut r) = (self.query.clone(), self.with.clone());
        let mut close = false;
        ui.horizontal(|ui| {
            let ir = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover()).0;
            icons::paint(ui.painter(), ir, Icon::Find, theme::TEXT_DIM, theme::ACCENT);
            let qe = ui.add(egui::TextEdit::singleline(&mut q).desired_width(200.0).hint_text("찾을 말"));
            if self.focus {
                qe.request_focus();
                self.focus = false;
            }
            let enter = qe.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("다음 찾기").clicked() || enter {
                if !ed.find_next(&q) {
                    done.status = Some(format!("'{q}'을(를) 찾지 못했습니다"));
                } else {
                    done.status = Some(String::new());
                    done.scroll = true;
                }
                if enter {
                    qe.request_focus();
                }
            }
            if ui.button("이전 찾기").clicked() {
                if !ed.find_prev(&q) {
                    done.status = Some(format!("'{q}'을(를) 찾지 못했습니다"));
                } else {
                    done.status = Some(String::new());
                    done.scroll = true;
                }
            }
            ui.separator();
            let re = ui.add(egui::TextEdit::singleline(&mut r).desired_width(200.0).hint_text("바꿀 말"));
            let enter_r = re.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("바꾸기").clicked() || enter_r {
                ed.replace_next(&q, &r);
                done.scroll = true;
                if enter_r {
                    re.request_focus();
                }
            }
            if ui.button("모두 바꾸기").clicked() {
                let n = ed.replace_all(&q, &r);
                done.status = Some(format!("{n}곳을 바꿨습니다"));
            }
            let esc = ui.input(|i| i.key_pressed(Key::Escape)) && esc_ok && !egui::Popup::is_any_open(ui.ctx());
            if ui.button("닫기").clicked() || esc {
                close = true;
            }
        });
        self.query = q;
        self.with = r;
        done.closed = close;
        done
    }
}
