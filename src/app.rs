//! The window: toolbar, pages, caret, and keyboard and mouse editing.

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Color32, Event, Key, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

use crate::entities::editor::{Editor, ListKind, Pos};
use crate::shared::lib::fonts::FontDb;
use crate::features::font_pick::ui::FontPicker;
use crate::shared::ui::icons::{self, Icon};
use crate::shared::ui::theme;
use crate::entities::document::layout::{Layout, Layouter};
use crate::entities::document::model::*;
use crate::entities::document::render::Renderer;

const GAP: f32 = 16.0;
/// Screen points per document point at 100 %.
const PT: f32 = 96.0 / 72.0;

enum Pending {
    /// Closing the window (asks for each tab with unsaved edits in turn).
    Close,
    /// Closing the tab with this id.
    CloseTab(u64),
}

/// A document in a tab that is not the active one. The active document's
/// state lives in `App`'s own fields and is swapped in and out.
struct DocTab {
    ed: Editor,
    layout: Layout,
    laid: (u64, String),
    textures: Vec<Option<PageTex>>,
    status: String,
    goal_x: Option<f32>,
    uid: u64,
}

struct PageTex {
    tex: TextureHandle,
    scale: f32,
    version: u64,
}

pub struct App {
    ed: Editor,
    fonts: FontDb,
    layout: Layout,
    laid: (u64, String),
    preedit: String,
    renderer: Renderer,
    textures: Vec<Option<PageTex>>,
    zoom: f32,
    status: String,
    picker: FontPicker,
    scroll_to_caret: bool,
    blink: Instant,
    goal_x: Option<f32>,
    /// The caret is shown at the end of its line rather than the start of
    /// the next, while it stays at this position (End on a wrapped line).
    eol: Option<Pos>,
    /// What was last copied, with its styles, for pasting within the program.
    clip: Option<crate::entities::editor::RichClip>,
    /// Height of the page view, for PageUp and PageDown.
    view_h: f32,
    /// Asking before overwriting a file with things the program drops.
    confirm_lossy: bool,
    /// 모양 복사: the style picked up, until it is put on the next selection.
    painter: Option<CharStyle>,
    /// Files opened or saved lately, newest first.
    recent_files: Vec<PathBuf>,
    /// The 머리말·꼬리말 window: header, footer, page number place.
    hf_dlg: Option<(String, String, PageNumPos)>,
    /// Letter count for the status bar, kept until the text or selection changes.
    count_cache: (u64, Option<(Pos, Pos)>, String),
    /// A picture being resized by its handle: where it is, its shape, whether a move happened yet.
    pic_drag: Option<(ParaPath, usize, f32, bool)>,
    /// This run's number, for its recovery copies, and when they were last written.
    session: u64,
    last_autosave: Instant,
    /// 한자 변환 list: the letter's place and what it can become.
    hanja_pick: Option<crate::features::hanja::model::HanjaJob>,
    /// The 번역 window, while open.
    tr: Option<TranslateUi>,
    /// Each translation service's key (kept encrypted on disk), model and
    /// address, and the one in use.
    setups: Vec<crate::features::translate::api::Setup>,
    service: crate::features::translate::api::Service,
    translate_lang: usize,
    /// The toolbar wraps onto more rows (else one row scrolls sideways),
    /// and whether the one row is wider than the window.
    toolbar_wrap: bool,
    toolbar_overflow: bool,
    /// The highlighted line in the 한자 list.
    hanja_sel: usize,
    /// Recovery copies left by a run that did not end cleanly, to offer back.
    recover: Vec<(PathBuf, Option<PathBuf>)>,
    dragging: bool,
    confirm_close: bool,
    /// What to do once the "save first?" question is answered.
    pending: Option<Pending>,
    /// The colours the 글자 색 / 형광펜 buttons put on, and colours used lately.
    pen_text: Option<Color>,
    pen_marker: Option<Color>,
    recent_colors: Vec<Color>,
    /// Colours the user keeps ("내 색"), saved between runs.
    my_colors: Vec<Color>,
    /// The 특수 문자 panel's page and the symbols put in lately.
    symbol_tab: usize,
    recent_symbols: Vec<String>,
    /// The 쪽 설정 window, while open.
    page_dlg: Option<PageDlg>,
    /// The "save as which kind?" window is open.
    choose_format: bool,
    /// What waits for that save to finish (closing a tab or the window).
    after_save: Option<Pending>,
    /// Give the document the keyboard on the next frame.
    want_focus: bool,
    /// Tell the input method to drop its composition (it was committed here).
    interrupt_ime: bool,
    /// Text this program committed for the input method; its own late commit of it is ignored.
    committed: Option<String>,
    allow_close: bool,
    /// Pages' top-left on screen in the last frame, for mouse hits.
    page_rects: Vec<Rect>,
    size_text: String,
    /// `--capture`: save a frame here, then quit.
    pub capture: Option<PathBuf>,
    /// `--type`: text typed in at the start (for checking).
    pub script: Option<String>,
    frames: u32,
    /// The find bar: shown, query, replacement.
    find: Option<(String, String)>,
    focus_find: bool,
    new_table: (usize, usize),
    /// The document had the keyboard; toolbar clicks give it back.
    doc_focus: bool,
    /// All tabs; the active one (`cur`) is `None` here, its state is in the fields above.
    tabs: Vec<Option<DocTab>>,
    cur: usize,
    /// The active document's tab id (keeps each tab's scroll position apart).
    uid: u64,
    next_uid: u64,
}

/// The translation services' settings, from storage: keys come back decrypted.
fn load_setups(saved: Option<&str>) -> Vec<crate::features::translate::api::Setup> {
    let v: serde_json::Value = saved.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    crate::features::translate::api::SERVICES
        .iter()
        .map(|&service| {
            let o = &v[service.id()];
            let text = |k: &str| o[k].as_str().unwrap_or_default().to_string();
            crate::features::translate::api::Setup { service, key: crate::features::translate::api::unseal(&text("key")), model: text("model"), url: text("url") }
        })
        .collect()
}

/// …and back, keys encrypted.
fn save_setups(setups: &[crate::features::translate::api::Setup]) -> String {
    let mut o = serde_json::Map::new();
    for st in setups {
        let key = if st.key.is_empty() { String::new() } else { crate::features::translate::api::seal(&st.key) };
        o.insert(st.service.id().into(), serde_json::json!({ "key": key, "model": st.model, "url": st.url }));
    }
    serde_json::Value::Object(o).to_string()
}

#[derive(Default)]
struct TranslateUi {
    /// When the clipboard was last looked at for a copied key, and what it held.
    clip_seen: Option<(Instant, String)>,
    /// "복사한 키를 넣었습니다" and the like.
    notice: String,
    whole: bool,
    has_sel: bool,
    note: String,
    editing_key: bool,
    /// The service/key/model page instead of the language question.
    settings: bool,
    /// The settings as they were on coming to that page, for 취소.
    before: Option<(crate::features::translate::api::Service, Vec<crate::features::translate::api::Setup>)>,
    key_input: String,
    error: String,
    job: Option<(crate::features::translate::api::Job, Vec<crate::features::translate::model::Segment>)>,
    result: Option<Vec<(crate::features::translate::model::Segment, String)>>,
}

impl Drop for App {
    fn drop(&mut self) {
        // A clean end: this run's recovery copies are not needed.
        crate::features::recovery::model::remove_session(self.session);
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext, path: Option<PathBuf>) -> App {
        let fonts = FontDb::system();
        theme::apply(&cc.egui_ctx, &fonts);
        let picker = FontPicker::new(&fonts, cc.storage.and_then(|st| st.get_string("font_favorites")));
        let mut status = String::new();
        let doc = match path {
            Some(p) => match crate::entities::document::api::open(&p) {
                Ok(d) => {
                    status = skipped_message(&d);
                    d
                }
                Err(e) => {
                    status = e;
                    Document::blank()
                }
            },
            None => Document::blank(),
        };
        crate::features::hanja::lib::warm_up();
        // Ctrl+=/- zoom the page, not the whole interface.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut app = App {
            ed: Editor::new(doc),
            fonts,
            layout: Layout::default(),
            laid: (0, String::new()),
            preedit: String::new(),
            renderer: Renderer::default(),
            textures: Vec::new(),
            zoom: 1.0,
            status,
            picker,
            scroll_to_caret: false,
            blink: Instant::now(),
            goal_x: None,
            eol: None,
            clip: None,
            view_h: 600.0,
            confirm_lossy: false,
            painter: None,
            recent_files: cc.storage.and_then(|st| st.get_string("recent_files")).map(|v| v.split('\u{1f}').filter(|x| !x.is_empty()).map(PathBuf::from).collect()).unwrap_or_default(),
            hf_dlg: None,
            hanja_pick: None,
            hanja_sel: 0,
            toolbar_wrap: cc.storage.and_then(|st| st.get_string("toolbar_wrap")).is_some_and(|v| v == "1"),
            toolbar_overflow: false,
            tr: None,
            setups: load_setups(cc.storage.and_then(|st| st.get_string("translate_setups")).as_deref()),
            service: crate::features::translate::api::Service::from_id(&cc.storage.and_then(|st| st.get_string("translate_service")).unwrap_or_default()),
            translate_lang: cc.storage.and_then(|st| st.get_string("translate_lang")).and_then(|v| v.parse().ok()).filter(|v: &usize| *v < crate::features::translate::api::LANGUAGES.len()).unwrap_or(1),
            count_cache: (u64::MAX, None, String::new()),
            pic_drag: None,
            session: crate::features::recovery::model::session(),
            last_autosave: Instant::now(),
            recover: crate::features::recovery::model::leftovers(),
            dragging: false,
            confirm_close: false,
            pending: None,
            choose_format: false,
            page_dlg: None,
            symbol_tab: 0,
            recent_symbols: cc.storage.and_then(|st| st.get_string("recent_symbols")).map(|v| v.split('\u{1f}').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default(),
            pen_text: Some(Color(255, 0, 0)),
            pen_marker: Some(Color(255, 255, 0)),
            recent_colors: cc.storage.and_then(|st| st.get_string("recent_colors")).map(|v| parse_colors(&v)).unwrap_or_default(),
            my_colors: cc.storage.and_then(|st| st.get_string("my_colors")).map(|v| parse_colors(&v)).unwrap_or_default(),
            after_save: None,
            want_focus: true,
            interrupt_ime: false,
            committed: None,
            allow_close: false,
            page_rects: Vec::new(),
            size_text: String::new(),
            capture: None,
            script: None,
            frames: 0,
            find: None,
            focus_find: false,
            new_table: (3, 3),
            doc_focus: false,
            tabs: vec![None],
            cur: 0,
            uid: 1,
            next_uid: 2,
        };
        app.relayout();
        app
    }

    fn relayout(&mut self) {
        let key = (self.ed.version, self.preedit.clone());
        if self.laid == key {
            return;
        }
        self.layout = if self.preedit.is_empty() {
            Layouter::run(&self.ed.doc, &mut self.fonts)
        } else {
            let d = self.ed.with_preedit(&self.preedit);
            Layouter::run(&d, &mut self.fonts)
        };
        self.laid = key;
        self.textures.resize_with(self.layout.pages.len(), || None);
        for t in self.textures.iter_mut().flatten() {
            t.version = 0;
        }
    }

