//! The tools the server offers, and the document they work on.

use crate::app::describe;
use crate::app::headless::{self, Opts};
use crate::entities::document::api::{self as io, markdown};
use crate::entities::document::layout;
use crate::entities::document::model::Document;
use crate::entities::editor::Editor;
use crate::shared::lib::fonts::FontDb;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn list() -> Value {
    let font = json!({"type": "string", "description": "글꼴 이름 (예: 맑은 고딕, 바탕, 나눔고딕). 설치된 이름은 list_fonts로"});
    json!([
        {
            "name": "write_markdown",
            "description": format!("문서 내용을 Markdown으로 넣습니다. mode가 replace(기본)면 새 문서를 그 내용으로 만들고, append면 지금 문서 끝에 덧붙입니다.\n{}", markdown::GUIDE),
            "inputSchema": {"type": "object", "properties": {
                "markdown": {"type": "string"},
                "mode": {"type": "string", "enum": ["replace", "append"]},
                "font": font,
                "size": {"type": "number", "description": "본문 크기 pt (기본 10, 제목은 비례)"}
            }, "required": ["markdown"]}
        },
        {
            "name": "open_document",
            "description": "hwp, hwpx, docx 문서나 .md .txt 파일을 엽니다.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string", "description": "파일 경로 (절대 경로 권장)"}
            }, "required": ["path"]}
        },
        {
            "name": "document_info",
            "description": "문서 요약: 쪽 수, 글자 수, 표, 그림, 글꼴, 쪽 설정, 머리말·꼬리말, 문단 목록(글자, 글꼴, 크기, 진하게, 정렬).",
            "inputSchema": {"type": "object", "properties": {
                "all": {"type": "boolean", "description": "문단을 모두 (기본 200개까지)"}
            }}
        },
        {
            "name": "read_text",
            "description": "문서의 글자만 읽습니다 (표 안 글자 포함).",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "replace_text",
            "description": "찾아 모두 바꿉니다 (양식의 빈칸 채우기 등). 짝마다 바꾼 곳 수를 알려 줍니다.",
            "inputSchema": {"type": "object", "properties": {
                "pairs": {"type": "array", "items": {"type": "object", "properties": {
                    "find": {"type": "string"}, "replace": {"type": "string"}
                }, "required": ["find", "replace"]}}
            }, "required": ["pairs"]}
        },
        {
            "name": "set_font",
            "description": "문서의 모든 글자를 한 글꼴로 바꿉니다 (코드처럼 고정폭인 영문은 그대로).",
            "inputSchema": {"type": "object", "properties": {"font": font}, "required": ["font"]}
        },
        {
            "name": "list_fonts",
            "description": "이 PC에 설치된 글꼴 이름.",
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string", "description": "이 말이 든 이름만"}
            }}
        },
        {
            "name": "render_page",
            "description": "한 쪽을 그림(PNG)으로 봅니다. 모양을 확인할 때 씁니다.",
            "inputSchema": {"type": "object", "properties": {
                "page": {"type": "integer", "description": "쪽 번호 (기본 1)"},
                "dpi": {"type": "integer", "description": "해상도 (기본 100, 50~200)"}
            }}
        },
        {
            "name": "save_document",
            "description": "확장자에 맞춰 저장합니다: .hwpx(한글), .docx(워드, 받는 쪽에 없을 글꼴은 문서 안에 넣음), .pdf.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string", "description": "파일 경로 (절대 경로 권장)"}
            }, "required": ["path"]}
        }
    ])
}

pub struct Server {
    doc: Document,
    path: Option<PathBuf>,
    fonts: Option<FontDb>,
}

fn text(t: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": t.into()}]})
}

fn fail(t: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": t.into()}], "isError": true})
}

fn opts(a: &Value) -> Result<Opts, String> {
    let font = a.get("font").and_then(Value::as_str).map(str::trim).filter(|f| !f.is_empty()).map(str::to_string);
    let size = a.get("size").and_then(Value::as_f64).map(|s| s as f32);
    if size.is_some_and(|s| !(4.0..=72.0).contains(&s)) {
        return Err("size는 4~72pt".into());
    }
    Ok(Opts { font, size })
}

impl Server {
    pub fn new() -> Server {
        Server { doc: Document::blank(), path: None, fonts: None }
    }

    fn fonts(&mut self) -> &mut FontDb {
        self.fonts.get_or_insert_with(FontDb::system)
    }

    fn pages(&mut self) -> usize {
        let fonts = self.fonts.get_or_insert_with(FontDb::system);
        layout::Layouter::run(&self.doc, fonts).pages.len()
    }

    /// A line to add when the font is not on this PC.
    fn font_note(&mut self, font: Option<&str>) -> String {
        match font {
            Some(f) if !self.fonts().has_family(f) => format!("\n주의: 이 PC에 '{f}' 글꼴이 없어 다른 글꼴로 보입니다 (list_fonts로 이름 확인)"),
            _ => String::new(),
        }
    }

