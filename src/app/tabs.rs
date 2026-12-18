//! Tabs: keeping each document's state, switching, closing.

use super::*;

impl App {
    pub(super) fn first_dirty(&self) -> Option<usize> {
        if self.ed.dirty {
            return Some(self.cur);
        }
        self.tabs.iter().position(|t| t.as_ref().is_some_and(|t| t.ed.dirty))
    }

    /// Takes the active document out of the fields (its preedit committed).
    pub(super) fn stash(&mut self) -> DocTab {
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

    pub(super) fn unstash(&mut self, t: DocTab) {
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

    pub(super) fn switch_to(&mut self, i: usize) {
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
    pub(super) fn new_tab(&mut self, doc: Document, status: String) {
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

    pub(super) fn tab_name(ed: &Editor) -> String {
        ed.doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "새 문서".into())
    }

    /// Closes the active tab, asking first when it has unsaved edits.
    pub(super) fn close_tab(&mut self, i: usize) {
        self.switch_to(i);
        if self.ed.dirty {
            self.pending = Some(Pending::CloseTab(self.uid));
            self.confirm_close = true;
        } else {
            self.close_now();
        }
    }

    pub(super) fn close_now(&mut self) {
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

    pub(super) fn tab_bar(&mut self, ui: &mut egui::Ui) {
        use crate::widgets::tab_bar::{self, Action, Tab};
        let tabs: Vec<Tab> = self
            .tabs
            .iter()
            .map(|t| {
                let ed = t.as_ref().map_or(&self.ed, |t| &t.ed);
                Tab { name: Self::tab_name(ed), dirty: ed.dirty, path: ed.doc.path.clone(), format: ed.doc.format }
            })
            .collect();
        match tab_bar::show(ui, &tabs, self.cur) {
            Some(Action::Close(i)) => self.close_tab(i),
            Some(Action::Switch(i)) => self.switch_to(i),
            Some(Action::New) => self.new_doc(),
            None => {}
        }
    }

    pub(super) fn new_doc(&mut self) {
        self.new_tab(Document::blank(), String::new());
    }

    /// A fresh document: top of page 1, keyboard on it, nothing half-typed.
    pub(super) fn reset_view(&mut self) {
        self.textures.clear();
        self.laid = (0, String::new());
        self.preedit.clear();
        self.goal_x = None;
        self.dragging = false;
        self.scroll_to_caret = true;
        self.want_focus = true;
        self.relayout();
    }
}
