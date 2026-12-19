use super::*;
use crate::entities::document::model::*;

fn sample_dir() -> Option<std::path::PathBuf> {
    let d = std::path::PathBuf::from(std::env::var("TT_SAMPLES").ok()?).join("python-docx");
    d.is_dir().then_some(d)
}

fn docx_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            docx_files(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("docx")) {
            out.push(p);
        }
    }
}

/// A 2×2 PNG, made here so the test needs no files.
fn tiny_png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 30, 30, 255]));
    let mut v = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
    v
}

fn para(ps: usize, runs: Vec<Run>) -> Block {
    Block::Para(Para { runs, ps })
}

/// A document touching every part of the model the writer handles.
fn rich_doc() -> Document {
    let mut d = Document::blank();
    d.format = Some(Format::Docx);
    d.char_styles[0] = CharStyle { font: "맑은 고딕".into(), latin: "Arial".into(), size: 10.0, ..Default::default() };
    let c0 = d.char_styles[0].clone();
    let bold = intern(&mut d.char_styles, CharStyle { bold: true, size: 14.0, color: Color(200, 0, 0), ..c0.clone() });
    let fancy = intern(
        &mut d.char_styles,
        CharStyle { font: "바탕".into(), latin: "Times New Roman".into(), italic: true, underline: true, strike: true, highlight: Some(Color(255, 255, 0)), vert: 1, ratio: 90.0, spacing: -5.0, ..c0.clone() },
    );
    let shaded = intern(&mut d.char_styles, CharStyle { highlight: Some(Color(10, 120, 200)), ..c0.clone() });
    d.para_styles[0] = ParaStyle { align: Align::Justify, line: LineSpacing::Multiple(1.15), after: 8.0, keep_korean_words: true, tab: 36.0, ..Default::default() };
    let p0 = d.para_styles[0].clone();
    let centered = intern(&mut d.para_styles, ParaStyle { align: Align::Center, before: 12.0, line: LineSpacing::Exactly(20.0), keep_with_next: true, ..p0.clone() });
    let hanging = intern(&mut d.para_styles, ParaStyle { align: Align::Left, left: 10.0, indent: -18.0, right: 5.0, line: LineSpacing::AtLeast(14.0), keep_korean_words: false, ..p0.clone() });
    let first = intern(&mut d.para_styles, ParaStyle { align: Align::Distribute, indent: 20.0, page_break_before: true, ..p0.clone() });
    let percent = intern(&mut d.para_styles, ParaStyle { line: LineSpacing::Percent(160.0), ..p0.clone() });
    d.images.push(Image { bytes: tiny_png(), ext: "png".into() });
    let boxed = intern(&mut d.border_fills, BorderFill { left: Border::solid(0.5), right: Border::solid(0.5), top: Border::solid(1.0), bottom: Border { kind: LineKind::Double, width: 0.75, color: Color(0, 0, 255) }, fill: None });
    let filled = intern(&mut d.border_fills, BorderFill { left: Border::solid(0.5), right: Border::solid(0.5), top: Border::solid(0.5), bottom: Border::solid(0.5), fill: Some(Color(220, 230, 240)) });

    let cell = |row, col, rows, cols, text: &str, bf| Cell { row, col, rows, cols, blocks: vec![para(0, vec![Run::text(text, 0)])], bf, valign: VAlign::Center, margin: [5.4, 5.4, 1.0, 2.0] };
    // ┌───┬───────┐
    // │ 가 │ 나 다 │
    // │   ├───┬───┤
    // │   │ 라 │ 마 │
    // └───┴───┴───┘
    let table = Table {
        col_widths: vec![100.0, 80.0, 60.0],
        row_heights: vec![30.0, 0.0],
        cells: vec![cell(0, 0, 2, 1, "가", boxed), cell(0, 1, 1, 2, "나 다", filled), cell(1, 1, 1, 1, "라", boxed), cell(1, 2, 1, 1, "마", 0)],
        align: Align::Center,
        out_margin: [0.0; 4],
        repeat_header: true,
        inline: false,
    };
    d.sections[0] = Section {
        page: Page::default(),
        blocks: vec![
            para(centered, vec![Run::text("제목 Title", bold)]),
            para(0, vec![Run::text("보통 글 <&> ", 0), Run::text("꾸민 글", fancy), Run { kind: RunKind::Tab, cs: 0 }, Run::text("음영", shaded), Run { kind: RunKind::LineBreak, cs: 0 }, Run::text("둘째 줄", 0)]),
            para(hanging, vec![Run::text("내어쓰기 문단입니다.", 0)]),
            Block::Table(table),
            para(0, vec![Run { kind: RunKind::Picture(Picture { image: 0, width: 50.0, height: 40.0 }), cs: 0 }]),
            para(percent, vec![Run::text("160% 줄 간격", 0)]),
        ],
        header: vec![para(0, vec![Run::text("머리말", 0)])],
        footer: vec![para(0, vec![Run::text("꼬리말", 0)])],
        page_num: PageNumPos::None,
    };
    let landscape = Page { width: 842.0, height: 595.0, left: 50.0, right: 40.0, top: 70.0, bottom: 60.0, header: 30.0, footer: 25.0 };
    d.sections.push(Section { page: landscape, blocks: vec![para(first, vec![Run::text("둘째 구역", 0)])], page_num: PageNumPos::BottomCenter, ..Default::default() });
    d
}

