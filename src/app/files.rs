//! Files: opening, saving (and asking how), PDF, recovery copies.

use super::*;

impl App {
    pub(super) fn remember_file(&mut self, p: &std::path::Path) {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let p = PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\").to_string());
        self.recent_files.retain(|q| q != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(12);
    }

    /// Writes recovery copies of documents with unsaved changes, every so often.
    pub(super) fn autosave(&mut self) {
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
    pub(super) fn recover_window(&mut self, ctx: &egui::Context) {
        use crate::features::recovery::ui::Answer;
        if self.recover.is_empty() {
            return;
        }
        let answer = crate::features::recovery::ui::ask(ctx, &self.recover);
        match answer {
            Some(Answer::Restore) => {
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
            Some(Answer::Discard) => {
                for (copy, _) in std::mem::take(&mut self.recover) {
                    crate::features::recovery::model::discard(&copy);
                }
            }
            Some(Answer::Later) => self.recover.clear(),
            None => {}
        }
    }

    pub(super) fn open_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new().add_filter("문서", &["hwp", "hwpx", "docx"]).add_filter("모든 파일", &["*"]).pick_files() {
            for p in files {
                self.open(p);
            }
        }
    }

    /// Opens `p` in a new tab (or the active one when that is an untouched new
    /// document); a file already open just brings its tab forward.
    pub(super) fn open(&mut self, p: PathBuf) {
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
    pub(super) fn save(&mut self, ask: bool) {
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
    pub(super) fn save_as_format(&mut self, fmt: Format) -> bool {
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

    pub(super) fn write_to(&mut self, p: PathBuf) -> bool {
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
    pub(super) fn lossy_window(&mut self, ctx: &egui::Context) {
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
    pub(super) fn format_window(&mut self, ctx: &egui::Context) {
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
    pub(super) fn export_pdf(&mut self, print: bool) {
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
}
