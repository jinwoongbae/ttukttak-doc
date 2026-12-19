//! Files: opening, saving (and asking how), PDF, recovery copies.

use super::*;

impl App {
    pub(super) fn autosave(&mut self) {
        let mut docs = vec![(&self.ed.doc, self.ed.dirty, self.uid)];
        for t in self.tabs.iter().flatten() {
            docs.push((&t.ed.doc, t.ed.dirty, t.uid));
        }
        self.recovery.tick(docs);
    }

    /// "Recover the documents left unsaved last time?"
    pub(super) fn recover_window(&mut self, ctx: &egui::Context) {
        use crate::features::recovery::ui::Answer;
        if self.recovery.leftovers.is_empty() {
            return;
        }
        let answer = crate::features::recovery::ui::ask(ctx, &self.recovery.leftovers);
        match answer {
            Some(Answer::Restore) => {
                for (copy, from) in std::mem::take(&mut self.recovery.leftovers) {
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
                for (copy, _) in std::mem::take(&mut self.recovery.leftovers) {
                    crate::features::recovery::model::discard(&copy);
                }
            }
            Some(Answer::Later) => self.recovery.leftovers.clear(),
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
                self.recent.remember(&p);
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
        match crate::entities::document::api::save_with_fonts(&self.ed.doc, &p, Some(&self.fonts)) {
            Ok(()) => {
                self.ed.doc.path = Some(p.clone());
                self.ed.doc.format = Format::from_path(&p);
                // What could not be kept is not in the saved file either.
                self.ed.doc.skipped.clear();
                self.ed.saved();
                self.recovery.forget(self.uid);
                self.recent.remember(&p);
                self.status = format!("저장했습니다: {}", p.display());
                self.check_fonts(&p);
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// After saving to `p`: tells about fonts the reader will most likely
    /// not see, in a window the first time for this file and these fonts,
    /// on the status line after that.
    fn check_fonts(&mut self, p: &std::path::Path) {
        let Some(fmt) = Format::from_path(p) else { return };
        let left = crate::entities::document::api::fonts_left_out(&self.ed.doc, &self.fonts, fmt);
        if left.is_empty() {
            return;
        }
        let app = if fmt == Format::Docx { "워드" } else { "한컴오피스" };
        // The file's name only: with the fonts, the whole path would not fit.
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.status = format!("저장했습니다: {name} · {app}에 없을 수 있는 글꼴: {}", left.join(", "));
        let key = (p.to_path_buf(), left.clone());
        if !self.font_noticed.contains(&key) {
            self.font_noticed.push(key);
            self.font_notice = Some((left, fmt));
        }
    }

    pub(super) fn font_notice_window(&mut self, ctx: &egui::Context) {
        let Some((fonts, fmt)) = &self.font_notice else { return };
        if crate::features::save_format::ui::font_notice(ctx, fonts, *fmt) {
            self.font_notice = None;
        }
    }

    /// "Saving over the file drops …": before Ctrl+S overwrites a document
    /// with content the program could not read.
    pub(super) fn lossy_window(&mut self, ctx: &egui::Context) {
        use crate::features::save_format::ui::Lossy;
        if !self.confirm_lossy {
            return;
        }
        let what = self.ed.doc.skipped.iter().map(|(n, c)| format!("{n} {c}개")).collect::<Vec<_>>().join(", ");
        let answer = crate::features::save_format::ui::ask_lossy(ctx, &what);
        match answer {
            Some(Lossy::SaveAs) => {
                // On to "which kind?", which carries on what waited for the save.
                self.confirm_lossy = false;
                self.choose_format = true;
            }
            Some(Lossy::SaveAnyway) => {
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
            Some(Lossy::Cancel) => {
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
        let (pick, cancel) = match crate::features::save_format::ui::ask_format(ctx, &Self::tab_name(&self.ed), self.ed.doc.format) {
            Some(Some(f)) => (Some(f), false),
            Some(None) => (None, true),
            None => (None, false),
        };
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
