//! 번역: Google Gemini translates paragraphs, reading the whole document
//! for context, so names, terms and tone stay the same throughout.
//!
//! The user's own API key (free from Google AI Studio) is kept encrypted
//! for this Windows user (DPAPI).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

/// The model asked for unless the user names another: the newest Flash.
pub const DEFAULT_MODEL: &str = "gemini-flash-latest";
const API: &str = "https://generativelanguage.googleapis.com/v1beta";
/// Text sent per request, so a long document goes in parts.
const BATCH: usize = 6000;
/// How much of the document goes along as context.
const CONTEXT: usize = 40000;

pub const LANGUAGES: [(&str, &str); 12] = [
    ("한국어", "Korean"),
    ("영어", "English"),
    ("일본어", "Japanese"),
    ("중국어 (간체)", "Simplified Chinese"),
    ("중국어 (번체)", "Traditional Chinese"),
    ("베트남어", "Vietnamese"),
    ("스페인어", "Spanish"),
    ("프랑스어", "French"),
    ("독일어", "German"),
    ("러시아어", "Russian"),
    ("태국어", "Thai"),
    ("인도네시아어", "Indonesian"),
];

pub struct Job {
    rx: Receiver<Result<Vec<String>, String>>,
    pub done: Arc<AtomicUsize>,
    pub total: usize,
    cancel: Arc<AtomicBool>,
}

impl Job {
    /// The translations, once all are in (or what went wrong).
    pub fn poll(&self) -> Option<Result<Vec<String>, String>> {
        self.rx.try_recv().ok()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Starts translating `items` into `lang` (English name), with `context`
/// (the document's text) and the user's `note` on terms or tone.
pub fn start(key: String, model: String, lang: &str, note: String, context: String, items: Vec<String>, ctx: eframe::egui::Context) -> Job {
    let (tx, rx) = channel();
    // Paragraphs in batches of about BATCH letters.
    let mut batches: Vec<Vec<String>> = vec![Vec::new()];
    let mut size = 0;
    for it in items {
        if size + it.len() > BATCH && !batches.last().unwrap().is_empty() {
            batches.push(Vec::new());
            size = 0;
        }
        size += it.len();
        batches.last_mut().unwrap().push(it);
    }
    let total = batches.len();
    let done = Arc::new(AtomicUsize::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let (d, c, lang) = (done.clone(), cancel.clone(), lang.to_string());
    let context: String = context.chars().take(CONTEXT).collect();
    std::thread::spawn(move || {
        let mut model = model;
        let mut out = Vec::new();
        for b in batches {
            if c.load(Ordering::Relaxed) {
                return;
            }
            let r = match ask(&key, &model, &lang, &note, &context, &b) {
                Err(e) if e == "no-model" => match pick_model(&key) {
                    Ok(m) => {
                        model = m;
                        ask(&key, &model, &lang, &note, &context, &b)
                    }
                    Err(e) => Err(e),
                },
                r => r,
            };
            match r {
                Ok(v) => out.extend(v),
                Err(e) => {
                    let _ = tx.send(Err(e));
                    ctx.request_repaint();
                    return;
                }
            }
            d.fetch_add(1, Ordering::Relaxed);
            ctx.request_repaint();
        }
        let _ = tx.send(Ok(out));
        ctx.request_repaint();
    });
    Job { rx, done, total, cancel }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(180))).http_status_as_error(false).build().into()
}

/// One request: the items back, translated, in order.
fn ask(key: &str, model: &str, lang: &str, note: &str, context: &str, items: &[String]) -> Result<Vec<String>, String> {
    let system = format!(
        "You are a professional translator. Translate every string in `items` into {lang}. \
         `context` is the whole document the items come from: use it to understand what is meant \
         and keep names, terms and tone consistent. Keep line breaks, numbers, list markers \
         (such as \"1. \" or \"• \") and spacing at the start. Do not explain or add anything. \
         Answer with a JSON array of exactly {n} strings, one per item, in the same order.",
        n = items.len()
    );
    let user = json!({ "context": context, "instructions": note, "items": items });
    let body = json!({
        "systemInstruction": { "parts": [{ "text": system }] },
        "contents": [{ "role": "user", "parts": [{ "text": user.to_string() }] }],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json",
            "responseSchema": { "type": "ARRAY", "items": { "type": "STRING" } }
        }
    });
    let url = format!("{API}/models/{model}:generateContent");
    for attempt in 0..3 {
        let mut resp = agent().post(&url).header("x-goog-api-key", key).header("Content-Type", "application/json").send(body.to_string()).map_err(|e| format!("Gemini에 연결하지 못했습니다: {e}"))?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
        match status {
            200 => {}
            404 => return Err("no-model".into()),
            400 | 401 | 403 if text.contains("API_KEY") || text.contains("API key") || status != 400 => {
                return Err("API 키가 맞지 않습니다. 설정에서 키를 확인하세요".into());
            }
            429 if attempt < 2 => {
                // The free tier counts requests per minute: wait a little.
                std::thread::sleep(Duration::from_secs(20));
                continue;
            }
            429 => return Err("무료 사용 한도에 걸렸습니다. 잠시 뒤에 다시 해 보세요".into()),
            500..=599 if attempt < 2 => {
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
            _ => return Err(format!("Gemini 오류 ({status}): {}", message(&text))),
        }
        let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let answer: String = v["candidates"][0]["content"]["parts"].as_array().map(|ps| ps.iter().filter_map(|p| p["text"].as_str()).collect()).unwrap_or_default();
        if answer.is_empty() {
            let why = v["promptFeedback"]["blockReason"].as_str().or(v["candidates"][0]["finishReason"].as_str()).unwrap_or("빈 답");
            return Err(format!("Gemini가 번역을 돌려주지 않았습니다 ({why})"));
        }
        let list: Vec<String> = serde_json::from_str(&answer).map_err(|_| "Gemini의 답을 읽지 못했습니다".to_string())?;
        if list.len() == items.len() {
            return Ok(list);
        }
        if attempt == 2 {
            return Err("Gemini가 문단 수를 맞추지 못했습니다. 조금 나눠서 다시 해 보세요".into());
        }
    }
    unreachable!()
}

/// When the default model name is gone: the newest Flash model the key can use.
fn pick_model(key: &str) -> Result<String, String> {
    let mut resp = agent().get(format!("{API}/models?pageSize=200")).header("x-goog-api-key", key).call().map_err(|e| e.to_string())?;
    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let names: Vec<String> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x == "generateContent")))
        .filter_map(|m| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string()))
        .filter(|n| n.contains("flash") && !n.contains("image") && !n.contains("tts") && !n.contains("live"))
        .collect();
    names.iter().rev().find(|n| !n.contains("preview") && !n.contains("exp")).or(names.last()).cloned().ok_or_else(|| "쓸 수 있는 Gemini 모델을 찾지 못했습니다".into())
}

