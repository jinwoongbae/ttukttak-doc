//! 한자 변환 on screen: the list by the caret, and reading the 한자 key.

use eframe::egui::{self, Color32, Key, Pos2, Rect, Sense, Stroke, Vec2};

use crate::entities::editor::{Editor, Pos};
use crate::shared::ui::theme;

use super::lib as dict;
use super::model::{self, HanjaJob};

/// The list while it is open, and its highlighted line.
#[derive(Default)]
pub struct Picker {
    pub job: Option<HanjaJob>,
    pub sel: usize,
}

/// What a frame of the list did.
#[derive(Default)]
pub struct Done {
    pub edited: bool,
    pub closed: bool,
}

impl Picker {
    pub fn is_open(&self) -> bool {
        self.job.is_some()
    }

    /// Opens the list for what is selected or before the caret; false when
    /// there is nothing to change there.
    pub fn open(&mut self, ed: &mut Editor) -> bool {
        match model::target(ed) {
            Some(job) => {
                self.start(ed, job);
                true
            }
            None => false,
        }
    }

    /// Shows the list for the letter at `at`, which is selected meanwhile so
    /// it is plain which one is being changed.
    pub fn start(&mut self, ed: &mut Editor, job: HanjaJob) {
        ed.set_caret(job.at.clone(), false);
        ed.set_caret(Pos { path: job.at.path.clone(), off: job.at.off + job.len }, true);
        self.job = Some(job);
        self.sel = 0;
    }

