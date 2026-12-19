//! The window: toolbar, pages, caret, and keyboard and mouse editing.

mod dialogs;
mod checks;
pub mod cli;
pub mod describe;
pub mod headless;
pub mod mcp;
mod document_view;
mod files;
mod keys;
mod tabs;
mod toolbar;

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Color32, Event, Key, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

use crate::entities::editor::{Editor, ListKind, Pos};
use crate::shared::lib::fonts::FontDb;
use crate::features::font_pick::ui::FontPicker;
use crate::shared::ui::icons::Icon;
use crate::shared::ui::theme;
use crate::entities::document::layout::{Layout, Layouter};
use crate::entities::document::model::*;
use crate::entities::document::render::Renderer;
use crate::features::hanja::ui::hanja_key_pressed;
use crate::features::insert_date::ui::date_panel;
use crate::features::page_setup::model::*;
use crate::features::text_color::lib::parse_colors;
use crate::features::text_color::ui::*;
use crate::shared::lib::text::trim_num;
use crate::shared::ui::controls::*;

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
    /// After saving: fonts the reader most likely lacks, and the kind saved.
    font_notice: Option<(Vec<String>, Format)>,
    /// (file, fonts) already told about, so saving again does not ask again.
    font_noticed: Vec<(std::path::PathBuf, Vec<String>)>,
    /// 모양 복사.
    painter: crate::features::format_painter::model::FormatPainter,
    /// Files opened or saved lately.
    recent: crate::features::recent_files::model::RecentFiles,
    /// The 머리말·꼬리말 window: header, footer, page number place.
    hf_dlg: Option<crate::features::header_footer::ui::Dialog>,
    status_bar: crate::widgets::status_bar::StatusBar,
    /// The selected picture's resize handle.
    pic_handle: crate::features::picture_size::ui::PictureHandle,
    /// Recovery copies: this run's, and an earlier run's to offer back.
    recovery: crate::features::recovery::model::Recovery,
    /// 한자 변환 list: the letter's place and what it can become.
    hanja: crate::features::hanja::ui::Picker,
    /// The 번역 window, while open.
    translate: crate::features::translate::ui::Translate,
    /// The toolbar wraps onto more rows (else one row scrolls sideways),
    /// and whether the one row is wider than the window.
    toolbar_wrap: bool,
    toolbar_overflow: bool,
    dragging: bool,
    confirm_close: bool,
    /// What to do once the "save first?" question is answered.
    pending: Option<Pending>,
    /// The 글자 색 / 형광펜 buttons' colours.
    pens: crate::features::text_color::ui::Pens,
    /// The 특수 문자 panel.
    symbols: crate::features::insert_symbol::ui::Symbols,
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
    size_box: crate::features::font_size::ui::SizeBox,
    /// `--capture`: save a frame here, then quit.
    pub capture: Option<PathBuf>,
    /// `--type`: text typed in at the start (for checking).
    pub script: Option<String>,
    frames: u32,
    /// The find bar: shown, query, replacement.
    find: Option<crate::features::find_replace::ui::FindBar>,
    table: crate::features::table::ui::TableMenu,
    /// The document had the keyboard; toolbar clicks give it back.
    doc_focus: bool,
    /// All tabs; the active one (`cur`) is `None` here, its state is in the fields above.
    tabs: Vec<Option<DocTab>>,
    cur: usize,
    /// The active document's tab id (keeps each tab's scroll position apart).
    uid: u64,
    next_uid: u64,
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
            font_notice: None,
            font_noticed: Vec::new(),
            painter: Default::default(),
            recent: crate::features::recent_files::model::RecentFiles::load(cc.storage),
            hf_dlg: None,
            hanja: Default::default(),
            toolbar_wrap: cc.storage.and_then(|st| st.get_string("toolbar_wrap")).is_some_and(|v| v == "1"),
            toolbar_overflow: false,
            translate: crate::features::translate::ui::Translate::load(cc.storage),
            status_bar: Default::default(),
            pic_handle: Default::default(),
            recovery: crate::features::recovery::model::Recovery::start(),
            dragging: false,
            confirm_close: false,
            pending: None,
            choose_format: false,
            page_dlg: None,
            symbols: crate::features::insert_symbol::ui::Symbols::load(cc.storage),
            pens: crate::features::text_color::ui::Pens::load(cc.storage),
            after_save: None,
            want_focus: true,
            interrupt_ime: false,
            committed: None,
            allow_close: false,
            page_rects: Vec::new(),
            size_box: Default::default(),
            capture: None,
            script: None,
            frames: 0,
            find: None,
            table: Default::default(),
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

    fn after_edit(&mut self) {
        self.scroll_to_caret = true;
        self.goal_x = None;
        self.blink = Instant::now();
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
        self.pens.save(storage);
        self.symbols.save(storage);
        self.translate.save(storage);
        storage.set_string("toolbar_wrap", if self.toolbar_wrap { "1" } else { "0" }.into());
        self.recent.save(storage);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.outside_events(&ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
        self.frames += 1;
        self.checks(&ctx);
        if self.capture.is_some() {
            self.capture_frame(&ctx);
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
            self.file_shortcuts(&ctx);
        }
        if self.find.is_some() {
            egui::Panel::top("find").frame(egui::Frame::new().fill(theme::PANEL_DARK).inner_margin(egui::Margin::symmetric(10, 6))).show(ui, |ui| self.find_bar(ui));
        }
        egui::Panel::bottom("status").frame(egui::Frame::new().fill(theme::PANEL_DARK).inner_margin(egui::Margin::symmetric(10, 3))).show(ui, |ui| self.status_bar.show(ui, &mut self.ed, &self.layout, &self.status, &mut self.zoom));
        // Toolbar buttons hand the keyboard back to the document, so the caret
        // stays and typing goes on (with the new size, bold and so on). Text
        // fields such as the size box keep it.
        if self.doc_focus && !self.picker.is_open() && !self.confirm_close && !self.choose_format && self.page_dlg.is_none() {
            self.focus_back(&ctx, doc_id);
        }
        self.relayout();
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, theme::DESK);
            self.pages(ui, &ctx);
        });
        self.font_window(&ctx);
        self.relayout();

        self.format_window(&ctx);
        self.lossy_window(&ctx);
        self.font_notice_window(&ctx);
        self.header_window(&ctx);
        self.hanja_window(&ctx);
        self.translate_window(&ctx);
        self.recover_window(&ctx);
        self.autosave();
        self.page_window(&ctx);
        if self.confirm_close {
            self.close_window(&ctx);
        }
    }
}