fn tables(blocks: &[Block]) -> Vec<&Table> {
    blocks.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).collect()
}

fn paras(blocks: &[Block]) -> Vec<&Para> {
    blocks.iter().filter_map(|b| if let Block::Para(p) = b { Some(p) } else { None }).collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.06
}

#[test]
fn round_trip_in_code() {
    let d = rich_doc();
    let bytes = write(&d).expect("write");
    let r = read(&bytes).expect("read back");

    assert_eq!(r.plain_text(), d.plain_text());
    assert_eq!(r.sections.len(), 2);

    // Page setup.
    for (a, b) in d.sections.iter().zip(&r.sections) {
        let (p, q) = (&a.page, &b.page);
        for (x, y) in [(p.width, q.width), (p.height, q.height), (p.left, q.left), (p.right, q.right), (p.top, q.top), (p.bottom, q.bottom), (p.header, q.header), (p.footer, q.footer)] {
            assert!(close(x, y), "page {x} vs {y}");
        }
    }
    assert_eq!(paras(&r.sections[0].header)[0].plain_text(), "머리말");
    assert_eq!(paras(&r.sections[0].footer)[0].plain_text(), "꼬리말");
    assert_eq!(r.sections[1].page_num, PageNumPos::BottomCenter);

    // Character styles run by run.
    let (src, got) = (paras(&d.sections[0].blocks), paras(&r.sections[0].blocks));
    assert_eq!(src.len(), got.len());
    for (a, b) in src.iter().zip(&got) {
        assert_eq!(a.runs.len(), b.runs.len(), "runs of {:?}", a.plain_text());
        for (x, y) in a.runs.iter().zip(&b.runs) {
            let (s, t) = (&d.char_styles[x.cs], &r.char_styles[y.cs]);
            assert_eq!((&s.font, &s.latin, s.bold, s.italic, s.underline, s.strike, s.color, s.highlight, s.vert), (&t.font, &t.latin, t.bold, t.italic, t.underline, t.strike, t.color, t.highlight, t.vert));
            assert!(close(s.size, t.size) && close(s.ratio, t.ratio) && (s.spacing - t.spacing).abs() < 1.0, "{s:?} vs {t:?}");
        }
        // Paragraph styles; percent spacing has no Word twin.
        let (p, q) = (&d.para_styles[a.ps], &r.para_styles[b.ps]);
        assert_eq!((p.align, p.page_break_before, p.keep_with_next, p.keep_korean_words), (q.align, q.page_break_before, q.keep_with_next, q.keep_korean_words));
        for (x, y) in [(p.left, q.left), (p.right, q.right), (p.indent, q.indent), (p.before, q.before), (p.after, q.after)] {
            assert!(close(x, y), "para {p:?} vs {q:?}");
        }
        if !matches!(p.line, LineSpacing::Percent(_)) {
            assert_eq!(format!("{:?}", p.line), format!("{:?}", q.line));
        }
    }
    let p2 = paras(&r.sections[1].blocks)[0];
    assert!(r.para_styles[p2.ps].page_break_before);

    // Table shape, merges, borders and fill.
    let (ta, tb) = (tables(&d.sections[0].blocks)[0], tables(&r.sections[0].blocks)[0]);
    assert_eq!(ta.col_widths, tb.col_widths);
    assert_eq!(ta.rows(), tb.rows());
    assert_eq!((tb.align, tb.repeat_header), (Align::Center, true));
    assert_eq!(ta.cells.len(), tb.cells.len());
    for (x, y) in ta.cells.iter().zip(&tb.cells) {
        assert_eq!((x.row, x.col, x.rows, x.cols, x.valign), (y.row, y.col, y.rows, y.cols, y.valign));
        assert_eq!(d.border_fills[x.bf], r.border_fills[y.bf]);
        for i in 0..4 {
            assert!(close(x.margin[i], y.margin[i]));
        }
    }

    // The picture and its bytes.
    let pic = got.iter().flat_map(|p| &p.runs).find_map(|r| if let RunKind::Picture(p) = &r.kind { Some(p.clone()) } else { None }).expect("picture");
    assert!(close(pic.width, 50.0) && close(pic.height, 40.0));
    assert_eq!(r.images[pic.image].bytes, d.images[0].bytes);
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);

    // And again: a second trip changes nothing more.
    let again = read(&write(&r).unwrap()).unwrap();
    assert_eq!(again.plain_text(), r.plain_text());
}