    /// The 한자 list by the caret, nine to a page: 1–9 or a click puts one
    /// in, ↑↓ and Enter too; ←→ turn pages; Space keeps the letter as it is.
    /// Shows the list; whether the document changed, and whether it closed.
    pub fn show(&mut self, ctx: &egui::Context, ed: &mut Editor, caret: Option<Rect>) -> Done {
        let mut done = Done::default();
        let Some(job) = self.job.clone() else { return done };
        let (at, list) = (&job.at, &job.list);
        let Some(from) = ed.doc.para(&at.path).map(|p| p.plain_text().chars().skip(at.off).take(job.len).collect::<String>()).filter(|w| !w.is_empty()) else {
            self.job = None;
            return done;
        };
        // Skipping a word goes letter by letter instead; skipping a letter, on to the next.
        let more = !job.english && (job.word || model::next(ed, &at.path, at.off + 1, job.end).is_some());
        let to_hangul = from.chars().any(|c| dict::reading(c).is_some());
        let pages = list.len().div_ceil(PER);
        let mut sel = self.sel.min(list.len() - 1);
        let mut asks = read_keys(ctx, list, &mut sel);
        let page = sel / PER;

        // Below the letter being changed, kept inside the window.
        let below = caret.map(|r| r.left_bottom() + Vec2::new(-12.0, 6.0)).unwrap_or(Pos2::new(200.0, 200.0));
        let screen = ctx.content_rect();
        // English: the Korean word, with its 한자 beside it when it has one.
        let gloss_of = |c: &str| if job.english { dict::word_candidates(c).first().map(|h| h.to_string()).unwrap_or_default() } else { dict::gloss(c) };
        let wide = job.word || list.iter().any(|c| !dict::gloss(c).is_empty() && dict::gloss(c).chars().count() > 8);
        let size = Vec2::new(if wide { 300.0 } else { 216.0 }, 64.0 + PER as f32 * 34.0);
        let pos = Pos2::new(below.x.min(screen.right() - size.x - 8.0).max(8.0), if below.y + size.y > screen.bottom() - 8.0 { below.y - size.y - 30.0 } else { below.y });
        let area = egui::Area::new(egui::Id::new("hanja")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(10).inner_margin(egui::Margin::same(8)).shadow(egui::epaint::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(90) }).show(ui, |ui| {
                ui.set_width(size.x - 16.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&from).size(18.0).strong().color(theme::TEXT));
                    ui.label(egui::RichText::new(if job.english { "한국어로" } else if to_hangul { "한글로" } else { "한자로" }).color(theme::TEXT_DIM));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(egui::RichText::new("✕").color(theme::TEXT_DIM)).frame(false)).on_hover_text("닫기 (Esc)").clicked() {
                            asks.close = true;
                        }
                    });
                });
                ui.separator();
                for (n, idx) in (page * PER..((page + 1) * PER).min(list.len())).enumerate() {
                    row(ui, n, &list[idx], gloss_of(&list[idx]), idx, &mut sel, &mut asks);
                }
                ui.separator();
                footer(ui, page, pages, skip_label(&job, more), &mut sel, &mut asks.skip);
            });
        });
        self.sel = sel;
        if area.response.clicked_elsewhere() {
            asks.close = true;
        }
        self.finish(ed, &job, asks, &mut done);
        done
    }

    /// Puts the pick in (or skips), then on to the next letter or closed.
    fn finish(&mut self, ed: &mut Editor, job: &HanjaJob, mut asks: Asks, done: &mut Done) {
        let (at, end) = (&job.at, job.end);
        if job.english && (asks.chosen.is_some() || asks.skip) {
            // The Korean goes in; if it has 한자, those are offered next.
            asks.close = true;
            if let Some(c) = &asks.chosen {
                ed.replace_text(at, job.len, c);
                done.edited = true;
                let n = c.chars().count();
                let list: Vec<String> = dict::word_candidates(c).into_iter().map(String::from).collect();
                if !list.is_empty() {
                    self.start(ed, model::HanjaJob { at: at.clone(), len: n, list, end: at.off + n, word: true, english: false });
                    asks.close = false;
                }
            }
            if asks.close {
                self.job = None;
                done.closed = true;
            }
            return;
        }
        if asks.chosen.is_some() || asks.skip {
            let mut next_from = at.off + if job.word && asks.chosen.is_none() { 0 } else { 1 };
            if let Some(c) = &asks.chosen {
                ed.replace_text(at, job.len, c);
                done.edited = true;
                next_from = at.off + c.chars().count();
            }
            // Selected letters go one after another.
            match model::next(ed, &at.path, next_from, end) {
                Some(next) => self.start(ed, next),
                None => {
                    ed.set_caret(Pos { path: at.path.clone(), off: end }, false);
                    asks.close = true;
                }
            }
        }
        if asks.close {
            if ed.selection().is_some() && self.job.is_some() {
                ed.set_caret(Pos { path: at.path.clone(), off: end }, false);
            }
            self.job = None;
            done.closed = true;
        }
    }
}

/// The list's page size.
const PER: usize = 9;

/// What the keys and clicks asked for this frame.
#[derive(Default)]
struct Asks {
    chosen: Option<String>,
    close: bool,
    skip: bool,
}

/// The keys: ↑↓ move, ←→ turn pages, Enter and 1–9 pick, Space skips, Esc closes.
fn read_keys(ctx: &egui::Context, list: &[String], sel: &mut usize) -> Asks {
    let mut asks = Asks::default();
    ctx.input(|i| {
        asks.close = i.key_pressed(Key::Escape);
        asks.skip = i.key_pressed(Key::Space);
        if i.key_pressed(Key::ArrowDown) {
            *sel = (*sel + 1).min(list.len() - 1);
        }
        if i.key_pressed(Key::ArrowUp) {
            *sel = sel.saturating_sub(1);
        }
        if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown) {
            *sel = ((*sel / PER + 1) * PER).min(list.len() - 1);
        }
        if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp) {
            *sel = (*sel / PER).saturating_sub(1) * PER;
        }
        if i.key_pressed(Key::Enter) {
            asks.chosen = Some(list[*sel].clone());
        }
        let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        for (n, k) in keys.iter().enumerate() {
            let idx = *sel / PER * PER + n;
            if i.key_pressed(*k) && idx < list.len() {
                asks.chosen = Some(list[idx].clone());
            }
        }
    });
    asks
}

