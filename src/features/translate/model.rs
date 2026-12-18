//! 번역 on the document: the stretches to translate, and putting the
//! translations in.

use crate::entities::document::model::ParaPath;
use crate::entities::editor::{Editor, Pos};

/// A stretch of one paragraph to translate.
#[derive(Clone, Debug)]
pub struct Segment {
    pub path: ParaPath,
    pub from: usize,
    pub to: usize,
    pub text: String,
}

/// What to translate: the selected part of each paragraph, or (with
/// nothing selected, or `whole`) every paragraph with text in it.
pub fn segments(ed: &mut Editor, whole: bool) -> Vec<Segment> {
    let sel = if whole { None } else { ed.selection() };
    let paths = ed.paths().to_vec();
    let mut out = Vec::new();
    for p in paths.iter().cloned() {
        let Some(para) = ed.doc.para(&p) else { continue };
        let n = para.len();
        let (from, to) = match &sel {
            None => (0, n),
            Some((a, b)) => {
                let (ia, ib, ip) = (paths.iter().position(|x| *x == a.path), paths.iter().position(|x| *x == b.path), paths.iter().position(|x| *x == p));
                let (Some(ia), Some(ib), Some(ip)) = (ia, ib, ip) else { continue };
                if ip < ia || ip > ib {
                    continue;
                }
                (if ip == ia { a.off } else { 0 }, if ip == ib { b.off.min(n) } else { n })
            }
        };
        let text: String = para.plain_text().chars().skip(from).take(to.saturating_sub(from)).collect();
        if !text.trim().is_empty() {
            out.push(Segment { path: p, from, to, text });
        }
    }
    out
}

/// Puts translations in, as one undo step: in place of the originals, or
/// (`below`) as a new paragraph under each one.
pub fn apply(ed: &mut Editor, done: &[(Segment, String)], below: bool) {
    if done.is_empty() {
        return;
    }
    ed.begin(false);
    // From the end, so the places before stay where they are.
    for (seg, tr) in done.iter().rev() {
        let Some(p) = ed.doc.para(&seg.path) else { continue };
        let n = p.len();
        if below {
            let cs = p.style_at(n).or_else(|| p.style_at(1)).unwrap_or(0);
            ed.caret = Pos { path: seg.path.clone(), off: n };
            ed.split_here();
            let at = ed.caret.clone();
            if let Some(np) = ed.doc.para_mut(&at.path) {
                np.insert_text(0, tr, cs);
            }
        } else {
            let cs = p.style_at(seg.from + 1).unwrap_or(0);
            let p = ed.doc.para_mut(&seg.path).unwrap();
            p.delete(seg.from, seg.to.min(n));
            p.insert_text(seg.from, tr, cs);
        }
    }
    ed.anchor = None;
    let first = &done[0].0;
    ed.caret = Pos { path: first.path.clone(), off: first.from };
    ed.changed();
    ed.refresh_order();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::document::model::Document;

    fn ed(text: &str) -> Editor {
        let mut e = Editor::new(Document::blank());
        e.insert(text);
        e
    }

    fn text(e: &Editor) -> String {
        e.doc.plain_text()
    }

    #[test]
    fn translations_go_in_place_or_below() {
        let mut e = ed("안녕\n\n반가워");
        let segs = segments(&mut e, true);
        assert_eq!(segs.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), vec!["안녕", "반가워"]);
        let done: Vec<_> = segs.iter().cloned().zip(["Hello".to_string(), "Nice to meet you".to_string()]).collect();
        let mut below = ed("안녕\n\n반가워");
        apply(&mut e, &done, false);
        assert_eq!(text(&e), "Hello\n\nNice to meet you\n");
        apply(&mut below, &done, true);
        assert_eq!(text(&below), "안녕\nHello\n\n반가워\nNice to meet you\n");
        // One undo step takes it all back.
        assert!(e.undo());
        assert_eq!(text(&e), "안녕\n\n반가워\n");
        // Part of a paragraph.
        let mut e = ed("나는 학생이다");
        let p = e.caret.path.clone();
        e.set_caret(Pos { path: p.clone(), off: 3 }, false);
        e.set_caret(Pos { path: p, off: 6 }, true);
        let segs = segments(&mut e, false);
        assert_eq!((segs.len(), segs[0].text.as_str()), (1, "학생이"));
        apply(&mut e, &[(segs[0].clone(), "student".into())], false);
        assert_eq!(text(&e), "나는 student다\n");
    }
}