impl App {
    /// What comes from outside the window this frame: files dropped on it,
    /// the close button, a click while composing, the 한자 key, the focus.
    fn outside_events(&mut self, ctx: &egui::Context) {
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
            && !self.hanja.is_open()
        {
            self.commit_preedit();
            self.open_hanja();
        }
        if std::mem::take(&mut self.want_focus) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("document")));
        }
    }

    /// A checking run (--capture): a screenshot of the 45th frame, then quit.
    fn capture_frame(&mut self, ctx: &egui::Context) {
        let Some(out) = self.capture.clone() else { return };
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

    /// The file keys (save, open, new, close, print) when the document has
    /// not taken them.
    fn file_shortcuts(&mut self, ctx: &egui::Context) {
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

    /// The keyboard back to the document after a toolbar button, unless a
    /// text field has it.
    fn focus_back(&mut self, ctx: &egui::Context, doc_id: egui::Id) {
        let focused = ctx.memory(|m| m.focused());
        let typing_elsewhere = focused.is_some_and(|id| id != doc_id && egui::TextEdit::load_state(ctx, id).is_some());
        if typing_elsewhere {
            self.doc_focus = false;
        } else if focused != Some(doc_id) && !ctx.input(|i| i.pointer.any_down()) {
            ctx.memory_mut(|m| m.request_focus(doc_id));
        }
    }

    /// The 글꼴 window; a font picked goes on and the keyboard goes back.
    fn font_window(&mut self, ctx: &egui::Context) {
        let current = self.ed.doc.char_styles[self.ed.style_shown()].font.clone();
        let in_doc = self.doc_fonts();
        if let Some(f) = self.picker.window(ctx, &mut self.fonts, &current, &in_doc) {
            self.set_font(f);
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("document")));
        }
    }

    /// The 번역 window, and what follows from it.
    fn translate_window(&mut self, ctx: &egui::Context) {
        match self.translate.show(ctx, &mut self.ed) {
            Some(crate::features::translate::ui::Outcome::Edited) => {
                self.after_edit();
                self.want_focus = true;
            }
            Some(crate::features::translate::ui::Outcome::NewDoc(doc, msg)) => {
                self.new_tab(doc, msg);
                self.ed.mark_unsaved();
                self.want_focus = true;
            }
            Some(crate::features::translate::ui::Outcome::Closed) => self.want_focus = true,
            None => {}
        }
    }

    /// "저장하지 않은 내용이 있습니다": save, don't, or cancel; then what was
    /// waiting (closing the tab or the program, opening, …) goes on.
    fn close_window(&mut self, ctx: &egui::Context) {
        let what = format!("'{}'을(를) 닫기 전에 저장할까요?", Self::tab_name(&self.ed));
        let mut answer = None;
        egui::Modal::new(egui::Id::new("close")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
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
                        self.run(act, Some(ctx));
                    }
                } else {
                    self.pending = None;
                }
            }
            Some(2) => {
                self.confirm_close = false;
                self.ed.dirty = false;
                if let Some(act) = self.pending.take() {
                    self.run(act, Some(ctx));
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

