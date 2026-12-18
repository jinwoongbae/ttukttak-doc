//! The toolbar: its groups and what their buttons do.

use super::*;

impl App {
    pub(super) fn step_size(&mut self, up: bool, by_point: bool) {
        let cur = self.ed.doc.char_styles[self.ed.style_shown()].size;
        let v = crate::features::font_size::model::step(cur, up, by_point);
        self.ed.restyle(&|s| s.size = v);
    }

    /// One row that scrolls sideways, or (with "툴바 펼쳐 보기") rows that
    /// wrap; the box to switch shows when the row does not fit.
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn toolbar_groups(&mut self, ui: &mut egui::Ui) {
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
                    let on = self.painter.is_on();
                    let r = tool_button(ui, Icon::Painter, "모양 복사", "모양 복사: 지금 글자의 모양을 집어서, 다음에 끌어서 고른 글자에 입힙니다 (Esc: 그만두기)");
                    if on {
                        ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
                    }
                    if r.clicked() {
                        self.painter.toggle(&self.ed);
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
                        self.translate.open(&mut self.ed);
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
                        let (header, footer, num) = self.ed.header_footer();
                        self.hf_dlg = Some(crate::features::header_footer::ui::Dialog { header, footer, num });
                    }
                });
            }
        }
    }

    pub(super) fn doc_fonts(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for c in &self.ed.doc.char_styles {
            if v.len() < 12 && !c.font.is_empty() && !v.iter().any(|f| f.eq_ignore_ascii_case(&c.font)) {
                v.push(c.font.clone());
            }
        }
        v
    }

    pub(super) fn set_font(&mut self, font: String) {
        self.ed.restyle(&|s| {
            s.font = font.clone();
            s.latin = font.clone();
        });
        self.scroll_to_caret = false;
    }

    pub(super) fn char_group(&mut self, ui: &mut egui::Ui) {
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
                use crate::features::font_size::model::{SIZES, step};
                let mut pick = self.size_box.show(ui, cs.size, &SIZES, size_w);
                if size_step_button(ui, true, "글자 크게").clicked() {
                    pick = Some(step(cs.size, true, false));
                }
                if size_step_button(ui, false, "글자 작게").clicked() {
                    pick = Some(step(cs.size, false, false));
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
                if let Some(col) = self.pens.button(ui, Ink::Text, Some(cs.color), "글자 색") {
                    let col = col.unwrap_or(Color(0, 0, 0));
                    self.ed.restyle(&|s| s.color = col);
                }
                if let Some(col) = self.pens.button(ui, Ink::Marker, cs.highlight, "형광펜") {
                    self.ed.restyle(&|s| s.highlight = col);
                }
            });
        });
    }

    pub(super) fn para_group(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn insert_group(&mut self, ui: &mut egui::Ui) {
        let resp = tool_button(ui, Icon::Table, "표", "표 만들기와 고치기");
        egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new("table-menu")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            match self.table.menu(ui, &mut self.ed) {
                Some(crate::features::table::ui::Done::Made) => self.after_edit(),
                Some(crate::features::table::ui::Done::Changed) => self.scroll_to_caret = true,
                None => {}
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
            if let Some(t) = self.symbols.panel(ui) {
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

    pub(super) fn insert_picture(&mut self) {
        use crate::features::insert_picture::{model, ui};
        let Some(path) = ui::pick_file() else { return };
        let pic = match model::read(&path) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let page = &self.ed.doc.sections[self.ed.caret.path.0[0]].page;
        let (w, h) = model::fit(pic.size, self.ed.room_here(), page);
        let i = self.ed.insert_picture(pic.bytes, pic.ext, w, h);
        // An undo may have dropped a picture that had this number.
        self.renderer.forget_image(i);
        self.after_edit();
        self.want_focus = true;
    }

    /// 쪽 추가: an empty page right after the caret's page.
    pub(super) fn add_page(&mut self) {
        let here = self.layout.caret(&self.ed.caret.path, self.ed.caret.off).map(|c| c.0).unwrap_or(0);
        // Where the next page's body text begins, if there is a next page.
        let next = self.layout.lines.iter().find(|l| l.page == here + 1 && l.path.0.get(1).is_some_and(|&b| b < usize::MAX - 2)).map(|l| Pos { path: l.path.clone(), off: l.start });
        self.ed.add_page(next);
        self.after_edit();
        self.status = format!("{}쪽 뒤에 빈 쪽을 넣었습니다", here + 1);
        self.doc_focus = true;
    }

    pub(super) fn page_break(&mut self) {
        if self.ed.page_break() {
            self.after_edit();
        } else {
            self.status = "표 안에서는 쪽을 나눌 수 없습니다".into();
        }
        self.doc_focus = true;
    }
}