    fn run(&mut self, act: Pending, ctx: Option<&egui::Context>) {
        match act {
            Pending::Close => {
                // Next tab with unsaved edits, if any: show it and ask again.
                if let Some(i) = self.first_dirty() {
                    self.switch_to(i);
                    self.pending = Some(Pending::Close);
                    self.confirm_close = true;
                } else {
                    self.allow_close = true;
                    if let Some(ctx) = ctx {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
            Pending::CloseTab(uid) => {
                if self.uid == uid {
                    self.close_now();
                }
            }
        }
    }

    fn first_dirty(&self) -> Option<usize> {
        if self.ed.dirty {
            return Some(self.cur);
        }
        self.tabs.iter().position(|t| t.as_ref().is_some_and(|t| t.ed.dirty))
    }

    /// Takes the active document out of the fields (its preedit committed).
    fn stash(&mut self) -> DocTab {
        self.commit_preedit();
        DocTab {
            ed: std::mem::replace(&mut self.ed, Editor::new(Document::blank())),
            layout: std::mem::take(&mut self.layout),
            laid: std::mem::take(&mut self.laid),
            textures: std::mem::take(&mut self.textures),
            status: std::mem::take(&mut self.status),
            goal_x: self.goal_x.take(),
            uid: self.uid,
        }
    }

    fn unstash(&mut self, t: DocTab) {
        self.ed = t.ed;
        self.layout = t.layout;
        self.laid = t.laid;
        self.textures = t.textures;
        self.status = t.status;
        self.goal_x = t.goal_x;
        self.eol = None;
        self.uid = t.uid;
        self.page_rects.clear();
        self.dragging = false;
        self.want_focus = true;
        self.relayout();
    }

    fn switch_to(&mut self, i: usize) {
        if i == self.cur || i >= self.tabs.len() {
            return;
        }
        let t = self.stash();
        self.tabs[self.cur] = Some(t);
        let Some(next) = self.tabs[i].take() else { return };
        self.cur = i;
        self.unstash(next);
    }

    /// A new tab right of the active one, showing `doc`.
    fn new_tab(&mut self, doc: Document, status: String) {
        let t = self.stash();
        self.tabs[self.cur] = Some(t);
        self.tabs.insert(self.cur + 1, None);
        self.cur += 1;
        self.ed = Editor::new(doc);
        self.status = status;
        self.uid = self.next_uid;
        self.next_uid += 1;
        self.reset_view();
    }

    fn tab_name(ed: &Editor) -> String {
        ed.doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into())
    }

    /// Closes the active tab, asking first when it has unsaved edits.
    fn close_tab(&mut self, i: usize) {
        self.switch_to(i);
        if self.ed.dirty {
            self.pending = Some(Pending::CloseTab(self.uid));
            self.confirm_close = true;
        } else {
            self.close_now();
        }
    }

    fn close_now(&mut self) {
        crate::features::recovery::model::remove(self.session, self.uid);
        self.preedit.clear();
        if self.tabs.len() == 1 {
            // The last tab becomes an empty document instead.
            self.ed = Editor::new(Document::blank());
            self.status.clear();
            self.uid = self.next_uid;
            self.next_uid += 1;
            self.reset_view();
            return;
        }
        self.tabs.remove(self.cur);
        self.cur = self.cur.min(self.tabs.len() - 1);
        if let Some(t) = self.tabs[self.cur].take() {
            self.unstash(t);
        }
    }

    fn remember_file(&mut self, p: &std::path::Path) {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let p = PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\").to_string());
        self.recent_files.retain(|q| q != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(12);
    }

    /// Writes recovery copies of documents with unsaved changes, every so often.
    fn autosave(&mut self) {
        if self.last_autosave.elapsed() < crate::features::recovery::model::EVERY {
            return;
        }
        self.last_autosave = Instant::now();
        let mut docs: Vec<(&Editor, u64)> = vec![(&self.ed, self.uid)];
        for t in self.tabs.iter().flatten() {
            docs.push((&t.ed, t.uid));
        }
        for (ed, uid) in docs {
            if ed.dirty {
                let _ = crate::features::recovery::model::write(&ed.doc, self.session, uid);
            } else {
                crate::features::recovery::model::remove(self.session, uid);
            }
        }
    }

    /// "Recover the documents left unsaved last time?"
    fn recover_window(&mut self, ctx: &egui::Context) {
        if self.recover.is_empty() {
            return;
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::new("recover")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(egui::RichText::new("저장하지 못한 문서가 있습니다").heading().color(theme::TEXT));
            ui.add_space(4.0);
            ui.label(egui::RichText::new("지난번에 뚝딱문서가 저장하지 않은 채 꺼졌습니다. 그때 고치던 문서를 되살릴 수 있습니다.").color(theme::TEXT_DIM));
            ui.add_space(6.0);
            for (_, from) in &self.recover {
                let name = from.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into());
                ui.label(egui::RichText::new(format!("• {name}")).color(theme::TEXT));
            }
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("나중에").min_size(egui::vec2(72.0, 30.0))).clicked() {
                    answer = Some(0);
                }
                if ui.add(egui::Button::new("버리기").min_size(egui::vec2(72.0, 30.0))).clicked() {
                    answer = Some(2);
                }
                if ui.add(egui::Button::new(egui::RichText::new("되살리기").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(96.0, 30.0))).clicked() {
                    answer = Some(1);
                }
            });
        });
        match answer {
            Some(1) => {
                for (copy, from) in std::mem::take(&mut self.recover) {
                    match crate::entities::document::api::open(&copy) {
                        Ok(mut d) => {
                            // Saving goes where the user says, never over the copy.
                            d.path = None;
                            d.format = from.as_deref().and_then(Format::from_path);
                            let name = from.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into());
                            let status = format!("되살린 문서입니다 (원래: {name}). 저장해 두세요");
                            if self.ed.doc.path.is_none() && !self.ed.dirty && self.tabs.len() == 1 {
                                self.ed = Editor::new(d);
                                self.status = status;
                                self.reset_view();
                            } else {
                                self.new_tab(d, status);
                            }
                            self.ed.mark_unsaved();
                            crate::features::recovery::model::discard(&copy);
                        }
                        Err(e) => self.status = e,
                    }
                }
                self.relayout();
            }
            Some(2) => {
                for (copy, _) in std::mem::take(&mut self.recover) {
                    crate::features::recovery::model::discard(&copy);
                }
            }
            Some(_) => self.recover.clear(),
            None => {}
        }
    }

    /// The 머리말·꼬리말 window.
    fn header_window(&mut self, ctx: &egui::Context) {
        let Some((mut h, mut f, mut n)) = self.hf_dlg.take() else { return };
        let mut done = None;
        egui::Modal::new(egui::Id::new("header-footer")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(egui::RichText::new("머리말·꼬리말").heading().color(theme::TEXT));
            ui.add_space(8.0);
            ui.label(egui::RichText::new("머리말 (쪽마다 맨 위)").color(theme::TEXT_DIM));
            ui.add(egui::TextEdit::multiline(&mut h).desired_rows(2).desired_width(f32::INFINITY).hint_text("예: 회사 이름, 문서 제목"));
            ui.add_space(6.0);
            ui.label(egui::RichText::new("꼬리말 (쪽마다 맨 아래)").color(theme::TEXT_DIM));
            ui.add(egui::TextEdit::multiline(&mut f).desired_rows(2).desired_width(f32::INFINITY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("쪽 번호").color(theme::TEXT_DIM));
                let places = [
                    (PageNumPos::None, "넣지 않음"),
                    (PageNumPos::BottomCenter, "아래 가운데"),
                    (PageNumPos::BottomRight, "아래 오른쪽"),
                    (PageNumPos::BottomLeft, "아래 왼쪽"),
                    (PageNumPos::TopCenter, "위 가운데"),
                    (PageNumPos::TopRight, "위 오른쪽"),
                    (PageNumPos::TopLeft, "위 왼쪽"),
                ];
                let cur = places.iter().find(|p| p.0 == n).map(|p| p.1).unwrap_or("넣지 않음");
                egui::ComboBox::from_id_salt("pagenum").selected_text(cur).show_ui(ui, |ui| {
                    for (pos, name) in places {
                        ui.selectable_value(&mut n, pos, name);
                    }
                });
            });
            if self.ed.doc.sections.len() > 1 {
                ui.label(egui::RichText::new("커서가 있는 구역에만 적용됩니다").size(11.0).color(theme::TEXT_DIM));
            }
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("취소").min_size(egui::vec2(72.0, 30.0))).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    done = Some(false);
                }
                if ui.add(egui::Button::new(egui::RichText::new("적용").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(72.0, 30.0))).clicked() {
                    done = Some(true);
                }
            });
        });
        match done {
            Some(true) => {
                self.ed.set_header_footer(&h, &f, n);
                self.want_focus = true;
            }
            Some(false) => self.want_focus = true,
            None => self.hf_dlg = Some((h, f, n)),
        }
    }

    fn open_translate(&mut self) {
        let has_sel = self.ed.selection().is_some();
        let editing_key = self.setup().key.is_empty() && self.service.needs_key();
        self.tr = Some(TranslateUi { whole: !has_sel, has_sel, editing_key, ..Default::default() });
    }

    /// The first time, no key yet: pick a service from cards, one big button
    /// to the page that gives the key, and the key comes in when copied.
    fn key_onboarding(&mut self, ui: &mut egui::Ui, t: &mut TranslateUi, close: &mut bool) {
        use crate::features::translate::api::Service;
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

    fn setup(&mut self) -> &mut crate::features::translate::api::Setup {
        let i = crate::features::translate::api::SERVICES.iter().position(|s| *s == self.service).unwrap_or(0);
        &mut self.setups[i]
    }

    /// The 번역 window: key, language, what to translate; then progress;
    /// then the originals beside the translations, to put in one way or another.
    fn translate_window(&mut self, ctx: &egui::Context) {
        let Some(mut t) = self.tr.take() else { return };
        // A key copied on the service's page comes in by itself.
        if t.editing_key && t.job.is_none() && t.result.is_none() {
            let due = t.clip_seen.as_ref().is_none_or(|(at, _)| at.elapsed() > std::time::Duration::from_millis(600));
            if due {
                let text = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()).unwrap_or_default();
                let fresh = t.clip_seen.as_ref().is_none_or(|(_, old)| *old != text);
                if fresh && let Some((sv, key)) = crate::features::translate::api::guess_key(&text) {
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
                        ui.label(egui::RichText::new(format!("번역 ({})", crate::features::translate::api::LANGUAGES[self.translate_lang].0)).strong().color(theme::TEXT_DIM));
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
                        for sv in crate::features::translate::api::SERVICES {
                            ui.selectable_value(&mut self.service, sv, format!("{}  ·  {}", sv.name(), sv.price()));
                        }
                    });
                    if self.service != before {
                        t.editing_key = self.setup().key.is_empty() && self.service.needs_key();
                        t.key_input.clear();
                        t.error.clear();
                    }
                    ui.end_row();
                    if self.service == crate::features::translate::api::Service::Custom {
                        label(ui, "서버 주소");
                        ui.add(egui::TextEdit::singleline(&mut self.setup().url).desired_width(300.0).hint_text("http://localhost:11434/v1"));
                        ui.end_row();
                    }
                });
                let sv = self.service;
                if sv == crate::features::translate::api::Service::Custom {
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
                    } else if sv == crate::features::translate::api::Service::Custom {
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
            egui::ComboBox::from_id_salt("tr-lang").width(ui.available_width()).height(400.0).selected_text(egui::RichText::new(crate::features::translate::api::LANGUAGES[self.translate_lang].0).size(14.0)).show_ui(ui, |ui| {
                for (i, (name, en, _)) in crate::features::translate::api::LANGUAGES.iter().enumerate() {
                    ui.selectable_value(&mut self.translate_lang, i, format!("{name}  ({en})"));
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
            let segs = crate::features::translate::model::segments(&mut self.ed, t.whole);
            if segs.is_empty() {
                t.error = "번역할 글이 없습니다".into();
            } else {
                t.error.clear();
                let items = segs.iter().map(|s| s.text.clone()).collect();
                let note = if self.service.takes_requests() { t.note.clone() } else { String::new() };
                let job = crate::features::translate::api::start(self.setup().clone(), self.translate_lang, note, self.ed.doc.plain_text(), items, ctx.clone());
                t.job = Some((job, segs));
            }
        }
        match apply {
            Some(2) => {
                let res = t.result.take().unwrap_or_default();
                let mut copy = Editor::new(self.ed.doc.clone());
                crate::features::translate::model::apply(&mut copy, &res, false);
                let mut doc = copy.doc;
                doc.path = None;
                let lang = crate::features::translate::api::LANGUAGES[self.translate_lang].0;
                self.new_tab(doc, format!("번역본({lang})입니다. 저장해 두세요"));
                self.ed.mark_unsaved();
                close = true;
            }
            Some(below) => {
                let res = t.result.take().unwrap_or_default();
                crate::features::translate::model::apply(&mut self.ed, &res, below == 1);
                self.after_edit();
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
            self.want_focus = true;
        } else {
            self.tr = Some(t);
        }
    }

    fn fix_input_mode(&mut self) {
        if crate::features::han_eng_fix::model::fix_input_mode(&mut self.ed) {
            self.after_edit();
            self.status.clear();
        } else {
            self.status = "한/영 고침: 고칠 글자를 고르거나 그 뒤에 커서를 두고 F8을 누르세요".into();
        }
    }

    fn open_hanja(&mut self) {
        match crate::features::hanja::model::target(&mut self.ed) {
            Some(job) => self.pick_hanja(job),
            None => self.status = "한자로 바꿀 글자를 고르거나 그 뒤에 커서를 두고 한자 키나 F9를 누르세요".into(),
        }
    }

    /// Shows the list for the letter at `at`, which is selected meanwhile so
    /// it is plain which one is being changed.
    fn pick_hanja(&mut self, job: crate::features::hanja::model::HanjaJob) {
        self.ed.set_caret(job.at.clone(), false);
        self.ed.set_caret(Pos { path: job.at.path.clone(), off: job.at.off + job.len }, true);
        self.hanja_pick = Some(job);
        self.hanja_sel = 0;
        self.status.clear();
    }

    /// The 한자 list by the caret, nine to a page: 1–9 or a click puts one
    /// in, ↑↓ and Enter too; ←→ turn pages; Space keeps the letter as it is.
    fn hanja_window(&mut self, ctx: &egui::Context) {
        const PER: usize = 9;
        let Some(job) = self.hanja_pick.clone() else { return };
        let (at, list, end) = (&job.at, &job.list, job.end);
        let Some(from) = self.ed.doc.para(&at.path).map(|p| p.plain_text().chars().skip(at.off).take(job.len).collect::<String>()).filter(|w| !w.is_empty()) else {
            self.hanja_pick = None;
            return;
        };
        // Skipping a word goes letter by letter instead; skipping a letter, on to the next.
        let more = !job.english && (job.word || crate::features::hanja::model::next(&self.ed, &at.path, at.off + 1, end).is_some());
        let to_hangul = from.chars().any(|c| crate::features::hanja::lib::reading(c).is_some());
        let pages = list.len().div_ceil(PER);
        let mut sel = self.hanja_sel.min(list.len() - 1);
        let mut chosen = None;
        let (mut close, mut skip) = (false, false);
        ctx.input(|i| {
            close = i.key_pressed(Key::Escape);
            skip = i.key_pressed(Key::Space);
            if i.key_pressed(Key::ArrowDown) {
                sel = (sel + 1).min(list.len() - 1);
            }
            if i.key_pressed(Key::ArrowUp) {
                sel = sel.saturating_sub(1);
            }
            if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown) {
                sel = ((sel / PER + 1) * PER).min(list.len() - 1);
            }
            if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp) {
                sel = (sel / PER).saturating_sub(1) * PER;
            }
            if i.key_pressed(Key::Enter) {
                chosen = Some(list[sel].clone());
            }
            let keys = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
            for (n, k) in keys.iter().enumerate() {
                let idx = sel / PER * PER + n;
                if i.key_pressed(*k) && idx < list.len() {
                    chosen = Some(list[idx].clone());
                }
            }
        });
        let page = sel / PER;
        // Below the letter being changed, kept inside the window.
        let below = self.caret_screen().map(|r| r.left_bottom() + Vec2::new(-12.0, 6.0)).unwrap_or(Pos2::new(200.0, 200.0));
        let screen = ctx.content_rect();
        // English: the Korean word, with its 한자 beside it when it has one.
        let gloss_of = |c: &str| if job.english { crate::features::hanja::lib::word_candidates(c).first().map(|h| h.to_string()).unwrap_or_default() } else { crate::features::hanja::lib::gloss(c) };
        let wide = job.word || list.iter().any(|c| !crate::features::hanja::lib::gloss(c).is_empty() && crate::features::hanja::lib::gloss(c).chars().count() > 8);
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
                            close = true;
                        }
                    });
                });
                ui.separator();
                for (n, idx) in (page * PER..((page + 1) * PER).min(list.len())).enumerate() {
                    let c = &list[idx];
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                    if resp.hovered() {
                        sel = idx;
                    }
                    if resp.clicked() {
                        chosen = Some(c.clone());
                    }
                    let p = ui.painter();
                    if idx == sel {
                        p.rect_filled(r, 6.0, theme::ACCENT_DIM);
                    }
                    let fg = if idx == sel { Color32::WHITE } else { theme::TEXT };
                    p.text(r.left_center() + Vec2::new(12.0, 0.0), egui::Align2::CENTER_CENTER, (n + 1).to_string(), egui::FontId::proportional(12.0), if idx == sel { fg } else { theme::TEXT_DIM });
                    let big = p.text(r.left_center() + Vec2::new(28.0, 0.0), egui::Align2::LEFT_CENTER, c, egui::FontId::proportional(22.0), fg);
                    let gloss = gloss_of(c);
                    let room = r.right() - big.right() - 12.0;
                    let font = egui::FontId::proportional(13.0);
                    let galley = ui.fonts_mut(|f| f.layout(gloss, font, if idx == sel { fg } else { theme::TEXT_DIM }, f32::INFINITY));
                    let shown = if galley.size().x > room {
                        // Too long: cut, with "…".
                        let mut g = gloss_of(c);
                        while !g.is_empty() && ui.fonts_mut(|f| f.layout_no_wrap(format!("{g}…"), egui::FontId::proportional(13.0), Color32::WHITE).size().x) > room {
                            g.pop();
                        }
                        ui.fonts_mut(|f| f.layout_no_wrap(format!("{g}…"), egui::FontId::proportional(13.0), if idx == sel { fg } else { theme::TEXT_DIM }))
                    } else {
                        galley
                    };
                    ui.painter().galley(Pos2::new(big.right() + 10.0, r.center().y - shown.size().y / 2.0), shown, fg);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if pages > 1 {
                        if ui.add_enabled(page > 0, egui::Button::new("◀").frame(false)).on_hover_text("앞쪽 (←)").clicked() {
                            sel = (page - 1) * PER;
                        }
                        ui.label(egui::RichText::new(format!("{}/{}", page + 1, pages)).size(12.0).color(theme::TEXT_DIM));
                        if ui.add_enabled(page + 1 < pages, egui::Button::new("▶").frame(false)).on_hover_text("뒤쪽 (→)").clicked() {
                            sel = (page + 1) * PER;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, tip) = if job.english {
                            ("그대로", "그대로 두기 (Space)")
                        } else if job.word {
                            ("한 글자씩", "낱말 대신 한 글자씩 바꾸기 (Space)")
                        } else if more {
                            ("건너뛰기", "이 글자는 그대로 두고 다음 글자로 (Space)")
                        } else {
                            ("그대로", "그대로 두기 (Space)")
                        };
                        if ui.add(egui::Button::new(egui::RichText::new(label).size(12.0))).on_hover_text(tip).clicked() {
                            skip = true;
                        }
                    });
                });
            });
        });
        self.hanja_sel = sel;
        if area.response.clicked_elsewhere() {
            close = true;
        }
        if job.english && (chosen.is_some() || skip) {
            // The Korean goes in; if it has 한자, those are offered next.
            close = true;
            if let Some(c) = &chosen {
                self.ed.replace_text(at, job.len, c);
                self.after_edit();
                let n = c.chars().count();
                let list: Vec<String> = crate::features::hanja::lib::word_candidates(c).into_iter().map(String::from).collect();
                if !list.is_empty() {
                    self.pick_hanja(crate::features::hanja::model::HanjaJob { at: at.clone(), len: n, list, end: at.off + n, word: true, english: false });
                    close = false;
                }
            }
            if close {
                self.hanja_pick = None;
                self.want_focus = true;
            }
            return;
        }
        if chosen.is_some() || skip {
            let mut next_from = at.off + if job.word && chosen.is_none() { 0 } else { 1 };
            if let Some(c) = &chosen {
                self.ed.replace_text(at, job.len, c);
                self.after_edit();
                next_from = at.off + c.chars().count();
            }
            // Selected letters go one after another.
            match crate::features::hanja::model::next(&self.ed, &at.path, next_from, end) {
                Some(next) => self.pick_hanja(next),
                None => {
                    self.ed.set_caret(Pos { path: at.path.clone(), off: end }, false);
                    close = true;
                }
            }
        }
        if close {
            if self.ed.selection().is_some() && self.hanja_pick.is_some() {
                self.ed.set_caret(Pos { path: at.path.clone(), off: end }, false);
            }
            self.hanja_pick = None;
            self.want_focus = true;
        }
    }

    /// The letter count shown in the status bar: the selection's, or the whole document's.
    fn letter_count(&mut self) -> String {
        let sel = self.ed.selection();
        if self.count_cache.0 != self.ed.version || self.count_cache.1 != sel {
            let (text, what) = if sel.is_some() { (self.ed.selected_text(), "선택") } else { (self.ed.doc.plain_text(), "글자") };
            let (all, no_space) = crate::entities::editor::count_letters(&text);
            self.count_cache = (self.ed.version, sel, format!("{what} {all}자 (공백 빼고 {no_space}자)"));
        }
        self.count_cache.2.clone()
    }

    fn step_size(&mut self, up: bool, by_point: bool) {
        let cur = self.ed.doc.char_styles[self.ed.style_shown()].size;
        let sizes = [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 72.0];
        let v: f32 = if by_point {
            if up { cur + 1.0 } else { (cur - 1.0).max(1.0) }
        } else if up {
            sizes.iter().copied().find(|v| *v > cur + 0.05).unwrap_or(cur + 10.0)
        } else {
            sizes.iter().rev().copied().find(|v| *v < cur - 0.05).unwrap_or((cur - 1.0).max(1.0))
        };
        self.ed.restyle(&|s| s.size = v);
    }

    /// Where the picture at `off` is drawn: its page and box on the page.
    fn picture_box(&self, path: &ParaPath, off: usize) -> Option<(usize, Rect)> {
        let (w, h) = self.ed.picture_at(path, off)?;
        let li = self.layout.line_index(path, off)?;
        let l = &self.layout.lines[li];
        let x = *l.xs.get(off.checked_sub(l.start)?)?;
        Some((l.page, Rect::from_min_size(Pos2::new(x, l.baseline - h), Vec2::new(w, h))))
    }

    /// The picture the selection is exactly, if it is one.
    fn selected_picture(&mut self) -> Option<(ParaPath, usize)> {
        let (a, b) = self.ed.selection()?;
        (a.path == b.path && b.off == a.off + 1 && self.ed.picture_at(&a.path, a.off).is_some()).then_some((a.path, a.off))
    }

    fn open_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new().add_filter("문서", &["hwp", "hwpx", "docx"]).add_filter("모든 파일", &["*"]).pick_files() {
            for p in files {
                self.open(p);
            }
        }
    }

    /// Opens `p` in a new tab (or the active one when that is an untouched new
    /// document); a file already open just brings its tab forward.
    fn open(&mut self, p: PathBuf) {
        let same = |a: &std::path::Path| std::fs::canonicalize(a).ok() == std::fs::canonicalize(&p).ok();
        if self.ed.doc.path.as_deref().is_some_and(same) {
            return;
        }
        if let Some(i) = self.tabs.iter().position(|t| t.as_ref().is_some_and(|t| t.ed.doc.path.as_deref().is_some_and(same))) {
            self.switch_to(i);
            return;
        }
        match crate::entities::document::api::open(&p) {
            Ok(d) => {
                self.remember_file(&p);
                let status = skipped_message(&d);
                if self.ed.doc.path.is_none() && !self.ed.dirty {
                    self.ed = Editor::new(d);
                    self.status = status;
                    self.reset_view();
                } else {
                    self.new_tab(d, status);
                }
            }
            Err(e) => self.status = e,
        }
    }

    /// Saves to the document's own file, or asks which kind of document to save as.
    fn save(&mut self, ask: bool) {
        match self.ed.doc.path.clone() {
            // Writing over the file would drop what the program cannot keep
            // (equations, drawings, footnotes …): asked first.
            Some(_) if !ask && crate::entities::document::api::can_save(self.ed.doc.path.as_ref().unwrap()) && !self.ed.doc.skipped.is_empty() => {
                self.confirm_lossy = true;
            }
            Some(p) if !ask && crate::entities::document::api::can_save(&p) => {
                self.write_to(p);
            }
            _ => self.choose_format = true,
        }
    }

    /// After the kind is chosen: the file dialog, then saving.
    fn save_as_format(&mut self, fmt: Format) -> bool {
        let (ext, label) = match fmt {
            Format::Docx => ("docx", "워드 문서 (docx)"),
            _ => ("hwpx", "한글 문서 (hwpx)"),
        };
        let stem = self.ed.doc.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into());
        let mut dlg = rfd::FileDialog::new().set_file_name(format!("{stem}.{ext}")).add_filter(label, &[ext]);
        if let Some(dir) = self.ed.doc.path.as_ref().and_then(|p| p.parent()) {
            dlg = dlg.set_directory(dir);
        }
        let Some(mut p) = dlg.save_file() else { return false };
        // The chosen kind decides the ending, whatever was typed.
        if p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some(ext.into()) {
            let name = format!("{}.{ext}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            p.set_file_name(name);
        }
        self.write_to(p)
    }

    fn write_to(&mut self, p: PathBuf) -> bool {
        match crate::entities::document::api::save(&self.ed.doc, &p) {
            Ok(()) => {
                self.ed.doc.path = Some(p.clone());
                self.ed.doc.format = Format::from_path(&p);
                // What could not be kept is not in the saved file either.
                self.ed.doc.skipped.clear();
                self.ed.saved();
                crate::features::recovery::model::remove(self.session, self.uid);
                self.remember_file(&p);
                self.status = format!("저장했습니다: {}", p.display());
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// "Saving over the file drops …": before Ctrl+S overwrites a document
    /// with content the program could not read.
    fn lossy_window(&mut self, ctx: &egui::Context) {
        if !self.confirm_lossy {
            return;
        }
        let what = self.ed.doc.skipped.iter().map(|(n, c)| format!("{n} {c}개")).collect::<Vec<_>>().join(", ");
        let mut answer = None;
        egui::Modal::new(egui::Id::new("lossy")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(egui::RichText::new("원래 파일에 저장하면 빠지는 내용이 있습니다").heading().color(theme::TEXT));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(format!("이 문서의 {what}은(는) 뚝딱문서가 아직 다루지 못해, 그대로 저장하면 원래 파일에서 사라집니다. 다른 이름으로 저장하면 원래 파일은 그대로 남습니다.")).color(theme::TEXT_DIM));
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("취소").min_size(egui::vec2(72.0, 30.0))).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    answer = Some(0);
                }
                if ui.add(egui::Button::new("그래도 저장").min_size(egui::vec2(96.0, 30.0))).clicked() {
                    answer = Some(2);
                }
                if ui.add(egui::Button::new(egui::RichText::new("다른 이름으로 저장").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(128.0, 30.0))).clicked() {
                    answer = Some(1);
                }
            });
        });
        match answer {
            Some(1) => {
                // On to "which kind?", which carries on what waited for the save.
                self.confirm_lossy = false;
                self.choose_format = true;
            }
            Some(2) => {
                self.confirm_lossy = false;
                let saved = self.ed.doc.path.clone().is_some_and(|p| self.write_to(p));
                if let Some(act) = self.after_save.take()
                    && saved
                    && !self.ed.dirty
                {
                    self.run(act, Some(ctx));
                }
                self.want_focus = true;
            }
            Some(_) => {
                self.confirm_lossy = false;
                self.after_save = None;
                self.want_focus = true;
            }
            None => {}
        }
    }

    /// The "save as which kind?" window. Returns true when it saved.
    fn format_window(&mut self, ctx: &egui::Context) {
        if !self.choose_format {
            return;
        }
        let current = match self.ed.doc.format {
            Some(Format::Docx) => Format::Docx,
            _ => Format::Hwpx,
        };
        // A new document has no kind yet: 한글 is offered as the default.
        let tag = if self.ed.doc.format.is_none() { "기본" } else { "지금 형식" };
        let mut pick = None;
        let mut cancel = false;
        egui::Modal::new(egui::Id::new("save-kind")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(452.0);
            ui.label(egui::RichText::new("어떤 문서로 저장할까요?").heading().color(theme::TEXT));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(format!("'{}'", Self::tab_name(&self.ed))).color(theme::TEXT_DIM));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (fmt, letter, col, title, ext, note) in [
                    (Format::Hwpx, "한", Color32::from_rgb(28, 150, 190), "한글 문서", ".hwpx", "한글 2010 이후, 한컴오피스"),
                    (Format::Docx, "W", Color32::from_rgb(52, 112, 220), "워드 문서", ".docx", "MS 워드, 구글 문서, 한컴오피스"),
                ] {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(220.0, 132.0), Sense::click());
                    let p = ui.painter();
                    let chosen = fmt == current;
                    let bg = if resp.is_pointer_button_down_on() { theme::ACCENT_DIM } else if resp.hovered() { Color32::from_rgb(50, 55, 63) } else { Color32::from_rgb(40, 44, 51) };
                    p.rect_filled(r, 10.0, bg);
                    let stroke = if resp.hovered() { Stroke::new(2.0, theme::ACCENT) } else if chosen { Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.6)) } else { Stroke::new(1.0, theme::BORDER) };
                    p.rect_stroke(r, 10.0, stroke, egui::StrokeKind::Inside);
                    let badge = Rect::from_min_size(r.min + egui::vec2(16.0, 16.0), egui::vec2(40.0, 40.0));
                    p.rect_filled(badge, 9.0, col);
                    p.text(badge.center() + egui::vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(22.0), Color32::WHITE);
                    p.text(egui::pos2(badge.right() + 12.0, badge.top() + 3.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(16.0), Color32::WHITE);
                    p.text(egui::pos2(badge.right() + 12.0, badge.bottom() - 2.0), egui::Align2::LEFT_BOTTOM, ext, egui::FontId::proportional(13.0), theme::TEXT_DIM);
                    p.text(egui::pos2(r.left() + 16.0, r.bottom() - 40.0), egui::Align2::LEFT_CENTER, "여는 프로그램", egui::FontId::proportional(11.0), theme::TEXT_DIM);
                    p.text(egui::pos2(r.left() + 16.0, r.bottom() - 22.0), egui::Align2::LEFT_CENTER, note, egui::FontId::proportional(12.0), theme::TEXT);
                    if chosen {
                        p.text(egui::pos2(r.right() - 14.0, r.top() + 14.0), egui::Align2::RIGHT_TOP, tag, egui::FontId::proportional(10.5), theme::ACCENT);
                    }
                    if resp.clicked() {
                        pick = Some(fmt);
                    }
                }
            });
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("취소").min_size(egui::vec2(88.0, 30.0))).clicked() {
                    cancel = true;
                }
                ui.label(egui::RichText::new(format!("Enter: {} 형식({})으로", tag.trim_end_matches(" 형식"), if current == Format::Docx { "워드" } else { "한글" })).small().color(theme::TEXT_DIM));
            });
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            cancel = true;
        }
        if ctx.input(|i| i.key_pressed(Key::Enter)) {
            pick = Some(current);
        }
        if let Some(fmt) = pick {
            self.choose_format = false;
            let saved = self.save_as_format(fmt);
            // A close or tab close that waited for this save goes on.
            if let Some(act) = self.after_save.take()
                && saved
                && !self.ed.dirty
            {
                self.run(act, Some(ctx));
            }
            self.want_focus = true;
        } else if cancel {
            self.choose_format = false;
            self.after_save = None;
            self.want_focus = true;
        }
    }

    /// Saves a PDF; for printing, a temporary one opened in the system's PDF viewer.
    fn export_pdf(&mut self, print: bool) {
        let stem = self.ed.doc.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into());
        let path = if print {
            // A new name each time: a viewer may still hold the last one open.
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            Some(std::env::temp_dir().join(format!("{stem}-인쇄-{t}.pdf")))
        } else {
            rfd::FileDialog::new().set_file_name(format!("{stem}.pdf")).add_filter("PDF", &["pdf"]).save_file()
        };
        let Some(path) = path else { return };
        let layout = Layouter::run(&self.ed.doc, &mut self.fonts);
        match crate::entities::document::api::pdf::write(&self.ed.doc, &layout, &self.fonts).and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.status = format!("PDF를 만들었습니다: {}", path.display());
                if print {
                    let _ = std::process::Command::new("explorer").arg(&path).spawn();
                }
            }
            Err(e) => self.status = format!("PDF를 만들지 못했습니다: {e}"),
        }
    }

    fn scale(&self) -> f32 {
        self.zoom * PT
    }

    /// The line the caret is on: the end of a wrapped line when put there.
    fn caret_line(&self) -> Option<usize> {
        let c = &self.ed.caret;
        if self.eol.as_ref() == Some(c) && self.preedit.is_empty()
            && let Some(i) = self.layout.lines.iter().position(|l| l.path == c.path && l.end == c.off && l.start < c.off)
        {
            return Some(i);
        }
        self.layout.line_index(&c.path, c.off)
    }

    /// Puts the caret at `off` on line `li`; at the end of a line that wraps
    /// into another of the same paragraph it stays shown on this line.
    fn place(&mut self, li: usize, off: usize, extend: bool) {
        let l = &self.layout.lines[li];
        let p = Pos { path: l.path.clone(), off };
        let wraps = self.layout.lines.get(li + 1).is_some_and(|n| n.path == l.path);
        let at_end = wraps && off == l.end && off > l.start;
        self.ed.set_caret(p.clone(), extend);
        self.eol = at_end.then_some(p);
    }

    fn caret_screen(&self) -> Option<Rect> {
        let off = self.ed.caret.off + self.preedit.chars().count();
        let at_eol = self.preedit.is_empty().then(|| self.caret_line()).flatten().filter(|_| self.eol.as_ref() == Some(&self.ed.caret));
        let (page, x, y, h) = match at_eol {
            Some(li) => {
                let l = &self.layout.lines[li];
                (l.page, *l.xs.last()?, l.y, l.h)
            }
            None => self.layout.caret(&self.ed.caret.path, off)?,
        };
        let r = self.page_rects.get(page)?;
        let s = self.scale();
        // As tall as the letters there, not the whole line: line spacing and
        // tall things elsewhere on the line would make it huge.
        let cs = &self.ed.doc.char_styles[self.ed.style_shown().min(self.ed.doc.char_styles.len() - 1)];
        let size = cs.size * if cs.vert != 0 { 0.7 } else { 1.0 };
        let base = match at_eol {
            Some(li) => Some(self.layout.lines[li].baseline),
            None => self.layout.caret_baseline(&self.ed.caret.path, off),
        };
        let (top, height) = match base {
            Some(base) => {
                let top = (base - size * 0.92).max(y);
                (top, (base + size * 0.24).min(y + h) - top)
            }
            None => (y, h),
        };
        Some(Rect::from_min_size(r.min + Vec2::new(x * s, top * s), Vec2::new(1.5, height.max(1.0) * s)))
    }

    /// Up or down a line: to the nearest line above or below whose column
    /// (the cell, in a table) is under the caret, keeping the caret's x.
    fn vertical(&mut self, dir: i32, extend: bool) -> bool {
        let Some(li) = self.caret_line() else { return false };
        let line = &self.layout.lines[li];
        let at_eol = self.eol.as_ref() == Some(&self.ed.caret);
        let x = self.goal_x.unwrap_or_else(|| if at_eol { *line.xs.last().unwrap_or(&0.0) } else { line.xs[(self.ed.caret.off - line.start).min(line.xs.len() - 1)] });
        let key = |l: &crate::entities::document::layout::LineBox| (l.page, l.y);
        let here = key(line);
        let beyond = |l: &crate::entities::document::layout::LineBox| {
            let k = key(l);
            if dir > 0 { k.0 > here.0 || (k.0 == here.0 && k.1 > here.1 + 0.5) } else { k.0 < here.0 || (k.0 == here.0 && k.1 < here.1 - 0.5) }
        };
        let nearer = |a: (usize, f32), b: (usize, f32)| if dir > 0 { a.0 < b.0 || (a.0 == b.0 && a.1 < b.1) } else { a.0 > b.0 || (a.0 == b.0 && a.1 > b.1) };
        let mut best: Option<usize> = None;
        for (i, l) in self.layout.lines.iter().enumerate() {
            if !beyond(l) || x < l.left - 1.0 || x > l.right + 1.0 {
                continue;
            }
            if best.is_none_or(|b| nearer(key(l), key(&self.layout.lines[b]))) {
                best = Some(i);
            }
        }
        let Some(ni) = best else { return false };
        let off = self.layout.lines[ni].offset_at(x);
        self.place(ni, off, extend);
        self.goal_x = Some(x);
        true
    }

    /// PageUp / PageDown: about a screen's height up or down.
    fn page_move(&mut self, dir: i32, extend: bool) {
        let s = self.scale();
        let step = (self.view_h * 0.9 / s).max(20.0);
        let Some(start) = self.caret_line().map(|i| (self.layout.lines[i].page, self.layout.lines[i].y)) else { return };
        let page_h: Vec<f32> = self.layout.pages.iter().map(|p| p.height + GAP / s).collect();
        let abs = |(p, y): (usize, f32)| page_h[..p.min(page_h.len())].iter().sum::<f32>() + y;
        let from = abs(start);
        for _ in 0..2000 {
            if !self.vertical(dir, extend) {
                break;
            }
            let Some(i) = self.caret_line() else { break };
            let l = &self.layout.lines[i];
            if (abs((l.page, l.y)) - from).abs() >= step {
                break;
            }
        }
    }

    fn line_edge(&mut self, end: bool, extend: bool) {
        let Some(li) = self.caret_line() else { return };
        let l = &self.layout.lines[li];
        let off = if end {
            // A wrapped line ending in a space or break: before it. One broken
            // between letters (Korean text mostly): after its last letter.
            let wraps = li + 1 < self.layout.lines.len() && self.layout.lines[li + 1].path == l.path;
            let last_char = self.ed.doc.para(&l.path).and_then(|p| p.plain_text().chars().nth(l.end.saturating_sub(1)));
            if wraps && last_char.is_some_and(|c| c.is_whitespace() || c == '\n') { l.end.saturating_sub(1).max(l.start) } else { l.end }
        } else {
            l.start
        };
        self.place(li, off, extend);
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                Event::Text(t) => {
                    if !self.preedit.is_empty() {
                        continue;
                    }
                    self.ed.insert(&t);
                    self.after_edit();
                }
                Event::Ime(egui::ImeEvent::Preedit { text, .. }) if !text.is_empty() => {
                    // Composing over a selection replaces it from the first letter on.
                    if self.preedit.is_empty() && self.ed.selection().is_some() {
                        self.ed.delete_selection();
                    }
                    self.committed = None;
                    self.preedit = text;
                    self.scroll_to_caret = true;
                }
                Event::Ime(egui::ImeEvent::Commit(t)) if self.committed.as_deref() == Some(t.as_str()) => {
                    self.committed = None;
                }
                Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                    self.preedit = text;
                    self.scroll_to_caret = true;
                }
                Event::Ime(egui::ImeEvent::Commit(t)) => {
                    self.preedit.clear();
                    self.ed.insert(&t);
                    self.after_edit();
                }
                Event::Copy => {
                    let t = self.ed.selected_text();
                    if !t.is_empty() {
                        self.clip = self.ed.selected_rich();
                        ctx.copy_text(t);
                    }
                }
                Event::Cut => {
                    let t = self.ed.selected_text();
                    if !t.is_empty() {
                        self.clip = self.ed.selected_rich();
                        ctx.copy_text(t);
                        self.ed.delete_selection();
                        self.after_edit();
                    }
                }
                Event::Paste(t) => {
                    let t = t.replace("\r\n", "\n");
                    // Copied here: pasted with its styles. From elsewhere: the text.
                    match self.clip.clone().filter(|c| c.text.replace("\r\n", "\n") == t) {
                        Some(c) => self.ed.insert_rich(&c),
                        None => self.ed.insert(&t),
                    }
                    self.after_edit();
                }
                Event::Key { key, pressed: true, modifiers, .. } => self.key(ctx, key, modifiers),
                _ => {}
            }
        }
    }

    fn after_edit(&mut self) {
        self.scroll_to_caret = true;
        self.goal_x = None;
        self.blink = Instant::now();
    }

    fn key(&mut self, ctx: &egui::Context, key: Key, m: egui::Modifiers) {
        if !self.preedit.is_empty() {
            return;
        }
        let cmd = m.command;
        let sh = m.shift;
        let mut moved = true;
        match key {
            Key::ArrowLeft if cmd => {
                self.ed.word_left(sh);
                self.goal_x = None;
            }
            Key::ArrowRight if cmd => {
                self.ed.word_right(sh);
                self.goal_x = None;
            }
            Key::ArrowLeft => {
                self.ed.left(sh);
                self.goal_x = None;
            }
            Key::ArrowRight => {
                self.ed.right(sh);
                self.goal_x = None;
            }
            Key::ArrowUp => {
                self.vertical(-1, sh);
            }
            Key::ArrowDown => {
                self.vertical(1, sh);
            }
            Key::PageUp => self.page_move(-1, sh),
            Key::PageDown => self.page_move(1, sh),
            Key::Home if cmd => {
                let first = self.ed.paths().first().cloned();
                if let Some(p) = first {
                    self.ed.set_caret(Pos { path: p, off: 0 }, sh);
                }
            }
            Key::End if cmd => {
                let last = self.ed.paths().last().cloned();
                if let Some(p) = last {
                    let n = self.ed.doc.para(&p).map(Para::len).unwrap_or(0);
                    self.ed.set_caret(Pos { path: p, off: n }, sh);
                }
            }
            Key::Home => self.line_edge(false, sh),
            Key::End => self.line_edge(true, sh),
            Key::Enter if m.command => self.page_break(),
            Key::Enter => {
                if sh {
                    self.insert_run(RunKind::LineBreak);
                } else {
                    self.ed.newline();
                }
                self.after_edit();
            }
            Key::Backspace if cmd => {
                self.ed.delete_word(false);
                self.after_edit();
            }
            Key::Delete if cmd => {
                self.ed.delete_word(true);
                self.after_edit();
            }
            Key::Backspace => {
                self.ed.backspace();
                self.after_edit();
            }
            Key::Delete => {
                self.ed.delete();
                self.after_edit();
            }
            Key::Tab if m.ctrl => {
                // Ctrl+Tab / Ctrl+Shift+Tab: next / previous tab.
                let n = self.tabs.len();
                let i = if sh { (self.cur + n - 1) % n } else { (self.cur + 1) % n };
                self.switch_to(i);
                moved = false;
            }
            Key::W if cmd => {
                self.close_tab(self.cur);
                moved = false;
            }
            Key::Tab => {
                // In a table: to the next (Shift: previous) cell, as in 한글 and Word.
                if !self.ed.next_cell(sh) {
                    self.ed.insert("\t");
                }
                self.after_edit();
            }
            Key::A if cmd => {
                // Selects everything but leaves the view where it is, as Hangul and Word do.
                self.ed.select_all();
                moved = false;
            }
            Key::Z if cmd && sh => {
                self.ed.redo();
            }
            Key::Z if cmd => {
                self.ed.undo();
            }
            Key::Y if cmd => {
                self.ed.redo();
            }
            // Alignment: Word's Ctrl+L/E/R/J and 한글's Ctrl+Shift+L/C/R/M.
            Key::L if cmd => self.ed.restyle_paras(&|p| p.align = Align::Left),
            Key::E if cmd && !sh => self.ed.restyle_paras(&|p| p.align = Align::Center),
            Key::C if cmd && sh => self.ed.restyle_paras(&|p| p.align = Align::Center),
            Key::R if cmd => self.ed.restyle_paras(&|p| p.align = Align::Right),
            Key::J if cmd && !sh => self.ed.restyle_paras(&|p| p.align = Align::Justify),
            Key::M if cmd && sh => self.ed.restyle_paras(&|p| p.align = Align::Justify),
            // Letter size: Word's Ctrl+] / Ctrl+[ (1pt) and Ctrl+Shift+> / < (list steps), 한글's Alt+Shift+E / R.
            Key::CloseBracket if cmd => self.step_size(true, true),
            Key::OpenBracket if cmd => self.step_size(false, true),
            Key::Period if cmd && sh => self.step_size(true, false),
            Key::Comma if cmd && sh => self.step_size(false, false),
            Key::E if m.alt && sh => self.step_size(true, true),
            Key::R if m.alt && sh => self.step_size(false, true),
            Key::Space if cmd => self.ed.clear_format(),
            Key::Escape if self.painter.is_some() => {
                self.painter = None;
                self.status.clear();
            }
            Key::F9 => self.open_hanja(),
            Key::F8 => self.fix_input_mode(),
            Key::T if cmd && sh => self.open_translate(),
            Key::B if cmd => self.toggle(|s| &mut s.bold),
            Key::I if cmd => self.toggle(|s| &mut s.italic),
            Key::U if cmd => self.toggle(|s| &mut s.underline),
            Key::S if cmd => self.save(sh),
            Key::P if cmd => self.export_pdf(true),
            Key::F | Key::H if cmd => {
                let sel = self.ed.selected_text();
                let q = if sel.is_empty() || sel.contains('\n') { self.find.as_ref().map(|f| f.0.clone()).unwrap_or_default() } else { sel };
                let r = self.find.as_ref().map(|f| f.1.clone()).unwrap_or_default();
                self.find = Some((q, r));
                self.focus_find = true;
            }
            Key::O if cmd => self.open_dialog(),
            Key::F7 => self.open_page_setup(),
            Key::N if cmd => self.new_doc(),
            Key::Plus | Key::Equals if cmd => self.zoom = (self.zoom * 1.1).min(5.0),
            Key::Minus if cmd => self.zoom = (self.zoom / 1.1).max(0.25),
            Key::Num0 if cmd => self.zoom = 1.0,
            _ => moved = false,
        }
        if moved {
            self.scroll_to_caret = true;
            self.blink = Instant::now();
        }
        let _ = ctx;
    }

    fn insert_run(&mut self, kind: RunKind) {
        // Through text insertion so the selection is replaced and undo works.
        self.ed.insert("\u{1}");
        let cs = self.ed.style_here();
        let path = self.ed.caret.path.clone();
        let off = self.ed.caret.off;
        if let Some(p) = self.ed.doc.para_mut(&path) {
            p.delete(off - 1, off);
            p.insert_run(off - 1, Run { kind, cs });
        }
        self.ed.version += 1;
    }

    fn toggle(&mut self, f: fn(&mut CharStyle) -> &mut bool) {
        let cur = *f(&mut self.ed.doc.char_styles[self.ed.style_shown()].clone());
        self.ed.restyle(&|s| *f(s) = !cur);
    }

    fn new_doc(&mut self) {
        self.new_tab(Document::blank(), String::new());
    }

    /// The row of document tabs.
    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let mut switch = None;
        let mut close = None;
        let n = self.tabs.len();
        let hovered_tab = std::cell::Cell::new(None::<usize>);
        egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(8.0);
                let mut rects = Vec::new();
                for i in 0..n {
                    let (name, dirty, path, format) = match &self.tabs[i] {
                        Some(t) => (Self::tab_name(&t.ed), t.ed.dirty, t.ed.doc.path.clone(), t.ed.doc.format),
                        None => (Self::tab_name(&self.ed), self.ed.dirty, self.ed.doc.path.clone(), self.ed.doc.format),
                    };
                    let active = i == self.cur;
                    let (outer, resp) = ui.allocate_exact_size(egui::vec2(196.0, 34.0), Sense::click());
                    rects.push(outer);
                    let rect = outer.shrink2(egui::vec2(3.0, 4.0));
                    if resp.hovered() {
                        hovered_tab.set(Some(i));
                    }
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
                    // File kind badge.
                    let badge = Rect::from_center_size(egui::pos2(rect.left() + 17.0, rect.center().y), egui::vec2(16.0, 16.0));
                    let (letter, col) = match format {
                        Some(Format::Docx) => ("W", Color32::from_rgb(52, 112, 220)),
                        Some(Format::Hwp | Format::Hwpx) => ("한", Color32::from_rgb(28, 150, 190)),
                        None => ("", Color32::from_rgb(96, 104, 116)),
                    };
                    let faded = if active || resp.hovered() { 1.0 } else { 0.7 };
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
                        close = Some(i);
                    } else if resp.clicked() {
                        switch = Some(i);
                    }
                    let tip = path.map(|p| p.display().to_string()).unwrap_or_else(|| "저장하지 않은 새 문서".into());
                    resp.on_hover_text(if dirty { format!("{tip}\n고친 내용을 아직 저장하지 않았습니다") } else { tip });
                    x_resp.on_hover_text("닫기 (Ctrl+W)");
                }
                // Thin dividers between tabs, hidden beside the active or pointed one.
                let hov = hovered_tab.get();
                for i in 1..n {
                    let near = |j: usize| j == self.cur || Some(j) == hov;
                    if !near(i) && !near(i - 1) {
                        let x = rects[i].left();
                        ui.painter().vline(x, rects[i].y_range().shrink(10.0), Stroke::new(1.0, theme::BORDER));
                    }
                }
                // New tab: a button as tall as the tabs, its "+" drawn crisp.
                ui.add_space(6.0);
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
                if resp.on_hover_text("새 문서 (Ctrl+N)").clicked() {
                    self.new_doc();
                }
            });
        });
        if let Some(i) = close {
            self.close_tab(i);
        } else if let Some(i) = switch {
            self.switch_to(i);
        }
    }

    /// A fresh document: top of page 1, keyboard on it, nothing half-typed.
    fn reset_view(&mut self) {
        self.textures.clear();
        self.laid = (0, String::new());
        self.preedit.clear();
        self.goal_x = None;
        self.dragging = false;
        self.scroll_to_caret = true;
        self.want_focus = true;
        self.relayout();
    }

    /// Puts letters still being composed by the input method into the text.
    fn commit_preedit(&mut self) {
        if !self.preedit.is_empty() {
            let t = std::mem::take(&mut self.preedit);
            self.ed.insert(&t);
            self.committed = Some(t);
            self.interrupt_ime = true;
            self.after_edit();
        }
    }

    /// One row that scrolls sideways, or (with "툴바 펼쳐 보기") rows that
    /// wrap; the box to switch shows when the row does not fit.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let show_toggle = self.toolbar_wrap || self.toolbar_overflow;
        // The arrow sits at a fixed place at the right end, worked out from the
        // panel alone (not from the buttons, whose width is unknown the first
        // frame), so it never moves; its place is kept even when hidden.
        let full = ui.available_rect_before_wrap();
        let arrow = Rect::from_min_size(egui::pos2(full.right() - 22.0, full.top()), egui::vec2(20.0, 66.0));
        let area = Rect::from_min_max(full.min, egui::pos2(full.right() - 26.0, full.bottom()));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::left_to_right(egui::Align::Min)));
        bar.set_clip_rect(area.intersect(ui.clip_rect()));
        if self.toolbar_wrap {
            bar.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(2.0, 4.0);
                self.toolbar_groups(ui);
            });
        } else {
            let out = egui::ScrollArea::horizontal().max_width(area.width()).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut bar, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    self.toolbar_groups(ui);
                });
            });
            self.toolbar_overflow = out.content_size.x > out.inner_rect.width() + 1.0;
        }
        let bottom = bar.min_rect().bottom().max(arrow.bottom());
        ui.advance_cursor_after_rect(Rect::from_min_max(full.min, egui::pos2(full.right(), bottom)));
        if show_toggle {
            // ⌄ unfolds the hidden buttons, ⌃ folds back to one row.
            let resp = ui.interact(arrow, egui::Id::new("toolbar-arrow"), Sense::click());
            let tip = if self.toolbar_wrap { "툴바 접기: 한 줄로 (넘치는 버튼은 옆으로 밀어서 봅니다)" } else { "툴바 펼쳐 보기: 창에 다 들어가지 않은 버튼을 다음 줄에 보여 줍니다" };
            let resp = resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(arrow, 4.0, theme::HOVER);
            }
            let c = arrow.center();
            let (dy, color) = (if self.toolbar_wrap { -3.0 } else { 3.0 }, if resp.hovered() { theme::TEXT } else { theme::TEXT_DIM });
            p.line_segment([c + egui::vec2(-5.0, -dy), c + egui::vec2(0.0, dy)], Stroke::new(1.8, color));
            p.line_segment([c + egui::vec2(0.0, dy), c + egui::vec2(5.0, -dy)], Stroke::new(1.8, color));
            if resp.clicked() {
                self.toolbar_wrap = !self.toolbar_wrap;
                self.toolbar_overflow = false;
            }
        }
    }

    fn toolbar_groups(&mut self, ui: &mut egui::Ui) {
        {
            {
                ui.add_space(4.0);
                group(ui, "파일", |ui| {
                    if tool_button(ui, Icon::New, "새 문서", "새 문서 (Ctrl+N)").clicked() {
                        self.new_doc();
                    }
                    if tool_button(ui, Icon::Open, "열기", "열기 (Ctrl+O)\nhwp · hwpx · docx").clicked() {
                        self.open_dialog();
                    }
                    let resp = tool_button(ui, Icon::Recent, "최근", "최근에 연 문서");
                    egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new("recent-files")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                        ui.set_min_width(320.0);
                        section_title(ui, "최근 문서");
                        let list: Vec<PathBuf> = self.recent_files.iter().filter(|p| p.exists()).cloned().collect();
                        if list.is_empty() {
                            ui.label(egui::RichText::new("아직 연 문서가 없습니다").color(theme::TEXT_DIM));
                        }
                        for p in list {
                            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let dir = p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
                            if ui.add(egui::Button::new(egui::RichText::new(name).color(theme::TEXT)).frame(false)).on_hover_text(&dir).clicked() {
                                self.open(p.clone());
                                ui.close();
                            }
                        }
                    });
                    if tool_button(ui, Icon::Save, "저장", "저장 (Ctrl+S)").clicked() {
                        self.save(false);
                    }
                    if tool_button(ui, Icon::SaveAs, "다른 이름", "다른 이름으로 저장 (Ctrl+Shift+S)\nhwpx · docx").clicked() {
                        self.save(true);
                    }
                    if tool_button(ui, Icon::Pdf, "PDF", "PDF로 저장 (보내기용)").clicked() {
                        self.export_pdf(false);
                    }
                    if tool_button(ui, Icon::Print, "인쇄", "인쇄 (Ctrl+P)\nPDF로 만들어 열어 줍니다. 열린 창에서 인쇄하세요").clicked() {
                        self.export_pdf(true);
                    }
                });
                group(ui, "편집", |ui| {
                    if tool_button(ui, Icon::Undo, "되돌리기", "되돌리기 (Ctrl+Z)").clicked() && self.ed.undo() {
                        self.after_edit();
                    }
                    if tool_button(ui, Icon::Redo, "다시", "다시 하기 (Ctrl+Y)").clicked() && self.ed.redo() {
                        self.after_edit();
                    }
                    if tool_button(ui, Icon::Find, "찾기", "찾기·바꾸기 (Ctrl+F)").clicked() {
                        self.open_find();
                    }
                    let on = self.painter.is_some();
                    let r = tool_button(ui, Icon::Painter, "모양 복사", "모양 복사: 지금 글자의 모양을 집어서, 다음에 끌어서 고른 글자에 입힙니다 (Esc: 그만두기)");
                    if on {
                        ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
                    }
                    if r.clicked() {
                        self.painter = if on { None } else { Some(self.ed.doc.char_styles[self.ed.style_shown()].clone()) };
                        self.status = if on { String::new() } else { "모양 복사: 모양을 입힐 글자를 끌어서 고르세요 (Esc: 그만두기)".into() };
                    }
                    if tool_button(ui, Icon::ClearFormat, "서식 지우기", "서식 지우기 (Ctrl+Space): 고른 글자를 기본 모양으로 (글꼴은 그대로)").clicked() {
                        self.ed.clear_format();
                    }
                });
                group(ui, "글자", |ui| self.char_group(ui));
                group(ui, "문단", |ui| self.para_group(ui));
                group(ui, "번역", |ui| {
                    if tool_button(ui, Icon::Translate, "번역", "번역 (Ctrl+Shift+T)\n고른 부분이나 문서 전체를 다른 언어로. 문서 전체의 맥락을 읽고 번역합니다\n(Gemini · DeepL · Claude · ChatGPT · 직접 지정 중에서 고름)").clicked() {
                        self.open_translate();
                    }
                    if tool_button(ui, Icon::Hanja, "한자", "한자로 바꾸기 (한자 키, F9)\n커서 앞 낱말·글자(또는 고른 글자)를 한자로, 한자는 한글로.\n영어 낱말은 한국어 낱말로 바꾼 뒤 한자로.").clicked() {
                        self.open_hanja();
                    }
                    if tool_button(ui, Icon::HanEng, "한/영", "한/영 고침 (F8): 한/영을 잘못 놓고 친 글자를 고칩니다\neogkr → 대학, ㅗ디ㅣㅐ → hello").clicked() {
                        self.fix_input_mode();
                    }
                });
                group(ui, "넣기", |ui| self.insert_group(ui));
                group(ui, "쪽", |ui| {
                    if tool_button(ui, Icon::PageSetup, "쪽 설정", "쪽 설정: 용지 크기, 방향, 여백 (F7)").clicked() {
                        self.open_page_setup();
                    }
                    if tool_button(ui, Icon::HeaderFooter, "머리말", "머리말·꼬리말·쪽 번호").clicked() {
                        self.hf_dlg = Some(self.ed.header_footer());
                    }
                });
            }
        }
    }

    fn doc_fonts(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for c in &self.ed.doc.char_styles {
            if v.len() < 12 && !c.font.is_empty() && !v.iter().any(|f| f.eq_ignore_ascii_case(&c.font)) {
                v.push(c.font.clone());
            }
        }
        v
    }

    fn set_font(&mut self, font: String) {
        self.ed.restyle(&|s| {
            s.font = font.clone();
            s.latin = font.clone();
        });
        self.scroll_to_caret = false;
    }

    fn open_find(&mut self) {
        if self.find.is_none() {
            let sel = self.ed.selected_text();
            self.find = Some((if sel.contains('\n') { String::new() } else { sel }, String::new()));
        }
        self.focus_find = true;
    }

    fn char_group(&mut self, ui: &mut egui::Ui) {
        let cs = self.ed.doc.char_styles[self.ed.style_shown()].clone();
        // Both rows are laid out on one grid so they start and end together:
        // row 2 = B I U S | x² x₂ | 글자 색 형광펜, row 1 = 글꼴, 크기, 가+ 가-.
        const SP: f32 = 2.0;
        const GAP: f32 = 8.0;
        let row2 = 6.0 * BTN.x + 3.0 * SP + GAP + SP + GAP + 2.0 * COLOR_W + SP;
        let size_w = 54.0;
        let font_w = row2 - size_w - 2.0 * BTN.x - 3.0 * SP;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SP;
                let in_doc = self.doc_fonts();
                if let Some(font) = self.picker.combo(ui, &mut self.fonts, &cs.font, &in_doc, egui::vec2(font_w, BTN.y)) {
                    self.set_font(font);
                }
                let sizes = [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 72.0];
                let mut pick = self.size_box(ui, &cs, &sizes, size_w);
                if size_step_button(ui, true, "글자 크게").clicked() {
                    pick = Some(sizes.iter().copied().find(|v| *v > cs.size + 0.05).unwrap_or(cs.size + 10.0));
                }
                if size_step_button(ui, false, "글자 작게").clicked() {
                    pick = Some(sizes.iter().rev().copied().find(|v| *v < cs.size - 0.05).unwrap_or((cs.size - 1.0).max(1.0)));
                }
                if let Some(v) = pick {
                    self.ed.restyle(&|s| s.size = v);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SP;
                let toggles: [(Deco, &str, fn(&mut CharStyle) -> &mut bool); 4] = [
                    (Deco::Bold, "진하게 (Ctrl+B)", |s| &mut s.bold),
                    (Deco::Italic, "기울임 (Ctrl+I)", |s| &mut s.italic),
                    (Deco::Underline, "밑줄 (Ctrl+U)", |s| &mut s.underline),
                    (Deco::Strike, "취소선", |s| &mut s.strike),
                ];
                for (deco, tip, get) in toggles {
                    let on = *get(&mut cs.clone());
                    if deco_button(ui, deco, on, tip).clicked() {
                        self.toggle(get);
                    }
                }
                ui.add_space(GAP);
                let sup = cs.vert > 0;
                let sub = cs.vert < 0;
                if deco_button(ui, Deco::Sup, sup, "위 첨자").clicked() {
                    self.ed.restyle(&|s| s.vert = if sup { 0 } else { 1 });
                }
                if deco_button(ui, Deco::Sub, sub, "아래 첨자").clicked() {
                    self.ed.restyle(&|s| s.vert = if sub { 0 } else { -1 });
                }
                ui.add_space(GAP);
                if let Some(col) = color_button(ui, Ink::Text, &mut self.pen_text, &mut self.recent_colors, &mut self.my_colors, Some(cs.color), "글자 색") {
                    let col = col.unwrap_or(Color(0, 0, 0));
                    self.ed.restyle(&|s| s.color = col);
                }
                if let Some(col) = color_button(ui, Ink::Marker, &mut self.pen_marker, &mut self.recent_colors, &mut self.my_colors, cs.highlight, "형광펜") {
                    self.ed.restyle(&|s| s.highlight = col);
                }
            });
        });
    }

    /// The size field and its list as one box: type a number, or ▾ for the list.
    fn size_box(&mut self, ui: &mut egui::Ui, cs: &CharStyle, sizes: &[f32], w: f32) -> Option<f32> {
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
            self.size_text = trim_num(cs.size);
        }
        // Its own child area, so the field can't take more room than the box gives it.
        let line = Rect::from_center_size(field.center() - egui::vec2(0.0, 4.0), egui::vec2(field.width() - 4.0, 18.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(line).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let r = child
            .add(egui::TextEdit::singleline(&mut self.size_text).id(egui::Id::new("size")).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(line.width()).horizontal_align(egui::Align::Center).font(egui::FontId::proportional(13.5)))
            .on_hover_text("글자 크기 (pt)");
        let mut pick = None;
        if r.lost_focus() {
            // Escape cancels; an unchanged number changes nothing.
            let escaped = ui.input(|i| i.key_pressed(Key::Escape));
            if let Ok(v) = self.size_text.trim().parse::<f32>()
                && !escaped
                && (v.clamp(1.0, 400.0) - cs.size).abs() > 0.001
            {
                pick = Some(v.clamp(1.0, 400.0));
            }
            self.size_text = trim_num(cs.size);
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
                    let cur = (cs.size - v).abs() < 0.05;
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

    fn para_group(&mut self, ui: &mut egui::Ui) {
        let ps = self.ed.doc.para_styles.get(self.ed.para_style_here()).cloned().unwrap_or_default();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (a, icon, tip) in [(Align::Left, Icon::AlignLeft, "왼쪽 정렬 (Ctrl+L, Ctrl+Shift+L)"), (Align::Center, Icon::AlignCenter, "가운데 정렬 (Ctrl+E, Ctrl+Shift+C)"), (Align::Right, Icon::AlignRight, "오른쪽 정렬 (Ctrl+R, Ctrl+Shift+R)"), (Align::Justify, Icon::AlignJustify, "양쪽 정렬 (Ctrl+J, Ctrl+Shift+M)")] {
                    if small_icon(ui, icon, ps.align == a, tip).clicked() {
                        self.ed.restyle_paras(&|p| p.align = a);
                    }
                }
                let mark = self.ed.doc.para(&self.ed.caret.path).and_then(|p| crate::entities::editor::list_mark(&p.plain_text())).map(|m| m.0);
                if small_icon(ui, Icon::Bullets, mark == Some(ListKind::Bullet), "글머리표 (•)").clicked() {
                    self.ed.toggle_list(ListKind::Bullet);
                    self.after_edit();
                }
                if small_icon(ui, Icon::Numbering, mark == Some(ListKind::Number), "문단 번호 (1. 2. 3.)").clicked() {
                    self.ed.toggle_list(ListKind::Number);
                    self.after_edit();
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let cur = match ps.line {
                    LineSpacing::Percent(p) => format!("{}%", trim_num(p)),
                    LineSpacing::Multiple(m) => format!("{}배", trim_num(m)),
                    LineSpacing::Exactly(v) => format!("고정 {}pt", trim_num(v)),
                    LineSpacing::AtLeast(v) => format!("최소 {}pt", trim_num(v)),
                };
                let mut pick = None;
                egui::ComboBox::from_id_salt("linesp").width(84.0).selected_text(format!("줄 {cur}")).show_ui(ui, |ui| {
                    for p in [100.0, 130.0, 160.0, 180.0, 200.0, 250.0, 300.0] {
                        if ui.selectable_label(matches!(ps.line, LineSpacing::Percent(x) if (x - p).abs() < 0.5), format!("{p}%")).clicked() {
                            pick = Some(p);
                        }
                    }
                })
                .response
                .on_hover_text("줄 간격");
                if let Some(p) = pick {
                    self.ed.restyle_paras(&|s| s.line = LineSpacing::Percent(p));
                }
                let kind = self.ed.para_kind_here();
                let mut pick_kind = None;
                egui::ComboBox::from_id_salt("parakind").width(64.0).selected_text(kind.map(|k| crate::entities::editor::PARA_KINDS[k].0).unwrap_or("모양")).show_ui(ui, |ui| {
                    for (i, k) in crate::entities::editor::PARA_KINDS.iter().enumerate() {
                        if ui.selectable_label(kind == Some(i), egui::RichText::new(k.0).size(11.0 + k.1 * 0.25).strong()).clicked() {
                            pick_kind = Some(i);
                        }
                    }
                })
                .response
                .on_hover_text("문단 모양: 본문, 제목 1·2·3");
                if let Some(k) = pick_kind {
                    self.ed.set_para_kind(k);
                }
                if small_icon(ui, Icon::IndentLess, false, "들여쓰기 줄이기 (왼쪽 여백 10pt 줄임)").clicked() {
                    self.ed.restyle_paras(&|s| s.left = (s.left - 10.0).max(0.0));
                }
                if small_icon(ui, Icon::IndentMore, false, "들여쓰기 늘리기 (왼쪽 여백 10pt 늘림)").clicked() {
                    self.ed.restyle_paras(&|s| s.left += 10.0);
                }
            });
        });
    }

    fn insert_group(&mut self, ui: &mut egui::Ui) {
        let resp = tool_button(ui, Icon::Table, "표", "표 만들기와 고치기");
        egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new("table-menu")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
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
                self.ed.insert_table(hr, hc);
                self.after_edit();
                ui.close();
            }
            // Bigger than the grid: type the size.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_sized([58.0, 26.0], egui::DragValue::new(&mut self.new_table.0).range(1..=200).suffix(" 줄"));
                ui.label(egui::RichText::new("×").color(theme::TEXT_DIM));
                ui.add_sized([58.0, 26.0], egui::DragValue::new(&mut self.new_table.1).range(1..=60).suffix(" 칸"));
                let w = ui.available_width();
                if ui.add_sized([w, 26.0], egui::Button::new(egui::RichText::new("만들기").color(Color32::WHITE)).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT))).clicked() {
                    self.ed.insert_table(self.new_table.0, self.new_table.1);
                    self.after_edit();
                    ui.close();
                }
            });
            ui.separator();
            section_title(ui, "표 고치기");
            let inside = self.ed.in_table();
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
                    f(&mut self.ed);
                    self.scroll_to_caret = true;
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
        });
        if tool_button(ui, Icon::Picture, "그림", "그림 넣기 (png, jpg, bmp, gif)").clicked() {
            self.insert_picture();
        }
        if tool_button(ui, Icon::AddPage, "쪽 추가", "쪽 추가: 지금 쪽 바로 뒤에 빈 쪽을 넣고 그리로 갑니다\n(지금 쪽의 글은 그대로)").clicked() {
            self.add_page();
        }
        if tool_button(ui, Icon::PageBreak, "쪽 나눔", "쪽 나누기: 여기서 다음 쪽으로 넘기기 (Ctrl+Enter)").clicked() {
            self.page_break();
        }
        let resp = tool_button(ui, Icon::Symbol, "기호", "특수 문자: 기호, 원 숫자, 단위 넣기");
        egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new("symbols")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            if let Some(t) = symbol_panel(ui, &mut self.symbol_tab, &mut self.recent_symbols) {
                self.ed.insert(&t);
                self.after_edit();
                self.doc_focus = true;
            }
        });
        let resp = tool_button(ui, Icon::Date, "날짜", "오늘 날짜·지금 시각 넣기");
        egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new("dates")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            if let Some(t) = date_panel(ui) {
                self.ed.insert(&t);
                self.after_edit();
                self.doc_focus = true;
                ui.close();
            }
        });
    }

    fn open_page_setup(&mut self) {
        let page = self.ed.doc.sections[self.ed.caret.path.0[0]].page.clone();
        self.page_dlg = Some(PageDlg::from_page(&page));
    }

    /// The 쪽 설정 window: paper, direction, margins, with a preview.
    fn page_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.page_dlg.take() else { return };
        let several = self.ed.doc.sections.len() > 1;
        let mut done: Option<bool> = None;
        egui::Modal::new(egui::Id::new("page-setup")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(egui::RichText::new("쪽 설정").heading().color(theme::TEXT));
            ui.add_space(12.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                page_preview(ui, &d);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    section_title(ui, "용지");
                    ui.horizontal(|ui| {
                        let name = d.paper_name();
                        egui::ComboBox::from_id_salt("paper").width(150.0).selected_text(name.clone()).show_ui(ui, |ui| {
                            for (n, w, h) in PAPERS {
                                if ui.selectable_label(name == n, format!("{n}  ({} × {} mm)", trim_num(w), trim_num(h))).clicked() {
                                    let land = d.w > d.h;
                                    (d.w, d.h) = if land { (h, w) } else { (w, h) };
                                }
                            }
                        });
                        // 세로 / 가로 as a two-part switch.
                        for (land, label) in [(false, "세로"), (true, "가로")] {
                            let on = (d.w > d.h) == land;
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(48.0, 24.0), Sense::click());
                            let p = ui.painter();
                            p.rect_filled(r, 4.0, if on { theme::ACCENT_DIM } else if resp.hovered() { theme::HOVER } else { Color32::from_rgb(40, 44, 51) });
                            if on {
                                p.rect_stroke(r, 4.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
                            }
                            p.text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.5), if on { Color32::WHITE } else { theme::TEXT });
                            if resp.clicked() && !on {
                                std::mem::swap(&mut d.w, &mut d.h);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    section_title(ui, "여백 (mm)");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (name, m) in MARGIN_PRESETS {
                            let on = d.margins() == m;
                            let resp = ui.add(egui::Button::new(egui::RichText::new(name).size(12.0).color(if on { Color32::WHITE } else { theme::TEXT })).fill(if on { theme::ACCENT_DIM } else { Color32::from_rgb(40, 44, 51) }).stroke(Stroke::new(1.0, if on { theme::ACCENT } else { theme::BORDER })).min_size(egui::vec2(0.0, 24.0)));
                            let resp = resp.on_hover_text(format!("위 {} · 아래 {} · 왼쪽 {} · 오른쪽 {}", trim_num(m[0]), trim_num(m[1]), trim_num(m[2]), trim_num(m[3])));
                            if resp.clicked() {
                                [d.top, d.bottom, d.left, d.right] = m;
                            }
                        }
                    });
                    egui::Grid::new("margins").num_columns(4).spacing(egui::vec2(8.0, 6.0)).show(ui, |ui| {
                        let mut field = |ui: &mut egui::Ui, label: &str, v: &mut f32, max: f32| {
                            ui.label(egui::RichText::new(label).color(theme::TEXT_DIM));
                            ui.add_sized([64.0, 22.0], egui::DragValue::new(v).range(0.0..=max).speed(0.5).max_decimals(1));
                        };
                        field(ui, "위", &mut d.top, d.h * 0.4);
                        field(ui, "아래", &mut d.bottom, d.h * 0.4);
                        ui.end_row();
                        field(ui, "왼쪽", &mut d.left, d.w * 0.4);
                        field(ui, "오른쪽", &mut d.right, d.w * 0.4);
                        ui.end_row();
                        field(ui, "머리말", &mut d.header, d.h * 0.3);
                        field(ui, "꼬리말", &mut d.footer, d.h * 0.3);
                        ui.end_row();
                    });
                    if several {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut d.all, false, "이 구역만");
                            ui.radio_value(&mut d.all, true, "문서 전체");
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
                ui.label(egui::RichText::new(format!("글 쓰는 폭 {} × {} mm", trim_num((d.w - d.left - d.right).max(0.0)), trim_num((d.h - d.top - d.bottom).max(0.0)))).size(11.5).color(theme::TEXT_DIM));
            });
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            done = Some(false);
        }
        match done {
            Some(true) => {
                let page = d.to_page();
                self.ed.set_page(page, d.all || !several);
                self.after_edit();
                self.want_focus = true;
            }
            Some(false) => self.want_focus = true,
            None => self.page_dlg = Some(d),
        }
    }

    fn insert_picture(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("그림", &["png", "jpg", "jpeg", "bmp", "gif"]).pick_file() else { return };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("그림을 읽지 못했습니다: {e}");
                return;
            }
        };
        let reader = match image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format() {
            Ok(r) => r,
            Err(e) => {
                self.status = format!("그림을 읽지 못했습니다: {e}");
                return;
            }
        };
        let ext = match reader.format() {
            Some(image::ImageFormat::Png) => "png",
            Some(image::ImageFormat::Jpeg) => "jpg",
            Some(image::ImageFormat::Bmp) => "bmp",
            Some(image::ImageFormat::Gif) => "gif",
            _ => {
                self.status = "png, jpg, bmp, gif 그림만 넣을 수 있습니다".into();
                return;
            }
        };
        let Ok((pw, ph)) = reader.into_dimensions() else {
            self.status = "그림 크기를 알 수 없습니다".into();
            return;
        };
        // Pixels at 96 dpi, made smaller to fit the text width and most of a page.
        let (mut w, mut h) = (pw as f32 * 0.75, ph as f32 * 0.75);
        let page = &self.ed.doc.sections[self.ed.caret.path.0[0]].page;
        let max_h = (page.height - page.top - page.bottom) * 0.8;
        let k = (self.ed.room_here() / w).min(max_h / h).min(1.0);
        w *= k;
        h *= k;
        let i = self.ed.insert_picture(bytes, ext, w.max(1.0), h.max(1.0));
        // An undo may have dropped a picture that had this number.
        self.renderer.forget_image(i);
        self.after_edit();
        self.want_focus = true;
    }

    /// 쪽 추가: an empty page right after the caret's page.
    fn add_page(&mut self) {
        let here = self.layout.caret(&self.ed.caret.path, self.ed.caret.off).map(|c| c.0).unwrap_or(0);
        // Where the next page's body text begins, if there is a next page.
        let next = self.layout.lines.iter().find(|l| l.page == here + 1 && l.path.0.get(1).is_some_and(|&b| b < usize::MAX - 2)).map(|l| Pos { path: l.path.clone(), off: l.start });
        self.ed.add_page(next);
        self.after_edit();
        self.status = format!("{}쪽 뒤에 빈 쪽을 넣었습니다", here + 1);
        self.doc_focus = true;
    }

    fn page_break(&mut self) {
        if self.ed.page_break() {
            self.after_edit();
        } else {
            self.status = "표 안에서는 쪽을 나눌 수 없습니다".into();
        }
        self.doc_focus = true;
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let page = self.layout.caret(&self.ed.caret.path, self.ed.caret.off).map(|c| c.0 + 1).unwrap_or(1);
            ui.label(egui::RichText::new(format!("{} / {}쪽", page, self.layout.pages.len())).color(theme::TEXT));
            let fmt = self.ed.doc.path.as_ref().and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "새 문서".into());
            ui.label(egui::RichText::new(fmt).color(theme::TEXT_DIM));
            if self.ed.dirty {
                ui.label(egui::RichText::new("● 고침").color(theme::ACCENT)).on_hover_text("저장하지 않은 내용이 있습니다");
            }
            let count = self.letter_count();
            ui.label(egui::RichText::new(count).color(theme::TEXT_DIM));
            if !self.status.is_empty() {
                ui.label(egui::RichText::new(&self.status).color(theme::WARN));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if small_icon(ui, Icon::Plus, false, "확대 (Ctrl++)").clicked() {
                    self.zoom = (self.zoom * 1.1).min(5.0);
                }
                let mut pct = self.zoom * 100.0;
                if ui.add(egui::Slider::new(&mut pct, 25.0..=500.0).logarithmic(true).show_value(false).trailing_fill(true)).changed() {
                    self.zoom = pct / 100.0;
                }
                if small_icon(ui, Icon::Minus, false, "축소 (Ctrl+-)").clicked() {
                    self.zoom = (self.zoom / 1.1).max(0.25);
                }
                if ui.add(egui::Button::new(format!("{:.0}%", self.zoom * 100.0)).frame(false).min_size(egui::vec2(44.0, 0.0))).on_hover_text("100%로").clicked() {
                    self.zoom = 1.0;
                }
            });
        });
    }

    fn pages(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let s = self.scale();
        let total_h: f32 = self.layout.pages.iter().map(|p| p.height * s + GAP).sum::<f32>() + GAP;
        let max_w = self.layout.pages.iter().map(|p| p.width * s).fold(0.0, f32::max) + 2.0 * GAP;
        let id = egui::Id::new("document");
        let caret_rect = self.caret_screen();
        self.view_h = ui.available_height();
        // Ctrl+wheel (and pinch) zoom the pages, keeping the point under the
        // pointer where it is.
        let zd = ctx.input(|i| i.zoom_delta());
        let mut zoom_at: Option<(Pos2, f32)> = None;
        if zd != 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
            let old = self.zoom;
            self.zoom = (self.zoom * zd).clamp(0.25, 5.0);
            if let Some(p) = ctx.pointer_hover_pos() {
                zoom_at = Some((p, self.zoom / old));
            }
        }
        let s = self.scale();
        let mut scroll = egui::ScrollArea::both().id_salt(("pages", self.uid)).auto_shrink([false, false]);
        if let Some((p, k)) = zoom_at
            && let Some(st) = egui::scroll_area::State::load(ctx, ui.make_persistent_id(egui::Id::new(("pages", self.uid))))
        {
            let top = ui.max_rect().min;
            let off = st.offset();
            let local = p - top;
            scroll = scroll.scroll_offset(((off + local) * k - local).max(Vec2::ZERO));
        }
        if self.scroll_to_caret {
            // Done below with scroll_to_rect, once page rects are known.
            scroll = scroll.animated(false);
        }
        scroll.show(ui, |ui| {
            let avail = ui.available_width().max(max_w);
            let (area, resp) = ui.allocate_exact_size(Vec2::new(avail, total_h), Sense::click_and_drag());
            let resp = ui.interact(area, id, Sense::click_and_drag());
            if resp.clicked() || resp.drag_started() {
                resp.request_focus();
            }
            if resp.has_focus() {
                ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false }));
            }
            let painter = ui.painter_at(ui.clip_rect());
            let mut y = area.top() + GAP;
            self.page_rects.clear();
            let ppp = ctx.pixels_per_point();
            let clip = ui.clip_rect();
            for (i, page) in self.layout.pages.iter().enumerate() {
                let w = page.width * s;
                let h = page.height * s;
                let x = area.left() + (avail - w) / 2.0;
                let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
                self.page_rects.push(r);
                y += h + GAP;
                if !r.intersects(clip) {
                    // Pages well out of view give their memory back.
                    if !r.intersects(clip.expand(clip.height() * 2.0)) {
                        self.textures[i] = None;
                    }
                    continue;
                }
                for (k, a) in [(6.0, 14u8), (4.0, 22), (2.0, 34)] {
                    painter.rect_filled(r.expand(k).translate(Vec2::new(0.0, k * 0.6)), k, Color32::from_black_alpha(a));
                }
                // Within the graphics card's largest texture.
                let max_side = ctx.input(|i| i.max_texture_side) as f32;
                let want = (s * ppp).min(max_side / page.width.max(page.height).max(1.0));
                let stale = match &self.textures[i] {
                    Some(t) => t.version != self.laid.0 || (t.scale - want).abs() > 0.01 || t.version == 0,
                    None => true,
                };
                if stale {
                    let pm = self.renderer.page(if self.preedit.is_empty() { &self.ed.doc } else { &self.ed.doc }, &self.fonts, page, want);
                    let img = egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data());
                    let tex = ctx.load_texture(format!("page{i}"), img, egui::TextureOptions::LINEAR);
                    self.textures[i] = Some(PageTex { tex, scale: want, version: self.laid.0 });
                }
                if let Some(t) = &self.textures[i] {
                    painter.image(t.tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
            }
            // Selection highlight.
            if let Some((a, b)) = self.ed.selection() {
                let paths = self.ed.paths().to_vec();
                let index: std::collections::HashMap<&ParaPath, usize> = paths.iter().enumerate().map(|(i, p)| (p, i)).collect();
                let ia = index.get(&a.path).copied().unwrap_or(0);
                let ib = index.get(&b.path).copied().unwrap_or(0);
                for l in &self.layout.lines {
                    let Some(&pi) = index.get(&l.path) else { continue };
                    if pi < ia || pi > ib {
                        continue;
                    }
                    let from = if pi == ia { a.off.max(l.start) } else { l.start };
                    let to = if pi == ib { b.off.min(l.end) } else { l.end };
                    if from > to || (from == to && pi == ib) {
                        continue;
                    }
                    let Some(pr) = self.page_rects.get(l.page) else { continue };
                    let x1 = l.xs[from - l.start];
                    let x2 = l.xs[(to - l.start).min(l.xs.len() - 1)] + if to == l.end && pi != ib { 4.0 } else { 0.0 };
                    let rr = Rect::from_min_max(pr.min + Vec2::new(x1 * s, l.y * s), pr.min + Vec2::new(x2 * s, (l.y + l.h) * s));
                    painter.rect_filled(rr, 0.0, Color32::from_rgba_unmultiplied(60, 120, 230, 70));
                }
            }
            // Caret.
            let focused = resp.has_focus();
            if let Some(cr) = self.caret_screen() {
                let on = (self.blink.elapsed().as_millis() / 530) % 2 == 0;
                if (focused && (on || !self.preedit.is_empty())) || self.capture.is_some() {
                    painter.line_segment([cr.center_top(), cr.center_bottom()], Stroke::new(1.5, Color32::BLACK));
                }
                if focused {
                    let to_global = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
                    ui.output_mut(|o| {
                        o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Normal, rect: to_global * area, cursor_rect: to_global * cr, should_interrupt_composition: std::mem::take(&mut self.interrupt_ime) });
                    });
                }
                if self.scroll_to_caret {
                    ui.scroll_to_rect(cr.expand(30.0), None);
                    self.scroll_to_caret = false;
                }
            }
            if focused {
                ctx.request_repaint_after(std::time::Duration::from_millis(530));
            }
            // A selected picture: a frame, and a handle at its corner to resize it.
            if let Some((ppath, poff)) = self.selected_picture()
                && let Some((page, b)) = self.picture_box(&ppath, poff)
                && let Some(pr) = self.page_rects.get(page).copied()
            {
                let sr = Rect::from_min_max(pr.min + b.min.to_vec2() * s, pr.min + b.max.to_vec2() * s);
                painter.rect_stroke(sr, 0.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Outside);
                let hr = Rect::from_center_size(sr.right_bottom(), Vec2::splat(10.0));
                let h = ui.interact(hr, id.with("pic-handle"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeNwSe);
                painter.rect_filled(hr, 2.0, Color32::WHITE);
                painter.rect_stroke(hr, 2.0, Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
                if h.drag_started() {
                    self.pic_drag = Some((ppath.clone(), poff, b.height() / b.width().max(1.0), true));
                }
                if h.dragged()
                    && let Some(p) = h.interact_pointer_pos()
                    && let Some((dp, doff, aspect, first)) = self.pic_drag.clone()
                {
                    // Not wider than the text (or cell) it sits in.
                    let room = self.ed.room_here();
                    let w = ((p.x - sr.left()) / s).clamp(8.0, room);
                    self.ed.set_picture_size(&dp, doff, w, w * aspect, first);
                    self.pic_drag = Some((dp, doff, aspect, false));
                }
                if h.drag_stopped() {
                    self.pic_drag = None;
                }
            }
            // Mouse.
            if let Some(pos) = resp.interact_pointer_pos()
                && self.pic_drag.is_none()
            {
                let shift = ui.input(|i| i.modifiers.shift);
                if resp.drag_started() || resp.clicked() || (resp.dragged() && self.dragging) {
                    if let Some((pi, pr)) = self.page_rects.iter().enumerate().min_by(|a, b| dist(a.1, pos).total_cmp(&dist(b.1, pos))) {
                        // A drag starts where the button went down, not where it was first noticed.
                        if resp.drag_started() && !shift
                            && let Some(o) = ui.input(|i| i.pointer.press_origin())
                            && let Some((opi, opr)) = self.page_rects.iter().enumerate().min_by(|a, b| dist(a.1, o).total_cmp(&dist(b.1, o)))
                            && let Some((path, off)) = self.layout.hit(opi, (o.x - opr.left()) / s, (o.y - opr.top()) / s)
                        {
                            self.ed.set_caret(Pos { path, off }, false);
                        }
                        let (x, yy) = ((pos.x - pr.left()) / s, (pos.y - pr.top()) / s);
                        if let Some(li) = self.layout.hit_line(pi, x, yy) {
                            let extend = resp.dragged() || shift;
                            let off = self.layout.lines[li].offset_at(x);
                            self.place(li, off, extend);
                            self.goal_x = None;
                            self.blink = Instant::now();
                            // A click on a picture selects it.
                            if resp.clicked() && !shift {
                                let path = self.layout.lines[li].path.clone();
                                for o in [off, off.saturating_sub(1)] {
                                    if let Some((pg, b)) = self.picture_box(&path, o)
                                        && pg == pi
                                        && b.contains(Pos2::new(x, yy))
                                    {
                                        self.ed.set_caret(Pos { path: path.clone(), off: o }, false);
                                        self.ed.set_caret(Pos { path: path.clone(), off: o + 1 }, true);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    self.dragging = resp.dragged() || resp.drag_started();
                }
                if resp.triple_clicked() {
                    self.select_paragraph();
                } else if resp.double_clicked() {
                    self.select_word();
                }
            }
            if resp.drag_stopped() {
                self.dragging = false;
            }
            // 모양 복사: the style picked up goes on what was just selected.
            if (resp.drag_stopped() || resp.double_clicked() || resp.triple_clicked())
                && self.ed.selection().is_some()
                && let Some(st) = self.painter.take()
            {
                self.ed.paint_style(&st);
                self.status.clear();
            }
            if focused && !self.confirm_close && !self.confirm_lossy && !self.choose_format && self.page_dlg.is_none() && self.hf_dlg.is_none() && self.recover.is_empty() && self.hanja_pick.is_none() && self.tr.is_none() && !self.picker.is_open() {
                self.handle_keys(ctx);
            }
        });
        let _ = caret_rect;
    }

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let Some((mut q, mut r)) = self.find.clone() else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            let ir = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover()).0;
            icons::paint(ui.painter(), ir, Icon::Find, theme::TEXT_DIM, theme::ACCENT);
            let qe = ui.add(egui::TextEdit::singleline(&mut q).desired_width(200.0).hint_text("찾을 말"));
            if self.focus_find {
                qe.request_focus();
                self.focus_find = false;
            }
            let enter = qe.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("다음 찾기").clicked() || enter {
                if !self.ed.find_next(&q) {
                    self.status = format!("'{q}'을(를) 찾지 못했습니다");
                } else {
                    self.status.clear();
                    self.scroll_to_caret = true;
                }
                if enter {
                    qe.request_focus();
                }
            }
            if ui.button("이전 찾기").clicked() {
                if !self.ed.find_prev(&q) {
                    self.status = format!("'{q}'을(를) 찾지 못했습니다");
                } else {
                    self.status.clear();
                    self.scroll_to_caret = true;
                }
            }
            ui.separator();
            let re = ui.add(egui::TextEdit::singleline(&mut r).desired_width(200.0).hint_text("바꿀 말"));
            let enter_r = re.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button("바꾸기").clicked() || enter_r {
                self.ed.replace_next(&q, &r);
                self.scroll_to_caret = true;
                if enter_r {
                    re.request_focus();
                }
            }
            if ui.button("모두 바꾸기").clicked() {
                let n = self.ed.replace_all(&q, &r);
                self.status = format!("{n}곳을 바꿨습니다");
            }
            let esc = ui.input(|i| i.key_pressed(Key::Escape)) && !self.picker.is_open() && !self.confirm_close && !egui::Popup::is_any_open(ui.ctx());
            if ui.button("닫기").clicked() || esc {
                close = true;
            }
        });
        self.find = if close { None } else { Some((q, r)) };
        if close {
            ui.memory_mut(|m| m.request_focus(egui::Id::new("document")));
        }
    }

    fn select_paragraph(&mut self) {
        let path = self.ed.caret.path.clone();
        let n = self.ed.doc.para(&path).map(Para::len).unwrap_or(0);
        self.ed.set_caret(Pos { path: path.clone(), off: 0 }, false);
        self.ed.set_caret(Pos { path, off: n }, true);
    }

    fn select_word(&mut self) {
        let Some(p) = self.ed.doc.para(&self.ed.caret.path) else { return };
        let chars: Vec<char> = p.plain_text().chars().collect();
        let off = self.ed.caret.off.min(chars.len());
        let word = |c: char| c.is_alphanumeric();
        let mut a = off;
        while a > 0 && word(chars[a - 1]) {
            a -= 1;
        }
        let mut b = off;
        while b < chars.len() && word(chars[b]) {
            b += 1;
        }
        let path = self.ed.caret.path.clone();
        self.ed.set_caret(Pos { path: path.clone(), off: a }, false);
        self.ed.set_caret(Pos { path, off: b }, true);
    }

    fn title(&self) -> String {
        let name = self.ed.doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into());
        format!("{}{} — 뚝딱문서", if self.ed.dirty { "* " } else { "" }, name)
    }
}

