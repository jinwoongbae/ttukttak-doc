//! A document as JSON for a person, a script or an AI tool to read.

use crate::entities::document::layout;
use crate::entities::document::model::{Block, Document, RunKind};
use crate::shared::lib::fonts::FontDb;
use serde_json::{Value, json};
use std::path::Path;

fn mm(pt: f32) -> f32 {
    (pt * 25.4 / 72.0 * 10.0).round() / 10.0
}

/// What the document holds, and its first `limit` paragraphs.
pub fn info(doc: &Document, path: &Path, limit: usize) -> Value {
    let mut fonts = FontDb::system();
    let pages = layout::Layouter::run(doc, &mut fonts).pages.len();
    let (mut tables, mut pictures) = (Vec::new(), 0usize);
    fn walk(blocks: &[Block], tables: &mut Vec<Value>, pictures: &mut usize) {
        for b in blocks {
            match b {
                Block::Para(p) => *pictures += p.runs.iter().filter(|r| matches!(r.kind, RunKind::Picture(_))).count(),
                Block::Table(t) => {
                    tables.push(json!({"rows": t.rows(), "cols": t.col_widths.len()}));
                    for c in &t.cells {
                        walk(&c.blocks, tables, pictures);
                    }
                }
            }
        }
    }
    let mut sections = Vec::new();
    for s in &doc.sections {
        walk(&s.blocks, &mut tables, &mut pictures);
        let text = |blocks: &[Block]| {
            let d = Document { sections: vec![crate::entities::document::model::Section { blocks: blocks.to_vec(), ..Default::default() }], ..Default::default() };
            d.plain_text().trim().to_string()
        };
        let p = &s.page;
        sections.push(json!({
            "page_mm": {"width": mm(p.width), "height": mm(p.height), "left": mm(p.left), "right": mm(p.right), "top": mm(p.top), "bottom": mm(p.bottom)},
            "header": text(&s.header),
            "footer": text(&s.footer),
            "page_number": format!("{:?}", s.page_num),
        }));
    }
    let mut used: Vec<String> = Vec::new();
    let paths = doc.para_paths();
    let mut paras = Vec::new();
    for (i, pp) in paths.iter().enumerate() {
        let Some(p) = doc.para(pp) else { continue };
        for r in &p.runs {
            if let Some(cs) = doc.char_styles.get(r.cs)
                && !used.contains(&cs.font)
            {
                used.push(cs.font.clone());
            }
        }
        if paras.len() >= limit {
            continue;
        }
        let cs = p.runs.first().and_then(|r| doc.char_styles.get(r.cs)).cloned().unwrap_or_default();
        let ps = doc.para_styles.get(p.ps).cloned().unwrap_or_default();
        let mut v = json!({"index": i, "text": p.plain_text(), "font": cs.font, "size": cs.size, "align": format!("{:?}", ps.align)});
        if cs.bold {
            v["bold"] = json!(true);
        }
        // Path [section, block, …]: longer when inside a table cell.
        if pp.0.len() > 2 {
            v["in_table"] = json!(true);
        }
        paras.push(v);
    }
    let text = doc.plain_text();
    json!({
        "file": path.display().to_string(),
        "format": doc.format.map(|f| f.ext()),
        "pages": pages,
        "paragraphs": paths.len(),
        "characters": text.chars().filter(|c| !c.is_whitespace()).count(),
        "characters_with_spaces": text.chars().filter(|c| *c != '\n').count(),
        "tables": tables,
        "pictures": pictures,
        "fonts": used,
        "sections": sections,
        "not_shown": doc.skipped.iter().map(|(n, c)| json!({"what": n, "count": c})).collect::<Vec<_>>(),
        "paragraph_list": paras,
    })
}
