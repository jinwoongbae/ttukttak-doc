//! 번역: a service the user picks (Gemini, DeepL, Claude, OpenAI, or an
//! OpenAI-style server of their own) translates paragraphs, reading the
//! whole document for context, so names, terms and tone stay the same.
//!
//! Each service's key is the user's own, kept encrypted for this Windows
//! user (DPAPI).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

/// The translation services one can pick, each with the user's own key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Service {
    #[default]
    Gemini,
    DeepL,
    Claude,
    OpenAI,
    /// An OpenAI-style server of one's own choosing (Ollama, LM Studio, …).
    Custom,
}

pub const SERVICES: [Service; 5] = [Service::Gemini, Service::DeepL, Service::Claude, Service::OpenAI, Service::Custom];

impl Service {
    pub fn id(self) -> &'static str {
        match self {
            Service::Gemini => "gemini",
            Service::DeepL => "deepl",
            Service::Claude => "claude",
            Service::OpenAI => "openai",
            Service::Custom => "custom",
        }
    }

    pub fn from_id(id: &str) -> Service {
        SERVICES.into_iter().find(|s| s.id() == id).unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        match self {
            Service::Gemini => "Google Gemini",
            Service::DeepL => "DeepL",
            Service::Claude => "Claude (Anthropic)",
            Service::OpenAI => "ChatGPT (OpenAI)",
            Service::Custom => "직접 지정 (Ollama 등)",
        }
    }

    /// What it costs, in a word.
    pub fn price(self) -> &'static str {
        match self {
            Service::Gemini => "무료 키 있음",
            Service::DeepL => "한 달 50만 자 무료",
            Service::Claude => "유료",
            Service::OpenAI => "유료",
            Service::Custom => "내 PC·서버",
        }
    }

    /// Where to get a key.
    pub fn key_page(self) -> Option<&'static str> {
        match self {
            Service::Gemini => Some("https://aistudio.google.com/apikey"),
            Service::DeepL => Some("https://www.deepl.com/pro-api"),
            Service::Claude => Some("https://platform.claude.com/"),
            Service::OpenAI => Some("https://platform.openai.com/api-keys"),
            Service::Custom => None,
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Service::Gemini => "gemini-flash-latest",
            Service::DeepL => "",
            Service::Claude => "claude-opus-5-5",
            Service::OpenAI => "gpt-5-mini",
            Service::Custom => "",
        }
    }

    /// The service's own page on how to get an API key.
    pub fn guide_page(self) -> Option<&'static str> {
        match self {
            Service::Gemini => Some("https://ai.google.dev/gemini-api/docs/api-key"),
            Service::DeepL => Some("https://developers.deepl.com/docs/getting-started/auth"),
            Service::Claude => Some("https://platform.claude.com/docs/en/get-started"),
            Service::OpenAI => Some("https://help.openai.com/en/articles/4936850-where-do-i-find-my-openai-api-key"),
            Service::Custom => None,
        }
    }

    /// For the first-time cards: short name, tag, one line, where the key
    /// comes from, and the whole way there in one line.
    pub fn card(self) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
        match self {
            Service::Gemini => ("Gemini", "추천 · 무료", "Google 계정만 있으면 바로", "Google AI Studio", "Google 로그인 → 'Create API key' → 복사"),
            Service::DeepL => ("DeepL", "무료", "한 달 50만 자 · 카드 등록 필요", "DeepL", "'API Free'로 가입 → 계정 → API 키 → 복사"),
            Service::Claude => ("Claude", "유료", "긴 문서의 맥락을 잘 살려요", "Claude Console", "로그인 → 결제 등록 → API Keys → Create Key → 복사"),
            Service::OpenAI => ("ChatGPT", "유료", "OpenAI 계정이 있다면", "OpenAI", "로그인 → 결제 등록 → Create new secret key → 복사"),
            Service::Custom => ("내 서버", "", "Ollama 등", "", ""),
        }
    }

    /// The models to choose from, in plain words: (label, model id). The
    /// first is the default. Empty for DeepL (no choice) and Custom (typed).
    pub fn models(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Service::Gemini => &[
                ("추천 · 빠르고 무료 한도 넉넉", "gemini-flash-latest"),
                ("가장 빠르게 · 짧은 글에", "gemini-flash-lite-latest"),
                ("최고 품질 · 느리고 무료 한도 적음", "gemini-pro-latest"),
            ],
            Service::Claude => &[
                ("추천 · 최고 품질", "claude-opus-5-5"),
                ("빠르고 저렴하게", "claude-sonnet-5-5"),
                ("가장 저렴하게", "claude-haiku-5-5"),
            ],
            Service::OpenAI => &[
                ("추천 · 빠르고 저렴하게", "gpt-5-mini"),
                ("최고 품질 · 비쌈", "gpt-5"),
            ],
            Service::DeepL | Service::Custom => &[],
        }
    }

    /// Whether it reads the user's request (tone, terms); DeepL does not.
    pub fn takes_requests(self) -> bool {
        self != Service::DeepL
    }

    pub fn needs_key(self) -> bool {
        self != Service::Custom
    }

    /// Who the document goes to, for the warning in the window.
    pub fn privacy(self) -> &'static str {
        match self {
            Service::Gemini => "번역할 글과 문서 내용(맥락)이 Google로 보내집니다. 무료 키로 보낸 내용은 Google이 서비스 개선에 쓸 수 있으니, 비밀 문서는 조심하세요.",
            Service::DeepL => "번역할 글과 문서 내용(맥락)이 DeepL로 보내집니다. 무료(Free) 키로 보낸 내용은 DeepL이 서비스 개선에 쓸 수 있습니다.",
            Service::Claude => "번역할 글과 문서 내용(맥락)이 Anthropic으로 보내지고, 쓴 만큼 요금이 나옵니다.",
            Service::OpenAI => "번역할 글과 문서 내용(맥락)이 OpenAI로 보내지고, 쓴 만큼 요금이 나옵니다.",
            Service::Custom => "번역할 글과 문서 내용(맥락)이 아래 주소의 서버로 보내집니다.",
        }
    }
}