fn dist(r: &Rect, p: Pos2) -> f32 {
    let dx = if p.x < r.left() { r.left() - p.x } else if p.x > r.right() { p.x - r.right() } else { 0.0 };
    let dy = if p.y < r.top() { r.top() - p.y } else if p.y > r.bottom() { p.y - r.bottom() } else { 0.0 };
    dx + dy
}

fn trim_num(v: f32) -> String {
    let s = format!("{v:.1}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn skipped_message(d: &Document) -> String {
    if d.skipped.is_empty() {
        return String::new();
    }
    let v: Vec<String> = d.skipped.iter().map(|(n, c)| format!("{n} {c}개")).collect();
    format!("아직 그대로 보여주지 못하는 것: {}", v.join(", "))
}

impl eframe::App for App {
    /// `--capture` checks: TTDOC_POINTER=x,y puts the mouse there.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.capture.is_some()
            && let Ok(v) = std::env::var("TTDOC_POINTER")
            && let Some((x, y)) = v.split_once(',')
            && let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>())
        {
            raw.events.push(egui::Event::PointerMoved(egui::pos2(x, y)));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        // Checking runs leave the user's settings alone.
        if self.capture.is_some() {
            return;
        }
        storage.set_string("font_favorites", self.picker.saved());
        storage.set_string("my_colors", hex_list(&self.my_colors));
        storage.set_string("recent_symbols", self.recent_symbols.join("\u{1f}"));
        storage.set_string("recent_colors", hex_list(&self.recent_colors));
        storage.set_string("translate_setups", save_setups(&self.setups));
        storage.set_string("toolbar_wrap", if self.toolbar_wrap { "1" } else { "0" }.into());
        storage.set_string("translate_service", self.service.id().to_string());
        storage.set_string("translate_lang", self.translate_lang.to_string());
        storage.set_string("recent_files", self.recent_files.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\u{1f}"));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Files dropped on the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        for p in dropped {
            self.open(p);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && !self.confirm_close && let Some(i) = self.first_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.switch_to(i);
            self.pending = Some(Pending::Close);
            self.confirm_close = true;
        }
        // A click anywhere while a syllable is being composed finishes it where it is.
        if !self.preedit.is_empty() && ctx.input(|i| i.pointer.any_pressed()) {
            self.commit_preedit();
        }
        // The 한자 key: the Korean input method takes it before the program sees
        // it, so ask Windows whether it went down. A syllable still being
        // composed is finished first, so the input method's own list stays shut.
        if hanja_key_pressed()
            && ctx.input(|i| i.viewport().focused) != Some(false)
            && ctx.memory(|m| m.has_focus(egui::Id::new("document")))
            && self.hanja_pick.is_none()
        {
            self.commit_preedit();
            self.open_hanja();
        }
        if std::mem::take(&mut self.want_focus) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("document")));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
        self.frames += 1;
        if self.frames == 3 && self.capture.is_some() {
            // Screenshots for checking are not about recovery copies.
            self.recover.clear();
            // For checking the font pickers in screenshots.
            match std::env::var("TTDOC_SHOW").as_deref() {
                Ok("fontwin") => self.picker.open_window(),
                Ok("wrap") => self.toolbar_wrap = true,
                Ok("onerow") => self.toolbar_wrap = false,
                Ok("fontmenu") => egui::Popup::open_id(&ctx, egui::Id::new("font-menu")),
                Ok("confirm") => {
                    self.ed.insert("고친 내용");
                    self.pending = Some(Pending::Close);
                    self.confirm_close = true;
                }
                Ok("savekind") => {
                    self.ed.insert("고친 내용");
                    self.choose_format = true;
                }
                Ok("colors") => egui::Popup::open_id(&ctx, egui::Id::new("ink-text").with("pop")),
                Ok("mycolors") => {
                    self.my_colors = parse_colors("C00000,2F5597,548235,BF9000,7030A0");
                    egui::Popup::open_id(&ctx, egui::Id::new("ink-text").with("pop"));
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("ink-text").with("more"), true));
                }
                Ok("picture") => {
                    // TTDOC_PIC=<png>: put that picture in, as the 그림 button would.
                    if let Ok(f) = std::env::var("TTDOC_PIC")
                        && let Ok(b) = std::fs::read(f)
                    {
                        self.ed.insert("그림 앞 ");
                        self.ed.insert_picture(b, "png", 200.0, 120.0);
                        self.ed.insert(" 그림 뒤");
                    }
                }
                Ok("table") => egui::Popup::open_id(&ctx, egui::Id::new("table-menu")),
                Ok("page") => self.open_page_setup(),
                Ok("pageapply") => {
                    self.ed.insert("가로 용지에 좁은 여백으로 바꾼 쪽입니다. ".repeat(12).as_str());
                    let mut d = PageDlg::from_page(&self.ed.doc.sections[0].page);
                    std::mem::swap(&mut d.w, &mut d.h);
                    [d.top, d.bottom, d.left, d.right] = MARGIN_PRESETS[2].1;
                    self.ed.set_page(d.to_page(), true);
                }
                Ok("symbols") => egui::Popup::open_id(&ctx, egui::Id::new("symbols")),
                Ok("dates") => egui::Popup::open_id(&ctx, egui::Id::new("dates")),
                Ok("colormore") => {
                    egui::Popup::open_id(&ctx, egui::Id::new("ink-text").with("pop"));
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("ink-text").with("more"), true));
                }
                Ok("markers") => egui::Popup::open_id(&ctx, egui::Id::new("ink-marker").with("pop")),
                Ok("tabs") => {
                    for p in std::env::var("TTDOC_OPEN2").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
                        self.open(PathBuf::from(p));
                    }
                    self.new_doc();
                    self.ed.insert("새 탭");
                    self.switch_to(1);
                }
                _ => {}
            }
        }
        if self.frames == 3 {
            if let Some(t) = self.script.take() {
                for line in t.split("\\n") {
                    if !self.ed.doc.para(&self.ed.caret.path).is_some_and(|p| p.is_empty()) {
                        self.ed.newline();
                    }
                    self.ed.insert(line);
                }
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("document")));
            }
        }
        // 쪽 추가 checked: two pages, then a new one put after the first.
        if self.capture.is_some() && std::env::var("TTDOC_SHOW").as_deref() == Ok("addpage") {
            if self.frames == 8 {
                self.ed.set_caret(Pos { path: crate::entities::document::model::ParaPath(vec![0, 1]), off: 0 }, false);
                self.page_break();
            }
            if self.frames == 10 {
                self.zoom = 0.35;
            }
            if self.frames == 12 {
                self.ed.set_caret(Pos { path: crate::entities::document::model::ParaPath(vec![0, 0]), off: 0 }, false);
                self.add_page();
            }
        }
        if self.frames == 5 && self.capture.is_some() && std::env::var("TTDOC_SHOW").as_deref() == Ok("hanja") {
            self.open_hanja();
        }
        // Checking runs get a made-up key in memory only (never on the
        // clipboard, where a real window could pick it up), and never save it.
        if self.frames == 4 && self.capture.is_some()
            && let Ok(k) = std::env::var("TTDOC_FAKE_KEY")
        {
            self.setup().key = k;
        }
        if self.frames == 5 && self.capture.is_some() && std::env::var("TTDOC_SHOW").as_deref() == Ok("translate") {
            self.open_translate();
        }
        if self.frames == 20 && self.capture.is_some() && std::env::var("TTDOC_SHOW").as_deref() == Ok("translate") && std::env::var("TTDOC_SETTINGS").is_ok()
            && let Some(t) = &mut self.tr
        {
            t.settings = true;
            t.editing_key = std::env::var("TTDOC_SETTINGS").as_deref() == Ok("key");
        }
        if let Some(out) = self.capture.clone() {
            self.allow_close = true;
            if self.frames == 45 {
                let c2 = ctx.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    let [w, h] = img.resolution();
                    let bytes: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                    if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        let _ = buf.save(&out);
                    }
                    c2.send_viewport_cmd(egui::ViewportCommand::Close);
                    c2.request_repaint();
                })));
            }
            ctx.request_repaint();
        }

        let doc_id = egui::Id::new("document");
        if ctx.memory(|m| m.has_focus(doc_id)) {
            self.doc_focus = true;
        }
        egui::Panel::top("toolbar").frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER))).show(ui, |ui| {
            self.toolbar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::top("tabs").frame(egui::Frame::new().fill(theme::PANEL_DARK).stroke(Stroke::new(1.0, theme::BORDER)).inner_margin(egui::Margin::symmetric(0, 1))).show(ui, |ui| self.tab_bar(ui));
        // File shortcuts work wherever the focus is.
        if !ctx.memory(|m| m.has_focus(egui::Id::new("document"))) {
            let cmd = egui::Modifiers::COMMAND;
            let shift_cmd = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
            if ctx.input_mut(|i| i.consume_key(shift_cmd, Key::S)) {
                self.save(true);
            } else if ctx.input_mut(|i| i.consume_key(cmd, Key::S)) {
                self.save(false);
            }
            if ctx.input_mut(|i| i.consume_key(cmd, Key::O)) {
                self.open_dialog();
            }
            if ctx.input_mut(|i| i.consume_key(cmd, Key::N)) {
                self.new_doc();
            }
            if ctx.input_mut(|i| i.consume_key(cmd, Key::W)) {
                self.close_tab(self.cur);
            }
            if ctx.input_mut(|i| i.consume_key(cmd, Key::P)) {
                self.export_pdf(true);
            }
        }
        if self.find.is_some() {
            egui::Panel::top("find").frame(egui::Frame::new().fill(theme::PANEL_DARK).inner_margin(egui::Margin::symmetric(10, 6))).show(ui, |ui| self.find_bar(ui));
        }
        egui::Panel::bottom("status").frame(egui::Frame::new().fill(theme::PANEL_DARK).inner_margin(egui::Margin::symmetric(10, 3))).show(ui, |ui| self.status_bar(ui));
        // Toolbar buttons hand the keyboard back to the document, so the caret
        // stays and typing goes on (with the new size, bold and so on). Text
        // fields such as the size box keep it.
        if self.doc_focus && !self.picker.is_open() && !self.confirm_close && !self.choose_format && self.page_dlg.is_none() {
            let focused = ctx.memory(|m| m.focused());
            let typing_elsewhere = focused.is_some_and(|id| id != doc_id && egui::TextEdit::load_state(&ctx, id).is_some());
            if typing_elsewhere {
                self.doc_focus = false;
            } else if focused != Some(doc_id) && !ctx.input(|i| i.pointer.any_down()) {
                ctx.memory_mut(|m| m.request_focus(doc_id));
            }
        }
        self.relayout();
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, theme::DESK);
            self.pages(ui, &ctx);
        });
        let current = self.ed.doc.char_styles[self.ed.style_shown()].font.clone();
        let in_doc = self.doc_fonts();
        if let Some(f) = self.picker.window(&ctx, &mut self.fonts, &current, &in_doc) {
            self.set_font(f);
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("document")));
        }
        self.relayout();

        self.format_window(&ctx);
        self.lossy_window(&ctx);
        self.header_window(&ctx);
        self.hanja_window(&ctx);
        self.translate_window(&ctx);
        self.recover_window(&ctx);
        self.autosave();
        self.page_window(&ctx);
        if self.confirm_close {
            let what = format!("'{}'을(를) 닫기 전에 저장할까요?", Self::tab_name(&self.ed));
            let mut answer = None;
            egui::Modal::new(egui::Id::new("close")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(&ctx, |ui| {
                ui.set_width(340.0);
                ui.label(egui::RichText::new("저장하지 않은 내용이 있습니다").heading().color(theme::TEXT));
                ui.add_space(4.0);
                ui.label(egui::RichText::new(what).color(theme::TEXT_DIM));
                ui.add_space(10.0);
                // Fixed-size buttons, right-aligned, so pointing at one doesn't shift the others.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let size = egui::vec2(88.0, 30.0);
                    if ui.add(egui::Button::new("취소").min_size(size)).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        answer = Some(0);
                    }
                    if ui.add(egui::Button::new("저장 안 함").min_size(size)).clicked() {
                        answer = Some(2);
                    }
                    if ui.add(egui::Button::new(egui::RichText::new("저장").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(size)).clicked() {
                        answer = Some(1);
                    }
                });
            });
            match answer {
                Some(1) => {
                    self.save(false);
                    self.confirm_close = false;
                    if self.choose_format || self.confirm_lossy {
                        // Asked first (the kind, or about lost content), then this goes on.
                        self.after_save = self.pending.take();
                    } else if !self.ed.dirty {
                        if let Some(act) = self.pending.take() {
                            self.run(act, Some(&ctx));
                        }
                    } else {
                        self.pending = None;
                    }
                }
                Some(2) => {
                    self.confirm_close = false;
                    self.ed.dirty = false;
                    if let Some(act) = self.pending.take() {
                        self.run(act, Some(&ctx));
                    }
                }
                Some(_) => {
                    self.confirm_close = false;
                    self.pending = None;
                    self.want_focus = true;
                }
                None => {}
            }
        }
    }
}

