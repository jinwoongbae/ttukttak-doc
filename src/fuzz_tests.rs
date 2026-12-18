//! Random editing on real documents: nothing may panic, the caret must stay
//! valid, and the result must save and reopen in every format.

use crate::entities::editor::{Editor, Pos};
use crate::shared::lib::fonts::FontDb;
use crate::entities::document::layout::Layouter;
use crate::entities::document::model::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

const TEXTS: [&str; 8] = ["가", "한글 문서", "abc", " ", "\t", "\n", "줄\n바꿈\n", "😀é"];

fn check(e: &mut Editor, step: usize, op: &str) {
    let ok = |e: &Editor, p: &Pos| e.doc.para(&p.path).is_some_and(|para| p.off <= para.len());
    assert!(ok(e, &e.caret), "step {step} after {op}: caret invalid {:?}", e.caret);
    if let Some(a) = e.anchor.clone() {
        assert!(ok(e, &a), "step {step} after {op}: anchor invalid {a:?}");
    }
    for p in e.doc.para_paths() {
        let para = e.doc.para(&p).unwrap();
        for r in &para.runs {
            assert!(r.cs < e.doc.char_styles.len(), "step {step} after {op}: bad cs");
        }
        assert!(para.ps < e.doc.para_styles.len(), "step {step} after {op}: bad ps");
    }
    for s in &e.doc.sections {
        assert!(!s.blocks.is_empty(), "step {step} after {op}: empty section");
    }
}

fn fuzz(doc: Document, seed: u64, steps: usize, fonts: &mut FontDb) -> Result<(), String> {
    let mut e = Editor::new(doc);
    let mut rng = Rng(seed | 1);
    let mut log: Vec<String> = Vec::new();
    for step in 0..steps {
        let paths = e.paths().to_vec();
        let op = rng.below(26);
        let name = match op {
            0..=3 => {
                let p = paths[rng.below(paths.len())].clone();
                let n = e.doc.para(&p).map(|x| x.len()).unwrap_or(0);
                let off = rng.below(n + 1);
                let ext = rng.below(3) == 0;
                e.set_caret(Pos { path: p.clone(), off }, ext);
                format!("set_caret {:?} {off} {ext}", p.0)
            }
            4..=7 => {
                let t = TEXTS[rng.below(TEXTS.len())];
                e.insert(t);
                format!("insert {t:?}")
            }
            8 => { e.newline(); "newline".into() }
            9 | 10 => { e.backspace(); "backspace".into() }
            11 => { e.delete(); "delete".into() }
            12 => { let x = rng.below(2) == 0; e.left(x); "left".into() }
            13 => { let x = rng.below(2) == 0; e.right(x); "right".into() }
            14 => { e.select_all(); "select_all".into() }
            15 => { e.delete_selection(); "delete_selection".into() }
            16 => { let v = 6.0 + rng.below(30) as f32; e.restyle(&|s| { s.size = v; s.bold = !s.bold; }); "restyle".into() }
            17 => { e.restyle_paras(&|p| p.align = Align::Center); "restyle_paras".into() }
            18 => { e.undo(); "undo".into() }
            19 => { e.redo(); "redo".into() }
            20 => { e.find_next("문"); "find".into() }
            21 => { let n = e.replace_all("가", "가나"); format!("replace_all {n}") }
            22 => { let (r, c) = (1 + rng.below(3), 1 + rng.below(3)); e.insert_table(r, c); format!("insert_table {r}x{c}") }
            23 => { let b = rng.below(2) == 0; if rng.below(2) == 0 { e.add_row(b) } else { e.add_col(b) }; "add row/col".into() }
            24 => { match rng.below(3) { 0 => e.delete_row(), 1 => e.delete_col(), _ => e.delete_table() }; "delete row/col/table".into() }
            _ => { let s = e.selected_text(); format!("copy {}", s.chars().count()) }
        };
        log.push(name.clone());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut e, step, &name)));
        if let Err(p) = r {
            let msg = p.downcast_ref::<String>().cloned().unwrap_or_default();
            return Err(format!("{msg}\nlast ops: {:?}", &log[log.len().saturating_sub(8)..]));
        }
        if step % 25 == 0 {
            let _ = Layouter::run(&e.doc, fonts);
        }
    }
    let _ = Layouter::run(&e.doc, fonts);
    for (fmt, w) in [("hwpx", crate::entities::document::api::hwpx_write::write as fn(&Document) -> Result<Vec<u8>, String>), ("docx", crate::entities::document::api::docx::write)] {
        let bytes = w(&e.doc).map_err(|x| format!("{fmt} write: {x}"))?;
        let back = if fmt == "hwpx" { crate::entities::document::api::hwpx::read(&bytes) } else { crate::entities::document::api::docx::read(&bytes) }.map_err(|x| format!("{fmt} reread: {x}"))?;
        let (a, b) = (e.doc.plain_text().replace(['\u{FFFC}', '\u{1}'], ""), back.plain_text().replace(['\u{FFFC}', '\u{1}'], ""));
        let norm = |s: &str| s.split_whitespace().collect::<String>();
        if norm(&a) != norm(&b) {
            if std::env::var("TT_FUZZ_DUMP").is_ok() {
                let dump = |d: &Document| d.para_paths().iter().map(|p| format!("{:?} {:?}", p.0, d.para(p).unwrap().plain_text())).collect::<Vec<_>>().join("\n");
                println!("--- before\n{}\n--- after\n{}", dump(&e.doc), dump(&back));
            }
            let (x, y) = (norm(&a), norm(&b));
            let i = x.chars().zip(y.chars()).take_while(|(p, q)| p == q).count();
            let near = |t: &str| t.chars().skip(i.saturating_sub(15)).take(40).collect::<String>();
            return Err(format!("{fmt} round trip changed text at {i}: {:?} vs {:?} ({} vs {} chars)\nlast ops: {:?}", near(&x), near(&y), a.chars().count(), b.chars().count(), &log[log.len().saturating_sub(8)..]));
        }
    }
    Ok(())
}

#[test]
fn random_editing_on_samples() {
    let Ok(dir) = std::env::var("TT_SAMPLES") else { return };
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for sub in ["hwplib/sample_hwp", "hwpxlib/testFile", "python-docx"] {
        let mut stack = vec![std::path::PathBuf::from(&dir).join(sub)];
        while let Some(d) = stack.pop() {
            for ent in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = ent.path();
                if p.is_dir() { stack.push(p) } else if matches!(p.extension().and_then(|x| x.to_str()), Some("hwp" | "hwpx" | "docx")) { files.push(p) }
            }
        }
    }
    files.sort();
    let mut fonts = FontDb::system();
    let mut failures = Vec::new();
    let runs: usize = std::env::var("TT_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    for (i, f) in files.iter().enumerate() {
        if std::env::var("TT_FUZZ_FILE").is_ok_and(|w| !f.to_string_lossy().contains(&w)) { continue }
        let Ok(doc) = crate::entities::document::api::open(f) else { continue };
        if doc.para_paths().len() > 3000 { continue }
        for k in 0..runs {
            let seed = 0x9E37_79B9 ^ ((i * 1000 + k) as u64 * 0x1000_0001);
            let d = doc.clone();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fuzz(d, seed, 300, &mut fonts)));
            match r {
                Ok(Ok(())) => {}
                Ok(Err(m)) => failures.push(format!("{} seed {seed:x}: {m}", f.display())),
                Err(p) => failures.push(format!("{} seed {seed:x}: PANIC {}", f.display(), p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())),
            }
        }
    }
    for f in failures.iter().take(15) {
        println!("FAIL {f}\n");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}