impl Service {
    /// How to get a key, for people who have never made one.
    pub fn steps(self) -> &'static [&'static str] {
        match self {
            Service::Gemini => &[
                "아래 '키 받는 페이지 열기'를 누르고 Google 계정으로 로그인합니다.",
                "'API 키 만들기'(Create API key)를 누릅니다. 처음이면 약관에 동의하라고 나옵니다.",
                "만들어진 키 옆의 복사 버튼을 누릅니다. 그러면 여기에 저절로 들어갑니다.",
            ],
            Service::DeepL => &[
                "아래 '키 받는 페이지 열기'를 누르고 'DeepL API Free'로 가입합니다. 본인 확인용으로 카드를 등록하지만 무료 한도 안에서는 돈이 나가지 않습니다.",
                "로그인한 뒤 '계정' → 'API 키' 탭으로 갑니다.",
                "키를 복사합니다. 그러면 여기에 저절로 들어갑니다.",
            ],
            Service::Claude => &[
                "아래 '키 받는 페이지 열기'를 누르고 가입·로그인한 뒤, 결제(Billing)에서 카드를 등록하고 크레딧을 충전합니다.",
                "'API Keys'에서 'Create Key'를 누릅니다.",
                "만들어진 키를 복사합니다. 그러면 여기에 저절로 들어갑니다.",
            ],
            Service::OpenAI => &[
                "아래 '키 받는 페이지 열기'를 누르고 로그인한 뒤, Billing에서 결제 수단을 등록합니다.",
                "'Create new secret key'를 누릅니다.",
                "만들어진 키를 복사합니다. 그러면 여기에 저절로 들어갑니다.",
            ],
            Service::Custom => &[],
        }
    }
}