/// A ribbon group: its tools, a caption underneath, a divider after.
fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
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
fn group_body(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) -> f32 {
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

/// Big icon-over-label button.
/// A slim ribbon row: a small icon and its name.
fn mini_button(ui: &mut egui::Ui, icon: Icon, label: &str, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(84.0, 18.0), Sense::click());
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(rect, 4.0, theme::ACCENT_DIM);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, theme::HOVER);
    }
    let col = if resp.hovered() { Color32::WHITE } else { theme::TEXT };
    icons::paint(p, Rect::from_center_size(egui::pos2(rect.left() + 11.0, rect.center().y), egui::vec2(16.0, 16.0)), icon, col, theme::ACCENT);
    p.text(egui::pos2(rect.left() + 23.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), col);
    resp.on_hover_text(tip)
}

fn tool_button(ui: &mut egui::Ui, icon: Icon, label: &str, tip: &str) -> egui::Response {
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

fn small_frame(ui: &egui::Ui, rect: Rect, resp: &egui::Response, on: bool) {
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 4.0, theme::ACCENT_DIM);
        p.rect_stroke(rect, 4.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, theme::HOVER);
    }
}

/// The size of the ribbon's small buttons; every row of them shares it.
const BTN: egui::Vec2 = egui::vec2(26.0, 26.0);
/// The 글자 색 / 형광펜 split buttons.
const COLOR_W: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
enum Deco {
    Bold,
    Italic,
    Underline,
    Strike,
    Sup,
    Sub,
}

