//! Feature windows on top of the document, and what follows their answers.

use super::*;

impl App {
    pub(super) fn find_bar(&mut self, ui: &mut egui::Ui) {
        let esc_ok = !self.picker.is_open() && !self.confirm_close;
        let Some(bar) = &mut self.find else { return };
        let done = bar.show(ui, &mut self.ed, esc_ok);
        if let Some(st) = done.status {
            self.status = st;
        }
        if done.scroll {
            self.scroll_to_caret = true;
        }
        if done.closed {
            self.find = None;
            ui.memory_mut(|m| m.request_focus(egui::Id::new("document")));
        }
    }

    pub(super) fn open_find(&mut self) {
        if self.find.is_none() {
            let sel = self.ed.selected_text();
            self.find = Some(crate::features::find_replace::ui::FindBar { query: if sel.contains('\n') { String::new() } else { sel }, ..Default::default() });
        }
        if let Some(f) = &mut self.find {
            f.focus = true;
        }
    }

    pub(super) fn open_hanja(&mut self) {
        if self.hanja.open(&mut self.ed) {
            self.status.clear();
        } else {
            self.status = "한자로 바꿀 글자를 고르거나 그 뒤에 커서를 두고 한자 키나 F9를 누르세요".into();
        }
    }

    pub(super) fn hanja_window(&mut self, ctx: &egui::Context) {
        let caret = self.caret_screen();
        let done = self.hanja.show(ctx, &mut self.ed, caret);
        if done.edited {
            self.after_edit();
        }
        if done.closed {
            self.want_focus = true;
        }
    }

    /// The 머리말·꼬리말 window.
    pub(super) fn header_window(&mut self, ctx: &egui::Context) {
        let Some(dlg) = &mut self.hf_dlg else { return };
        match crate::features::header_footer::ui::show(ctx, dlg, self.ed.doc.sections.len() > 1) {
            Some(true) => {
                let d = self.hf_dlg.take().unwrap();
                self.ed.set_header_footer(&d.header, &d.footer, d.num);
                self.want_focus = true;
            }
            Some(false) => {
                self.hf_dlg = None;
                self.want_focus = true;
            }
            None => {}
        }
    }

    pub(super) fn fix_input_mode(&mut self) {
        if crate::features::han_eng_fix::model::fix_input_mode(&mut self.ed) {
            self.after_edit();
            self.status.clear();
        } else {
            self.status = "한/영 고침: 고칠 글자를 고르거나 그 뒤에 커서를 두고 F8을 누르세요".into();
        }
    }

    pub(super) fn open_page_setup(&mut self) {
        let page = self.ed.doc.sections[self.ed.caret.path.0[0]].page.clone();
        self.page_dlg = Some(PageDlg::from_page(&page));
    }

    /// The 쪽 설정 window: paper, direction, margins, with a preview.
    pub(super) fn page_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.page_dlg.take() else { return };
        let several = self.ed.doc.sections.len() > 1;
        let done = crate::features::page_setup::ui::show(ctx, &mut d, several);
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
}
