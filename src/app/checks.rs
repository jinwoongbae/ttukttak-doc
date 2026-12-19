//! Checking runs (`--capture`, `--type`): what to type, which window or
//! menu to show (TTDOC_SHOW=…), set up on fixed frames before the screenshot.

use super::*;

impl App {
    pub(super) fn checks(&mut self, ctx: &egui::Context) {
        if self.frames == 3 && self.capture.is_some() {
            // Screenshots for checking are not about recovery copies.
            self.recovery.leftovers.clear();
            self.show_at_start(ctx);
        }
        if self.frames == 3 {
            self.type_script(ctx);
        }
        if self.capture.is_some() {
            self.later_steps();
        }
    }

    /// TTDOC_SHOW: the window or menu to have open (some with made-up content).
    fn show_at_start(&mut self, ctx: &egui::Context) {
        match std::env::var("TTDOC_SHOW").as_deref() {
            Ok("fontwin") => self.picker.open_window(),
            Ok("wrap") => self.toolbar_wrap = true,
            Ok("onerow") => self.toolbar_wrap = false,
            Ok("fontmenu") => egui::Popup::open_id(ctx, egui::Id::new("font-menu")),
            Ok("confirm") => {
                self.ed.insert("고친 내용");
                self.pending = Some(Pending::Close);
                self.confirm_close = true;
            }
            Ok("savekind") => {
                self.ed.insert("고친 내용");
                self.choose_format = true;
            }
            Ok("colors") => egui::Popup::open_id(ctx, egui::Id::new("ink-text").with("pop")),
            Ok("mycolors") => {
                self.pens.mine = parse_colors("C00000,2F5597,548235,BF9000,7030A0");
                egui::Popup::open_id(ctx, egui::Id::new("ink-text").with("pop"));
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
            Ok("table") => egui::Popup::open_id(ctx, egui::Id::new("table-menu")),
            // TTDOC_SAVE=<file>: save the open document there, as the save
            // button would (with the notice about fonts the reader lacks).
            Ok("fontnotice") => {
                if let Ok(p) = std::env::var("TTDOC_SAVE") {
                    self.write_to(PathBuf::from(p));
                }
            }
            Ok("page") => self.open_page_setup(),
            Ok("pageapply") => {
                self.ed.insert("가로 용지에 좁은 여백으로 바꾼 쪽입니다. ".repeat(12).as_str());
                let mut d = PageDlg::from_page(&self.ed.doc.sections[0].page);
                std::mem::swap(&mut d.w, &mut d.h);
                [d.top, d.bottom, d.left, d.right] = MARGIN_PRESETS[2].1;
                self.ed.set_page(d.to_page(), true);
            }
            Ok("symbols") => egui::Popup::open_id(ctx, egui::Id::new("symbols")),
            Ok("dates") => egui::Popup::open_id(ctx, egui::Id::new("dates")),
            Ok("colormore") => {
                egui::Popup::open_id(ctx, egui::Id::new("ink-text").with("pop"));
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("ink-text").with("more"), true));
            }
            Ok("markers") => egui::Popup::open_id(ctx, egui::Id::new("ink-marker").with("pop")),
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

    /// `--type`: the words to type, lines split at "\\n".
    fn type_script(&mut self, ctx: &egui::Context) {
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

    /// Steps on later frames: windows that need the document laid out first,
    /// 쪽 추가, a made-up key for the translation window.
    fn later_steps(&mut self) {
        if self.frames == 5 && std::env::var("TTDOC_SHOW").as_deref() == Ok("header") {
            let (header, footer, num) = self.ed.header_footer();
            self.hf_dlg = Some(crate::features::header_footer::ui::Dialog { header, footer, num });
        }
        if self.frames == 5 && std::env::var("TTDOC_SHOW").as_deref() == Ok("find") {
            self.open_find();
        }
        // 쪽 추가 checked: two pages, then a new one put after the first.
        if std::env::var("TTDOC_SHOW").as_deref() == Ok("addpage") {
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
        if self.frames == 5 && std::env::var("TTDOC_SHOW").as_deref() == Ok("hanja") {
            self.open_hanja();
        }
        // Checking runs get a made-up key in memory only (never on the
        // clipboard, where a real window could pick it up), and never save it.
        if self.frames == 4
            && let Ok(k) = std::env::var("TTDOC_FAKE_KEY")
        {
            self.translate.setup().key = k;
        }
        if self.frames == 5 && std::env::var("TTDOC_SHOW").as_deref() == Ok("translate") {
            self.translate.open(&mut self.ed);
        }
        if self.frames == 20 && std::env::var("TTDOC_SHOW").as_deref() == Ok("translate") && std::env::var("TTDOC_SETTINGS").is_ok()
            && let Some(t) = &mut self.translate.win
        {
            t.settings = true;
            t.editing_key = std::env::var("TTDOC_SETTINGS").as_deref() == Ok("key");
        }
    }
}
