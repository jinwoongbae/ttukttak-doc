//! Reading HWPX (OWPML, KS X 6101): a zip of XML parts. The header part
//! holds the fonts and the character, paragraph and border styles; each
//! section part holds the text.

use std::collections::HashMap;
use std::io::Read;

use crate::entities::document::model::*;
use crate::shared::lib::xml::{self, Elem, Node};

pub fn hwpunit(v: f32) -> f32 {
    v / 100.0
}

/// Paragraph margins, indents and spacing are stored doubled (HWP and HWPX).
pub fn para_margin(v: f32) -> f32 {
    v / 200.0
}

pub fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    if s.eq_ignore_ascii_case("none") || s.len() < 6 {
        return None;
    }
    let s = &s[s.len() - 6..];
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// "0.12 mm" -> points.
fn parse_width(s: &str) -> f32 {
    let t = s.trim();
    let num: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let v: f32 = num.parse().unwrap_or(0.1);
    if t.ends_with("mm") { v * 72.0 / 25.4 } else { v }
}

fn line_kind(s: &str) -> LineKind {
    match s {
        "NONE" => LineKind::None,
        "DASH" | "LONG_DASH" | "DASH_DOT" | "DASH_DOT_DOT" => LineKind::Dash,
        "DOT" | "CIRCLE" => LineKind::Dot,
        "DOUBLE_SLIM" | "SLIM_THICK" | "THICK_SLIM" | "SLIM_THICK_SLIM" => LineKind::Double,
        _ => LineKind::Solid,
    }
}

struct Ctx<'a> {
    doc: &'a mut Document,
    /// charPr id -> index in doc.char_styles (same order, but kept explicit).
    cs: HashMap<String, usize>,
    ps: HashMap<String, usize>,
    bf: HashMap<String, usize>,
    /// Manifest id -> (path in zip).
    bin: HashMap<String, String>,
    bin_loaded: HashMap<String, usize>,
    files: HashMap<String, Vec<u8>>,
}

pub fn read(bytes: &[u8]) -> Result<Document, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("hwpx 압축을 풀 수 없습니다: {e}"))?;
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let mut v = Vec::new();
        f.read_to_end(&mut v).map_err(|e| e.to_string())?;
        files.insert(name, v);
    }
    let mut doc = Document { format: Some(Format::Hwpx), ..Default::default() };

    // Package manifest: the header, the sections in order, binary items.
    let hpf_path = files
        .get("META-INF/container.xml")
        .and_then(|c| xml::parse(c).ok())
        .and_then(|c| {
            let mut v = Vec::new();
            c.find_all("rootfile", &mut v);
            v.iter().filter_map(|r| r.attr("full-path")).find(|p| p.ends_with(".hpf")).map(String::from)
        })
        .unwrap_or_else(|| "Contents/content.hpf".to_string());
    let mut header = "Contents/header.xml".to_string();
    let mut sections: Vec<String> = Vec::new();
    let mut bin = HashMap::new();
    if let Some(hpf) = files.get(&hpf_path).and_then(|d| xml::parse(d).ok()) {
        let mut items = Vec::new();
        hpf.find_all("item", &mut items);
        let mut by_id = HashMap::new();
        for it in &items {
            let (Some(id), Some(href)) = (it.attr("id"), it.attr("href")) else { continue };
            by_id.insert(id.to_string(), href.to_string());
            if id == "header" {
                header = href.to_string();
            }
            if it.attr("media-type").is_some_and(|m| m.starts_with("image/")) || href.starts_with("BinData/") {
                bin.insert(id.to_string(), href.to_string());
            }
        }
        let mut refs = Vec::new();
        hpf.find_all("itemref", &mut refs);
        for r in refs {
            if let Some(h) = r.attr("idref").and_then(|i| by_id.get(i)) {
                if h.contains("section") {
                    sections.push(h.clone());
                }
            }
        }
    }
    if sections.is_empty() {
        let mut v: Vec<String> = files.keys().filter(|k| k.starts_with("Contents/section") && k.ends_with(".xml")).cloned().collect();
        v.sort_by_key(|k| k.trim_start_matches("Contents/section").trim_end_matches(".xml").parse::<u32>().unwrap_or(0));
        sections = v;
    }
    if sections.is_empty() {
        return Err("hwpx 안에 본문(section)이 없습니다".into());
    }

    let mut ctx = Ctx { doc: &mut doc, cs: HashMap::new(), ps: HashMap::new(), bf: HashMap::new(), bin, bin_loaded: HashMap::new(), files };
    if let Some(h) = ctx.files.get(&header).and_then(|d| xml::parse(d).ok()) {
        ctx.header(&h);
    }
    for s in sections {
        let Some(data) = ctx.files.get(&s) else { continue };
        let sec = xml::parse(data)?;
        let section = ctx.section(&sec);
        ctx.doc.sections.push(section);
    }
    doc.ensure_editable();
    Ok(doc)
}

