//! Searching backwards (forwards is with the rest in the editor).

use super::*;

impl Editor {
    /// Selects the previous occurrence of `q` before the selection or caret (wrapping around).
    pub fn find_prev(&mut self, q: &str) -> bool {
        if q.is_empty() {
            return false;
        }
        let q = fold(q);
        self.refresh_order();
        let n = self.order.len();
        if n == 0 {
            return false;
        }
        let here = self.selection().map(|(a, _)| a).unwrap_or_else(|| self.caret.clone());
        let start = self.index_of(&here.path);
        for k in 0..=n {
            let i = (start + n - k % n) % n;
            let path = self.order[i].clone();
            let Some(p) = self.doc.para(&path) else { continue };
            let text = fold(&p.plain_text());
            // Matches that start before `limit`.
            let limit = if k == 0 { here.off } else { text.len() + 1 };
            let mut found = None;
            let mut from = 0;
            while let Some(pos) = find_chars(&text, &q, from, usize::MAX) {
                if pos >= limit || (k == n && pos < here.off) {
                    break;
                }
                found = Some(pos);
                from = pos + 1;
            }
            if let Some(pos) = found {
                self.anchor = Some(Pos { path: path.clone(), off: pos });
                self.caret = Pos { path, off: pos + q.len() };
                self.typing = false;
                return true;
            }
        }
        false
    }
}