    /// A tool's answer; `None` when there is no such tool.
    pub fn call(&mut self, name: &str, a: &Value) -> Option<Value> {
        let r = match name {
            "write_markdown" => self.write_markdown(a),
            "open_document" => self.open(a),
            "document_info" => {
                let all = a.get("all").and_then(Value::as_bool).unwrap_or(false);
                let p = self.path.clone().unwrap_or_else(|| PathBuf::from("(저장 안 함)"));
                Ok(text(serde_json::to_string_pretty(&describe::info(&self.doc, &p, if all { usize::MAX } else { 200 })).unwrap_or_default()))
            }
            "read_text" => Ok(text(self.doc.plain_text())),
            "replace_text" => self.replace(a),
            "set_font" => self.set_font(a),
            "list_fonts" => {
                let q = a.get("query").and_then(Value::as_str).map(str::to_lowercase);
                let names: Vec<String> = self.fonts().families().into_iter().filter(|f| q.as_ref().is_none_or(|q| f.to_lowercase().contains(q.as_str()))).collect();
                Ok(text(format!("{}개\n{}", names.len(), names.join("\n"))))
            }
            "render_page" => self.render(a),
            "save_document" => self.save(a),
            _ => return None,
        };
        Some(r.unwrap_or_else(fail))
    }

    fn write_markdown(&mut self, a: &Value) -> Result<Value, String> {
        let md = a.get("markdown").and_then(Value::as_str).ok_or("markdown이 필요합니다")?;
        let o = opts(a)?;
        let append = a.get("mode").and_then(Value::as_str) == Some("append");
        let base = self.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        let new = headless::from_markdown(md, false, base.as_deref(), &o);
        let missing: Vec<String> = new.skipped.iter().map(|(n, c)| format!("{n} {c}개")).collect();
        if append {
            self.doc.append_document(new);
        } else {
            self.doc = new;
            self.path = None;
        }
        let pages = self.pages();
        let mut msg = format!("{}. 지금 {}쪽, 문단 {}개", if append { "덧붙였습니다" } else { "새 문서를 만들었습니다" }, pages, self.doc.para_paths().len());
        if !missing.is_empty() {
            msg.push_str(&format!("\n넣지 못한 것: {} (그림 경로 확인)", missing.join(", ")));
        }
        msg.push_str(&self.font_note(o.font.as_deref()));
        Ok(text(msg))
    }

    fn open(&mut self, a: &Value) -> Result<Value, String> {
        let p = PathBuf::from(a.get("path").and_then(Value::as_str).ok_or("path가 필요합니다")?);
        self.doc = headless::open_any(&p, &Opts::default())?;
        self.path = Some(p.clone());
        let pages = self.pages();
        let mut msg = format!("{}을(를) 열었습니다. {}쪽, 문단 {}개", p.display(), pages, self.doc.para_paths().len());
        if !self.doc.skipped.is_empty() {
            let s: Vec<String> = self.doc.skipped.iter().map(|(n, c)| format!("{n} {c}개")).collect();
            msg.push_str(&format!("\n아직 보여 주지 못하는 것: {}", s.join(", ")));
        }
        Ok(text(msg))
    }

    fn replace(&mut self, a: &Value) -> Result<Value, String> {
        let pairs = a.get("pairs").and_then(Value::as_array).ok_or("pairs: [{find, replace}] 배열이 필요합니다")?;
        let mut ed = Editor::new(std::mem::take(&mut self.doc));
        let mut lines = Vec::new();
        let mut missed = 0;
        for p in pairs {
            let (Some(f), Some(r)) = (p.get("find").and_then(Value::as_str), p.get("replace").and_then(Value::as_str)) else {
                self.doc = ed.doc;
                return Err("pairs의 항목마다 find와 replace가 필요합니다".into());
            };
            if f.is_empty() {
                self.doc = ed.doc;
                return Err("빈 글자는 찾을 수 없습니다".into());
            }
            let n = ed.replace_all(f, r);
            if n == 0 {
                missed += 1;
            }
            lines.push(format!("'{f}' → '{r}': {n}곳"));
        }
        self.doc = ed.doc;
        let t = lines.join("\n");
        Ok(if missed > 0 && missed == pairs.len() { fail(t) } else { text(t) })
    }

    fn set_font(&mut self, a: &Value) -> Result<Value, String> {
        let f = a.get("font").and_then(Value::as_str).map(str::trim).filter(|f| !f.is_empty()).ok_or("font가 필요합니다")?.to_string();
        self.doc.set_font_everywhere(&f);
        let note = self.font_note(Some(&f));
        Ok(text(format!("모든 글자를 '{f}'(으)로 바꿨습니다.{note}")))
    }

    fn render(&mut self, a: &Value) -> Result<Value, String> {
        let page = a.get("page").and_then(Value::as_u64).unwrap_or(1).max(1) as usize;
        let dpi = a.get("dpi").and_then(Value::as_u64).unwrap_or(100).clamp(50, 200) as f32;
        let fonts = self.fonts.get_or_insert_with(FontDb::system);
        let (png, total) = headless::page_png(&self.doc, fonts, page, dpi)?;
        Ok(json!({"content": [
            {"type": "image", "data": super::base64(&png), "mimeType": "image/png"},
            {"type": "text", "text": format!("{page}/{total}쪽")}
        ]}))
    }

    fn save(&mut self, a: &Value) -> Result<Value, String> {
        let p = PathBuf::from(a.get("path").and_then(Value::as_str).ok_or("path가 필요합니다")?);
        if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty())
            && !dir.is_dir()
        {
            return Err(format!("폴더가 없습니다: {}", dir.display()));
        }
        let msg = headless::save_any(&self.doc, &p)?;
        if io::can_save(&p) {
            self.path = Some(p);
        }
        Ok(text(msg))
    }
}