/// Copied text that looks like some service's API key: which, and the key.
pub fn guess_key(text: &str) -> Option<(Service, String)> {
    let t = text.trim();
    if t.is_empty() || t.len() > 300 || t.chars().any(char::is_whitespace) {
        return None;
    }
    let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if t.len() == 39 && t.starts_with("AIza") && t.chars().all(word) {
        return Some((Service::Gemini, t.into()));
    }
    if t.starts_with("sk-ant-api") && t.len() > 40 && t.chars().all(word) {
        return Some((Service::Claude, t.into()));
    }
    if t.starts_with("sk-") && !t.starts_with("sk-ant") && t.len() >= 40 && t.chars().all(word) {
        return Some((Service::OpenAI, t.into()));
    }
    // DeepL: a UUID, ":fx" at the end for free keys.
    let uuid = t.strip_suffix(":fx").unwrap_or(t);
    let parts: Vec<&str> = uuid.split('-').collect();
    if parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12]) && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_hexdigit())) {
        return Some((Service::DeepL, t.into()));
    }
    None
}

/// One service's settings.
#[derive(Clone, Debug, Default)]
pub struct Setup {
    pub service: Service,
    pub key: String,
    /// Empty: the service's default.
    pub model: String,
    /// For Custom: the server, e.g. http://localhost:11434/v1
    pub url: String,
}

impl Setup {
    fn model(&self) -> String {
        if self.model.trim().is_empty() { self.service.default_model().to_string() } else { self.model.trim().to_string() }
    }
}

const GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta";
/// Text sent per request, so a long document goes in parts.
const BATCH: usize = 6000;
/// How much of the document goes along as context.
const CONTEXT: usize = 40000;