#[test]
fn blank_document_round_trips() {
    let d = Document::blank();
    let r = read(&write(&d).unwrap()).unwrap();
    assert_eq!(r.sections.len(), 1);
    assert_eq!(r.plain_text(), "\n");
}

#[test]
fn escapes_and_odd_text() {
    let mut d = Document::blank();
    if let Block::Para(p) = &mut d.sections[0].blocks[0] {
        p.insert_text(0, "a<b>&\"c'\u{1}\t탭\n줄", 0);
    }
    let r = read(&write(&d).unwrap()).unwrap();
    assert_eq!(r.plain_text(), "a<b>&\"c'\t탭\n줄\n");
}

#[test]
fn reads_numbering_fields_and_breaks() {
    // A hand-made minimal package: numbering, a field, a page break, a
    // vMerge table and a style chain.
    let doc = r#"<?xml version="1.0"?><w:document xmlns:w="w" xmlns:r="r"><w:body>
<w:p><w:pPr><w:pStyle w:val="H1"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>하나</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>둘</w:t></w:r><w:r><w:br w:type="page"/><w:t>뒤</w:t></w:r></w:p>
<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>DATE</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>2026</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1701" w:right="1440" w:bottom="1440" w:left="1440" w:header="851" w:footer="992" w:gutter="0"/></w:sectPr>
</w:body></w:document>"#;
    let styles = r#"<?xml version="1.0"?><w:styles xmlns:w="w"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:eastAsia="맑은 고딕"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:jc w:val="both"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Base"><w:basedOn w:val="Normal"/><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="H1"><w:basedOn w:val="Base"/><w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:color w:val="FF0000"/></w:rPr></w:style></w:styles>"#;
    let numbering = r#"<?xml version="1.0"?><w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#;
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/></Relationships>"#;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (n, s) in [("word/document.xml", doc), ("word/styles.xml", styles), ("word/numbering.xml", numbering), ("word/_rels/document.xml.rels", rels)] {
        zip.start_file(n, opts).unwrap();
        std::io::Write::write_all(&mut zip, s.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let d = read(&bytes).unwrap();
    let ps = paras(&d.sections[0].blocks);
    assert_eq!(ps[0].plain_text(), "1.\t하나");
    assert_eq!(ps[1].plain_text(), "2.\t둘");
    assert_eq!(ps[2].plain_text(), "뒤");
    assert!(d.para_styles[ps[2].ps].page_break_before);
    assert_eq!(ps[3].plain_text(), "2026");
    // Style chain: H1 → Base → Normal.
    let h1 = &d.char_styles[ps[0].runs.last().unwrap().cs];
    assert!(h1.bold && h1.size == 16.0 && h1.color == Color(255, 0, 0) && h1.font == "맑은 고딕" && h1.latin == "Calibri");
    assert_eq!(d.para_styles[ps[0].ps].align, Align::Center);
    let normal = &d.para_styles[ps[1].ps];
    assert_eq!(normal.align, Align::Justify);
    // Numbering indent: left 36 hanging 18 → model left 18, indent −18.
    assert!(close(normal.left, 18.0) && close(normal.indent, -18.0) && close(normal.tab, 18.0));
    assert!(close(normal.after, 8.0));
    assert!(matches!(normal.line, LineSpacing::Multiple(m) if (m - 259.0 / 240.0).abs() < 1e-3));
    let t = tables(&d.sections[0].blocks)[0];
    assert_eq!(t.cells.len(), 3);
    assert_eq!((t.cells[0].rows, t.cells[0].cols), (2, 1));
    let pg = &d.sections[0].page;
    assert!(close(pg.top, 85.05) && close(pg.header, 42.55) && close(pg.width, 595.3));
}

/// The text as the writer puts it out: objects as "[label]".
fn shown_text(d: &Document) -> String {
    let mut d = d.clone();
    fn walk(blocks: &mut [Block]) {
        for b in blocks {
            match b {
                Block::Para(p) => {
                    for r in &mut p.runs {
                        if let RunKind::Object { label, .. } = &r.kind {
                            r.kind = RunKind::Text(format!("[{label}]"));
                        }
                    }
                }
                Block::Table(t) => t.cells.iter_mut().for_each(|c| walk(&mut c.blocks)),
            }
        }
    }
    d.sections.iter_mut().for_each(|s| walk(&mut s.blocks));
    d.plain_text()
}

/// Every python-docx sample opens, and survives a write and re-read with
/// the same text.
#[test]
fn reads_and_rewrites_samples() {
    let Some(dir) = sample_dir() else { return };
    let mut files = Vec::new();
    docx_files(&dir, &mut files);
    assert!(files.len() >= 40, "found {}", files.len());
    let out = std::env::var("TT_ROUNDTRIP_OUT").ok().map(std::path::PathBuf::from);
    for f in files {
        let bytes = std::fs::read(&f).unwrap();
        let d = match read(&bytes) {
            Ok(d) => d,
            Err(e) => panic!("{}: {e}", f.display()),
        };
        let w = write(&d).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let r = read(&w).unwrap_or_else(|e| panic!("{} (rewritten): {e}", f.display()));
        // Objects that cannot be shown are written as their "[label]".
        assert_eq!(r.plain_text(), shown_text(&d), "{}", f.display());
        if let Some(o) = &out {
            std::fs::create_dir_all(o).unwrap();
            std::fs::write(o.join(f.file_name().unwrap()), w).unwrap();
        }
    }
}

#[test]
fn reads_sample_tables_and_headers() {
    let Some(dir) = sample_dir() else { return };
    let steps = dir.join("features/steps/test_files");
    let d = read(&std::fs::read(steps.join("tbl-cell-props.docx")).unwrap()).unwrap();
    let t = tables(&d.sections[0].blocks)[0];
    assert_eq!(t.col_widths.len(), 4);
    assert_eq!(t.rows(), 5);
    let n = t.cells.iter().find(|c| c.row == 4).unwrap();
    assert_eq!(n.cols, 4);
    let d = read(&std::fs::read(steps.join("hdr-header-footer.docx")).unwrap()).unwrap();
    assert!(d.sections.iter().any(|s| !s.header.is_empty()));
    let d = read(&std::fs::read(dir.join("tests/test_files/having-images.docx")).unwrap()).unwrap();
    assert!(!d.images.is_empty());
}

/// Korean documents from the hwpx samples written as docx: the text must
/// survive, and with `TT_ROUNDTRIP_OUT` set the files are kept for a look
/// (and for checking with other docx readers).
#[test]
fn writes_hwpx_samples_as_docx() {
    let out = std::env::var("TT_ROUNDTRIP_OUT").ok().map(std::path::PathBuf::from);
    if let Some(o) = &out {
        std::fs::create_dir_all(o).unwrap();
        std::fs::write(o.join("rich.docx"), write(&rich_doc()).unwrap()).unwrap();
    }
    let Some(dir) = std::env::var("TT_SAMPLES").ok().map(|d| std::path::PathBuf::from(d).join("hwpxlib/testFile/reader_writer")) else { return };
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if !p.extension().is_some_and(|x| x == "hwpx") {
            continue;
        }
        let Ok(d) = crate::entities::document::api::hwpx::read(&std::fs::read(&p).unwrap()) else { continue };
        let w = write(&d).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let r = read(&w).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert_eq!(r.plain_text(), shown_text(&d), "{}", p.display());
        if let Some(o) = &out {
            std::fs::write(o.join(p.with_extension("docx").file_name().unwrap()), w).unwrap();
        }
    }
}

