//! 그림 크기: a frame round the selected picture, and a handle at its
//! corner to drag it bigger or smaller (its shape kept).

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::entities::document::layout::Layout;
use crate::entities::document::model::ParaPath;
use crate::entities::editor::Editor;
use crate::shared::ui::theme;

#[derive(Default)]
pub struct PictureHandle {
    /// The picture being resized, its shape, and whether nothing moved yet.
    drag: Option<(ParaPath, usize, f32, bool)>,
}

/// Where the picture at `off` in paragraph `path` is: its page, and its box
/// on the page in points.
pub fn picture_box(ed: &Editor, layout: &Layout, path: &ParaPath, off: usize) -> Option<(usize, Rect)> {
    let (w, h) = ed.picture_at(path, off)?;
    let li = layout.line_index(path, off)?;
    let l = &layout.lines[li];
    let x = *l.xs.get(off.checked_sub(l.start)?)?;
    Some((l.page, Rect::from_min_size(Pos2::new(x, l.baseline - h), Vec2::new(w, h))))
}

/// The picture the selection is exactly, if it is one.
pub fn selected_picture(ed: &mut Editor) -> Option<(ParaPath, usize)> {
    let (a, b) = ed.selection()?;
    (a.path == b.path && b.off == a.off + 1 && ed.picture_at(&a.path, a.off).is_some()).then_some((a.path, a.off))
}

impl PictureHandle {
    /// The handle is being dragged (the mouse is not for the text then).
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Draws the frame and handle on the pages (`page_rects` on screen, `s`
    /// screen points per point) and resizes while the handle is dragged.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, id: egui::Id, ed: &mut Editor, layout: &Layout, page_rects: &[Rect], s: f32) {
        let Some((ppath, poff)) = selected_picture(ed) else { return };
        let Some((page, b)) = picture_box(ed, layout, &ppath, poff) else { return };
        let Some(pr) = page_rects.get(page).copied() else { return };
        let sr = Rect::from_min_max(pr.min + b.min.to_vec2() * s, pr.min + b.max.to_vec2() * s);
        painter.rect_stroke(sr, 0.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Outside);
        let hr = Rect::from_center_size(sr.right_bottom(), Vec2::splat(10.0));
        let h = ui.interact(hr, id, Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeNwSe);
        painter.rect_filled(hr, 2.0, Color32::WHITE);
        painter.rect_stroke(hr, 2.0, Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
        if h.drag_started() {
            self.drag = Some((ppath.clone(), poff, b.height() / b.width().max(1.0), true));
        }
        if h.dragged()
            && let Some(p) = h.interact_pointer_pos()
            && let Some((dp, doff, aspect, first)) = self.drag.clone()
        {
            // Not wider than the text (or cell) it sits in.
            let room = ed.room_here();
            let w = ((p.x - sr.left()) / s).clamp(8.0, room);
            ed.set_picture_size(&dp, doff, w, w * aspect, first);
            self.drag = Some((dp, doff, aspect, false));
        }
        if h.drag_stopped() {
            self.drag = None;
        }
    }
}
