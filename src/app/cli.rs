//! Working without a window: reading, converting, filling in and drawing
//! documents from the command line (for people, scripts and AI agents).

use crate::entities::document::api::{self as io, markdown};
use crate::entities::document::model::{Block, Document, RunKind};
use crate::entities::document::{layout, render};
use crate::entities::editor::Editor;
use crate::shared::lib::fonts::FontDb;
use serde_json::{Value, json};
use std::path::Path;

pub const USAGE: &str = "뚝딱문서 (TtukttakDoc) — 무료 문서 편집기 (hwp, hwpx, docx)

사용법:
  ttukttak-doc [문서 …]                      창으로 열기
  ttukttak-doc --help                        이 도움말
  ttukttak-doc --markdown                    Markdown으로 문서 쓰는 법 (--convert에 씀)
  ttukttak-doc --info <문서> [--all]          문서 요약과 문단 목록을 JSON으로 (기본 200문단, --all이면 전부)
  ttukttak-doc --text <문서>                  글자만 출력
  ttukttak-doc --convert <원본> <결과>        결과의 확장자로 저장: .hwpx .docx .pdf
        원본: .hwp .hwpx .docx, 또는 .md(Markdown) .txt로 새 문서 만들기
        docx로 저장하면 받는 쪽에 없을 글꼴을 문서 안에 넣습니다.
  ttukttak-doc --replace <원본> <결과> <찾기> <바꾸기> [<찾기> <바꾸기> …]
        모두 찾아 바꿔 저장합니다 (양식 채우기). 바꾼 곳 수를 출력하고, 하나도 못 찾은
        짝이 있으면 종료 코드 1.
  ttukttak-doc --shot <문서> <그림.png> [쪽]   한 쪽을 그림으로 (기본 1쪽)
";

pub const MARKDOWN: &str = "Markdown으로 문서 쓰기 (ttukttak-doc --convert 글.md 결과.hwpx|docx|pdf)