/// (Korean name, English name, DeepL code)
pub const LANGUAGES: [(&str, &str, &str); 12] = [
    ("한국어", "Korean", "KO"),
    ("영어", "English", "EN-US"),
    ("일본어", "Japanese", "JA"),
    ("중국어 (간체)", "Simplified Chinese", "ZH-HANS"),
    ("중국어 (번체)", "Traditional Chinese", "ZH-HANT"),
    ("베트남어", "Vietnamese", "VI"),
    ("스페인어", "Spanish", "ES"),
    ("프랑스어", "French", "FR"),
    ("독일어", "German", "DE"),
    ("러시아어", "Russian", "RU"),
    ("태국어", "Thai", "TH"),
    ("인도네시아어", "Indonesian", "ID"),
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

/// Starts translating `items` into LANGUAGES[`lang`], with `context` (the
/// document's text) and the user's `note` on terms or tone.
pub fn start(setup: Setup, lang: usize, note: String, context: String, items: Vec<String>, ctx: eframe::egui::Context) -> Job {
    let (tx, rx) = channel();
    // Paragraphs in batches of about BATCH letters (DeepL: at most 50 a request).
    let mut batches: Vec<Vec<String>> = vec![Vec::new()];
    let mut size = 0;
    for it in items {
        let last = batches.last().unwrap();
        if !last.is_empty() && (size + it.len() > BATCH || last.len() >= 50) {
            batches.push(Vec::new());
            size = 0;
        }
        size += it.len();
        batches.last_mut().unwrap().push(it);
    }
    let total = batches.len();
    let done = Arc::new(AtomicUsize::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let (d, c) = (done.clone(), cancel.clone());
    let context: String = context.chars().take(CONTEXT).collect();
    std::thread::spawn(move || {
        let mut setup = setup;
        let mut out = Vec::new();
        for b in batches {
            if c.load(Ordering::Relaxed) {
                return;
            }
            let mut r = ask(&setup, lang, &note, &context, &b);
            if setup.service == Service::Gemini && r.as_ref().err().is_some_and(|e| e == "no-model") {
                // The default name went away: the newest Flash the key can use.
                r = pick_gemini_model(&setup.key).and_then(|m| {
                    setup.model = m;
                    ask(&setup, lang, &note, &context, &b)
                });
            }
            match r {
                Ok(v) => out.extend(v),
                Err(e) => {
                    let e = if e == "no-model" { format!("모델 '{}'을(를) 찾지 못했습니다. 설정에서 모델 이름을 확인하세요", setup.model()) } else { e };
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
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(300))).http_status_as_error(false).build().into()
}

fn instructions(lang: &str, n: usize) -> String {
    format!(
        "You are a professional translator. Translate every string in `items` into {lang}. \
         `context` is the whole document the items come from: use it to understand what is meant \
         and keep names, terms and tone consistent. Follow `instructions` from the user if given. \
         Keep line breaks, numbers, list markers (such as \"1. \" or \"• \") and spacing at the start. \
         Do not explain or add anything. Answer with JSON: {{\"items\": [...]}} holding exactly {n} \
         strings, one per item, in the same order."
    )
}

/// The answer's JSON: {"items": [...]}, or a bare array; text around it is ignored.
fn read_items(answer: &str, n: usize) -> Result<Vec<String>, String> {
    let t = answer.trim();
    let start = t.find(['{', '[']).unwrap_or(0);
    let end = t.rfind(['}', ']']).map(|e| e + 1).unwrap_or(t.len());
    let v: Value = serde_json::from_str(&t[start..end]).map_err(|_| "번역 서비스의 답을 읽지 못했습니다".to_string())?;
    let arr = v.get("items").unwrap_or(&v).as_array().ok_or("번역 서비스의 답을 읽지 못했습니다")?;
    let list: Vec<String> = arr.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect();
    if list.len() != n {
        return Err("count".into());
    }
    Ok(list)
}

const SCHEMA: &str = r#"{"type":"object","properties":{"items":{"type":"array","items":{"type":"string"}}},"required":["items"],"additionalProperties":false}"#;

/// One request: the items back, translated, in order. Retries when the
/// service is busy or miscounts.
fn ask(setup: &Setup, lang: usize, note: &str, context: &str, items: &[String]) -> Result<Vec<String>, String> {
    let mut last = String::new();
    for attempt in 0..3 {
        let r = match setup.service {
            Service::Gemini => ask_gemini(setup, lang, note, context, items),
            Service::DeepL => ask_deepl(setup, lang, context, items),
            Service::Claude => ask_claude(setup, lang, note, context, items),
            Service::OpenAI | Service::Custom => ask_openai(setup, lang, note, context, items),
        };
        match r {
            Err(Fail::Busy(wait)) if attempt < 2 => {
                std::thread::sleep(Duration::from_secs(wait));
            }
            Err(Fail::Busy(_)) => return Err("사용 한도에 걸렸습니다. 잠시 뒤에 다시 해 보세요".into()),
            Err(Fail::Stop(e)) => return Err(e),
            Ok(answer) => match answer {
                Answer::Items(v) => return Ok(v),
                Answer::Json(text) => match read_items(&text, items.len()) {
                    Ok(v) => return Ok(v),
                    Err(e) if e == "count" => last = "번역 서비스가 문단 수를 맞추지 못했습니다. 조금 나눠서 다시 해 보세요".into(),
                    Err(e) => last = e,
                },
            },
        }
    }
    Err(last)
}

enum Answer {
    Json(String),
    Items(Vec<String>),
}

enum Fail {
    /// Try again after this many seconds.
    Busy(u64),
    Stop(String),
}

/// Sends `body` and sorts out what came back.
fn send(req: ureq::RequestBuilder<ureq::typestate::WithBody>, body: &Value) -> Result<Value, Fail> {
    let mut resp = req.header("Content-Type", "application/json").send(body.to_string()).map_err(|e| Fail::Stop(format!("번역 서비스에 연결하지 못했습니다: {e}")))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().map_err(|e| Fail::Stop(e.to_string()))?;
    let msg = || serde_json::from_str::<Value>(&text).ok().and_then(|v| v["error"]["message"].as_str().or(v["message"].as_str()).map(String::from)).unwrap_or_else(|| text.chars().take(200).collect());
    match status {
        200..=299 => serde_json::from_str(&text).map_err(|e| Fail::Stop(e.to_string())),
        401 | 403 => Err(Fail::Stop("API 키가 맞지 않습니다. 설정에서 키를 확인하세요".into())),
        400 if text.contains("API_KEY") || text.contains("API key") => Err(Fail::Stop("API 키가 맞지 않습니다. 설정에서 키를 확인하세요".into())),
        404 => Err(Fail::Stop("no-model".into())),
        456 => Err(Fail::Stop("DeepL 무료 사용량(한 달 50만 자)을 다 썼습니다".into())),
        429 | 529 => Err(Fail::Busy(20)),
        500..=599 => Err(Fail::Busy(3)),
        _ => Err(Fail::Stop(format!("번역 서비스 오류 ({status}): {}", msg()))),
    }
}

fn user_json(note: &str, context: &str, items: &[String]) -> String {
    json!({ "context": context, "instructions": note, "items": items }).to_string()
}

fn ask_gemini(setup: &Setup, lang: usize, note: &str, context: &str, items: &[String]) -> Result<Answer, Fail> {
    let body = json!({
        "systemInstruction": { "parts": [{ "text": instructions(LANGUAGES[lang].1, items.len()) }] },
        "contents": [{ "role": "user", "parts": [{ "text": user_json(note, context, items) }] }],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json",
            "responseSchema": { "type": "OBJECT", "properties": { "items": { "type": "ARRAY", "items": { "type": "STRING" } } }, "required": ["items"] }
        }
    });
    let v = send(agent().post(format!("{GEMINI}/models/{}:generateContent", setup.model())).header("x-goog-api-key", &setup.key), &body)?;
    let answer: String = v["candidates"][0]["content"]["parts"].as_array().map(|ps| ps.iter().filter_map(|p| p["text"].as_str()).collect()).unwrap_or_default();
    if answer.is_empty() {
        let why = v["promptFeedback"]["blockReason"].as_str().or(v["candidates"][0]["finishReason"].as_str()).unwrap_or("빈 답");
        return Err(Fail::Stop(format!("Gemini가 번역을 돌려주지 않았습니다 ({why})")));
    }
    Ok(Answer::Json(answer))
}

fn ask_claude(setup: &Setup, lang: usize, note: &str, context: &str, items: &[String]) -> Result<Answer, Fail> {
    let body = json!({
        "model": setup.model(),
        "max_tokens": 16000,
        "system": instructions(LANGUAGES[lang].1, items.len()),
        "messages": [{ "role": "user", "content": user_json(note, context, items) }],
        "output_config": { "format": { "type": "json_schema", "schema": serde_json::from_str::<Value>(SCHEMA).unwrap() } },
        // If a safety check declines, the API tries a suitable other model in the same call.
        "fallbacks": "default"
    });
    let req = agent()
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", &setup.key)
        .header("anthropic-version", "2026-10-21")
        .header("anthropic-beta", "server-side-fallback-2026-07-01");
    let v = send(req, &body)?;
    match v["stop_reason"].as_str() {
        Some("refusal") => return Err(Fail::Stop("Claude가 이 글의 번역을 거절했습니다".into())),
        Some("max_tokens") => return Err(Fail::Stop("번역이 너무 길어 중간에 끊겼습니다. 조금 나눠서 다시 해 보세요".into())),
        _ => {}
    }
    let answer: String = v["content"].as_array().map(|bs| bs.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect()).unwrap_or_default();
    Ok(Answer::Json(answer))
}

fn ask_openai(setup: &Setup, lang: usize, note: &str, context: &str, items: &[String]) -> Result<Answer, Fail> {
    let custom = setup.service == Service::Custom;
    let base = if custom { setup.url.trim().trim_end_matches('/').to_string() } else { "https://api.openai.com/v1".into() };
    if base.is_empty() {
        return Err(Fail::Stop("서버 주소를 넣으세요 (예: http://localhost:11434/v1)".into()));
    }
    if custom && setup.model().is_empty() {
        return Err(Fail::Stop("모델 이름을 넣으세요 (예: qwen3)".into()));
    }
    let mut body = json!({
        "model": setup.model(),
        "messages": [
            { "role": "system", "content": instructions(LANGUAGES[lang].1, items.len()) },
            { "role": "user", "content": user_json(note, context, items) }
        ]
    });
    if !custom {
        body["response_format"] = json!({ "type": "json_schema", "json_schema": { "name": "translation", "strict": true, "schema": serde_json::from_str::<Value>(SCHEMA).unwrap() } });
    }
    let mut req = agent().post(format!("{base}/chat/completions"));
    if !setup.key.trim().is_empty() {
        req = req.header("Authorization", format!("Bearer {}", setup.key.trim()));
    }
    let v = send(req, &body)?;
    if v["choices"][0]["message"]["refusal"].is_string() {
        return Err(Fail::Stop("번역을 거절당했습니다".into()));
    }
    Ok(Answer::Json(v["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string()))
}

fn ask_deepl(setup: &Setup, lang: usize, context: &str, items: &[String]) -> Result<Answer, Fail> {
    // Free keys end in ":fx" and have their own address.
    let host = if setup.key.trim().ends_with(":fx") { "api-free.deepl.com" } else { "api.deepl.com" };
    let body = json!({ "text": items, "target_lang": LANGUAGES[lang].2, "context": context.chars().take(4000).collect::<String>() });
    let v = send(agent().post(format!("https://{host}/v2/translate")).header("Authorization", format!("DeepL-Auth-Key {}", setup.key.trim())), &body)?;
    let list: Vec<String> = v["translations"].as_array().map(|a| a.iter().map(|t| t["text"].as_str().unwrap_or_default().to_string()).collect()).unwrap_or_default();
    if list.len() != items.len() {
        return Err(Fail::Stop("DeepL의 답을 읽지 못했습니다".into()));
    }
    Ok(Answer::Items(list))
}

/// When the default Gemini name is gone: the newest Flash model the key can use.
fn pick_gemini_model(key: &str) -> Result<String, String> {
    let mut resp = agent().get(format!("{GEMINI}/models?pageSize=200")).header("x-goog-api-key", key).call().map_err(|e| e.to_string())?;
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
        for service in [super::Service::Gemini, super::Service::Claude, super::Service::OpenAI, super::Service::DeepL] {
            let setup = super::Setup { service, key: "not-a-real-key".into(), ..Default::default() };
            let r = super::ask(&setup, 0, "", "", &["hello".to_string()]);
            assert_eq!(r, Err("API 키가 맞지 않습니다. 설정에서 키를 확인하세요".to_string()), "{service:?}");
        }
    }

    #[test]
    fn copied_keys_are_known() {
        use super::{Service, guess_key};
        assert_eq!(guess_key(&format!(" AIza{} \n", "x".repeat(35))).map(|k| k.0), Some(Service::Gemini));
        assert_eq!(guess_key(&format!("sk-ant-api03-{}", "x".repeat(40))).map(|k| k.0), Some(Service::Claude));
        assert_eq!(guess_key(&format!("sk-proj-{}", "x".repeat(40))).map(|k| k.0), Some(Service::OpenAI));
        assert_eq!(guess_key("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0:fx").map(|k| k.0), Some(Service::DeepL));
        assert_eq!(guess_key("안녕하세요"), None);
        assert_eq!(guess_key("sk-short"), None);
    }

    #[test]
    fn answers_are_read_loosely() {
        assert_eq!(super::read_items("```json\n{\"items\": [\"a\", \"b\"]}\n```", 2).unwrap(), vec!["a", "b"]);
        assert_eq!(super::read_items("[\"a\"]", 1).unwrap(), vec!["a"]);
        assert_eq!(super::read_items("[\"a\"]", 2), Err("count".to_string()));
    }

    #[test]
    fn key_round_trip() {
        let sealed = super::seal("AIza-test-key");
        assert!(!sealed.is_empty() && !sealed.contains("AIza"));
        assert_eq!(super::unseal(&sealed), "AIza-test-key");
    }
}