#[test]
fn embedded_fonts_are_obfuscated_and_listed() {
    use std::io::Read;
    let doc = rich_doc();
    let font: Vec<u8> = (0..100u8).collect();
    let fonts = [EmbeddedFont { name: "뚝딱체".into(), bold: false, italic: false, data: font.clone() }, EmbeddedFont { name: "뚝딱체".into(), bold: true, italic: false, data: font.clone() }];
    let bytes = write_with_fonts(&doc, &fonts).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut text = |n: &str| {
        let mut s = String::new();
        z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
        s
    };
    let table = text("word/fontTable.xml");
    assert!(table.contains(r#"<w:font w:name="뚝딱체">"#) && table.contains("embedRegular") && table.contains("embedBold"));
    assert!(text("[Content_Types].xml").contains(r#"Extension="odttf""#));
    assert!(text("word/_rels/document.xml.rels").contains("fontTable.xml"));
    assert!(text("word/settings.xml").contains("<w:embedTrueTypeFonts/>"));
    // Undoing the XOR with the key from the table gives the font back.
    let key = table.split(r#"w:fontKey=""#).nth(1).unwrap().split('"').next().unwrap().to_string();
    let mut odttf = Vec::new();
    z.by_name("word/fonts/font1.odttf").unwrap().read_to_end(&mut odttf).unwrap();
    assert_ne!(odttf, font);
    let hex: String = key.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    for i in 0..32 {
        let j = i % 16;
        odttf[i] ^= u8::from_str_radix(&hex[30 - 2 * j..32 - 2 * j], 16).unwrap();
    }
    assert_eq!(odttf, font);
    // The file still reads.
    assert_eq!(read(&bytes).unwrap().plain_text(), doc.plain_text());
}