fn message(text: &str) -> String {
    serde_json::from_str::<Value>(text).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_else(|| text.chars().take(200).collect())
}

/// The key, encrypted for this Windows user, as hex for storing.
pub fn seal(key: &str) -> String {
    dpapi(key.as_bytes(), true).map(|b| b.iter().map(|x| format!("{x:02x}")).collect()).unwrap_or_default()
}

pub fn unseal(hex: &str) -> String {
    let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
    dpapi(&bytes, false).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default()
}

#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(input: *const Blob, descr: *const u16, entropy: *const Blob, reserved: *const u8, prompt: *const u8, flags: u32, out: *mut Blob) -> i32;
        fn CryptUnprotectData(input: *const Blob, descr: *mut *mut u16, entropy: *const Blob, reserved: *const u8, prompt: *const u8, flags: u32, out: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(mem: *mut u8) -> *mut u8;
    }
    if data.is_empty() {
        return None;
    }
    let input = Blob { len: data.len() as u32, data: data.as_ptr() as *mut u8 };
    let mut out = Blob { len: 0, data: std::ptr::null_mut() };
    const UI_FORBIDDEN: u32 = 1;
    let ok = unsafe {
        if protect {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), UI_FORBIDDEN, &mut out)
        }
    };
    if ok == 0 || out.data.is_null() {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(out.data, out.len as usize) }.to_vec();
    unsafe { LocalFree(out.data) };
    Some(v)
}

#[cfg(not(windows))]
fn dpapi(_data: &[u8], _protect: bool) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    /// Talks to Google: run by hand with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn a_wrong_key_is_told_plainly() {
        let r = super::ask("not-a-real-key", super::DEFAULT_MODEL, "Korean", "", "", &["hello".to_string()]);
        assert_eq!(r, Err("API 키가 맞지 않습니다. 설정에서 키를 확인하세요".to_string()));
    }

    #[test]
    fn key_round_trip() {
        let sealed = super::seal("AIza-test-key");
        assert!(!sealed.is_empty() && !sealed.contains("AIza"));
        assert_eq!(super::unseal(&sealed), "AIza-test-key");
    }
}