# 제목 1 … ###### 제목 6     크고 진한 제목
빈 줄로 문단을 나눕니다. 이어진 줄은 한 문단으로 붙고, 줄 끝에 공백 두 개나 \\ 를 두면 그 자리에서 줄을 바꿉니다.
**진하게**  *기울임*  ~~취소선~~  `코드`  [글](주소)는 글만
- 글머리표 (* + 도 됨), 1. 번호 목록, 두 칸 들여 쓰면 안쪽 목록
> 인용 (회색 기울임, 들여씀)
```로 감싼 줄은 코드 (고정폭 글꼴)
| 이름 | 값 |       표: 둘째 줄이 |---|:---:|---:| 이면 표 (: 로 왼쪽·가운데·오른쪽 정렬)
|---|---:|          첫 줄은 머리 줄 (진하게, 회색 바탕, 쪽마다 반복)
| 가 | 1 |
![설명](그림.png)    한 줄에 그림만 있으면 그림 (경로는 .md 파일 기준, 글 너비에 맞춤)
\\newpage 또는 <!-- pagebreak -->    새 쪽
글꼴은 맑은 고딕 10pt, 쪽은 A4 (한글 기본 여백)입니다.";

/// The first arguments that mean the command line, not the window.
pub const COMMANDS: [&str; 10] = ["--help", "-h", "/?", "--markdown", "--commands", "--info", "--text", "--convert", "--replace", "--shot"];

/// Handles a command-line call; `None` when the arguments are for the window.
pub fn run(args: &[String]) -> Option<Result<(), String>> {
    let cmd = args.first()?.as_str();
    let rest = &args[1..];
    Some(match cmd {
        "--help" | "-h" | "/?" => {
            print!("{USAGE}");
            Ok(())
        }
        "--markdown" | "--commands" => {
            println!("{MARKDOWN}");
            Ok(())
        }
        "--info" => info_cmd(rest),
        "--text" => match rest.first() {
            Some(f) => open_any(Path::new(f)).map(|d| print!("{}", d.plain_text())),
            None => Err("사용법: --text <문서>".into()),
        },
        "--convert" => match rest {
            [from, to, ..] => convert(Path::new(from), Path::new(to)).map(|m| println!("{m}")),
            _ => Err("사용법: --convert <원본> <결과>".into()),
        },
        "--replace" => replace_cmd(rest),
        "--shot" => match rest {
            [from, to, more @ ..] => {
                let page = more.first().and_then(|p| p.parse().ok()).unwrap_or(1);
                shot(Path::new(from), Path::new(to), page).map(|m| println!("{m}"))
            }
            _ => Err("사용법: --shot <문서> <그림.png> [쪽]".into()),
        },
        _ => return None,
    })
}

/// A document file, or a new one made from Markdown or plain text.
pub fn open_any(path: &Path) -> Result<Document, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "md" | "markdown" | "txt" => {
            let text = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = String::from_utf8_lossy(&text);
            let text = text.trim_start_matches('\u{feff}');
            Ok(if ext == "txt" { markdown::from_text(text) } else { markdown::from_markdown(text, path.parent()) })
        }
        _ => io::open(path),
    }
}

/// Saves by the extension: hwpx, docx (carrying fonts its reader may lack)
/// or pdf. Returns a line saying what was written.
pub fn save_any(doc: &Document, path: &Path) -> Result<String, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut fonts = FontDb::system();
    match ext.as_str() {
        "pdf" => {
            let lay = layout::Layouter::run(doc, &mut fonts);
            let bytes = io::pdf::write(doc, &lay, &fonts)?;
            std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(format!("저장: {} (PDF {}쪽)", path.display(), lay.pages.len()))
        }
        "hwpx" | "docx" => {
            io::save_with_fonts(doc, path, (ext == "docx").then_some(&fonts))?;
            let mut msg = format!("저장: {}", path.display());
            let format = crate::entities::document::model::Format::from_path(path).unwrap();
            let left = io::fonts_left_out(doc, &fonts, format);
            if !left.is_empty() {
                msg.push_str(&format!("\n주의: 받는 쪽에 없을 수 있는 글꼴 (다른 글꼴로 보일 수 있음): {}", left.join(", ")));
            }
            Ok(msg)
        }
        _ => Err(format!("저장할 수 있는 형식은 .hwpx .docx .pdf입니다: {}", path.display())),
    }
}

fn convert(from: &Path, to: &Path) -> Result<String, String> {
    let doc = open_any(from)?;
    let mut msg = save_any(&doc, to)?;
    if !doc.skipped.is_empty() {
        let s: Vec<String> = doc.skipped.iter().map(|(n, c)| format!("{n} {c}개")).collect();
        msg.push_str(&format!("\n옮기지 못한 것: {}", s.join(", ")));
    }
    Ok(msg)
}

fn replace_cmd(args: &[String]) -> Result<(), String> {
    let [from, to, pairs @ ..] = args else {
        return Err("사용법: --replace <원본> <결과> <찾기> <바꾸기> [<찾기> <바꾸기> …]".into());
    };
    if pairs.is_empty() || pairs.len() % 2 != 0 {
        return Err("찾기와 바꾸기를 짝으로 주세요".into());
    }
    let mut ed = Editor::new(open_any(Path::new(from))?);
    let mut missed = 0;
    for pair in pairs.chunks(2) {
        if pair[0].is_empty() {
            return Err("빈 글자는 찾을 수 없습니다".into());
        }
        let n = ed.replace_all(&pair[0], &pair[1]);
        println!("'{}' → '{}': {n}곳", pair[0], pair[1]);
        if n == 0 {
            missed += 1;
        }
    }
    println!("{}", save_any(&ed.doc, Path::new(to))?);
    if missed > 0 {
        return Err(format!("못 찾은 글자 {missed}개"));
    }
    Ok(())
}

fn info_cmd(args: &[String]) -> Result<(), String> {
    let f = args.first().ok_or("사용법: --info <문서> [--all]")?;
    let doc = open_any(Path::new(f))?;
    let limit = if args.iter().any(|a| a == "--all") { usize::MAX } else { 200 };
    println!("{}", serde_json::to_string_pretty(&info(&doc, Path::new(f), limit)).unwrap_or_default());
    Ok(())
}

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

pub fn shot(path: &Path, out: &Path, page: usize) -> Result<String, String> {
    let t = std::time::Instant::now();
    let doc = open_any(path)?;
    let t_read = t.elapsed();
    let mut fonts = FontDb::system();
    let t_fonts = t.elapsed();
    let lay = layout::Layouter::run(&doc, &mut fonts);
    let t_lay = t.elapsed();
    let p = lay.pages.get(page.saturating_sub(1)).ok_or_else(|| format!("{}쪽이 없습니다 (전체 {}쪽)", page, lay.pages.len()))?;
    let mut r = render::Renderer::default();
    let pm = r.page(&doc, &fonts, p, 150.0 / 72.0);
    pm.save_png(out).map_err(|e| e.to_string())?;
    let skipped: Vec<String> = doc.skipped.iter().map(|(n, c)| format!("{n} {c}")).collect();
    Ok(format!(
        "pages: {}, paragraphs: {}, read {:?}, fonts {:?}, layout {:?}, total {:?}, skipped: [{}]",
        lay.pages.len(),
        doc.para_paths().len(),
        t_read,
        t_fonts - t_read,
        t_lay - t_fonts,
        t.elapsed(),
        skipped.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ttdoc-cli-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    #[test]
    fn markdown_becomes_every_format() {
        let md = tmp("글.md");
        std::fs::write(&md, "# 회의록\n\n**참석:** 김, 이\n\n| 안건 | 결정 |\n|---|---|\n| 예산 | 승인 |\n\n- 다음 회의: {날짜}\n").unwrap();
        for ext in ["hwpx", "docx", "pdf"] {
            let out = tmp(&format!("회의록.{ext}"));
            convert(&md, &out).unwrap();
            let bytes = std::fs::read(&out).unwrap();
            assert!(bytes.len() > 500, "{ext}");
            if ext == "pdf" {
                assert!(bytes.starts_with(b"%PDF"));
                continue;
            }
            let back = io::open(&out).unwrap();
            let text = back.plain_text();
            assert!(text.contains("회의록") && text.contains("승인") && text.contains("• 다음 회의"), "{ext}: {text}");
        }
        // Filling in the copy.
        let from = tmp("회의록.hwpx");
        let to = tmp("채움.docx");
        replace_cmd(&[from.display().to_string(), to.display().to_string(), "{날짜}".into(), "5월 2일".into()]).unwrap();
        assert!(io::open(&to).unwrap().plain_text().contains("다음 회의: 5월 2일"));
        assert!(replace_cmd(&[from.display().to_string(), to.display().to_string(), "없는글".into(), "x".into()]).is_err());

        let v = info(&io::open(&from).unwrap(), &from, 200);
        assert_eq!(v["pages"], 1);
        assert_eq!(v["tables"][0]["rows"], 2);
        assert_eq!(v["paragraph_list"][0]["text"], "회의록");
        assert_eq!(v["paragraph_list"][0]["bold"], true);
        let _ = std::fs::remove_dir_all(md.parent().unwrap());
    }
}
