//! Keyboard: shortcuts, typing, the input method.

use super::*;

impl App {
    pub(super) fn handle_keys(&mut self, ctx: &egui::Context) {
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
                Event::Key { key, pressed: true, modifiers, .. } => self.key(key, modifiers),
                _ => {}
            }
        }
    }

    pub(super) fn key(&mut self, key: Key, m: egui::Modifiers) {
        if !self.preedit.is_empty() {
            return;
        }
        let moved = self.caret_key(key, m).or_else(|| self.edit_key(key, m)).or_else(|| self.format_key(key, m)).or_else(|| self.command_key(key, m)).unwrap_or(false);
        if moved {
            self.scroll_to_caret = true;
            self.blink = Instant::now();
        }
    }

    /// Arrows, pages, Home and End (Shift selects).
    fn caret_key(&mut self, key: Key, m: egui::Modifiers) -> Option<bool> {
        let (cmd, sh) = (m.command, m.shift);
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
            _ => return None,
        }
        Some(true)
    }

    /// Enter, deleting, Tab, select all, undo and redo.
    fn edit_key(&mut self, key: Key, m: egui::Modifiers) -> Option<bool> {
        let (cmd, sh) = (m.command, m.shift);
        let mut moved = true;
        match key {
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
            Key::Tab if !m.ctrl => {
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
            _ => return None,
        }
        Some(moved)
    }

    /// Alignment, letter size, bold and the like, 모양 복사 off.
    fn format_key(&mut self, key: Key, m: egui::Modifiers) -> Option<bool> {
        let (cmd, sh) = (m.command, m.shift);
        match key {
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
            Key::Escape if self.painter.is_on() => {
                self.painter.cancel();
                self.status.clear();
            }
            Key::B if cmd => self.toggle(|s| &mut s.bold),
            Key::I if cmd => self.toggle(|s| &mut s.italic),
            Key::U if cmd => self.toggle(|s| &mut s.underline),
            _ => return None,
        }
        Some(true)
    }

    /// Tabs, files, windows and zoom.
    fn command_key(&mut self, key: Key, m: egui::Modifiers) -> Option<bool> {
        let (cmd, sh) = (m.command, m.shift);
        let mut moved = true;
        match key {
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
            Key::F9 => self.open_hanja(),
            Key::F8 => self.fix_input_mode(),
            Key::T if cmd && sh => self.translate.open(&mut self.ed),
            Key::S if cmd => self.save(sh),
            Key::P if cmd => self.export_pdf(true),
            Key::F | Key::H if cmd => {
                let sel = self.ed.selected_text();
                let q = if sel.is_empty() || sel.contains('\n') { self.find.as_ref().map(|f| f.query.clone()).unwrap_or_default() } else { sel };
                let r = self.find.as_ref().map(|f| f.with.clone()).unwrap_or_default();
                self.find = Some(crate::features::find_replace::ui::FindBar { query: q, with: r, focus: true });
            }
            Key::O if cmd => self.open_dialog(),
            Key::F7 => self.open_page_setup(),
            Key::N if cmd => self.new_doc(),
            Key::Plus | Key::Equals if cmd => self.zoom = (self.zoom * 1.1).min(5.0),
            Key::Minus if cmd => self.zoom = (self.zoom / 1.1).max(0.25),
            Key::Num0 if cmd => self.zoom = 1.0,
            _ => return None,
        }
        Some(moved)
    }

    pub(super) fn insert_run(&mut self, kind: RunKind) {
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

    pub(super) fn toggle(&mut self, f: fn(&mut CharStyle) -> &mut bool) {
        let cur = *f(&mut self.ed.doc.char_styles[self.ed.style_shown()].clone());
        self.ed.restyle(&|s| *f(s) = !cur);
    }

    /// Puts letters still being composed by the input method into the text.
    pub(super) fn commit_preedit(&mut self) {
        if !self.preedit.is_empty() {
            let t = std::mem::take(&mut self.preedit);
            self.ed.insert(&t);
            self.committed = Some(t);
            self.interrupt_ime = true;
            self.after_edit();
        }
    }

    pub(super) fn select_paragraph(&mut self) {
        let path = self.ed.caret.path.clone();
        let n = self.ed.doc.para(&path).map(Para::len).unwrap_or(0);
        self.ed.set_caret(Pos { path: path.clone(), off: 0 }, false);
        self.ed.set_caret(Pos { path, off: n }, true);
    }

    pub(super) fn select_word(&mut self) {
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
}
