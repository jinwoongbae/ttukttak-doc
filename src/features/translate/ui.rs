//! The 번역 window: connecting a service the first time, the language
//! question, the work going on, and the result to put in.

use std::time::Instant;

use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke};

use crate::entities::editor::Editor;
use crate::shared::ui::theme;

use super::{api, model};

/// What the window did, for the app to follow up.
pub enum Outcome {
    /// The document was changed.
    Edited,
    /// A translated copy, to open in a new tab (with a word for the status bar).
    NewDoc(crate::entities::document::model::Document, String),
    /// Closed with nothing changed.
    Closed,
}

/// The 번역 feature's state: the window while open, each service's settings
/// (keys kept encrypted on disk), the service in use and the last language.
pub struct Translate {
    pub win: Option<Window>,
    pub setups: Vec<api::Setup>,
    pub service: api::Service,
    pub lang: usize,
}

/// The translation services' settings, from storage: keys come back decrypted.
fn load_setups(saved: Option<&str>) -> Vec<api::Setup> {
    let v: serde_json::Value = saved.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    api::SERVICES
        .iter()
        .map(|&service| {
            let o = &v[service.id()];
            let text = |k: &str| o[k].as_str().unwrap_or_default().to_string();
            api::Setup { service, key: api::unseal(&text("key")), model: text("model"), url: text("url") }
        })
        .collect()
}

/// …and back, keys encrypted.
fn save_setups(setups: &[api::Setup]) -> String {
    let mut o = serde_json::Map::new();
    for st in setups {
        let key = if st.key.is_empty() { String::new() } else { api::seal(&st.key) };
        o.insert(st.service.id().into(), serde_json::json!({ "key": key, "model": st.model, "url": st.url }));
    }
    serde_json::Value::Object(o).to_string()
}

#[derive(Default)]
pub struct Window {
    /// When the clipboard was last looked at for a copied key, and what it held.
    pub clip_seen: Option<(Instant, String)>,
    /// "복사한 키를 넣었습니다" and the like.
    pub notice: String,
    pub whole: bool,
    pub has_sel: bool,
    pub note: String,
    pub editing_key: bool,
    /// The service/key/model page instead of the language question.
    pub settings: bool,
    /// The settings as they were on coming to that page, for 취소.
    pub before: Option<(api::Service, Vec<api::Setup>)>,
    pub key_input: String,
    pub error: String,
    pub job: Option<(api::Job, Vec<model::Segment>)>,
    pub result: Option<Vec<(model::Segment, String)>>,
}

impl Translate {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Translate {
        let get = |k: &str| storage.and_then(|st| st.get_string(k));
        Translate {
            win: None,
            setups: load_setups(get("translate_setups").as_deref()),
            service: api::Service::from_id(&get("translate_service").unwrap_or_default()),
            lang: get("translate_lang").and_then(|v| v.parse().ok()).filter(|v: &usize| *v < api::LANGUAGES.len()).unwrap_or(1),
        }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string("translate_setups", save_setups(&self.setups));
        storage.set_string("translate_service", self.service.id().to_string());
        storage.set_string("translate_lang", self.lang.to_string());
    }

    pub fn is_open(&self) -> bool {
        self.win.is_some()
    }

    /// Opens the window; with no key yet it starts at connecting a service.
    pub fn open(&mut self, ed: &mut Editor) {
        let has_sel = ed.selection().is_some();
        let editing_key = self.setup().key.is_empty() && self.service.needs_key();
        self.win = Some(Window { whole: !has_sel, has_sel, editing_key, ..Default::default() });
    }

