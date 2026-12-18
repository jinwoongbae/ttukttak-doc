//! A picture's size.

use super::*;

impl Editor {
    /// The picture at `off` in paragraph `path`: its size.
    pub fn picture_at(&self, path: &ParaPath, off: usize) -> Option<(f32, f32)> {
        let para = self.doc.para(path)?;
        let mut pos = 0;
        for r in &para.runs {
            let n = r.len();
            if off >= pos && off < pos + n {
                return match &r.kind {
                    RunKind::Picture(p) => Some((p.width, p.height)),
                    _ => None,
                };
            }
            pos += n;
        }
        None
    }

    /// Resizes the picture at `off`; `first` starts an undo step (the first
    /// move of a drag), later moves join it.
    pub fn set_picture_size(&mut self, path: &ParaPath, off: usize, w: f32, h: f32, first: bool) {
        if first {
            self.begin(false);
        }
        let Some(para) = self.doc.para_mut(path) else { return };
        let mut pos = 0;
        for r in &mut para.runs {
            let n = r.len();
            if off >= pos && off < pos + n {
                if let RunKind::Picture(p) = &mut r.kind {
                    p.width = w.max(8.0);
                    p.height = h.max(8.0);
                }
                break;
            }
            pos += n;
        }
        self.changed();
    }
}