/// B I U S x² x₂, drawn by hand so every letter sits on the same line and the
/// marks (underline, strike, the small 2) land in the same place.
fn deco_button(ui: &mut egui::Ui, deco: Deco, on: bool, tip: &str) -> egui::Response {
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

/// Whether the 한자 key went down since the last look.
#[cfg(windows)]
fn hanja_key_pressed() -> bool {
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
fn hanja_key_pressed() -> bool {
    false
}

/// 가+ / 가-: the letter with a small crisp + or − beside it.
fn size_step_button(ui: &mut egui::Ui, up: bool, tip: &str) -> egui::Response {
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

/// Small square toggle with text.
fn small_button(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>, on: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(BTN, Sense::click());
    small_frame(ui, rect, &resp, on);
    let galley = text.into().into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let col = if on || resp.hovered() { Color32::WHITE } else { theme::TEXT };
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, col);
    resp.on_hover_text(tip)
}

fn small_icon(ui: &mut egui::Ui, icon: Icon, on: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(BTN, Sense::click());
    small_frame(ui, rect, &resp, on);
    let col = if on || resp.hovered() { Color32::WHITE } else { theme::TEXT };
    icons::paint(ui.painter(), rect.shrink2(egui::vec2(5.0, 3.5)), icon, col, theme::ACCENT);
    resp.on_hover_text(tip)
}

/// Office-like theme colours: the top row, then tints and shades of each below.
const THEME: [(u8, u8, u8); 10] = [
    (0, 0, 0), (255, 255, 255), (231, 230, 230), (68, 84, 106), (68, 114, 196),
    (237, 125, 49), (165, 165, 165), (255, 192, 0), (91, 155, 213), (112, 173, 71),
];
const STANDARD: [(u8, u8, u8); 10] = [
    (192, 0, 0), (255, 0, 0), (255, 192, 0), (255, 255, 0), (146, 208, 80),
    (0, 176, 80), (0, 176, 240), (0, 112, 192), (0, 32, 96), (112, 48, 160),
];
/// Highlighter colours (Word's set, which docx can store as real highlights).
const MARKERS: [(u8, u8, u8); 15] = [
    (255, 255, 0), (0, 255, 0), (0, 255, 255), (255, 0, 255), (0, 0, 255),
    (255, 0, 0), (0, 0, 128), (0, 128, 128), (0, 128, 0), (128, 0, 128),
    (128, 0, 0), (128, 128, 0), (128, 128, 128), (192, 192, 192), (255, 192, 203),
];

/// A tint (t > 0, toward white) or shade (t < 0, toward black) of a colour.
fn tint(c: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let f = |v: u8| {
        let v = v as f32;
        (if t >= 0.0 { v + (255.0 - v) * t } else { v * (1.0 + t) }).round() as u8
    };
    (f(c.0), f(c.1), f(c.2))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Ink {
    Text,
    Marker,
}

/// One swatch; true when clicked.
fn swatch(ui: &mut egui::Ui, c: (u8, u8, u8), size: f32, selected: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(size, size), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 3.0, Color32::from_rgb(c.0, c.1, c.2));
    p.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_white_alpha(28)), egui::StrokeKind::Inside);
    if selected || resp.hovered() {
        swatch_ring(p, r, if selected { theme::ACCENT } else { Color32::WHITE });
    }
    let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
    resp.clicked()
}

