//! The toolbar: its groups and what their buttons do.

use super::*;

impl App {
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
    pub(super) fn size_box(&mut self, ui: &mut egui::Ui, cs: &CharStyle, sizes: &[f32], w: f32) -> Option<f32> {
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

    pub(super) fn step_size(&mut self, up: bool, by_point: bool) {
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

    pub(super) fn insert_picture(&mut self) {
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
