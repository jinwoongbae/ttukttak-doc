//! The pages on screen: drawing them, the caret, the mouse.

use super::*;

impl App {
    pub(super) fn scale(&self) -> f32 {
        self.zoom * PT
    }

    /// The line the caret is on: the end of a wrapped line when put there.
    pub(super) fn caret_line(&self) -> Option<usize> {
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
    pub(super) fn place(&mut self, li: usize, off: usize, extend: bool) {
        let l = &self.layout.lines[li];
        let p = Pos { path: l.path.clone(), off };
        let wraps = self.layout.lines.get(li + 1).is_some_and(|n| n.path == l.path);
        let at_end = wraps && off == l.end && off > l.start;
        self.ed.set_caret(p.clone(), extend);
        self.eol = at_end.then_some(p);
    }

    pub(super) fn caret_screen(&self) -> Option<Rect> {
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
    pub(super) fn vertical(&mut self, dir: i32, extend: bool) -> bool {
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
    pub(super) fn page_move(&mut self, dir: i32, extend: bool) {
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

    pub(super) fn line_edge(&mut self, end: bool, extend: bool) {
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

    pub(super) fn pages(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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
            let (area, _resp) = ui.allocate_exact_size(Vec2::new(avail, total_h), Sense::click_and_drag());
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
            if focused && !self.confirm_close && !self.confirm_lossy && !self.choose_format && self.page_dlg.is_none() && self.hf_dlg.is_none() && self.recover.is_empty() && !self.hanja.is_open() && !self.translate.is_open() && !self.picker.is_open() {
                self.handle_keys(ctx);
            }
        });
        let _ = caret_rect;
    }

    /// Where the picture at `off` is drawn: its page and box on the page.
    pub(super) fn picture_box(&self, path: &ParaPath, off: usize) -> Option<(usize, Rect)> {
        let (w, h) = self.ed.picture_at(path, off)?;
        let li = self.layout.line_index(path, off)?;
        let l = &self.layout.lines[li];
        let x = *l.xs.get(off.checked_sub(l.start)?)?;
        Some((l.page, Rect::from_min_size(Pos2::new(x, l.baseline - h), Vec2::new(w, h))))
    }

    /// The picture the selection is exactly, if it is one.
    pub(super) fn selected_picture(&mut self) -> Option<(ParaPath, usize)> {
        let (a, b) = self.ed.selection()?;
        (a.path == b.path && b.off == a.off + 1 && self.ed.picture_at(&a.path, a.off).is_some()).then_some((a.path, a.off))
    }
}
