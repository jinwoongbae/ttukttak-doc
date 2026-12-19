//! Working without a window: reading, converting, filling in and drawing
//! documents from the command line (for people, scripts and AI agents).

use crate::app::describe;
use crate::app::headless::{Opts, font_warning, open_any, save_any, shot};
use crate::entities::document::api::markdown;
use crate::entities::editor::Editor;
use crate::shared::lib::fonts::FontDb;
use std::path::Path;

pub const USAGE: &str = "뚝딱문서 (TtukttakDoc) — 무료 문서 편집기 (hwp, hwpx, docx)

사용법:
  ttukttak-doc [문서 …]                      창으로 열기
  ttukttak-doc --help                        이 도움말
  ttukttak-doc --markdown                    Markdown으로 문서 쓰는 법 (--convert에 씀)
  ttukttak-doc --info <문서> [--all]          문서 요약과 문단 목록을 JSON으로 (기본 200문단, --all이면 전부)
  ttukttak-doc --text <문서>                  글자만 출력
  ttukttak-doc --convert <원본> <결과> [--font 글꼴] [--size 크기]
        결과의 확장자로 저장: .hwpx .docx .pdf
        원본: .hwp .hwpx .docx, 또는 .md(Markdown) .txt로 새 문서 만들기
        --font: 모든 글자를 그 글꼴로 (코드처럼 고정폭인 영문은 그대로)
        --size: .md .txt로 만들 때 본문 크기(pt, 기본 10). 제목은 비례해서 커짐
        docx로 저장하면 받는 쪽에 없을 글꼴을 문서 안에 넣습니다.
  ttukttak-doc --replace <원본> <결과> <찾기> <바꾸기> [<찾기> <바꾸기> …] [--font 글꼴]
        모두 찾아 바꿔 저장합니다 (양식 채우기). 바꾼 곳 수를 출력하고, 하나도 못 찾은
        짝이 있으면 종료 코드 1.
  ttukttak-doc --fonts [찾을 말]              이 PC에 설치된 글꼴 이름 (--font에 씀)
  ttukttak-doc --mcp                         AI 도구용 MCP 서버 (stdin/stdout)
  ttukttak-doc --shot <문서> <그림.png> [쪽]   한 쪽을 그림으로 (기본 1쪽)
";

/// The first arguments that mean the command line, not the window.
pub const COMMANDS: [&str; 11] = ["--help", "-h", "/?", "--markdown", "--commands", "--info", "--text", "--convert", "--replace", "--shot", "--fonts"];

/// The words that are not options, and the options.
fn take_opts(args: &[String]) -> Result<(Vec<String>, Opts), String> {
    let mut words = Vec::new();
    let mut o = Opts::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--font" => o.font = Some(it.next().filter(|f| !f.trim().is_empty()).ok_or("--font 다음에 글꼴 이름")?.trim().to_string()),
            "--size" => {
                let v: f32 = it.next().and_then(|v| v.parse().ok()).ok_or("--size 다음에 크기(pt)")?;
                if !(4.0..=72.0).contains(&v) {
                    return Err("--size는 4~72pt".into());
                }
                o.size = Some(v);
            }
            _ => words.push(a.clone()),
        }
    }
    Ok((words, o))
}

/// Handles a command-line call; `None` when the arguments are for the window.
pub fn run(args: &[String]) -> Option<Result<(), String>> {
    let cmd = args.first()?.as_str();
    if !COMMANDS.contains(&cmd) {
        return None;
    }
    let (rest, opts) = match take_opts(&args[1..]) {
        Ok(r) => r,
        Err(e) => return Some(Err(e)),
    };
    let rest = rest.as_slice();
    Some(match cmd {
        "--help" | "-h" | "/?" => {
            print!("{USAGE}");
            Ok(())
        }
        "--markdown" | "--commands" => {
            println!("Markdown으로 문서 쓰기 (ttukttak-doc --convert 글.md 결과.hwpx|docx|pdf [--font 글꼴] [--size 크기])\n\n{}", markdown::GUIDE);
            Ok(())
        }
        "--info" => info_cmd(rest),
        "--text" => match rest.first() {
            Some(f) => open_any(Path::new(f), &Opts::default()).map(|d| print!("{}", d.plain_text())),
            None => Err("사용법: --text <문서>".into()),
        },
        "--convert" => match rest {
            [from, to, ..] => convert(Path::new(from), Path::new(to), &opts).map(|m| println!("{m}")),
            _ => Err("사용법: --convert <원본> <결과>".into()),
        },
        "--replace" => replace_cmd(rest, &opts),
        "--fonts" => {
            let q = rest.first().map(|q| q.to_lowercase());
            for f in FontDb::system().families() {
                if q.as_ref().is_none_or(|q| f.to_lowercase().contains(q.as_str())) {
                    println!("{f}");
                }
            }
            Ok(())
        }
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

fn convert(from: &Path, to: &Path, o: &Opts) -> Result<String, String> {
    let doc = open_any(from, o)?;
    let mut msg = save_any(&doc, to)?;
    if let Some(w) = font_warning(o) {
        msg.push_str(&format!("\n{w}"));
    }
    if !doc.skipped.is_empty() {
        let s: Vec<String> = doc.skipped.iter().map(|(n, c)| format!("{n} {c}개")).collect();
        msg.push_str(&format!("\n옮기지 못한 것: {}", s.join(", ")));
    }
    Ok(msg)
}

fn replace_cmd(args: &[String], o: &Opts) -> Result<(), String> {
    let [from, to, pairs @ ..] = args else {
        return Err("사용법: --replace <원본> <결과> <찾기> <바꾸기> [<찾기> <바꾸기> …]".into());
    };
    if pairs.is_empty() || pairs.len() % 2 != 0 {
        return Err("찾기와 바꾸기를 짝으로 주세요".into());
    }
    let mut ed = Editor::new(open_any(Path::new(from), o)?);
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
    let doc = open_any(Path::new(f), &Opts::default())?;
    let limit = if args.iter().any(|a| a == "--all") { usize::MAX } else { 200 };
    println!("{}", serde_json::to_string_pretty(&describe::info(&doc, Path::new(f), limit)).unwrap_or_default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::document::api as io;
    use crate::entities::document::model::Block;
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
            convert(&md, &out, &Opts::default()).unwrap();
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
        replace_cmd(&[from.display().to_string(), to.display().to_string(), "{날짜}".into(), "5월 2일".into()], &Opts::default()).unwrap();
        assert!(io::open(&to).unwrap().plain_text().contains("다음 회의: 5월 2일"));
        assert!(replace_cmd(&[from.display().to_string(), to.display().to_string(), "없는글".into(), "x".into()], &Opts::default()).is_err());

        // Another font for all of it.
        let f = tmp("글꼴.hwpx");
        let o = Opts { font: Some("바탕".into()), size: None };
        convert(&from, &f, &o).unwrap();
        let d = io::open(&f).unwrap();
        assert!(d.sections[0].blocks.iter().all(|b| match b {
            Block::Para(p) => p.runs.iter().all(|r| d.char_styles[r.cs].font == "바탕"),
            _ => true,
        }));
        assert!(convert(&from, &f, &Opts { font: None, size: Some(12.0) }).is_err());

        let v = describe::info(&io::open(&from).unwrap(), &from, 200);
        assert_eq!(v["pages"], 1);
        assert_eq!(v["tables"][0]["rows"], 2);
        assert_eq!(v["paragraph_list"][0]["text"], "회의록");
        assert_eq!(v["paragraph_list"][0]["bold"], true);
        let _ = std::fs::remove_dir_all(md.parent().unwrap());
    }
}
