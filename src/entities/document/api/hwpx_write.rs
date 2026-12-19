//! Writing HWPX: the header (fonts, character, paragraph and border
//! styles) and one section part per section, packed with the manifest
//! parts Hancom Office expects.
//!
//! Lengths go back to HWPUNIT (1/100 pt). Things the model only keeps as
//! placeholders (equations, drawing objects) are not written.

use std::fmt::Write as _;
use std::io::Write as _;

use crate::entities::document::model::*;

const NS: &str = r#"xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hp10="http://www.hancom.co.kr/hwpml/2016/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hhs="http://www.hancom.co.kr/hwpml/2011/history" xmlns:hm="http://www.hancom.co.kr/hwpml/2011/master-page" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf/" xmlns:ooxmlchart="http://www.hancom.co.kr/hwpml/2016/ooxmlchart" xmlns:hwpunitchar="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar" xmlns:epub="http://www.idpf.org/2007/ops" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0""#;
const DECL: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#;
const LANGS: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];

fn u(pt: f32) -> i64 {
    (pt * 100.0).round() as i64
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => {}
            c => o.push(c),
        }
    }
    o
}

fn color(c: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

fn line_type(k: LineKind) -> &'static str {
    match k {
        LineKind::None => "NONE",
        LineKind::Solid => "SOLID",
        LineKind::Dash => "DASH",
        LineKind::Dot => "DOT",
        LineKind::Double => "DOUBLE_SLIM",
    }
}

/// HWP's border widths are a fixed list of millimetre values.
fn width_mm(pt: f32) -> &'static str {
    const W: [(f32, &str); 16] = [
        (0.1, "0.1 mm"),
        (0.12, "0.12 mm"),
        (0.15, "0.15 mm"),
        (0.2, "0.2 mm"),
        (0.25, "0.25 mm"),
        (0.3, "0.3 mm"),
        (0.4, "0.4 mm"),
        (0.5, "0.5 mm"),
        (0.6, "0.6 mm"),
        (0.7, "0.7 mm"),
        (1.0, "1.0 mm"),
        (1.5, "1.5 mm"),
        (2.0, "2.0 mm"),
        (3.0, "3.0 mm"),
        (4.0, "4.0 mm"),
        (5.0, "5.0 mm"),
    ];
    let mm = pt * 25.4 / 72.0;
    W.iter().min_by(|a, b| (a.0 - mm).abs().total_cmp(&(b.0 - mm).abs())).unwrap().1
}

struct Fonts {
    hangul: Vec<String>,
    latin: Vec<String>,
}

impl Fonts {
    fn of(doc: &Document) -> Fonts {
        let mut f = Fonts { hangul: Vec::new(), latin: Vec::new() };
        for s in &doc.char_styles {
            if !f.hangul.contains(&s.font) {
                f.hangul.push(s.font.clone());
            }
            if !f.latin.contains(&s.latin) {
                f.latin.push(s.latin.clone());
            }
        }
        if f.hangul.is_empty() {
            f.hangul.push("함초롬바탕".into());
        }
        if f.latin.is_empty() {
            f.latin.push("함초롬바탕".into());
        }
        f
    }
    fn list(&self, lang: &str) -> &Vec<String> {
        if lang == "LATIN" { &self.latin } else { &self.hangul }
    }
}