/// The hover/selected mark, kept inside the swatch so it never touches a neighbour:
/// a 2px ring in `col` with a thin dark line inside so it shows on any colour.
fn swatch_ring(p: &egui::Painter, r: Rect, col: Color32) {
    p.rect_stroke(r, 3.0, Stroke::new(2.0, col), egui::StrokeKind::Inside);
    p.rect_stroke(r.shrink(2.0), 1.5, Stroke::new(1.0, Color32::from_black_alpha(150)), egui::StrokeKind::Inside);
}

fn section_title(ui: &mut egui::Ui, t: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(t).size(11.5).color(theme::TEXT_DIM));
}

/// A split button as in Word: the letter puts on the pen's colour, the arrow
/// opens the palette (whose pick becomes the pen). Returns the colour to put
/// on, `Some(None)` meaning none.
fn color_button(ui: &mut egui::Ui, kind: Ink, pen: &mut Option<Color>, recent: &mut Vec<Color>, mine: &mut Vec<Color>, current: Option<Color>, tip: &str) -> Option<Option<Color>> {
    let id = egui::Id::new(match kind {
        Ink::Text => "ink-text",
        Ink::Marker => "ink-marker",
    });
    let (rect, _) = ui.allocate_exact_size(egui::vec2(COLOR_W, BTN.y), Sense::hover());
    let main = Rect::from_min_max(rect.min, egui::pos2(rect.left() + 27.0, rect.bottom()));
    let arrow = Rect::from_min_max(egui::pos2(main.right(), rect.top()), rect.max);
    let main_resp = ui.interact(main, id.with("main"), Sense::click());
    let arrow_resp = ui.interact(arrow, id.with("arrow"), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), id.with("pop"));
    let p = ui.painter();
    if main_resp.hovered() || arrow_resp.hovered() || open {
        p.rect_filled(rect, 4.0, theme::HOVER);
        p.vline(main.right(), rect.y_range().shrink(4.0), Stroke::new(1.0, Color32::from_rgb(72, 78, 88)));
    }
    if arrow_resp.hovered() || open {
        p.rect_filled(arrow, egui::CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, Color32::from_rgb(64, 70, 80));
    }
    let pen_col = pen.map(|c| Color32::from_rgb(c.0, c.1, c.2));
    // Both buttons share one 18-wide footprint: the letter at the same size
    // and height, the colour under it (a bar) or around it (the marker).
    let mid = main.center() + egui::vec2(1.0, 0.0);
    let letter_y = mid.y - 1.5;
    let font = egui::FontId::proportional(13.0);
    match kind {
        Ink::Text => {
            p.text(egui::pos2(mid.x, letter_y), egui::Align2::CENTER_CENTER, "가", font, theme::TEXT);
            let bar = Rect::from_min_max(egui::pos2(mid.x - 9.0, mid.y + 7.0), egui::pos2(mid.x + 9.0, mid.y + 10.0));
            p.rect_filled(bar, 1.0, pen_col.unwrap_or(Color32::BLACK));
        }
        Ink::Marker => {
            let back = Rect::from_min_max(egui::pos2(mid.x - 9.0, mid.y - 10.0), egui::pos2(mid.x + 9.0, mid.y + 10.0));
            match pen_col {
                Some(c) => {
                    p.rect_filled(back, 3.0, c);
                }
                None => {
                    p.rect_stroke(back, 3.0, Stroke::new(1.0, theme::TEXT_DIM), egui::StrokeKind::Inside);
                }
            }
            p.text(egui::pos2(mid.x, letter_y), egui::Align2::CENTER_CENTER, "가", font, if pen_col.is_some() { Color32::BLACK } else { theme::TEXT });
        }
    }
    let c = arrow.center() + egui::vec2(0.0, 1.0);
    p.add(egui::Shape::convex_polygon(vec![c + egui::vec2(-3.5, -2.0), c + egui::vec2(3.5, -2.0), c + egui::vec2(0.0, 2.0)], if arrow_resp.hovered() || open { Color32::WHITE } else { theme::TEXT_DIM }, Stroke::NONE));
    let what = match kind {
        Ink::Text => "글자 색",
        Ink::Marker => "형광펜",
    };
    let main_resp = main_resp.on_hover_text(format!("{tip}: 이 색 칠하기"));
    let arrow_resp = arrow_resp.on_hover_text(format!("{what} 고르기"));
    let mut picked = None;
    if main_resp.clicked() {
        picked = Some(*pen);
    }
    let mut chosen: Option<Option<Color>> = None;
    let cur = current.map(|c| (c.0, c.1, c.2));
    egui::Popup::from_toggle_button_response(&arrow_resp).id(id.with("pop")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        let sz = 18.0;
        ui.set_width(10.0 * sz + 9.0 * 4.0);
        ui.set_max_width(10.0 * sz + 9.0 * 4.0);
        match kind {
            Ink::Text => {
                // "자동" = black, as Hangul and Word start with.
                let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 4.0, theme::HOVER);
                }
                let sw = Rect::from_center_size(egui::pos2(r.left() + 14.0, r.center().y), egui::vec2(16.0, 16.0));
                ui.painter().rect_filled(sw, 3.0, Color32::BLACK);
                ui.painter().rect_stroke(sw, 3.0, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
                ui.painter().text(egui::pos2(sw.right() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, "자동 (검정)", egui::FontId::proportional(13.0), theme::TEXT);
                if resp.clicked() {
                    chosen = Some(Some(Color(0, 0, 0)));
                }
                section_title(ui, "테마 색");
                ui.horizontal(|ui| {
                    for c in THEME {
                        if swatch(ui, c, sz, cur == Some(c), "") {
                            chosen = Some(Some(Color(c.0, c.1, c.2)));
                        }
                    }
                });
                ui.add_space(2.0);
                for row in 0..5 {
                    ui.horizontal(|ui| {
                        for c in THEME {
                            // Black gets lighter greys and white darker ones; the rest tints then shades.
                            let t = match c {
                                (0, 0, 0) => [0.5, 0.35, 0.25, 0.15, 0.05][row],
                                (255, 255, 255) => [-0.05, -0.15, -0.25, -0.35, -0.5][row],
                                _ => [0.8, 0.6, 0.4, -0.25, -0.5][row],
                            };
                            let c = tint(c, t);
                            if swatch(ui, c, sz, cur == Some(c), "") {
                                chosen = Some(Some(Color(c.0, c.1, c.2)));
                            }
                        }
                    });
                }
                section_title(ui, "표준 색");
                ui.horizontal(|ui| {
                    for c in STANDARD {
                        if swatch(ui, c, sz, cur == Some(c), "") {
                            chosen = Some(Some(Color(c.0, c.1, c.2)));
                        }
                    }
                });
            }
            Ink::Marker => {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 4.0, theme::HOVER);
                }
                let sw = Rect::from_center_size(egui::pos2(r.left() + 14.0, r.center().y), egui::vec2(16.0, 16.0));
                ui.painter().rect_stroke(sw, 3.0, Stroke::new(1.0, theme::TEXT_DIM), egui::StrokeKind::Inside);
                ui.painter().line_segment([sw.left_bottom(), sw.right_top()], Stroke::new(1.2, Color32::from_rgb(230, 80, 80)));
                ui.painter().text(egui::pos2(sw.right() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, "형광펜 없음", egui::FontId::proportional(13.0), theme::TEXT);
                if resp.clicked() {
                    chosen = Some(None);
                }
                section_title(ui, "형광펜 색");
                for row in MARKERS.chunks(5) {
                    ui.horizontal(|ui| {
                        for &c in row {
                            if swatch(ui, c, 2.0 * sz + 4.0, cur == Some(c), "") {
                                chosen = Some(Some(Color(c.0, c.1, c.2)));
                            }
                        }
                    });
                }
            }
        }
        // 내 색: kept colours; the + tile keeps the colour in use, right-click removes.
        section_title(ui, "내 색");
        let keep = current.or(*pen);
        let mut remove = None;
        let mut add = false;
        let tiles: Vec<Option<Color>> = mine.iter().map(|c| Some(*c)).chain(std::iter::once(None)).collect();
        for row in tiles.chunks(10) {
            ui.horizontal(|ui| {
                for t in row {
                    match t {
                        Some(c) => {
                            let k = (c.0, c.1, c.2);
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(sz, sz), Sense::click());
                            let p = ui.painter();
                            p.rect_filled(r, 3.0, Color32::from_rgb(c.0, c.1, c.2));
                            p.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_white_alpha(28)), egui::StrokeKind::Inside);
                            if cur == Some(k) || resp.hovered() {
                                swatch_ring(p, r, if cur == Some(k) { theme::ACCENT } else { Color32::WHITE });
                            }
                            let resp = resp.on_hover_text(format!("#{:02X}{:02X}{:02X}\n오른쪽 클릭: 내 색에서 빼기", c.0, c.1, c.2));
                            if resp.clicked() {
                                chosen = Some(Some(*c));
                            }
                            if resp.secondary_clicked() {
                                remove = Some(*c);
                            }
                        }
                        None => {
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(sz, sz), Sense::click());
                            let p = ui.painter();
                            let hot = resp.hovered();
                            p.rect_stroke(r, 3.0, Stroke::new(1.0, if hot { theme::ACCENT } else { theme::TEXT_DIM }), egui::StrokeKind::Inside);
                            icons::plus(p, r.center(), 4.5, 1.5, if hot { theme::ACCENT } else { theme::TEXT_DIM });
                            let tip = match keep {
                                Some(c) => format!("지금 색(#{:02X}{:02X}{:02X})을 내 색에 넣기", c.0, c.1, c.2),
                                None => "넣을 색이 없습니다".into(),
                            };
                            if resp.on_hover_text(tip).clicked() {
                                add = true;
                            }
                        }
                    }
                }
            });
        }
        if mine.is_empty() {
            ui.label(egui::RichText::new("+ 를 누르면 지금 색을 넣어 둡니다").size(11.0).color(theme::TEXT_DIM));
        }
        if let Some(c) = remove {
            mine.retain(|m| *m != c);
        }
        if add && let Some(c) = keep {
            keep_color(mine, c);
        }
        if !recent.is_empty() {
            section_title(ui, "최근에 쓴 색");
            ui.horizontal(|ui| {
                for c in recent.clone() {
                    let c = (c.0, c.1, c.2);
                    if swatch(ui, c, sz, cur == Some(c), "") {
                        chosen = Some(Some(Color(c.0, c.1, c.2)));
                    }
                }
            });
        }
        ui.add_space(4.0);
        ui.separator();
        // Any colour: a picker that opens inside the palette.
        let more_id = id.with("more");
        let mut more = ui.data(|d| d.get_temp::<bool>(more_id).unwrap_or(false));
        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, theme::HOVER);
        }
        // A small colour wheel.
        let wc = egui::pos2(r.left() + 14.0, r.center().y);
        for k in 0..12 {
            let a0 = k as f32 / 12.0 * std::f32::consts::TAU;
            let a1 = (k + 1) as f32 / 12.0 * std::f32::consts::TAU;
            let col: Color32 = egui::ecolor::Hsva::new(k as f32 / 12.0, 0.85, 0.95, 1.0).into();
            ui.painter().add(egui::Shape::convex_polygon(vec![wc, wc + egui::vec2(a0.cos(), a0.sin()) * 8.0, wc + egui::vec2(a1.cos(), a1.sin()) * 8.0], col, Stroke::NONE));
        }
        ui.painter().text(egui::pos2(r.left() + 32.0, r.center().y), egui::Align2::LEFT_CENTER, if more { "다른 색 닫기" } else { "다른 색…" }, egui::FontId::proportional(13.0), theme::TEXT);
        if resp.clicked() {
            more = !more;
            ui.data_mut(|d| d.insert_temp(more_id, more));
        }
        if more {
            let start = current.map(|c| Color32::from_rgb(c.0, c.1, c.2)).or(pen_col).unwrap_or(Color32::BLACK);
            match custom_color(ui, id.with("custom"), start) {
                Some((c, false)) => chosen = Some(Some(Color(c.r(), c.g(), c.b()))),
                Some((c, true)) => keep_color(mine, Color(c.r(), c.g(), c.b())),
                None => {}
            }
        }
        if chosen.is_some() {
            ui.data_mut(|d| d.insert_temp(more_id, false));
            ui.close();
        }
    });
    if let Some(c) = chosen {
        *pen = c;
        if let Some(col) = c
            && !matches!(kind, Ink::Marker)
        {
            recent.retain(|r| *r != col);
            recent.insert(0, col);
            recent.truncate(10);
        }
        picked = Some(c);
    }
    picked
}