/// One line: its number, the letter, and its meaning (cut with "…" when too long).
fn row(ui: &mut egui::Ui, n: usize, c: &str, gloss: String, idx: usize, sel: &mut usize, asks: &mut Asks) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    if resp.hovered() {
        *sel = idx;
    }
    if resp.clicked() {
        asks.chosen = Some(c.to_string());
    }
    let p = ui.painter();
    if idx == *sel {
        p.rect_filled(r, 6.0, theme::ACCENT_DIM);
    }
    let fg = if idx == *sel { Color32::WHITE } else { theme::TEXT };
    p.text(r.left_center() + Vec2::new(12.0, 0.0), egui::Align2::CENTER_CENTER, (n + 1).to_string(), egui::FontId::proportional(12.0), if idx == *sel { fg } else { theme::TEXT_DIM });
    let big = p.text(r.left_center() + Vec2::new(28.0, 0.0), egui::Align2::LEFT_CENTER, c, egui::FontId::proportional(22.0), fg);
    let room = r.right() - big.right() - 12.0;
    let font = egui::FontId::proportional(13.0);
    let galley = ui.fonts_mut(|f| f.layout(gloss.clone(), font, if idx == *sel { fg } else { theme::TEXT_DIM }, f32::INFINITY));
    let shown = if galley.size().x > room {
        // Too long: cut, with "…".
        let mut g = gloss.clone();
        while !g.is_empty() && ui.fonts_mut(|f| f.layout_no_wrap(format!("{g}…"), egui::FontId::proportional(13.0), Color32::WHITE).size().x) > room {
            g.pop();
        }
        ui.fonts_mut(|f| f.layout_no_wrap(format!("{g}…"), egui::FontId::proportional(13.0), if idx == *sel { fg } else { theme::TEXT_DIM }))
    } else {
        galley
    };
    ui.painter().galley(Pos2::new(big.right() + 10.0, r.center().y - shown.size().y / 2.0), shown, fg);
}

/// The Space button's words and tip.
fn skip_label(job: &HanjaJob, more: bool) -> (&'static str, &'static str) {
    if job.english {
        ("그대로", "그대로 두기 (Space)")
    } else if job.word {
        ("한 글자씩", "낱말 대신 한 글자씩 바꾸기 (Space)")
    } else if more {
        ("건너뛰기", "이 글자는 그대로 두고 다음 글자로 (Space)")
    } else {
        ("그대로", "그대로 두기 (Space)")
    }
}

/// Page turning, and the Space button.
fn footer(ui: &mut egui::Ui, page: usize, pages: usize, (label, tip): (&str, &str), sel: &mut usize, skip: &mut bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if pages > 1 {
            if ui.add_enabled(page > 0, egui::Button::new("◀").frame(false)).on_hover_text("앞쪽 (←)").clicked() {
                *sel = (page - 1) * PER;
            }
            ui.label(egui::RichText::new(format!("{}/{}", page + 1, pages)).size(12.0).color(theme::TEXT_DIM));
            if ui.add_enabled(page + 1 < pages, egui::Button::new("▶").frame(false)).on_hover_text("뒤쪽 (→)").clicked() {
                *sel = (page + 1) * PER;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(egui::RichText::new(label).size(12.0))).on_hover_text(tip).clicked() {
                *skip = true;
            }
        });
    });
}

/// Whether the 한자 key went down since the last look.
#[cfg(windows)]
pub fn hanja_key_pressed() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    const VK_HANJA: i32 = 0x19;
    // The low bit: pressed since the last call; the high bit: held down now.
    static WAS_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let st = unsafe { GetAsyncKeyState(VK_HANJA) };
    let down = st < 0;
    let was = WAS_DOWN.swap(down, std::sync::atomic::Ordering::Relaxed);
    (down && !was) || (!down && st & 1 != 0)
}
#[cfg(not(windows))]
pub fn hanja_key_pressed() -> bool {
    false
}