impl Ctx<'_> {
    fn header(&mut self, h: &Elem) {
        // Fonts per language.
        let mut fonts: HashMap<String, Vec<String>> = HashMap::new();
        let mut faces = Vec::new();
        h.find_all("fontface", &mut faces);
        for ff in faces {
            let lang = ff.attr("lang").unwrap_or("").to_string();
            let mut list = Vec::new();
            for f in ff.children_named("font") {
                let id = f.attr_i("id").unwrap_or(list.len() as i64) as usize;
                if list.len() <= id {
                    list.resize(id + 1, String::new());
                }
                list[id] = f.attr("face").unwrap_or("").to_string();
            }
            fonts.insert(lang, list);
        }
        let font = |lang: &str, id: Option<i64>| -> String {
            id.and_then(|i| fonts.get(lang)?.get(i as usize).cloned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "함초롬바탕".into())
        };

        let mut bfs = Vec::new();
        h.find_all("borderFill", &mut bfs);
        for b in bfs {
            let side = |n: &str| -> Border {
                b.child(n)
                    .map(|e| Border {
                        kind: line_kind(e.attr("type").unwrap_or("NONE")),
                        width: parse_width(e.attr("width").unwrap_or("0.1 mm")),
                        color: e.attr("color").and_then(parse_color).unwrap_or(Color::BLACK),
                    })
                    .unwrap_or_default()
            };
            let fill = b.find("winBrush").and_then(|w| w.attr("faceColor")).and_then(parse_color);
            let bf = BorderFill { left: side("leftBorder"), right: side("rightBorder"), top: side("topBorder"), bottom: side("bottomBorder"), fill };
            self.doc.border_fills.push(bf);
            self.bf.insert(b.attr("id").unwrap_or("").to_string(), self.doc.border_fills.len() - 1);
        }

        let mut cps = Vec::new();
        h.find_all("charPr", &mut cps);
        for c in cps {
            let fr = c.child("fontRef");
            let mut s = CharStyle {
                font: font("HANGUL", fr.and_then(|f| f.attr_i("hangul"))),
                latin: font("LATIN", fr.and_then(|f| f.attr_i("latin"))),
                size: hwpunit(c.attr_f("height").unwrap_or(1000.0)),
                color: c.attr("textColor").and_then(parse_color).unwrap_or(Color::BLACK),
                ..Default::default()
            };
            s.highlight = c.attr("shadeColor").and_then(parse_color).filter(|c| *c != Color::WHITE);
            s.bold = c.child("bold").is_some();
            s.italic = c.child("italic").is_some();
            s.underline = c.child("underline").is_some_and(|u| u.attr("type").is_some_and(|t| t != "NONE"));
            s.strike = c.child("strikeout").is_some_and(|u| u.attr("shape").is_some_and(|t| t != "NONE"));
            s.vert = if c.child("supscript").is_some() {
                1
            } else if c.child("subscript").is_some() {
                -1
            } else {
                0
            };
            s.ratio = c.child("ratio").and_then(|r| r.attr_f("hangul")).unwrap_or(100.0);
            s.spacing = c.child("spacing").and_then(|r| r.attr_f("hangul")).unwrap_or(0.0);
            // relSz: the size as a percent of the base for each script.
            if let Some(rel) = c.child("relSz").and_then(|r| r.attr_f("hangul")) {
                if rel > 0.0 && rel != 100.0 {
                    s.size *= rel / 100.0;
                }
            }
            self.doc.char_styles.push(s);
            self.cs.insert(c.attr("id").unwrap_or("").to_string(), self.doc.char_styles.len() - 1);
        }

        let mut pps = Vec::new();
        h.find_all("paraPr", &mut pps);
        for p in pps {
            let mut s = ParaStyle::default();
            if let Some(a) = p.child("align") {
                s.align = match a.attr("horizontal").unwrap_or("JUSTIFY") {
                    "LEFT" => Align::Left,
                    "RIGHT" => Align::Right,
                    "CENTER" => Align::Center,
                    "DISTRIBUTE" | "DISTRIBUTE_SPACE" => Align::Distribute,
                    _ => Align::Justify,
                };
            }
            if let Some(b) = p.child("breakSetting") {
                s.keep_korean_words = b.attr("breakNonLatinWord") == Some("KEEP_WORD");
                s.page_break_before = b.attr("pageBreakBefore") == Some("1");
                s.keep_with_next = b.attr("keepWithNext") == Some("1");
            }
            // Margins and line spacing sit directly in paraPr or in a
            // switch; the default branch is in plain HWPUNITs.
            let src = p.child("switch").and_then(|sw| sw.child("default")).unwrap_or(p);
            if let Some(m) = src.child("margin") {
                let v = |n: &str| m.child(n).and_then(|e| e.attr_f("value")).map(para_margin).unwrap_or(0.0);
                s.indent = v("intent");
                s.left = v("left");
                s.right = v("right");
                s.before = v("prev");
                s.after = v("next");
            }
            if let Some(ls) = src.child("lineSpacing") {
                let v = ls.attr_f("value").unwrap_or(160.0);
                s.line = match ls.attr("type").unwrap_or("PERCENT") {
                    "FIXED" => LineSpacing::Exactly(hwpunit(v)),
                    "AT_LEAST" => LineSpacing::AtLeast(hwpunit(v)),
                    "BETWEEN_LINES" => LineSpacing::Percent(100.0 + hwpunit(v) * 10.0),
                    _ => LineSpacing::Percent(v),
                };
            }
            self.doc.para_styles.push(s);
            self.ps.insert(p.attr("id").unwrap_or("").to_string(), self.doc.para_styles.len() - 1);
        }
    }

    fn cs_of(&self, id: Option<&str>) -> usize {
        id.and_then(|i| self.cs.get(i).copied()).unwrap_or(0)
    }

    fn image(&mut self, id: &str) -> Option<usize> {
        if let Some(&i) = self.bin_loaded.get(id) {
            return Some(i);
        }
        let path = self.bin.get(id).cloned().or_else(|| {
            // Some writers leave the manifest out: look in BinData by name.
            self.files.keys().find(|k| k.starts_with("BinData/") && k.rsplit('/').next().is_some_and(|n| n.split('.').next() == Some(id))).cloned()
        })?;
        let bytes = self.files.get(&path)?.clone();
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        self.doc.images.push(Image { bytes, ext });
        let i = self.doc.images.len() - 1;
        self.bin_loaded.insert(id.to_string(), i);
        Some(i)
    }

    fn section(&mut self, sec: &Elem) -> Section {
        let mut s = Section::default();
        let mut blocks = Vec::new();
        for p in sec.children_named("p") {
            self.para(p, &mut blocks, Some(&mut s));
        }
        s.blocks = blocks;
        s
    }

    fn sublist(&mut self, e: &Elem) -> Vec<Block> {
        let mut blocks = Vec::new();
        let list = e.child("subList").unwrap_or(e);
        for p in list.children_named("p") {
            self.para(p, &mut blocks, None);
        }
        blocks
    }

    /// Reads a paragraph; tables and text boxes anchored in it follow it as blocks.
    fn para(&mut self, p: &Elem, out: &mut Vec<Block>, mut sec: Option<&mut Section>) {
        let mut ps = p.attr("paraPrIDRef").and_then(|i| self.ps.get(i).copied()).unwrap_or(0);
        if p.attr("pageBreak") == Some("1") {
            let mut st = self.doc.para_styles.get(ps).cloned().unwrap_or_default();
            if !st.page_break_before {
                st.page_break_before = true;
                ps = intern(&mut self.doc.para_styles, st);
            }
        }
        let mut para = Para::new(ps);
        let mut after: Vec<Block> = Vec::new();
        for run in p.children_named("run") {
            let base_cs = self.cs_of(run.attr("charPrIDRef"));
            for e in run.elems() {
                match e.name.as_str() {
                    "t" => self.text(e, &mut para, base_cs),
                    "secPr" => {
                        if let Some(s) = sec.as_deref_mut() {
                            if let Some(pp) = e.child("pagePr") {
                                let m = pp.child("margin");
                                let mv = |n: &str, d: f32| m.and_then(|m| m.attr_f(n)).map(hwpunit).unwrap_or(d);
                                let (mut w, mut h) = (hwpunit(pp.attr_f("width").unwrap_or(59528.0)), hwpunit(pp.attr_f("height").unwrap_or(84188.0)));
                                // NARROWLY means turned to landscape.
                                if pp.attr("landscape") == Some("NARROWLY") && w < h {
                                    std::mem::swap(&mut w, &mut h);
                                }
                                let d = Page::default();
                                let (header, footer) = (mv("header", d.header), mv("footer", d.footer));
                                // HWP's top margin is to the header; the text
                                // starts below header + top.
                                s.page = Page {
                                    width: w,
                                    height: h,
                                    left: mv("left", d.left) + mv("gutter", 0.0),
                                    right: mv("right", d.right),
                                    top: mv("top", d.top) + header,
                                    bottom: mv("bottom", d.bottom) + footer,
                                    header: mv("top", d.top),
                                    footer: mv("bottom", d.bottom),
                                };
                            }
                        }
                    }
                    "ctrl" => {
                        for c in e.elems() {
                            match c.name.as_str() {
                                "header" | "footer" => {
                                    let blocks = self.sublist(c);
                                    if let Some(s) = sec.as_deref_mut() {
                                        if c.name == "header" { s.header = blocks } else { s.footer = blocks }
                                    }
                                }
                                "pageNum" => {
                                    if let Some(s) = sec.as_deref_mut() {
                                        s.page_num = match c.attr("pos").unwrap_or("") {
                                            "BOTTOM_CENTER" => PageNumPos::BottomCenter,
                                            "BOTTOM_RIGHT" | "OUTSIDE_BOTTOM" => PageNumPos::BottomRight,
                                            "BOTTOM_LEFT" | "INSIDE_BOTTOM" => PageNumPos::BottomLeft,
                                            "TOP_CENTER" => PageNumPos::TopCenter,
                                            "TOP_RIGHT" | "OUTSIDE_TOP" => PageNumPos::TopRight,
                                            "TOP_LEFT" | "INSIDE_TOP" => PageNumPos::TopLeft,
                                            _ => PageNumPos::None,
                                        };
                                    }
                                }
                                "footNote" | "endNote" => self.doc.note_skipped("각주·미주"),
                                "colPr" | "fieldBegin" | "fieldEnd" | "bookmark" | "newNum" | "pageHiding" | "autoNum" | "pageNumCtrl" | "indexmark" | "hiddenComment" => {}
                                other => self.doc.note_skipped(&format!("조판 부호 {other}")),
                            }
                        }
                    }
                    "tbl" => {
                        let t = self.table(e);
                        after.push(Block::Table(t));
                    }
                    "pic" => {
                        let id = e.find("img").and_then(|i| i.attr("binaryItemIDRef")).map(String::from);
                        let (w, h) = size_of(e);
                        match id.and_then(|i| self.image(&i)) {
                            Some(img) => para.runs.push(Run { kind: RunKind::Picture(Picture { image: img, width: w, height: h }), cs: base_cs }),
                            None => {
                                self.doc.note_skipped("찾을 수 없는 그림");
                                para.runs.push(Run { kind: RunKind::Object { label: "그림".into(), width: w, height: h }, cs: base_cs });
                            }
                        }
                    }
                    "rect" | "ellipse" | "polygon" | "curve" | "arc" if e.child("drawText").is_some() => {
                        // A text box: a one-cell table, so its text shows and can be edited.
                        let (w, h) = size_of(e);
                        let blocks = self.sublist(e.child("drawText").unwrap());
                        let border = e.child("lineShape").map(|l| Border {
                            kind: if l.attr("style") == Some("NONE") { LineKind::None } else { line_kind(l.attr("style").unwrap_or("SOLID")) },
                            width: hwpunit(l.attr_f("width").unwrap_or(33.0)).max(0.1),
                            color: l.attr("color").and_then(parse_color).unwrap_or(Color::BLACK),
                        });
                        let b = border.unwrap_or_default();
                        let fill = e.find("winBrush").and_then(|w| w.attr("faceColor")).and_then(parse_color);
                        let bf = intern(&mut self.doc.border_fills, BorderFill { left: b, right: b, top: b, bottom: b, fill });
                        let m = e.child("drawText").and_then(|d| d.child("textMargin"));
                        let mm = |n: &str| m.and_then(|m| m.attr_f(n)).map(hwpunit).unwrap_or(1.4);
                        after.push(Block::Table(Table {
                            col_widths: vec![w],
                            row_heights: vec![h],
                            cells: vec![Cell { row: 0, col: 0, rows: 1, cols: 1, blocks, bf, valign: VAlign::Top, margin: [mm("left"), mm("right"), mm("top"), mm("bottom")] }],
                            align: Align::Left,
                            out_margin: [0.0; 4],
                            repeat_header: false,
                            inline: false,
                        }));
                    }
                    "equation" => {
                        let (w, h) = size_of(e);
                        let script = e.child("script").map(|s| s.text()).unwrap_or_default();
                        self.doc.note_skipped("수식 (모양만 표시)");
                        para.runs.push(Run { kind: RunKind::Object { label: format!("수식: {script}"), width: w.max(10.0), height: h.max(10.0) }, cs: base_cs });
                    }
                    "rect" | "ellipse" | "line" | "arc" | "polygon" | "curve" | "connectLine" | "container" | "ole" | "textart" | "chart" | "video" => {
                        let (w, h) = size_of(e);
                        let label = match e.name.as_str() {
                            "ole" => "OLE 개체",
                            "chart" => "차트",
                            "textart" => "글맵시",
                            "container" => "묶음 개체",
                            "video" => "동영상",
                            _ => "그리기 개체",
                        };
                        self.doc.note_skipped(label);
                        para.runs.push(Run { kind: RunKind::Object { label: label.into(), width: w, height: h }, cs: base_cs });
                    }
                    "linesegarray" | "markpenBegin" | "markpenEnd" | "fieldBegin" | "fieldEnd" | "titleMark" => {}
                    "compose" | "dutmal" => {
                        // 글자 겹침, 덧말: keep the main text.
                        let t = e.find("mainText").map(|m| m.text()).unwrap_or_else(|| e.attr("composeText").unwrap_or("").to_string());
                        para.insert_text(para.len(), &t, base_cs);
                    }
                    other => self.doc.note_skipped(&format!("알 수 없는 요소 {other}")),
                }
            }
        }
        para.normalize();
        // A paragraph that only anchors tables or boxes does not get its own line.
        if !(para.is_empty() && !after.is_empty()) {
            out.push(Block::Para(para));
        }
        out.extend(after);
    }

    fn text(&mut self, t: &Elem, para: &mut Para, base_cs: usize) {
        let mut cs = base_cs;
        for n in &t.children {
            match n {
                Node::Text(s) => {
                    let at = para.len();
                    para.insert_text(at, s, cs);
                }
                Node::Elem(e) => match e.name.as_str() {
                    "tab" => para.runs.push(Run { kind: RunKind::Tab, cs }),
                    "lineBreak" => para.runs.push(Run { kind: RunKind::LineBreak, cs }),
                    "nbSpace" => para.insert_text(para.len(), "\u{a0}", cs),
                    "fwSpace" => para.insert_text(para.len(), "\u{3000}", cs),
                    "hyphen" => para.insert_text(para.len(), "-", cs),
                    "markpenBegin" => {
                        let mut st = self.doc.char_styles[base_cs].clone();
                        st.highlight = e.attr("color").and_then(parse_color);
                        cs = intern(&mut self.doc.char_styles, st);
                    }
                    "markpenEnd" => cs = base_cs,
                    _ => {
                        let s = e.text();
                        if !s.is_empty() {
                            para.insert_text(para.len(), &s, cs);
                        }
                    }
                },
            }
        }
    }

    fn table(&mut self, e: &Elem) -> Table {
        let rows = e.attr_i("rowCnt").unwrap_or(1).max(1) as usize;
        let cols = e.attr_i("colCnt").unwrap_or(1).max(1) as usize;
        let in_m = e.child("inMargin");
        let im = |n: &str| in_m.and_then(|m| m.attr_f(n)).map(hwpunit).unwrap_or(1.4);
        let mut cells = Vec::new();
        let mut spans: Vec<(usize, usize, f32)> = Vec::new(); // col, cols, width
        let mut rspans: Vec<(usize, usize, f32)> = Vec::new();
        for tr in e.children_named("tr") {
            for tc in tr.children_named("tc") {
                let addr = tc.child("cellAddr");
                let span = tc.child("cellSpan");
                let sz = tc.child("cellSz");
                let (col, row) = (addr.and_then(|a| a.attr_i("colAddr")).unwrap_or(0) as usize, addr.and_then(|a| a.attr_i("rowAddr")).unwrap_or(0) as usize);
                let (cs, rs) = (span.and_then(|s| s.attr_i("colSpan")).unwrap_or(1).max(1) as usize, span.and_then(|s| s.attr_i("rowSpan")).unwrap_or(1).max(1) as usize);
                let (w, h) = (hwpunit(sz.and_then(|s| s.attr_f("width")).unwrap_or(0.0)), hwpunit(sz.and_then(|s| s.attr_f("height")).unwrap_or(0.0)));
                spans.push((col, cs, w));
                rspans.push((row, rs, h));
                let own = tc.attr("hasMargin") == Some("1");
                let cm = tc.child("cellMargin");
                let m = |n: &str| if own { cm.and_then(|m| m.attr_f(n)).map(hwpunit).unwrap_or(im(n)) } else { im(n) };
                let valign = match tc.child("subList").and_then(|s| s.attr("vertAlign")) {
                    Some("CENTER") => VAlign::Center,
                    Some("BOTTOM") => VAlign::Bottom,
                    _ => VAlign::Top,
                };
                let blocks = self.sublist(tc);
                let bf = tc.attr("borderFillIDRef").and_then(|i| self.bf.get(i).copied()).unwrap_or(0);
                cells.push(Cell { row, col, rows: rs, cols: cs, blocks, bf, valign, margin: [m("left"), m("right"), m("top"), m("bottom")] });
            }
        }
        let total_w = hwpunit(e.child("sz").and_then(|s| s.attr_f("width")).unwrap_or(0.0));
        let col_widths = solve_spans(cols, &spans, total_w);
        let row_heights: Vec<f32> = solve_spans(rows, &rspans, 0.0).into_iter().map(|h| h.max(0.0)).collect();
        let pos = e.child("pos");
        let inline = pos.and_then(|p| p.attr("treatAsChar")) == Some("1");
        let align = match pos.and_then(|p| p.attr("horzAlign")) {
            Some("CENTER") => Align::Center,
            Some("RIGHT") => Align::Right,
            _ => Align::Left,
        };
        let om = e.child("outMargin");
        let o = |n: &str| om.and_then(|m| m.attr_f(n)).map(hwpunit).unwrap_or(0.0);
        Table {
            col_widths,
            row_heights,
            cells,
            align,
            out_margin: [o("left"), o("right"), o("top"), o("bottom")],
            repeat_header: e.attr("repeatHeader") == Some("1"),
            inline,
        }
    }
}