/// A colour chooser: a saturation/brightness field, a hue bar, the old and
/// new colour side by side, hex and R G B fields, and "적용". Returns the
/// colour when 적용 is pressed.
fn custom_color(ui: &mut egui::Ui, id: egui::Id, start: Color32) -> Option<(Color32, bool)> {
    use egui::ecolor::Hsva;
    let hsv_id = id.with("hsv");
    let hex_id = id.with("hex");
    let mut hsv: Hsva = ui.data(|d| d.get_temp(hsv_id)).unwrap_or_else(|| Hsva::from(start));
    let w = ui.available_width();
    let mut changed = false;
    // Saturation (x) and brightness (y) for the chosen hue.
    let (field, resp) = ui.allocate_exact_size(egui::vec2(w, 132.0), Sense::click_and_drag());
    if let Some(p) = resp.interact_pointer_pos() {
        hsv.s = ((p.x - field.left()) / field.width()).clamp(0.0, 1.0);
        hsv.v = 1.0 - ((p.y - field.top()) / field.height()).clamp(0.0, 1.0);
        changed = true;
    }
    let n = 24;
    let mut mesh = egui::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f32 / n as f32, j as f32 / n as f32);
            let col: Color32 = Hsva::new(hsv.h, x, 1.0 - y, 1.0).into();
            mesh.colored_vertex(field.min + egui::vec2(x * field.width(), y * field.height()), col);
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = (j * (n + 1) + i) as u32;
            let b = a + 1;
            let c = a + (n + 1) as u32;
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, c + 1, c);
        }
    }
    let p = ui.painter();
    p.add(mesh);
    p.rect_stroke(field, 4.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let knob = egui::pos2(field.left() + hsv.s * field.width(), field.top() + (1.0 - hsv.v) * field.height());
    p.circle_stroke(knob, 6.0, Stroke::new(2.0, Color32::WHITE));
    p.circle_stroke(knob, 7.5, Stroke::new(1.0, Color32::from_black_alpha(140)));
    ui.add_space(6.0);
    // Hue.
    let (bar, resp) = ui.allocate_exact_size(egui::vec2(w, 14.0), Sense::click_and_drag());
    if let Some(pt) = resp.interact_pointer_pos() {
        hsv.h = ((pt.x - bar.left()) / bar.width()).clamp(0.0, 0.9999);
        changed = true;
    }
    let mut mesh = egui::Mesh::default();
    let segs = 36;
    for k in 0..=segs {
        let t = k as f32 / segs as f32;
        let col: Color32 = Hsva::new(t, 1.0, 1.0, 1.0).into();
        let x = bar.left() + t * bar.width();
        mesh.colored_vertex(egui::pos2(x, bar.top()), col);
        mesh.colored_vertex(egui::pos2(x, bar.bottom()), col);
    }
    for k in 0..segs as u32 {
        let a = k * 2;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    let p = ui.painter();
    p.add(mesh);
    let hx = bar.left() + hsv.h * bar.width();
    let handle = Rect::from_center_size(egui::pos2(hx, bar.center().y), egui::vec2(6.0, 18.0));
    p.rect_filled(handle, 3.0, Color32::WHITE);
    p.rect_stroke(handle, 3.0, Stroke::new(1.0, Color32::from_black_alpha(140)), egui::StrokeKind::Outside);
    ui.add_space(8.0);
    let mut col: Color32 = hsv.into();
    // Old | new, then hex and R G B.
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(52.0, 44.0), Sense::hover());
        let (top, bottom) = r.split_top_bottom_at_fraction(0.5);
        let p = ui.painter();
        p.rect_filled(top, egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, start);
        p.rect_filled(bottom, egui::CornerRadius { nw: 0, ne: 0, sw: 5, se: 5 }, col);
        p.rect_stroke(r, 5.0, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let mut hex: String = ui.data(|d| d.get_temp(hex_id)).unwrap_or_else(|| format!("#{:02X}{:02X}{:02X}", col.r(), col.g(), col.b()));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("코드").size(11.5).color(theme::TEXT_DIM));
                let r = ui.add(egui::TextEdit::singleline(&mut hex).desired_width(76.0).font(egui::TextStyle::Monospace));
                if r.changed() {
                    let h = hex.trim().trim_start_matches('#');
                    if h.len() == 6
                        && let Ok(v) = u32::from_str_radix(h, 16)
                    {
                        let c = Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
                        hsv = Hsva::from(c);
                        col = c;
                    }
                    ui.data_mut(|d| d.insert_temp(hex_id, hex.clone()));
                } else if !r.has_focus() {
                    ui.data_mut(|d| d.remove::<String>(hex_id));
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let mut rgb = [col.r(), col.g(), col.b()];
                let mut edited = false;
                for (k, label) in ["R", "G", "B"].iter().enumerate() {
                    ui.label(egui::RichText::new(*label).size(11.0).color(theme::TEXT_DIM));
                    // Fixed width: the popup mustn't grow when 9 becomes 10 or 100.
                    edited |= ui.add_sized([36.0, 22.0], egui::DragValue::new(&mut rgb[k]).range(0..=255).speed(1.0)).changed();
                }
                if edited {
                    col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    hsv = Hsva::from(col);
                    ui.data_mut(|d| d.remove::<String>(hex_id));
                }
            });
        });
    });
    if changed {
        ui.data_mut(|d| d.remove::<String>(hex_id));
    }
    ui.data_mut(|d| d.insert_temp(hsv_id, hsv));
    ui.add_space(8.0);
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let keep_w = 104.0;
        if ui.add_sized([keep_w, 30.0], egui::Button::new("내 색에 넣기")).on_hover_text("이 색을 '내 색'에 넣어 두기").clicked() {
            out = Some((col, true));
        }
        let apply = ui.add_sized([w - keep_w - 6.0, 30.0], egui::Button::new(egui::RichText::new("이 색 적용").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)));
        if apply.clicked() {
            ui.data_mut(|d| d.remove::<Hsva>(hsv_id));
            out = Some((col, false));
        }
    });
    out
}

