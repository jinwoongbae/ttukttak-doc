//! Merging and splitting table cells.

use super::*;

impl Editor {
    /// The table both ends of the selection are in, with their cell indices.
    fn selected_cells(&self) -> Option<(Vec<usize>, usize, usize)> {
        let (tp, cb) = self.table_here()?;
        let a = self.anchor.as_ref()?;
        let ap = &a.path.0;
        if ap.len() < tp.len() + 2 || ap[..tp.len()] != tp[..] {
            return None;
        }
        let ca = ap[tp.len()];
        Some((tp, ca, cb))
    }

    /// 칸 합치기: the cells the selection spans become one; their text is kept,
    /// one after another. Returns false when there is nothing to merge.
    pub fn merge_cells(&mut self) -> bool {
        let Some((tp, ca, cb)) = self.selected_cells() else { return false };
        if ca == cb {
            return false;
        }
        let Some(t) = self.table_mut(&tp) else { return false };
        let (a, b) = (&t.cells[ca], &t.cells[cb]);
        let (mut r0, mut c0) = (a.row.min(b.row), a.col.min(b.col));
        let (mut r1, mut c1) = ((a.row + a.rows).max(b.row + b.rows), (a.col + a.cols).max(b.col + b.cols));
        // Grow over merged cells that stick out of the box.
        loop {
            let mut grew = false;
            for c in &t.cells {
                let inside = c.row < r1 && c.row + c.rows > r0 && c.col < c1 && c.col + c.cols > c0;
                if inside && (c.row < r0 || c.col < c0 || c.row + c.rows > r1 || c.col + c.cols > c1) {
                    r0 = r0.min(c.row);
                    c0 = c0.min(c.col);
                    r1 = r1.max(c.row + c.rows);
                    c1 = c1.max(c.col + c.cols);
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        self.begin(false);
        let t = self.table_mut(&tp).unwrap();
        let inside: Vec<usize> = (0..t.cells.len()).filter(|&i| {
            let c = &t.cells[i];
            c.row >= r0 && c.row < r1 && c.col >= c0 && c.col < c1
        }).collect();
        let Some(&keep) = inside.iter().find(|&&i| t.cells[i].row == r0 && t.cells[i].col == c0) else { return false };
        let mut blocks = Vec::new();
        for &i in &inside {
            for b in std::mem::take(&mut t.cells[i].blocks) {
                // Empty paragraphs of the other cells do not pile up.
                if blocks.is_empty() || !matches!(&b, Block::Para(p) if p.is_empty()) {
                    blocks.push(b);
                }
            }
        }
        if blocks.is_empty() {
            blocks.push(Block::Para(Para::new(0)));
        }
        let k = &mut t.cells[keep];
        k.rows = r1 - r0;
        k.cols = c1 - c0;
        k.blocks = blocks;
        let mut n = 0;
        t.cells.retain(|_| {
            let i = n;
            n += 1;
            i == keep || !inside.contains(&i)
        });
        let new_keep = keep - inside.iter().filter(|&&i| i < keep).count();
        let mut cp = tp.clone();
        cp.extend([new_keep, 0]);
        self.anchor = None;
        self.caret = Pos { path: ParaPath(cp), off: 0 };
        self.changed();
        self.refresh_order();
        self.clamp();
        true
    }

    /// 칸 나누기: a merged cell back into single cells (its text stays in the
    /// first). Returns false when the caret's cell is not merged.
    pub fn split_cell(&mut self) -> bool {
        let Some((tp, ci)) = self.table_here() else { return false };
        let ps = self.para_style_here();
        let Some(t) = self.table_mut(&tp) else { return false };
        let c = t.cells[ci].clone();
        if c.rows == 1 && c.cols == 1 {
            return false;
        }
        self.begin(false);
        let t = self.table_mut(&tp).unwrap();
        t.cells[ci].rows = 1;
        t.cells[ci].cols = 1;
        for r in c.row..c.row + c.rows {
            for col in c.col..c.col + c.cols {
                if (r, col) != (c.row, c.col) {
                    t.cells.push(Cell { row: r, col, rows: 1, cols: 1, blocks: vec![Block::Para(Para::new(ps))], ..c.clone() });
                }
            }
        }
        self.sort_cells(&tp);
        self.changed();
        self.refresh_order();
        self.clamp();
        true
    }
}
