use super::*;
use serde_json::json;
use std::io::{Read, Write};

#[test]
fn parses_fenced_and_embedded_json_and_filters_candidates() {
    let text = format!(
        "说明\n```json\n{}\n```\n结束",
        json!({"slugs": [
            " Alarm Hysteresis ", "alarm-hysteresis", "温度报警", "sensor_Alarm", "a".repeat(41),
            "adjust-alarm-limit", "one", "one-two-three-four-five", "中文-alarm", 42
        ]})
    );
    assert_eq!(
        parse_slugs(&text).unwrap(),
        ["alarm-hysteresis", "sensor-alarm", "adjust-alarm-limit"]
    );
    assert_eq!(parse_slugs(r#"{"slugs":["same-slug","same-slug","中文"]}"#).unwrap(), vec!["same-slug"]);
    assert!(parse_slugs(r#"{"slugs":["中文","x"]}"#).is_err());
    assert!(parse_slugs("无 JSON").is_err());
    assert!(parse_slugs(r#"{"slugs":["alarm-limit","sensor-limit","change-limit"]}"#).is_ok());
}

#[test]
fn filters_invalid_word_counts_and_preserves_length_boundary() {
    let boundary = format!("{}-alarm", "a".repeat(34));
    let content = json!({"slugs":["one", "one-two-three-four-five", "mixed-中文", "bad.slug", "---", boundary,
        "ALARM -- LIMIT", "sensor limit"]}).to_string();
    assert_eq!(
        parse_slugs(&content).unwrap(),
        [boundary, "alarm-limit".into(), "sensor-limit".into()]
    );
}

#[test]
fn parses_non_standard_array_markdown_numbered_and_single_slug_formats() {
    assert_eq!(
        parse_slugs(r#"["Alarm_Hysteresis", "sensor limit"]"#).unwrap(),
        ["alarm-hysteresis", "sensor-limit"]
    );
    assert_eq!(
        parse_slugs("1. Alarm_Hysteresis\n2. `sensor-limit`\n- adjust alarm limit").unwrap(),
        ["alarm-hysteresis", "sensor-limit", "adjust-alarm-limit"]
    );
    assert_eq!(
        parse_slugs("```text\nsingle-branch-slug\n```").unwrap(),
        ["single-branch-slug"]
    );
    assert_eq!(parse_slugs("  Fix_Leak  ").unwrap(), ["fix-leak"]);
}

// 独立测试进程内唯一修改配置环境变量的测试，避免并行污染。
#[test]
fn config_key_lifecycle_and_http_round_trip() {
    let path = std::env::temp_dir().join(format!(
        "vibec-ai-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let previous = std::env::var_os("VIBEC_AI_CONFIG");
    unsafe {
        std::env::set_var("VIBEC_AI_CONFIG", &path);
    }
    struct Cleanup(std::path::PathBuf, Option<std::ffi::OsString>);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            unsafe {
                match &self.1 {
                    Some(v) => std::env::set_var("VIBEC_AI_CONFIG", v),
                    None => std::env::remove_var("VIBEC_AI_CONFIG"),
                }
            }
        }
    }
    let _cleanup = Cleanup(path.clone(), previous);
    assert_eq!(load_public().unwrap().base_url, "https://api.openai.com/v1");
    assert!(!load_public().unwrap().has_key);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1///", listener.local_addr().unwrap());
    let update = |key| SaveConfig {
        base_url: base.clone(),
        model: "test-model".into(),
        key,
    };
    assert!(
        save(update(Some("private-test-key".into())))
            .unwrap()
            .has_key
    );
    assert!(save(update(None)).unwrap().has_key);
    assert!(
        save(
            serde_json::from_value(json!({"baseUrl": base, "model":"test-model", "key":null}))
                .unwrap()
        )
        .unwrap()
        .has_key
    );
    let public = serde_json::to_string(&load_public().unwrap()).unwrap();
    assert!(!public.contains("private-test-key"));
    assert!(!public.contains("\"key\""));
    let server = std::thread::spawn(move || {
        for n in 0..5 {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut bytes = vec![];
            let mut buf = [0u8; 4096];
            loop {
                let size = socket.read(&mut buf).unwrap();
                assert!(size > 0);
                bytes.extend_from_slice(&buf[..size]);
                if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                    let len: usize = headers
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("content-length:")
                                .map(|s| s.trim().parse().unwrap())
                        })
                        .unwrap();
                    if bytes.len() >= end + 4 + len {
                        assert!(headers.starts_with("post /v1/chat/completions "));
                        assert!(headers.contains("authorization: bearer private-test-key"));
                        let request: serde_json::Value =
                            serde_json::from_slice(&bytes[end + 4..]).unwrap();
                        assert_eq!(request["model"], "test-model");
                        if n == 0 {
                            assert!(
                                request["messages"][1]["content"]
                                    .as_str()
                                    .unwrap()
                                    .contains("报警")
                            );
                        }
                        break;
                    }
                }
            }
            if n == 4 {
                // 慢响应测试：超过 6s 起名短超时时应提前报错退出且不泄露密钥
                std::thread::sleep(std::time::Duration::from_secs(8));
                continue;
            }
            let (status, body) = if n == 2 {
                (
                    "401 Unauthorized",
                    json!({"error":{"message":"bad private-test-key"}}).to_string(),
                )
            } else {
                let content = match n {
                    0 => r#"{"slugs":["alarm-hysteresis","adjust-alarm-limit","temperature-alarm"]}"#,
                    3 => "1. Temp_Alarm\n2. sensor-limit",
                    _ => "OK",
                };
                ("200 OK", json!({"choices":[{"message":{"content": content}}]}).to_string())
            };
            let _ = write!(socket, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    assert_eq!(
        suggest_slugs("报警回差改成 5℃", "说明").unwrap()[0],
        "alarm-hysteresis"
    );
    test().unwrap();
    let error = test().unwrap_err().to_string();
    assert!(error.contains("401"));
    assert!(!error.contains("private-test-key"));
    // 非标准编号格式通过模拟 HTTP 服务返回
    assert_eq!(
        suggest_slugs("温度报警", "").unwrap(),
        ["temp-alarm", "sensor-limit"]
    );
    // 慢服务验证 6 秒有界短超时，不等待 60 秒
    let start = std::time::Instant::now();
    let slow_err = suggest_slugs("慢服务测试", "").unwrap_err().to_string();
    let elapsed = start.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(8), "elapsed={elapsed:?}");
    assert!(!slow_err.contains("private-test-key"));
    server.join().unwrap();
    assert!(!save(update(Some(String::new()))).unwrap().has_key);
    assert!(suggest_slugs("", "").is_err());
    let before = std::fs::read(&path).unwrap();
    assert!(
        save(SaveConfig {
            base_url: "file:///secret".into(),
            model: "x".into(),
            key: None
        })
        .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