/// Puts a colour in "내 색" (once; at most 20, the oldest dropped).
fn keep_color(mine: &mut Vec<Color>, c: Color) {
    if !mine.contains(&c) {
        mine.push(c);
        if mine.len() > 20 {
            mine.remove(0);
        }
    }
}

fn hex_list(v: &[Color]) -> String {
    v.iter().map(|c| format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)).collect::<Vec<_>>().join(",")
}

fn parse_colors(s: &str) -> Vec<Color> {
    s.split(',')
        .filter_map(|h| {
            let v = u32::from_str_radix(h.trim().trim_start_matches('#'), 16).ok()?;
            (h.trim().trim_start_matches('#').len() == 6).then(|| Color((v >> 16) as u8, (v >> 8) as u8, v as u8))
        })
        .collect()
}

const SYMBOL_TABS: [(&str, &str); 6] = [
    ("기호", "※★☆●○◎◆◇■□▲△▼▽▶▷◀◁♥♡♣♧♠♤☎☏☞☜✓✗·…‥〃§¶†‡※"),
    ("괄호", "「」『』【】〈〉《》〔〕（）［］｛｝‘’“”〝〟"),
    ("화살표", "→←↑↓↔↕⇒⇔⇐⇑⇓↗↘↙↖"),
    ("수학", "±×÷≠≤≥≒≡∞∴∵√∑∏∫∮∂∇∈∋⊂⊃∪∩∧∨¬∀∃°′″‰％"),
    ("번호", "①②③④⑤⑥⑦⑧⑨⑩⑪⑫⑬⑭⑮⑯⑰⑱⑲⑳㉠㉡㉢㉣㉤㉥㉦㉧㉨㉩㉪㉫㉬㉭㉮㉯㉰㉱㉲㉳㉴㉵㉶㉷㉸㉹㉺㉻ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩⅰⅱⅲⅳⅴⅵⅶⅷⅸⅹ⑴⑵⑶⑷⑸⑹⑺⑻⑼⑽"),
    ("단위", "㎜㎝㎞㎡㎥㎎㎏㎖ℓ㏄㎾㎽℃℉₩$€¥£¢㈜㉿№™©®㏇"),
];

/// The 특수 문자 panel: pages of symbols and the ones used lately. Returns the
/// symbol clicked.
fn symbol_panel(ui: &mut egui::Ui, tab: &mut usize, recent: &mut Vec<String>) -> Option<String> {
    const CELL: f32 = 30.0;
    const COLS: usize = 10;
    let width = COLS as f32 * CELL;
    ui.set_width(width);
    let mut out = None;
    // Page tabs as a segmented bar.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let w = width / SYMBOL_TABS.len() as f32;
        for (i, (name, _)) in SYMBOL_TABS.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), Sense::click());
            let on = *tab == i;
            let p = ui.painter();
            if on {
                p.rect_filled(r.shrink(1.0), 4.0, theme::ACCENT_DIM);
            } else if resp.hovered() {
                p.rect_filled(r.shrink(1.0), 4.0, theme::HOVER);
            }
            p.text(r.center(), egui::Align2::CENTER_CENTER, *name, egui::FontId::proportional(12.5), if on { Color32::WHITE } else { theme::TEXT });
            if resp.clicked() {
                *tab = i;
            }
        }
    });
    ui.add_space(6.0);
    let mut grid = |ui: &mut egui::Ui, items: Vec<String>| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        for row in items.chunks(COLS) {
            ui.horizontal(|ui| {
                for t in row {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(CELL, CELL), Sense::click());
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(r.shrink(1.0), 4.0, theme::HOVER);
                        p.rect_stroke(r.shrink(1.0), 4.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
                    }
                    p.text(r.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(16.0), if resp.hovered() { Color32::WHITE } else { theme::TEXT });
                    let code = t.chars().next().map(|c| format!("U+{:04X}", c as u32)).unwrap_or_default();
                    if resp.on_hover_text(code).clicked() {
                        out = Some(t.clone());
                    }
                }
            });
        }
    };
    let items: Vec<String> = SYMBOL_TABS[*tab].1.chars().map(String::from).collect();
    egui::ScrollArea::vertical().id_salt("symbol-grid").max_height(6.0 * CELL).show(ui, |ui| grid(ui, items));
    if !recent.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new("최근에 쓴 문자").size(11.5).color(theme::TEXT_DIM));
        grid(ui, recent.clone());
    }
    if let Some(t) = &out {
        recent.retain(|r| r != t);
        recent.insert(0, t.clone());
        recent.truncate(COLS);
    }
    out
}

/// The computer's local date and time: (year, month, day, weekday 0=Sunday, hour, minute).
fn local_now() -> (u16, u16, u16, u16, u16, u16) {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            ms: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(st: *mut SystemTime);
        }
        let mut st = SystemTime::default();
        // SAFETY: GetLocalTime only fills the struct it is given.
        unsafe { GetLocalTime(&mut st) };
        (st.year, st.month, st.day, st.day_of_week, st.hour, st.minute)
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400);
        // Civil date from days since 1970 (Howard Hinnant's method).
        let z = days + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
        let wd = (days + 4).rem_euclid(7);
        (y as u16, m as u16, d as u16, wd as u16, (rem / 3600) as u16, (rem % 3600 / 60) as u16)
    }
}

/// The 날짜 panel: today's date and the time in a few common forms.
fn date_panel(ui: &mut egui::Ui) -> Option<String> {
    let (y, mo, d, wd, h, mi) = local_now();
    let day = ["일", "월", "화", "수", "목", "금", "토"][wd as usize % 7];
    let (ampm, h12) = (if h < 12 { "오전" } else { "오후" }, if h % 12 == 0 { 12 } else { h % 12 });
    let forms = [
        format!("{y}년 {mo}월 {d}일"),
        format!("{y}년 {mo}월 {d}일 {day}요일"),
        format!("{y}. {mo}. {d}."),
        format!("{y}-{mo:02}-{d:02}"),
        format!("{y}/{mo:02}/{d:02}"),
        format!("{ampm} {h12}:{mi:02}"),
        format!("{h:02}:{mi:02}"),
        format!("{y}년 {mo}월 {d}일 {ampm} {h12}:{mi:02}"),
    ];
    ui.set_width(250.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.label(egui::RichText::new("누르면 커서 자리에 넣습니다").size(11.5).color(theme::TEXT_DIM));
    ui.add_space(4.0);
    let mut out = None;
    for (i, f) in forms.iter().enumerate() {
        if i == 5 {
            ui.add_space(3.0);
            ui.separator();
            ui.add_space(3.0);
        }
        let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, theme::HOVER);
        }
        ui.painter().text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, f, egui::FontId::proportional(13.5), if resp.hovered() { Color32::WHITE } else { theme::TEXT });
        if resp.clicked() {
            out = Some(f.clone());
        }
    }
    out
}

const PAPERS: [(&str, f32, f32); 7] = [
    ("A4", 210.0, 297.0),
    ("A3", 297.0, 420.0),
    ("A5", 148.0, 210.0),
    ("B4", 257.0, 364.0),
    ("B5", 182.0, 257.0),
    ("레터", 215.9, 279.4),
    ("리걸", 215.9, 355.6),
];

/// Margin presets: top, bottom, left, right in mm.
const MARGIN_PRESETS: [(&str, [f32; 4]); 4] = [
    ("한글 기본", [20.0, 15.0, 30.0, 30.0]),
    ("워드 기본", [25.4, 25.4, 25.4, 25.4]),
    ("좁게", [12.7, 12.7, 12.7, 12.7]),
    ("넓게", [25.4, 25.4, 50.8, 50.8]),
];

/// The 쪽 설정 values being edited, in millimetres.
#[derive(Clone)]
struct PageDlg {
    w: f32,
    h: f32,
    top: f32,
    bottom: f32,
    left: f32,
    right: f32,
    header: f32,
    footer: f32,
    all: bool,
}

const PT_PER_MM: f32 = 72.0 / 25.4;

impl PageDlg {
    fn from_page(p: &Page) -> Self {
        let mm = |v: f32| (v / PT_PER_MM * 10.0).round() / 10.0;
        PageDlg { w: mm(p.width), h: mm(p.height), top: mm(p.top), bottom: mm(p.bottom), left: mm(p.left), right: mm(p.right), header: mm(p.header), footer: mm(p.footer), all: true }
    }

    fn to_page(&self) -> Page {
        // Leave at least 20 mm to write in, whatever was typed.
        let fit = |a: f32, b: f32, room: f32| {
            let over = (a + b - (room - 20.0)).max(0.0);
            if over > 0.0 && a + b > 0.0 { (a - over * a / (a + b), b - over * b / (a + b)) } else { (a, b) }
        };
        let (left, right) = fit(self.left, self.right, self.w);
        let (top, bottom) = fit(self.top, self.bottom, self.h);
        Page {
            width: self.w * PT_PER_MM,
            height: self.h * PT_PER_MM,
            left: left * PT_PER_MM,
            right: right * PT_PER_MM,
            top: top * PT_PER_MM,
            bottom: bottom * PT_PER_MM,
            header: self.header * PT_PER_MM,
            footer: self.footer * PT_PER_MM,
        }
    }

    fn margins(&self) -> [f32; 4] {
        [self.top, self.bottom, self.left, self.right]
    }

    fn paper_name(&self) -> String {
        let (a, b) = (self.w.min(self.h), self.w.max(self.h));
        PAPERS.iter().find(|(_, w, h)| (w - a).abs() < 1.0 && (h - b).abs() < 1.0).map(|p| p.0.to_string()).unwrap_or_else(|| format!("사용자 정의 {} × {}", trim_num(self.w), trim_num(self.h)))
    }
}

/// A small picture of the page: the paper, its margins, lines of text.
fn page_preview(ui: &mut egui::Ui, d: &PageDlg) {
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