fn size_of(e: &Elem) -> (f32, f32) {
    let sz = e.child("sz").or_else(|| e.child("curSz"));
    let w = sz.and_then(|s| s.attr_f("width")).unwrap_or(2000.0);
    let h = sz.and_then(|s| s.attr_f("height")).unwrap_or(2000.0);
    (hwpunit(w), hwpunit(h))
}

/// Column widths (or row heights) from cells that may span several: single
/// cells give their column directly, spanning cells fill in the rest.
pub fn solve_spans(n: usize, spans: &[(usize, usize, f32)], total: f32) -> Vec<f32> {
    let mut w: Vec<Option<f32>> = vec![None; n];
    for &(c, k, v) in spans {
        if k == 1 && c < n && v > 0.0 {
            w[c] = Some(w[c].map_or(v, |o: f32| o.max(v)));
        }
    }
    // Spanning cells with exactly one unknown column settle it; repeat.
    for _ in 0..n {
        let mut changed = false;
        for &(c, k, v) in spans {
            if c >= n || k < 2 {
                continue;
            }
            let range = c..(c + k).min(n);
            let unknown: Vec<usize> = range.clone().filter(|&i| w[i].is_none()).collect();
            if unknown.len() == 1 {
                let known: f32 = range.filter_map(|i| w[i]).sum();
                w[unknown[0]] = Some((v - known).max(1.0));
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Anything left shares what remains (or an even split).
    let known: f32 = w.iter().flatten().sum();
    let left = w.iter().filter(|x| x.is_none()).count();
    let each = if left > 0 { ((total - known) / left as f32).max(if total > 0.0 { 10.0 } else { 0.0 }) } else { 0.0 };
    w.into_iter().map(|x| x.unwrap_or(each)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Option<Vec<u8>> {
        let dir = std::env::var("TT_SAMPLES").ok()?;
        std::fs::read(std::path::Path::new(&dir).join(name)).ok()
    }

    #[test]
    fn spans_solve() {
        let w = solve_spans(3, &[(0, 2, 30.0), (2, 1, 10.0), (0, 1, 12.0)], 40.0);
        assert_eq!(w, vec![12.0, 18.0, 10.0]);
    }

    #[test]
    fn reads_sample_table() {
        let Some(b) = sample("hwpxlib/testFile/reader_writer/SimpleTable.hwpx") else { return };
        let d = read(&b).unwrap();
        let t = d.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("table");
        assert_eq!(t.col_widths.len(), 3);
        assert_eq!(t.rows(), 3);
        assert!(d.plain_text().contains('5'));
    }
}