    /// The first time, no key yet: pick a service from cards, one big button
    /// to the page that gives the key, and the key comes in when copied.
    fn key_onboarding(&mut self, ui: &mut egui::Ui, t: &mut Window, close: &mut bool) {
        use api::Service;
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            *close = true;
        }
        ui.add_space(2.0);
        ui.label(egui::RichText::new("번역 서비스를 한 번만 연결하세요").size(18.0).strong().color(theme::TEXT));
        ui.add_space(2.0);
        ui.label(egui::RichText::new("1분이면 끝나요. 다음부터는 바로 번역됩니다.").color(theme::TEXT_DIM));
        ui.add_space(16.0);
        let step = |ui: &mut egui::Ui, n: &str, title: &str| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 10.0, theme::ACCENT_DIM);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n, egui::FontId::proportional(12.0), Color32::WHITE);
                ui.label(egui::RichText::new(title).size(14.0).strong().color(theme::TEXT));
            });
            ui.add_space(6.0);
        };
        // 1. Which service: four cards, two to a row.
        step(ui, "1", "쓸 서비스 고르기");
        let w = (ui.available_width() - 8.0) / 2.0;
        for row in [[Service::Gemini, Service::DeepL], [Service::Claude, Service::OpenAI]] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for sv in row {
                    let (name, tag, blurb, _, _) = sv.card();
                    let on = self.service == sv;
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 58.0), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let p = ui.painter();
                    let fill = if on { Color32::from_rgb(30, 58, 48) } else if resp.hovered() { theme::HOVER } else { Color32::from_rgb(40, 44, 51) };
                    p.rect(r, 8.0, fill, Stroke::new(1.5, if on { theme::ACCENT } else { theme::BORDER }), egui::StrokeKind::Inside);
                    p.text(r.left_top() + egui::vec2(14.0, 11.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(15.0), theme::TEXT);
                    p.text(r.left_top() + egui::vec2(14.0, 34.0), egui::Align2::LEFT_TOP, blurb, egui::FontId::proportional(12.0), theme::TEXT_DIM);
                    // The tag, a pill at the top right.
                    let g = p.layout_no_wrap(tag.into(), egui::FontId::proportional(11.0), if tag.contains("무료") { Color32::WHITE } else { theme::TEXT });
                    let pill = Rect::from_min_size(egui::pos2(r.right() - 12.0 - g.size().x - 14.0, r.top() + 10.0), g.size() + egui::vec2(14.0, 6.0));
                    p.rect_filled(pill, 9.0, if tag.contains("무료") { theme::ACCENT_DIM } else { Color32::from_rgb(60, 65, 74) });
                    p.galley(pill.min + egui::vec2(7.0, 3.0), g, Color32::WHITE);
                    if on {
                        let c = egui::pos2(r.right() - 16.0, r.bottom() - 16.0);
                        p.circle_filled(c, 7.0, theme::ACCENT);
                        p.line_segment([c + egui::vec2(-3.0, 0.0), c + egui::vec2(-1.0, 2.5)], Stroke::new(1.6, Color32::WHITE));
                        p.line_segment([c + egui::vec2(-1.0, 2.5), c + egui::vec2(3.5, -2.5)], Stroke::new(1.6, Color32::WHITE));
                    }
                    if resp.clicked() && !on {
                        self.service = sv;
                        t.editing_key = true;
                        t.key_input.clear();
                        t.error.clear();
                    }
                }
            });
            ui.add_space(8.0);
        }
        ui.add_space(10.0);
        // 2. The key: one button to the service's own how-to page; then
        // copy the key (it comes in by itself) or paste it.
        let sv = self.service;
        step(ui, "2", "API 키 받아서 넣기");
        if let Some(page) = sv.guide_page() {
            // Drawn here so the words sit in the middle and nothing moves on hover.
            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), Sense::click());
            let resp = resp.on_hover_text(page).on_hover_cursor(egui::CursorIcon::PointingHand);
            let fill = if resp.is_pointer_button_down_on() { theme::ACCENT_DIM.gamma_multiply(0.8) } else if resp.hovered() { Color32::from_rgb(32, 112, 82) } else { theme::ACCENT_DIM };
            ui.painter().rect(r, 6.0, fill, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
            // The words, then a drawn "opens in the browser" mark, centred together.
            let g = ui.painter().layout_no_wrap(format!("{} API 키 발급 방법 보기", sv.card().0), egui::FontId::proportional(15.0), Color32::WHITE);
            let (icon, gap) = (12.0, 8.0);
            let x0 = r.center().x - (g.size().x + gap + icon) / 2.0;
            let ty = r.center().y - g.size().y / 2.0;
            let gw = g.size().x;
            ui.painter().galley(egui::pos2(x0, ty), g, Color32::WHITE);
            let b = Rect::from_min_size(egui::pos2(x0 + gw + gap, r.center().y - icon / 2.0), egui::vec2(icon, icon));
            let k = Stroke::new(1.5, Color32::WHITE);
            let p = ui.painter();
            // A box open at the top right, and an arrow leaving through it.
            p.line_segment([egui::pos2(b.left() + 5.0, b.top()), egui::pos2(b.left(), b.top())], k);
            p.line_segment([egui::pos2(b.left(), b.top()), egui::pos2(b.left(), b.bottom())], k);
            p.line_segment([egui::pos2(b.left(), b.bottom()), egui::pos2(b.right(), b.bottom())], k);
            p.line_segment([egui::pos2(b.right(), b.bottom()), egui::pos2(b.right(), b.bottom() - 5.0)], k);
            p.line_segment([egui::pos2(b.center().x - 0.5, b.center().y + 0.5), egui::pos2(b.right() + 1.5, b.top() - 1.5)], k);
            p.line_segment([egui::pos2(b.right() - 4.0, b.top() - 1.5), egui::pos2(b.right() + 1.5, b.top() - 1.5)], k);
            p.line_segment([egui::pos2(b.right() + 1.5, b.top() - 1.5), egui::pos2(b.right() + 1.5, b.top() + 4.0)], k);
            if resp.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(page));
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let edit = ui.add(egui::TextEdit::singleline(&mut t.key_input).password(true).desired_width(ui.available_width() - 70.0).hint_text("받은 키를 붙여 넣기 (복사만 해도 자동으로 들어가요)"));
            let go = ui.add_enabled(!t.key_input.trim().is_empty(), egui::Button::new("연결").min_size(egui::vec2(62.0, 24.0))).clicked() || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            if go && !t.key_input.trim().is_empty() {
                self.setup().key = t.key_input.trim().to_string();
                t.key_input.clear();
                t.editing_key = false;
                t.notice = format!("{} 연결됐어요! 이제 번역할 수 있어요", sv.card().0);
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Label::new(egui::RichText::new("내 서버 쓰기 (Ollama 등)").size(11.5).color(theme::TEXT_DIM)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.service = Service::Custom;
                    t.settings = true;
                }
            });
        });
    }

    pub fn setup(&mut self) -> &mut api::Setup {
        let i = api::SERVICES.iter().position(|s| *s == self.service).unwrap_or(0);
        &mut self.setups[i]
    }

    /// The 번역 window: key, language, what to translate; then progress;
    /// then the originals beside the translations, to put in one way or another.
    pub fn show(&mut self, ctx: &egui::Context, ed: &mut Editor) -> Option<Outcome> {
        let mut outcome = None;
        let Some(mut t) = self.win.take() else { return None };
        // A key copied on the service's page comes in by itself.
        if t.editing_key && t.job.is_none() && t.result.is_none() {
            let due = t.clip_seen.as_ref().is_none_or(|(at, _)| at.elapsed() > std::time::Duration::from_millis(600));
            if due {
                let text = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()).unwrap_or_default();
                let fresh = t.clip_seen.as_ref().is_none_or(|(_, old)| *old != text);
                if fresh && let Some((sv, key)) = api::guess_key(&text) {
                    self.service = sv;
                    self.setup().key = key;
                    t.editing_key = false;
                    t.key_input.clear();
                    t.error.clear();
                    t.notice = format!("{} 연결됐어요! 이제 번역할 수 있어요", sv.card().0);
                }
                t.clip_seen = Some((Instant::now(), text));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(600));
        }
        // A finished job.
        if let Some((job, segs)) = &t.job
            && let Some(r) = job.poll()
        {
            match r {
                Ok(v) => t.result = Some(segs.iter().cloned().zip(v).collect()),
                Err(e) => t.error = e,
            }
            t.job = None;
        }
        let mut close = false;
        let mut apply: Option<u8> = None;
        let mut go = false;
        egui::Modal::new(egui::Id::new("translate")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(if t.result.is_some() { 720.0 } else { 460.0 });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("번역").heading().color(theme::TEXT));
                ui.label(egui::RichText::new(self.service.name()).color(theme::TEXT_DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // X closes at once, from any page.
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
                    let resp = resp.on_hover_text("닫기").on_hover_cursor(egui::CursorIcon::PointingHand);
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(r, 4.0, theme::HOVER);
                    }
                    let (c, k) = (r.center(), Stroke::new(1.5, if resp.hovered() { theme::TEXT } else { theme::TEXT_DIM }));
                    p.line_segment([c + egui::vec2(-5.0, -5.0), c + egui::vec2(5.0, 5.0)], k);
                    p.line_segment([c + egui::vec2(-5.0, 5.0), c + egui::vec2(5.0, -5.0)], k);
                    if resp.clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(8.0);
            if let Some((job, _)) = &t.job {
                // Working.
                let n = job.done.load(std::sync::atomic::Ordering::Relaxed);
                ui.horizontal(|ui| {
                    ui.spinner();
                    let part = if job.total > 1 { format!(" ({n}/{} 묶음)", job.total) } else { String::new() };
                    ui.label(egui::RichText::new(format!("번역하는 중…{part}")).color(theme::TEXT));
                });
                ui.add(egui::ProgressBar::new(n as f32 / job.total.max(1) as f32));
                ui.add_space(10.0);
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("그만두기").min_size(egui::vec2(80.0, 30.0))).clicked() {
                        job.cancel();
                        close = true;
                    }
                });
                return;
            }
            if let Some(res) = &t.result {
                // The originals beside the translations.
                ui.label(egui::RichText::new(format!("{}문단을 번역했습니다. 어떻게 넣을까요?", res.len())).color(theme::TEXT));
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    egui::Grid::new("tr-pairs").num_columns(2).striped(true).spacing(egui::vec2(16.0, 8.0)).min_col_width(330.0).max_col_width(330.0).show(ui, |ui| {
                        ui.label(egui::RichText::new("원문").strong().color(theme::TEXT_DIM));
                        ui.label(egui::RichText::new(format!("번역 ({})", api::LANGUAGES[self.lang].0)).strong().color(theme::TEXT_DIM));
                        ui.end_row();
                        for (seg, tr) in res {
                            ui.add(egui::Label::new(egui::RichText::new(&seg.text).color(theme::TEXT_DIM)).wrap());
                            ui.add(egui::Label::new(egui::RichText::new(tr).color(theme::TEXT)).wrap());
                            ui.end_row();
                        }
                    });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(egui::RichText::new("바꾸기").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(88.0, 30.0))).on_hover_text("원문 자리에 번역을 넣습니다 (되돌리기로 돌아갈 수 있습니다)").clicked() {
                        apply = Some(0);
                    }
                    if ui.add(egui::Button::new("아래에 넣기").min_size(egui::vec2(88.0, 30.0))).on_hover_text("문단마다 바로 아래에 번역 문단을 넣습니다").clicked() {
                        apply = Some(1);
                    }
                    if ui.add(egui::Button::new("새 문서로").min_size(egui::vec2(88.0, 30.0))).on_hover_text("이 문서는 그대로 두고, 번역한 문서를 새 탭으로 엽니다").clicked() {
                        apply = Some(2);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("닫기").min_size(egui::vec2(72.0, 30.0))).clicked() {
                            close = true;
                        }
                    });
                });
                return;
            }
            let sv = self.service;
            let ready = !sv.needs_key() || !self.setup().key.is_empty();
            if !ready && !t.settings {
                self.key_onboarding(ui, &mut t, &mut close);
                return;
            }
            if t.editing_key || t.settings || !ready {
                // Settings: the service, its key (with how to get one), the model.
                // Come from the language question (a key is there), 취소 and Esc go back to it.
                let can_back = ready;
                // Rows of label and setting, the labels in one column.
                let label = |ui: &mut egui::Ui, s: &str| {
                    ui.add_sized(egui::vec2(64.0, 24.0), egui::Label::new(egui::RichText::new(s).color(theme::TEXT_DIM)));
                };
                ui.label(egui::RichText::new("번역 설정").size(15.0).strong().color(theme::TEXT));
                ui.add_space(8.0);
                egui::Grid::new("tr-set-1").num_columns(2).spacing(egui::vec2(10.0, 8.0)).show(ui, |ui| {
                    label(ui, "서비스");
                    let before = self.service;
                    egui::ComboBox::from_id_salt("tr-service").width(300.0).selected_text(format!("{}  ·  {}", self.service.name(), self.service.price())).show_ui(ui, |ui| {
                        for sv in api::SERVICES {
                            ui.selectable_value(&mut self.service, sv, format!("{}  ·  {}", sv.name(), sv.price()));
                        }
                    });
                    if self.service != before {
                        t.editing_key = self.setup().key.is_empty() && self.service.needs_key();
                        t.key_input.clear();
                        t.error.clear();
                    }
                    ui.end_row();
                    if self.service == api::Service::Custom {
                        label(ui, "서버 주소");
                        ui.add(egui::TextEdit::singleline(&mut self.setup().url).desired_width(300.0).hint_text("http://localhost:11434/v1"));
                        ui.end_row();
                    }
                });
                let sv = self.service;
                if sv == api::Service::Custom {
                    ui.label(egui::RichText::new("OpenAI 방식(chat/completions)을 따르는 서버: Ollama, LM Studio, vLLM 등. 내 PC에서 돌리면 문서가 밖으로 나가지 않습니다.").size(11.5).color(theme::TEXT_DIM));
                }
                if t.editing_key && !sv.steps().is_empty() {
                    ui.add_space(8.0);
                    egui::Frame::new().fill(theme::PANEL_DARK).corner_radius(8).inner_margin(10).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(egui::RichText::new(format!("{} 키 받기 (1~2분)", sv.name())).strong().color(theme::TEXT));
                        ui.add_space(4.0);
                        for (n, step) in sv.steps().iter().enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.label(egui::RichText::new(format!("{}.", n + 1)).strong().color(theme::ACCENT));
                                ui.add(egui::Label::new(egui::RichText::new(*step).color(theme::TEXT)).wrap());
                            });
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if let Some(page) = sv.key_page()
                                && ui.add(egui::Button::new(egui::RichText::new("키 받는 페이지 열기").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT))).clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(page));
                            }
                            ui.spinner();
                            ui.label(egui::RichText::new("키를 복사하기를 기다리는 중…").size(12.0).color(theme::TEXT_DIM));
                        });
                    });
                }
                ui.add_space(8.0);
                egui::Grid::new("tr-set-2").num_columns(2).spacing(egui::vec2(10.0, 8.0)).show(ui, |ui| {
                    label(ui, "API 키");
                    if t.editing_key {
                        ui.horizontal(|ui| {
                            let hint = if sv.needs_key() { "또는 여기에 붙여 넣기" } else { "있으면 붙여 넣기" };
                            ui.add(egui::TextEdit::singleline(&mut t.key_input).password(true).desired_width(236.0).hint_text(hint));
                            if ui.add_enabled(!t.key_input.trim().is_empty(), egui::Button::new("저장").min_size(egui::vec2(56.0, 24.0))).clicked() {
                                self.setup().key = t.key_input.trim().to_string();
                                t.key_input.clear();
                                t.editing_key = false;
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            let has = !self.setup().key.is_empty();
                            ui.label(egui::RichText::new(if has { "저장됨" } else { "없음" }).color(theme::TEXT));
                            if ui.small_button(if has { "바꾸기" } else { "넣기" }).clicked() {
                                t.editing_key = true;
                            }
                            if has && ui.small_button("지우기").clicked() {
                                self.setup().key.clear();
                                t.editing_key = sv.needs_key();
                            }
                        });
                    }
                    ui.end_row();
                    let models = sv.models();
                    if !models.is_empty() {
                        // Plain words to choose by; the model's name only small beside.
                        let st = self.setup();
                        let cur = st.model.trim().to_string();
                        let known = cur.is_empty() || models.iter().any(|(_, id)| *id == cur);
                        let shown = if !known {
                            "직접 입력".to_string()
                        } else {
                            models.iter().find(|(_, id)| *id == cur).copied().unwrap_or(models[0]).0.to_string()
                        };
                        label(ui, "품질");
                        egui::ComboBox::from_id_salt(("tr-model", sv.id())).width(300.0).selected_text(shown).show_ui(ui, |ui| {
                            for (n, (name, id)) in models.iter().enumerate() {
                                let on = if cur.is_empty() { n == 0 } else { *id == cur };
                                if ui.add(egui::Button::selectable(on, *name).right_text(egui::RichText::new(*id).size(11.0).color(theme::TEXT_DIM))).clicked() {
                                    st.model = if n == 0 { String::new() } else { id.to_string() };
                                    ui.close();
                                }
                            }
                        });
                        ui.end_row();
                        if !known {
                            label(ui, "모델 이름");
                            ui.add(egui::TextEdit::singleline(&mut st.model).desired_width(300.0));
                            ui.end_row();
                        }
                    } else if sv == api::Service::Custom {
                        label(ui, "모델 이름");
                        ui.add(egui::TextEdit::singleline(&mut self.setup().model).desired_width(300.0).hint_text("예: qwen3 (Ollama라면 'ollama list'에 나오는 이름)"));
                        ui.end_row();
                    }
                });
                ui.add_space(14.0);
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let esc = ui.input(|i| i.key_pressed(Key::Escape));
                    let cancel = ui.add(egui::Button::new("취소").min_size(egui::vec2(72.0, 30.0))).on_hover_text(if can_back { "바꾼 것 없이 번역 화면으로" } else { "닫기" }).clicked();
                    if cancel || esc {
                        if can_back {
                            if let Some((sv, setups)) = t.before.take() {
                                self.service = sv;
                                self.setups = setups;
                            }
                            t.editing_key = false;
                            t.settings = false;
                        } else {
                            close = true;
                        }
                    }
                    let ready = !self.service.needs_key() || !self.setup().key.is_empty();
                    if ui.add_enabled(ready, egui::Button::new(egui::RichText::new(if can_back { "완료" } else { "다음" }).color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(88.0, 30.0))).clicked() {
                        t.before = None;
                        t.editing_key = false;
                        t.settings = false;
                    }
                });
                return;
            }
            // The question: which language.
            if !t.notice.is_empty() {
                ui.label(egui::RichText::new(format!("✓ {}", t.notice)).color(theme::ACCENT));
                ui.add_space(4.0);
            }
            ui.label(egui::RichText::new("어느 언어로 번역할까요?").size(15.0).strong().color(theme::TEXT));
            ui.add_space(6.0);
            egui::ComboBox::from_id_salt("tr-lang").width(ui.available_width()).height(400.0).selected_text(egui::RichText::new(api::LANGUAGES[self.lang].0).size(14.0)).show_ui(ui, |ui| {
                for (i, (name, en, _)) in api::LANGUAGES.iter().enumerate() {
                    ui.selectable_value(&mut self.lang, i, format!("{name}  ({en})"));
                }
            });
            ui.add_space(8.0);
            if t.has_sel {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut t.whole, false, "고른 부분만");
                    ui.radio_value(&mut t.whole, true, "문서 전체");
                });
            } else {
                ui.label(egui::RichText::new("문서 전체를 번역합니다 (일부만 하려면 먼저 그 부분을 고르세요)").size(12.0).color(theme::TEXT_DIM));
            }
            if sv.takes_requests() {
                ui.add_space(4.0);
                ui.add(egui::TextEdit::multiline(&mut t.note).desired_rows(1).desired_width(f32::INFINITY).hint_text("요청 (없어도 됩니다): 예) 존댓말로, '뚝딱'은 'Ttukttak'으로"));
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new(sv.privacy()).size(11.5).color(theme::WARN));
            if !t.error.is_empty() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&t.error).color(theme::WARN).strong());
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Label::new(egui::RichText::new(format!("⚙ {} · 설정", sv.name())).size(12.0).color(theme::TEXT_DIM)).sense(Sense::click())).on_hover_text("번역 서비스, API 키, 모델 바꾸기").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    t.settings = true;
                    t.before = Some((self.service, self.setups.clone()));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("취소").min_size(egui::vec2(72.0, 30.0))).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        close = true;
                    }
                    if ui.add(egui::Button::new(egui::RichText::new("번역").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(88.0, 30.0))).clicked() || ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift) && !ui.ctx().memory(|m| m.focused().is_some()) {
                        go = true;
                    }
                });
            });
        });
        if go {
            let segs = model::segments(ed, t.whole);
            if segs.is_empty() {
                t.error = "번역할 글이 없습니다".into();
            } else {
                t.error.clear();
                let items = segs.iter().map(|s| s.text.clone()).collect();
                let note = if self.service.takes_requests() { t.note.clone() } else { String::new() };
                let job = api::start(self.setup().clone(), self.lang, note, ed.doc.plain_text(), items, ctx.clone());
                t.job = Some((job, segs));
            }
        }
        match apply {
            Some(2) => {
                let res = t.result.take().unwrap_or_default();
                let mut copy = Editor::new(ed.doc.clone());
                model::apply(&mut copy, &res, false);
                let mut doc = copy.doc;
                doc.path = None;
                let lang = api::LANGUAGES[self.lang].0;
                outcome = Some(Outcome::NewDoc(doc, format!("번역본({lang})입니다. 저장해 두세요")));
                close = true;
            }
            Some(below) => {
                let res = t.result.take().unwrap_or_default();
                model::apply(ed, &res, below == 1);
                outcome = Some(Outcome::Edited);
                close = true;
            }
            None => {}
        }
        if close {
            // Closed from settings not yet 완료: they stay as they were.
            if let Some((sv, setups)) = t.before.take() {
                self.service = sv;
                self.setups = setups;
            }
            if let Some((job, _)) = &t.job {
                job.cancel();
            }
            outcome.get_or_insert(Outcome::Closed);
        } else {
            self.win = Some(t);
        }
        outcome
    }
}