fn header(doc: &Document, sections: usize) -> String {
    let fonts = Fonts::of(doc);
    let mut h = String::new();
    let _ = write!(h, r#"{DECL}<hh:head {NS} version="1.4" secCnt="{sections}"><hh:beginNum page="1" footnote="1" endnote="1" pic="1" tbl="1" equation="1"/><hh:refList>"#);

    let _ = write!(h, r#"<hh:fontfaces itemCnt="7">"#);
    for lang in LANGS {
        let list = fonts.list(lang);
        let _ = write!(h, r#"<hh:fontface lang="{lang}" fontCnt="{}">"#, list.len());
        for (i, f) in list.iter().enumerate() {
            let _ = write!(
                h,
                r#"<hh:font id="{i}" face="{}" type="TTF" isEmbedded="0"><hh:typeInfo familyType="FCAT_GOTHIC" weight="8" proportion="4" contrast="0" strokeVariation="1" armStyle="1" letterform="1" midline="1" xHeight="1"/></hh:font>"#,
                esc(f)
            );
        }
        h.push_str("</hh:fontface>");
    }
    h.push_str("</hh:fontfaces>");

    // Border fills: the document's, ids from 1, plus a plain one at the end
    // for characters and paragraphs.
    let plain = doc.border_fills.len() + 1;
    let _ = write!(h, r#"<hh:borderFills itemCnt="{}">"#, plain);
    let mut all = doc.border_fills.clone();
    all.push(BorderFill::default());
    for (i, b) in all.iter().enumerate() {
        let _ = write!(h, r#"<hh:borderFill id="{}" threeD="0" shadow="0" centerLine="NONE" breakCellSeparateLine="0"><hh:slash type="NONE" Crooked="0" isCounter="0"/><hh:backSlash type="NONE" Crooked="0" isCounter="0"/>"#, i + 1);
        for (name, side) in [("leftBorder", b.left), ("rightBorder", b.right), ("topBorder", b.top), ("bottomBorder", b.bottom)] {
            let _ = write!(h, r#"<hh:{name} type="{}" width="{}" color="{}"/>"#, line_type(side.kind), width_mm(side.width), color(side.color));
        }
        h.push_str(r##"<hh:diagonal type="SOLID" width="0.1 mm" color="#000000"/>"##);
        if let Some(f) = b.fill {
            let _ = write!(h, r##"<hc:fillBrush><hc:winBrush faceColor="{}" hatchColor="#999999" alpha="0"/></hc:fillBrush>"##, color(f));
        }
        h.push_str("</hh:borderFill>");
    }
    h.push_str("</hh:borderFills>");

    let _ = write!(h, r#"<hh:charProperties itemCnt="{}">"#, doc.char_styles.len());
    for (i, s) in doc.char_styles.iter().enumerate() {
        let hf = fonts.hangul.iter().position(|f| *f == s.font).unwrap_or(0);
        let lf = fonts.latin.iter().position(|f| *f == s.latin).unwrap_or(0);
        let shade = s.highlight.map(color).unwrap_or_else(|| "none".into());
        let _ = write!(
            h,
            r#"<hh:charPr id="{i}" height="{}" textColor="{}" shadeColor="{shade}" useFontSpace="0" useKerning="0" symMark="NONE" borderFillIDRef="{plain}">"#,
            u(s.size),
            color(s.color)
        );
        let _ = write!(h, r#"<hh:fontRef hangul="{hf}" latin="{lf}" hanja="{hf}" japanese="{hf}" other="{hf}" symbol="{hf}" user="{hf}"/>"#);
        let r = s.ratio.round() as i64;
        let sp = s.spacing.round() as i64;
        let _ = write!(h, r#"<hh:ratio hangul="{r}" latin="{r}" hanja="{r}" japanese="{r}" other="{r}" symbol="{r}" user="{r}"/>"#);
        let _ = write!(h, r#"<hh:spacing hangul="{sp}" latin="{sp}" hanja="{sp}" japanese="{sp}" other="{sp}" symbol="{sp}" user="{sp}"/>"#);
        h.push_str(r#"<hh:relSz hangul="100" latin="100" hanja="100" japanese="100" other="100" symbol="100" user="100"/><hh:offset hangul="0" latin="0" hanja="0" japanese="0" other="0" symbol="0" user="0"/>"#);
        if s.bold {
            h.push_str("<hh:bold/>");
        }
        if s.italic {
            h.push_str("<hh:italic/>");
        }
        let _ = write!(h, r#"<hh:underline type="{}" shape="SOLID" color="{}"/>"#, if s.underline { "BOTTOM" } else { "NONE" }, color(s.color));
        let _ = write!(h, r#"<hh:strikeout shape="{}" color="{}"/>"#, if s.strike { "SOLID" } else { "NONE" }, color(s.color));
        h.push_str(r##"<hh:outline type="NONE"/><hh:shadow type="NONE" color="#B2B2B2" offsetX="10" offsetY="10"/>"##);
        match s.vert {
            1 => h.push_str("<hh:supscript/>"),
            -1 => h.push_str("<hh:subscript/>"),
            _ => {}
        }
        h.push_str("</hh:charPr>");
    }
    h.push_str("</hh:charProperties>");

    h.push_str(r#"<hh:tabProperties itemCnt="2"><hh:tabPr id="0" autoTabLeft="0" autoTabRight="0"/><hh:tabPr id="1" autoTabLeft="1" autoTabRight="0"/></hh:tabProperties>"#);
    h.push_str(r#"<hh:numberings itemCnt="0"/>"#);

    let _ = write!(h, r#"<hh:paraProperties itemCnt="{}">"#, doc.para_styles.len());
    for (i, p) in doc.para_styles.iter().enumerate() {
        let align = match p.align {
            Align::Justify => "JUSTIFY",
            Align::Left => "LEFT",
            Align::Right => "RIGHT",
            Align::Center => "CENTER",
            Align::Distribute => "DISTRIBUTE",
        };
        let (lt, lv) = match p.line {
            LineSpacing::Percent(v) => ("PERCENT", v.round() as i64),
            // Word's "1.15 lines" is about 1.15 × 1.2 of the font size in HWP terms.
            LineSpacing::Multiple(m) => ("PERCENT", (m * 120.0).round() as i64),
            LineSpacing::Exactly(v) => ("FIXED", u(v)),
            LineSpacing::AtLeast(v) => ("AT_LEAST", u(v)),
        };
        let _ = write!(
            h,
            r#"<hh:paraPr id="{i}" tabPrIDRef="0" condense="0" fontLineHeight="0" snapToGrid="1" suppressLineNumbers="0" checked="0"><hh:align horizontal="{align}" vertical="BASELINE"/><hh:heading type="NONE" idRef="0" level="0"/><hh:breakSetting breakLatinWord="KEEP_WORD" breakNonLatinWord="{}" widowOrphan="0" keepWithNext="{}" keepLines="0" pageBreakBefore="{}" lineWrap="BREAK"/><hh:autoSpacing eAsianEng="0" eAsianNum="0"/>"#,
            if p.keep_korean_words { "KEEP_WORD" } else { "BREAK_WORD" },
            p.keep_with_next as u8,
            p.page_break_before as u8
        );
        // Stored doubled, as Hangul does (see hwpx::para_margin).
        let _ = write!(
            h,
            r#"<hh:margin><hc:intent value="{}" unit="HWPUNIT"/><hc:left value="{}" unit="HWPUNIT"/><hc:right value="{}" unit="HWPUNIT"/><hc:prev value="{}" unit="HWPUNIT"/><hc:next value="{}" unit="HWPUNIT"/></hh:margin>"#,
            u(p.indent * 2.0),
            u(p.left * 2.0),
            u(p.right * 2.0),
            u(p.before * 2.0),
            u(p.after * 2.0)
        );
        let _ = write!(h, r#"<hh:lineSpacing type="{lt}" value="{lv}" unit="HWPUNIT"/>"#);
        let _ = write!(h, r#"<hh:border borderFillIDRef="{plain}" offsetLeft="0" offsetRight="0" offsetTop="0" offsetBottom="0" connect="0" ignoreMargin="0"/></hh:paraPr>"#);
    }
    h.push_str("</hh:paraProperties>");
    h.push_str(r#"<hh:styles itemCnt="1"><hh:style id="0" type="PARA" name="바탕글" engName="Normal" paraPrIDRef="0" charPrIDRef="0" nextStyleIDRef="0" langID="1042" lockForm="0"/></hh:styles>"#);
    h.push_str(r#"</hh:refList><hh:compatibleDocument targetProgram="HWP201X"><hh:layoutCompatibility/></hh:compatibleDocument><hh:docOption><hh:linkinfo path="" pageInherit="0" footnoteInherit="0"/></hh:docOption><hh:trackchageConfig flags="56"/></hh:head>"#);
    h
}

struct SecWriter<'a> {
    doc: &'a Document,
    out: String,
    /// Next object id (tables, pictures).
    next_id: u64,
}

impl SecWriter<'_> {
    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn sec_pr(&mut self, sec: &Section) -> String {
        let p = &sec.page;
        let landscape = if p.width > p.height { "NARROWLY" } else { "WIDELY" };
        let (w, h) = if p.width > p.height { (p.height, p.width) } else { (p.width, p.height) };
        format!(
            r##"<hp:secPr id="" textDirection="HORIZONTAL" spaceColumns="1134" tabStop="8000" tabStopVal="4000" tabStopUnit="HWPUNIT" outlineShapeIDRef="0" memoShapeIDRef="0" textVerticalWidthHead="0" masterPageCnt="0"><hp:grid lineGrid="0" charGrid="0" wonggojiFormat="0"/><hp:startNum pageStartsOn="BOTH" page="0" pic="0" tbl="0" equation="0"/><hp:visibility hideFirstHeader="0" hideFirstFooter="0" hideFirstMasterPage="0" border="SHOW_ALL" fill="SHOW_ALL" hideFirstPageNum="0" hideFirstEmptyLine="0" showLineNumber="0"/><hp:lineNumberShape restartType="0" countBy="0" distance="0" startNumber="0"/><hp:pagePr landscape="{landscape}" width="{}" height="{}" gutterType="LEFT_ONLY"><hp:margin header="{}" footer="{}" gutter="0" left="{}" right="{}" top="{}" bottom="{}"/></hp:pagePr><hp:footNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="-1" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="283" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="EACH_COLUMN" beneathText="0"/></hp:footNotePr><hp:endNotePr><hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="14692344" type="SOLID" width="0.12 mm" color="#000000"/><hp:noteSpacing betweenNotes="0" belowLine="567" aboveLine="850"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="END_OF_DOCUMENT" beneathText="0"/></hp:endNotePr></hp:secPr>"##,
            u(w),
            u(h),
            u((p.top - p.header).max(0.0)),
            u((p.bottom - p.footer).max(0.0)),
            u(p.left),
            u(p.right),
            u(p.header),
            u(p.footer)
        )
    }

    fn page_num(pos: PageNumPos) -> Option<&'static str> {
        Some(match pos {
            PageNumPos::None => return None,
            PageNumPos::BottomCenter => "BOTTOM_CENTER",
            PageNumPos::BottomRight => "BOTTOM_RIGHT",
            PageNumPos::BottomLeft => "BOTTOM_LEFT",
            PageNumPos::TopCenter => "TOP_CENTER",
            PageNumPos::TopRight => "TOP_RIGHT",
            PageNumPos::TopLeft => "TOP_LEFT",
        })
    }

    fn section(&mut self, sec: &Section) {
        let _ = write!(self.out, "{DECL}<hs:sec {NS}>");
        // The first paragraph carries the section and page setup, and the
        // header, footer and page number controls.
        let mut head = self.sec_pr(sec);
        head.push_str(r#"<hp:ctrl><hp:colPr id="" type="NEWSPAPER" layout="LEFT" colCount="1" sameSz="1" sameGap="0"/></hp:ctrl>"#);
        let text_w = u(sec.page.text_width());
        for (kind, blocks, h) in [("header", &sec.header, sec.page.top - sec.page.header), ("footer", &sec.footer, sec.page.bottom - sec.page.footer)] {
            if blocks.is_empty() {
                continue;
            }
            let id = self.id();
            let _ = write!(
                head,
                r#"<hp:ctrl><hp:{kind} id="{id}" applyPageType="BOTH"><hp:subList id="" textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="{}" linkListIDRef="0" linkListNextIDRef="0" textWidth="{text_w}" textHeight="{}" hasTextRef="0" hasNumRef="0">"#,
                if kind == "header" { "TOP" } else { "BOTTOM" },
                u(h.max(0.0))
            );
            let inner = self.blocks_xml(blocks);
            head.push_str(&inner);
            let _ = write!(head, "</hp:subList></hp:{kind}></hp:ctrl>");
        }
        if let Some(pos) = Self::page_num(sec.page_num) {
            let _ = write!(head, r#"<hp:ctrl><hp:pageNum pos="{pos}" formatType="DIGIT" sideChar="-"/></hp:ctrl>"#);
        }
        let body = self.blocks_with_head(&sec.blocks, &head);
        self.out.push_str(&body);
        self.out.push_str("</hs:sec>");
    }

    fn blocks_xml(&mut self, blocks: &[Block]) -> String {
        self.blocks_with_head(blocks, "")
    }

    /// Paragraphs for `blocks`; `head` goes into the first run of the first one.
    fn blocks_with_head(&mut self, blocks: &[Block], head: &str) -> String {
        let mut o = String::new();
        let mut head = head.to_string();
        for b in blocks {
            match b {
                Block::Para(p) => {
                    o.push_str(&self.para(p, &head));
                }
                Block::Table(t) => {
                    // A table is anchored in a paragraph of its own.
                    let tbl = self.table(t);
                    let _ = write!(o, r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0">{head}{tbl}<hp:t/></hp:run></hp:p>"#);
                }
            }
            head.clear();
        }
        if o.is_empty() {
            o.push_str(&self.para(&Para::new(0), &head));
        }
        o
    }

    fn para(&mut self, p: &Para, head: &str) -> String {
        let ps = p.ps.min(self.doc.para_styles.len().saturating_sub(1));
        let mut o = format!(r#"<hp:p id="0" paraPrIDRef="{ps}" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0">"#);
        let first_cs = p.runs.first().map(|r| r.cs).unwrap_or(0);
        let mut open: Option<usize> = None;
        let mut in_t = false;
        let mut head_done = head.is_empty();
        let close_t = |o: &mut String, in_t: &mut bool| {
            if *in_t {
                o.push_str("</hp:t>");
                *in_t = false;
            }
        };
        for r in &p.runs {
            if open != Some(r.cs) {
                close_t(&mut o, &mut in_t);
                if open.is_some() {
                    o.push_str("</hp:run>");
                }
                let _ = write!(o, r#"<hp:run charPrIDRef="{}">"#, r.cs);
                if !head_done {
                    o.push_str(head);
                    head_done = true;
                }
                open = Some(r.cs);
            }
            match &r.kind {
                RunKind::Text(t) => {
                    if !in_t {
                        o.push_str("<hp:t>");
                        in_t = true;
                    }
                    for c in t.chars() {
                        match c {
                            '\u{a0}' => o.push_str("<hp:nbSpace/>"),
                            '\u{3000}' => o.push_str("<hp:fwSpace/>"),
                            c => o.push_str(&esc(&c.to_string())),
                        }
                    }
                }
                RunKind::Tab => {
                    if !in_t {
                        o.push_str("<hp:t>");
                        in_t = true;
                    }
                    o.push_str(r#"<hp:tab width="4000" leader="0" type="1"/>"#);
                }
                RunKind::LineBreak => {
                    if !in_t {
                        o.push_str("<hp:t>");
                        in_t = true;
                    }
                    o.push_str("<hp:lineBreak/>");
                }
                RunKind::Picture(pic) => {
                    close_t(&mut o, &mut in_t);
                    let x = self.picture(pic);
                    o.push_str(&x);
                }
                RunKind::Object { .. } => {}
            }
        }
        close_t(&mut o, &mut in_t);
        if open.is_none() {
            let _ = write!(o, r#"<hp:run charPrIDRef="{first_cs}">{head}<hp:t/>"#);
        }
        o.push_str("</hp:run></hp:p>");
        o
    }

    fn picture(&mut self, pic: &Picture) -> String {
        let id = self.id();
        let (w, h) = (u(pic.width), u(pic.height));
        format!(
            r#"<hp:pic id="{id}" zOrder="0" numberingType="PICTURE" textWrap="TOP_AND_BOTTOM" textFlow="BOTH_SIDES" lock="0" dropcapstyle="None" href="" groupLevel="0" instid="{id}" reverse="0"><hp:offset x="0" y="0"/><hp:orgSz width="{w}" height="{h}"/><hp:curSz width="{w}" height="{h}"/><hp:flip horizontal="0" vertical="0"/><hp:rotationInfo angle="0" centerX="{}" centerY="{}" rotateimage="1"/><hp:renderingInfo><hc:transMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/><hc:scaMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/><hc:rotMatrix e1="1" e2="0" e3="0" e4="0" e5="1" e6="0"/></hp:renderingInfo><hp:imgRect><hc:pt0 x="0" y="0"/><hc:pt1 x="{w}" y="0"/><hc:pt2 x="{w}" y="{h}"/><hc:pt3 x="0" y="{h}"/></hp:imgRect><hp:imgClip left="0" right="{w}" top="0" bottom="{h}"/><hp:inMargin left="0" right="0" top="0" bottom="0"/><hp:imgDim dimwidth="{w}" dimheight="{h}"/><hc:img binaryItemIDRef="image{}" bright="0" contrast="0" effect="REAL_PIC" alpha="0"/><hp:sz width="{w}" widthRelTo="ABSOLUTE" height="{h}" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="1" affectLSpacing="0" flowWithText="1" allowOverlap="0" holdAnchorAndSO="0" vertRelTo="PARA" horzRelTo="COLUMN" vertAlign="TOP" horzAlign="LEFT" vertOffset="0" horzOffset="0"/><hp:outMargin left="0" right="0" top="0" bottom="0"/></hp:pic>"#,
            w / 2,
            h / 2,
            pic.image + 1
        )
    }

    fn table(&mut self, t: &Table) -> String {
        let id = self.id();
        let rows = t.rows();
        let cols = t.col_widths.len();
        let tw = u(t.width());
        let row_heights = fitted_row_heights(self.doc, t);
        let th: i64 = row_heights.iter().map(|h| u(*h)).sum();
        let align = match t.align {
            Align::Center => "CENTER",
            Align::Right => "RIGHT",
            _ => "LEFT",
        };
        let m = t.cells.first().map(|c| c.margin).unwrap_or([1.4, 1.4, 1.4, 1.4]);
        let bf = t.cells.first().map(|c| c.bf + 1).unwrap_or(1);
        let mut o = format!(
            r#"<hp:tbl id="{id}" zOrder="0" numberingType="TABLE" textWrap="TOP_AND_BOTTOM" textFlow="BOTH_SIDES" lock="0" dropcapstyle="None" pageBreak="CELL" repeatHeader="{}" rowCnt="{rows}" colCnt="{cols}" cellSpacing="0" borderFillIDRef="{bf}" noAdjust="0"><hp:sz width="{tw}" widthRelTo="ABSOLUTE" height="{th}" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="{}" affectLSpacing="0" flowWithText="1" allowOverlap="0" holdAnchorAndSO="0" vertRelTo="PARA" horzRelTo="COLUMN" vertAlign="TOP" horzAlign="{align}" vertOffset="0" horzOffset="0"/><hp:outMargin left="{}" right="{}" top="{}" bottom="{}"/><hp:inMargin left="{}" right="{}" top="{}" bottom="{}"/>"#,
            t.repeat_header as u8,
            t.inline as u8,
            u(t.out_margin[0]),
            u(t.out_margin[1]),
            u(t.out_margin[2]),
            u(t.out_margin[3]),
            u(m[0]),
            u(m[1]),
            u(m[2]),
            u(m[3]),
        );
        for r in 0..rows {
            o.push_str("<hp:tr>");
            let mut row_cells: Vec<&Cell> = t.cells.iter().filter(|c| c.row == r).collect();
            row_cells.sort_by_key(|c| c.col);
            for c in row_cells {
                let w: f32 = t.col_widths[c.col.min(cols)..(c.col + c.cols).min(cols)].iter().sum();
                let h: f32 = row_heights[c.row.min(rows)..(c.row + c.rows).min(rows)].iter().sum();
                let va = match c.valign {
                    VAlign::Top => "TOP",
                    VAlign::Center => "CENTER",
                    VAlign::Bottom => "BOTTOM",
                };
                let inner = self.blocks_xml(&c.blocks);
                let _ = write!(
                    o,
                    r#"<hp:tc name="" header="0" hasMargin="1" protect="0" editable="0" dirty="0" borderFillIDRef="{}"><hp:subList id="" textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="{va}" linkListIDRef="0" linkListNextIDRef="0" textWidth="0" textHeight="0" hasTextRef="0" hasNumRef="0">{inner}</hp:subList><hp:cellAddr colAddr="{}" rowAddr="{}"/><hp:cellSpan colSpan="{}" rowSpan="{}"/><hp:cellSz width="{}" height="{}"/><hp:cellMargin left="{}" right="{}" top="{}" bottom="{}"/></hp:tc>"#,
                    c.bf + 1,
                    c.col,
                    c.row,
                    c.cols,
                    c.rows,
                    u(w),
                    u(h),
                    u(c.margin[0]),
                    u(c.margin[1]),
                    u(c.margin[2]),
                    u(c.margin[3]),
                );
            }
            o.push_str("</hp:tr>");
        }
        o.push_str("</hp:tbl>");
        o
    }
}

fn media_type(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "wmf" => "image/x-wmf",
        "emf" => "image/x-emf",
        _ => "application/octet-stream",
    }
}

/// Row heights to write. Hancom Office takes a cell's height as the
/// smallest it may be, and when it is 0 (a Word row left to fit its
/// content) grows the row too little, so text runs into the borders. Each
/// row gets at least the height its cells' content needs, reckoned without
/// fonts and on the low side: what wraps more than reckoned, Hancom still
/// grows to fit, but a row reckoned too tall would stay too tall.
fn fitted_row_heights(doc: &Document, t: &Table) -> Vec<f32> {
    let rows = t.rows();
    let cols = t.col_widths.len();
    let mut rh = t.row_heights.clone();
    let need = |c: &Cell| {
        let w: f32 = t.col_widths[c.col.min(cols)..(c.col + c.cols).min(cols)].iter().sum();
        blocks_height(doc, &c.blocks, (w - c.margin[0] - c.margin[1]).max(4.0)) + c.margin[2] + c.margin[3]
    };
    for c in t.cells.iter().filter(|c| c.rows == 1 && c.row < rows) {
        rh[c.row] = rh[c.row].max(need(c));
    }
    for c in t.cells.iter().filter(|c| c.rows > 1 && c.row < rows) {
        let end = (c.row + c.rows).min(rows);
        let have: f32 = rh[c.row..end].iter().sum();
        let h = need(c);
        if h > have {
            rh[end - 1] += h - have;
        }
    }
    rh
}

/// Height of blocks laid at `width`, reckoned from font sizes and line
/// spacing; letters are taken as narrow (Hangul and Han a full em, others
/// half) so that wrapping is counted low rather than high.
fn blocks_height(doc: &Document, blocks: &[Block], width: f32) -> f32 {
    let mut h = 0.0;
    for b in blocks {
        h += match b {
            Block::Table(t) => fitted_row_heights(doc, t).iter().sum::<f32>() + t.out_margin[2] + t.out_margin[3],
            Block::Para(p) => {
                let ps = doc.para_styles.get(p.ps).cloned().unwrap_or_default();
                let inner = (width - ps.left - ps.right).max(4.0);
                let mut size: f32 = 0.0;
                let mut lines = 1.0;
                let mut x = ps.indent.max(0.0);
                let mut objects: f32 = 0.0;
                for r in &p.runs {
                    let cs = doc.char_styles.get(r.cs);
                    let sz = cs.map(|c| c.size).unwrap_or(10.0);
                    let ratio = cs.map(|c| c.ratio).filter(|r| *r > 0.0).unwrap_or(100.0) / 100.0;
                    size = size.max(sz);
                    match &r.kind {
                        RunKind::Text(s) => {
                            for ch in s.chars() {
                                let em = if (ch as u32) >= 0x1100 { 1.0 } else { 0.5 };
                                x += sz * em * ratio;
                                if x > inner {
                                    lines += 1.0;
                                    x = sz * em * ratio;
                                }
                            }
                        }
                        RunKind::LineBreak => {
                            lines += 1.0;
                            x = 0.0;
                        }
                        RunKind::Tab => x += sz * 2.0,
                        RunKind::Picture(pic) => objects = objects.max(pic.height),
                        RunKind::Object { height, .. } => objects = objects.max(*height),
                    }
                }
                if size == 0.0 {
                    size = 10.0;
                }
                let pitch = match ps.line {
                    LineSpacing::Percent(v) => size * v / 100.0,
                    // Word's line is the font's own height, for Korean faces
                    // up to 1.6 em; written as 120 % it is drawn as tall as
                    // that in Hancom, so the row needs the font's height.
                    LineSpacing::Multiple(m) => size * 1.6 * m,
                    LineSpacing::Exactly(v) => v,
                    LineSpacing::AtLeast(v) => v.max(size * 1.2),
                };
                let line_h = pitch.max(size);
                ps.before + ps.after + line_h * (lines - 1.0) + line_h.max(objects)
            }
        };
    }
    h
}

pub fn write(doc: &Document) -> Result<Vec<u8>, String> {
    let mut doc = doc.clone();
    doc.ensure_editable();
    let mut sections = Vec::new();
    let mut next_id = 1_000_000_000u64;
    for s in &doc.sections {
        let mut w = SecWriter { doc: &doc, out: String::new(), next_id };
        w.section(s);
        next_id = w.next_id;
        sections.push(w.out);
    }
    let header = header(&doc, sections.len());

    let mut manifest = String::from(r#"<opf:item id="header" href="Contents/header.xml" media-type="application/xml"/>"#);
    let mut spine = String::from(r#"<opf:itemref idref="header"/>"#);
    for i in 0..sections.len() {
        let _ = write!(manifest, r#"<opf:item id="section{i}" href="Contents/section{i}.xml" media-type="application/xml"/>"#);
        let _ = write!(spine, r#"<opf:itemref idref="section{i}"/>"#);
    }
    for (i, img) in doc.images.iter().enumerate() {
        let ext = if img.ext.is_empty() { "bin" } else { img.ext.as_str() };
        let _ = write!(manifest, r#"<opf:item id="image{}" href="BinData/image{}.{ext}" media-type="{}" isEmbeded="1"/>"#, i + 1, i + 1, media_type(ext));
    }
    manifest.push_str(r#"<opf:item id="settings" href="settings.xml" media-type="application/xml"/>"#);
    let hpf = format!(r#"{DECL}<opf:package {NS} version="" unique-identifier="" id=""><opf:metadata><opf:title/><opf:language>ko</opf:language><opf:meta name="creator" content="text">뚝딱문서</opf:meta></opf:metadata><opf:manifest>{manifest}</opf:manifest><opf:spine>{spine}</opf:spine></opf:package>"#);

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut put = |name: &str, data: &[u8], opt| -> Result<(), String> {
            z.start_file(name, opt).map_err(|e| e.to_string())?;
            z.write_all(data).map_err(|e| e.to_string())
        };
        // The mimetype comes first and uncompressed, as in EPUB and ODF.
        put("mimetype", b"application/hwp+zip", stored)?;
        put("version.xml", format!(r#"{DECL}<hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" tagetApplication="WORDPROCESSOR" major="5" minor="1" micro="0" buildNumber="1" os="1" xmlVersion="1.4" application="TtukttakDoc" appVersion="{}"/>"#, env!("CARGO_PKG_VERSION")).as_bytes(), deflated)?;
        put("META-INF/container.xml", format!(r#"{DECL}<ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf"><ocf:rootfiles><ocf:rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/></ocf:rootfiles></ocf:container>"#).as_bytes(), deflated)?;
        put("META-INF/manifest.xml", format!(r#"{DECL}<odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>"#).as_bytes(), deflated)?;
        put("Contents/content.hpf", hpf.as_bytes(), deflated)?;
        put("Contents/header.xml", header.as_bytes(), deflated)?;
        for (i, s) in sections.iter().enumerate() {
            put(&format!("Contents/section{i}.xml"), s.as_bytes(), deflated)?;
        }
        for (i, img) in doc.images.iter().enumerate() {
            let ext = if img.ext.is_empty() { "bin" } else { img.ext.as_str() };
            put(&format!("BinData/image{}.{ext}", i + 1), &img.bytes, stored)?;
        }
        put("settings.xml", format!(r#"{DECL}<ha:HWPApplicationSetting xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"><ha:CaretPosition listIDRef="0" paraIDRef="0" pos="0"/></ha:HWPApplicationSetting>"#).as_bytes(), deflated)?;
        put("Preview/PrvText.txt", doc.plain_text().chars().take(1000).collect::<String>().as_bytes(), deflated)?;
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_height_rows_get_their_content_height() {
        let mut d = Document::blank();
        let cs = intern(&mut d.char_styles, CharStyle { size: 11.0, ..Default::default() });
        let ps = intern(&mut d.para_styles, ParaStyle { line: LineSpacing::Multiple(1.0), ..Default::default() });
        let cell = |r, n: usize| {
            let blocks = (0..n)
                .map(|_| {
                    let mut p = Para::new(ps);
                    p.insert_text(0, "칸", cs);
                    Block::Para(p)
                })
                .collect();
            Cell { row: r, col: 0, rows: 1, cols: 1, blocks, bf: 0, valign: VAlign::Top, margin: [5.4, 5.4, 0.0, 0.0] }
        };
        // Rows left at 0, as Word's "fit the content" rows are read.
        let t = Table { col_widths: vec![200.0], row_heights: vec![0.0, 0.0], cells: vec![cell(0, 1), cell(1, 2)], align: Align::Left, out_margin: [0.0; 4], repeat_header: false, inline: false };
        let rh = fitted_row_heights(&d, &t);
        assert!(rh[0] >= 11.0 * 1.5, "{rh:?}");
        assert!((rh[1] - 2.0 * rh[0]).abs() < 0.01, "{rh:?}");
        // A height already set and big enough stays as it is.
        let t2 = Table { row_heights: vec![40.0, 40.0], ..t };
        assert_eq!(fitted_row_heights(&d, &t2), vec![40.0, 40.0]);
    }

    #[test]
    fn round_trip_keeps_text_styles_tables() {
        let mut d = Document::blank();
        let bold = intern(&mut d.char_styles, CharStyle { bold: true, size: 14.0, color: Color(200, 0, 0), font: "나눔고딕".into(), ..Default::default() });
        let center = intern(&mut d.para_styles, ParaStyle { align: Align::Center, line: LineSpacing::Percent(180.0), before: 6.0, ..Default::default() });
        let mut p = Para::new(center);
        p.insert_text(0, "제목 & <특수>", bold);
        p.runs.push(Run { kind: RunKind::Tab, cs: 0 });
        p.insert_text(p.len(), "본문", 0);
        let bf = intern(&mut d.border_fills, BorderFill { left: Border::solid(0.5), right: Border::solid(0.5), top: Border::solid(0.5), bottom: Border::solid(0.5), fill: Some(Color(255, 255, 0)) });
        let cell = |r, c, txt: &str| {
            let mut cp = Para::new(0);
            cp.insert_text(0, txt, 0);
            Cell { row: r, col: c, rows: 1, cols: 1, blocks: vec![Block::Para(cp)], bf, valign: VAlign::Center, margin: [1.4; 4] }
        };
        let t = Table {
            col_widths: vec![100.0, 50.0],
            row_heights: vec![20.0, 20.0],
            cells: vec![cell(0, 0, "가"), cell(0, 1, "나"), cell(1, 0, "다"), cell(1, 1, "라")],
            align: Align::Center,
            out_margin: [0.0; 4],
            repeat_header: false,
            inline: false,
        };
        d.sections[0].blocks = vec![Block::Para(p), Block::Table(t)];
        d.sections[0].page.width = 842.0;
        d.sections[0].page.height = 595.0;

        d.ensure_editable();
        let bytes = write(&d).unwrap();
        let back = crate::entities::document::api::hwpx::read(&bytes).unwrap();
        assert_eq!(back.plain_text().replace('\t', " "), d.plain_text().replace('\t', " "));
        let Block::Para(bp) = &back.sections[0].blocks[0] else { panic!() };
        let s = &back.char_styles[bp.runs[0].cs];
        assert!(s.bold && (s.size - 14.0).abs() < 0.01 && s.color == Color(200, 0, 0) && s.font == "나눔고딕");
        let ps = &back.para_styles[bp.ps];
        assert_eq!(ps.align, Align::Center);
        assert_eq!(ps.line, LineSpacing::Percent(180.0));
        assert!((ps.before - 6.0).abs() < 0.01);
        assert!(matches!(bp.runs[1].kind, RunKind::Tab));
        let Block::Table(bt) = &back.sections[0].blocks[1] else { panic!("{:?}", back.sections[0].blocks) };
        assert_eq!(bt.col_widths, vec![100.0, 50.0]);
        assert_eq!(bt.cells.len(), 4);
        assert_eq!(back.border_fills[bt.cells[0].bf].fill, Some(Color(255, 255, 0)));
        let pg = &back.sections[0].page;
        assert!((pg.width - 842.0).abs() < 0.01 && (pg.height - 595.0).abs() < 0.01);
        assert!((pg.top - d.sections[0].page.top).abs() < 0.01);
    }
}
