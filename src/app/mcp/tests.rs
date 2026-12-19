use super::*;

fn call(s: &mut tools::Server, method: &str, params: Value) -> Value {
    handle(s, &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})).unwrap()
}

fn tool(s: &mut tools::Server, name: &str, args: Value) -> (String, bool, bool) {
    let r = call(s, "tools/call", json!({"name": name, "arguments": args}));
    let r = &r["result"];
    let c = r["content"].as_array().unwrap();
    let t = c.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n");
    let image = c.iter().any(|c| c["type"] == "image" && c["data"].as_str().is_some_and(|d| d.starts_with("iVBOR")));
    (t, r["isError"].as_bool().unwrap_or(false), image)
}

#[test]
fn says_hello_and_lists_its_tools() {
    let mut s = tools::Server::new();
    let r = call(&mut s, "initialize", json!({"protocolVersion": "2024-11-05"}));
    assert_eq!(r["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(r["result"]["serverInfo"]["name"], "ttukttak-doc");
    assert!(handle(&mut s, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
    let names: Vec<String> = call(&mut s, "tools/list", json!({}))["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    for n in ["write_markdown", "replace_text", "render_page", "save_document", "set_font"] {
        assert!(names.iter().any(|x| x == n), "{n}");
    }
    assert_eq!(call(&mut s, "nope", json!({}))["error"]["code"], -32601);
}

#[test]
fn writes_fills_looks_and_saves() {
    let mut s = tools::Server::new();
    let (t, err, _) = tool(&mut s, "write_markdown", json!({"markdown": "# 신청서\n\n이름: {이름}\n\n| 항목 | 값 |\n|---|---|\n| 날짜 | {날짜} |", "font": "바탕", "size": 11}));
    assert!(!err, "{t}");
    let (t, err, _) = tool(&mut s, "write_markdown", json!({"markdown": "덧붙인 문단", "mode": "append"}));
    assert!(!err, "{t}");
    let (t, err, _) = tool(&mut s, "replace_text", json!({"pairs": [{"find": "{이름}", "replace": "홍길동"}, {"find": "{날짜}", "replace": "5월 2일"}]}));
    assert!(!err && t.contains("1곳"), "{t}");
    let (t, _, _) = tool(&mut s, "read_text", json!({}));
    assert!(t.contains("이름: 홍길동") && t.contains("5월 2일") && t.contains("덧붙인 문단"), "{t}");
    let (t, err, _) = tool(&mut s, "replace_text", json!({"pairs": [{"find": "없는말", "replace": "x"}]}));
    assert!(err && t.contains("0곳"), "{t}");

    let (t, _, _) = tool(&mut s, "document_info", json!({}));
    let v: Value = serde_json::from_str(&t).unwrap();
    assert_eq!(v["paragraph_list"][0]["font"], "바탕");
    assert_eq!(v["paragraph_list"][0]["size"], 22.0);
    assert_eq!(v["tables"][0]["rows"], 2);

    let (t, err, image) = tool(&mut s, "render_page", json!({"page": 1, "dpi": 60}));
    assert!(!err && image, "{t}");
    let (_, err, _) = tool(&mut s, "render_page", json!({"page": 9}));
    assert!(err);

    tool(&mut s, "set_font", json!({"font": "맑은 고딕"}));
    let dir = std::env::temp_dir().join(format!("ttdoc-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for ext in ["hwpx", "docx", "pdf"] {
        let f = dir.join(format!("신청서.{ext}"));
        let (t, err, _) = tool(&mut s, "save_document", json!({"path": f.to_str().unwrap()}));
        assert!(!err && f.is_file(), "{t}");
    }
    let mut s2 = tools::Server::new();
    let (t, err, _) = tool(&mut s2, "open_document", json!({"path": dir.join("신청서.hwpx").to_str().unwrap()}));
    assert!(!err, "{t}");
    let (t, _, _) = tool(&mut s2, "read_text", json!({}));
    assert!(t.contains("홍길동"), "{t}");
    let (_, err, _) = tool(&mut s2, "save_document", json!({"path": dir.join("x.png").to_str().unwrap()}));
    assert!(err);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn base64_matches_the_standard() {
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64(b"fo"), "Zm8=");
}
