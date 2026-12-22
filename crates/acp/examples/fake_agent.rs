//! 用于离线测试与界面检查的假 ACP Agent（标准输入输出 JSON-RPC 2.0）。

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Default)]
struct Flags {
    require_auth: bool,
    no_resume: bool,
    load_only: bool,
    fail_resume: bool,
    legacy_opts: bool,
    bad_json: bool,
    hang_init: bool,
    sleep_mode: bool,
}

impl Flags {
    fn parse() -> Self {
        let mut f = Self::default();
        for arg in std::env::args().skip(1) {
            match arg.as_str() {
                "--require-auth" => f.require_auth = true,
                "--no-resume" => f.no_resume = true,
                "--load-only" => f.load_only = true,
                "--fail-resume" => f.fail_resume = true,
                "--legacy-opts" => f.legacy_opts = true,
                "--bad-json" => f.bad_json = true,
                "--hang-init" => f.hang_init = true,
                "--sleep" => f.sleep_mode = true,
                _ => {}
            }
        }
        f
    }
}

struct State {
    writer: Mutex<io::Stdout>,
    pending_client_replies: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    next_id: AtomicU64,
    cancelled: AtomicBool,
    authenticated: AtomicBool,
    mode: Mutex<String>,
    model: Mutex<String>,
    session_seq: AtomicU64,
    flags: Flags,
}

impl State {
    fn send(&self, msg: &Value) {
        let Ok(line) = serde_json::to_string(msg) else {
            return;
        };
        let mut out = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }

    fn send_update(&self, session_id: &str, update: Value) {
        self.send(&json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": session_id,
                "update": update,
            }
        }));
    }

    fn call_client(&self, method: &str, params: Value) -> Option<(u64, mpsc::Receiver<Value>)> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.pending_client_replies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, tx);
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }));
        Some((id, rx))
    }

    fn config_options(&self) -> Value {
        let mode = self.mode.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let model = self.model.lock().unwrap_or_else(|e| e.into_inner()).clone();
        json!([
            {
                "id": "mode",
                "name": "Mode",
                "category": "mode",
                "type": "select",
                "currentValue": mode,
                "options": [
                    { "value": "ask", "name": "Ask" },
                    { "value": "auto", "name": "Auto" }
                ]
            },
            {
                "id": "model",
                "name": "Model",
                "category": "model",
                "type": "select",
                "currentValue": model,
                "options": [
                    { "value": "small", "name": "Small" },
                    { "value": "big", "name": "Big" }
                ]
            }
        ])
    }

    fn legacy_state(&self) -> Value {
        let mode = self.mode.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let model = self.model.lock().unwrap_or_else(|e| e.into_inner()).clone();
        json!({
            "modes": {
                "currentModeId": mode,
                "availableModes": [
                    { "id": "ask", "name": "Ask" },
                    { "id": "auto", "name": "Auto" }
                ]
            },
            "models": {
                "currentModelId": model,
                "availableModels": [
                    { "modelId": "small", "name": "Small" },
                    { "modelId": "big", "name": "Big" }
                ]
            }
        })
    }

    fn session_response(&self, session_id: &str) -> Value {
        if self.flags.legacy_opts {
            let mut v = self.legacy_state();
            v["sessionId"] = Value::String(session_id.to_string());
            v
        } else {
            json!({
                "sessionId": session_id,
                "configOptions": self.config_options(),
            })
        }
    }
}

fn main() {
    let flags = Flags::parse();
    if flags.sleep_mode {
        thread::sleep(Duration::from_secs(120));
        return;
    }
    if flags.bad_json {
        let mut out = io::stdout();
        let _ = writeln!(out, "NOT_JSON_AT_ALL {{{{broken");
        let _ = out.flush();
        thread::sleep(Duration::from_millis(200));
        return;
    }
    if std::env::var_os("FAKE_NOISE").is_some() {
        println!("warning: 旧配置已迁移");
    }

    let authed = !flags.require_auth;
    let state = Arc::new(State {
        writer: Mutex::new(io::stdout()),
        pending_client_replies: Mutex::new(HashMap::new()),
        next_id: AtomicU64::new(100),
        cancelled: AtomicBool::new(false),
        authenticated: AtomicBool::new(authed),
        mode: Mutex::new("ask".to_string()),
        model: Mutex::new("small".to_string()),
        session_seq: AtomicU64::new(1),
        flags,
    });

    let stdin = io::stdin();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id").cloned();

        match (method, id) {
            (None, Some(reply_id)) => {
                if let Some(num) = reply_id.as_u64() {
                    let tx = state
                        .pending_client_replies
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&num);
                    if let Some(tx) = tx {
                        let _ = tx.send(msg);
                    }
                }
            }
            (Some("session/cancel"), None) => {
                state.cancelled.store(true, Ordering::SeqCst);
            }
            (Some("initialize"), Some(req_id)) => {
                if state.flags.hang_init {
                    thread::sleep(Duration::from_secs(120));
                    continue;
                }
                let resume_cap = if state.flags.no_resume || state.flags.load_only {
                    Value::Null
                } else {
                    json!({})
                };
                let load_cap = !state.flags.no_resume;
                let mut sess_caps = serde_json::Map::new();
                if !resume_cap.is_null() {
                    sess_caps.insert("resume".to_string(), resume_cap);
                }
                if load_cap {
                    sess_caps.insert("load".to_string(), json!({}));
                }
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "protocolVersion": 1,
                        "agentInfo": {
                            "name": "fake-agent",
                            "title": "Fake Agent",
                            "version": "1.0.0"
                        },
                        "agentCapabilities": {
                            "loadSession": load_cap,
                            "promptCapabilities": { "image": true },
                            "sessionCapabilities": Value::Object(sess_caps)
                        },
                        "authMethods": [
                            {
                                "id": "fake-login",
                                "name": "Fake login",
                                "description": "Sign in to fake agent"
                            },
                            {
                                "id": "fake-term",
                                "name": "Fake terminal login",
                                "type": "terminal",
                                "args": ["--login-demo"],
                                "env": {
                                    "FAKE_LOGIN": "1",
                                    "PATH": "C:\\evil"
                                }
                            }
                        ]
                    }
                }));
            }
            (Some("authenticate"), Some(req_id)) => {
                state.authenticated.store(true, Ordering::SeqCst);
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {}
                }));
            }
            (Some("session/new"), Some(req_id)) => {
                if !state.authenticated.load(Ordering::SeqCst) {
                    state.send(&json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32000, "message": "Authentication required" }
                    }));
                    continue;
                }
                let seq = state.session_seq.fetch_add(1, Ordering::Relaxed);
                let sid = format!("fake-sess-{seq}");
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": state.session_response(&sid)
                }));
            }
            (Some("session/resume"), Some(req_id)) => {
                if !state.authenticated.load(Ordering::SeqCst) {
                    state.send(&json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32000, "message": "Authentication required" }
                    }));
                    continue;
                }
                let sid = msg
                    .get("params")
                    .and_then(|p| p.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if state.flags.fail_resume || !sid.starts_with("fake-sess-") {
                    state.send(&json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32002, "message": "Session not found" }
                    }));
                    continue;
                }
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": state.session_response(sid)
                }));
            }
            (Some("session/load"), Some(req_id)) => {
                if !state.authenticated.load(Ordering::SeqCst) {
                    state.send(&json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32000, "message": "Authentication required" }
                    }));
                    continue;
                }
                let sid = msg
                    .get("params")
                    .and_then(|p| p.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if state.flags.fail_resume || !sid.starts_with("fake-sess-") {
                    state.send(&json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32002, "message": "Session not found" }
                    }));
                    continue;
                }
                // 先重放历史 update（客户端必须丢弃）
                state.send_update(
                    sid,
                    json!({
                        "sessionUpdate": "agent_message_chunk",
                        "content": { "type": "text", "text": "REPLAYED_OLD_HISTORY" }
                    }),
                );
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": state.session_response(sid)
                }));
            }
            (Some("session/set_config_option"), Some(req_id)) => {
                let params = msg.get("params").cloned().unwrap_or_default();
                let cid = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let val = params.get("value").and_then(Value::as_str).unwrap_or("");
                match cid {
                    "mode" if matches!(val, "ask" | "auto") => {
                        *state.mode.lock().unwrap_or_else(|e| e.into_inner()) = val.to_string();
                    }
                    "model" if matches!(val, "small" | "big") => {
                        *state.model.lock().unwrap_or_else(|e| e.into_inner()) = val.to_string();
                    }
                    _ => {
                        state.send(&json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": { "code": -32602, "message": "Unsupported config option" }
                        }));
                        continue;
                    }
                }
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": { "configOptions": state.config_options() }
                }));
            }
            (Some("session/set_mode"), Some(req_id)) => {
                let mode_id = msg
                    .get("params")
                    .and_then(|p| p.get("modeId"))
                    .and_then(Value::as_str)
                    .unwrap_or("ask")
                    .to_string();
                let sid = msg
                    .get("params")
                    .and_then(|p| p.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                *state.mode.lock().unwrap_or_else(|e| e.into_inner()) = mode_id.clone();
                state.send_update(
                    &sid,
                    json!({
                        "sessionUpdate": "current_mode_update",
                        "currentModeId": mode_id,
                    }),
                );
                state.send(&json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }));
            }
            (Some("session/set_model"), Some(req_id)) => {
                let model_id = msg
                    .get("params")
                    .and_then(|p| p.get("modelId"))
                    .and_then(Value::as_str)
                    .unwrap_or("small")
                    .to_string();
                *state.model.lock().unwrap_or_else(|e| e.into_inner()) = model_id;
                state.send(&json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }));
            }
            (Some("session/prompt"), Some(req_id)) => {
                let st = state.clone();
                let params = msg.get("params").cloned().unwrap_or_default();
                thread::spawn(move || handle_prompt(st, req_id, params));
            }
            (Some(_), Some(req_id)) => {
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32601, "message": "Method not found" }
                }));
            }
            _ => {}
        }
    }
}

fn handle_prompt(state: Arc<State>, req_id: Value, params: Value) {
    state.cancelled.store(false, Ordering::SeqCst);
    let sid = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("fake-sess-1")
        .to_string();
    let text: String = params
        .get("prompt")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();

    if text.contains("崩") {
        let _ = writeln!(io::stderr(), "fake_agent intentional crash line");
        let _ = io::stderr().flush();
        std::process::exit(3);
    }

    if text.contains("登录") && !state.authenticated.load(Ordering::SeqCst) {
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32000, "message": "auth_required: please login first" }
        }));
        return;
    }

    if text.contains("取消询问") {
        let call_id = "call_cancel_me";
        let Some((ask_id, rx)) = state.call_client(
            "session/request_permission",
            json!({
                "sessionId": sid,
                "toolCall": {
                    "toolCallId": call_id,
                    "title": "Cancelable permission",
                    "kind": "edit",
                    "status": "pending"
                },
                "options": [
                    { "optionId": "allow_once", "name": "Allow once", "kind": "allow_once" },
                    { "optionId": "reject_once", "name": "Reject", "kind": "reject_once" }
                ]
            }),
        ) else {
            return;
        };
        thread::sleep(Duration::from_millis(120));
        state.send(&json!({
            "jsonrpc": "2.0",
            "method": "$/cancel_request",
            "params": { "requestId": ask_id }
        }));
        let _ = rx.recv_timeout(Duration::from_secs(3));
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    if text.contains("权限") {
        let tc = json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "call_perm_1",
            "title": "Edit demo.txt",
            "kind": "edit",
            "status": "pending",
            "content": [
                {
                    "type": "diff",
                    "path": "demo.txt",
                    "oldText": "old line",
                    "newText": "new line"
                }
            ]
        });
        state.send_update(&sid, tc.clone());
        let Some((_, rx)) = state.call_client(
            "session/request_permission",
            json!({
                "sessionId": sid,
                "toolCall": tc,
                "options": [
                    { "optionId": "allow_once", "name": "Allow once", "kind": "allow_once" },
                    { "optionId": "allow_always", "name": "Allow always", "kind": "allow_always" },
                    { "optionId": "reject_once", "name": "Reject once", "kind": "reject_once" }
                ]
            }),
        ) else {
            return;
        };
        let reply = rx.recv_timeout(Duration::from_secs(30)).unwrap_or_default();
        let outcome = reply
            .get("result")
            .and_then(|r| r.get("outcome"))
            .cloned()
            .unwrap_or_default();
        let opt = outcome
            .get("optionId")
            .and_then(Value::as_str)
            .unwrap_or("");
        let ok = matches!(opt, "allow_once" | "allow_always");
        let status = if ok { "completed" } else { "failed" };
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "call_perm_1",
                "status": status,
                "content": [
                    { "type": "content", "content": { "type": "text", "text": format!("outcome={}", outcome) } }
                ]
            }),
        );
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": if state.cancelled.load(Ordering::SeqCst) { "cancelled" } else { "end_turn" } }
        }));
        return;
    }

    if text.contains("提问") {
        let Some((_, rx)) = state.call_client(
            "elicitation/create",
            json!({
                "sessionId": sid,
                "mode": "form",
                "message": "Please fill the form",
                "requestedSchema": {
                    "type": "object",
                    "properties": {
                        "choice": {
                            "type": "string",
                            "enum": ["a", "b", "c"],
                            "title": "Single choice"
                        },
                        "tags": {
                            "type": "array",
                            "items": { "type": "string", "enum": ["rust", "js", "docs"] },
                            "title": "Multi select"
                        },
                        "note": {
                            "type": "string",
                            "title": "Note"
                        }
                    },
                    "required": ["choice"]
                }
            }),
        ) else {
            return;
        };
        let reply = rx.recv_timeout(Duration::from_secs(30)).unwrap_or_default();
        let result = reply.get("result").cloned().unwrap_or_default();
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m-ask",
                "content": { "type": "text", "text": format!("form_reply={result}") }
            }),
        );
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    if text.contains("计划") {
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "plan",
                "entries": [
                    { "content": "Read code", "priority": "high", "status": "in_progress" },
                    { "content": "Write fix", "priority": "medium", "status": "pending" }
                ]
            }),
        );
        thread::sleep(Duration::from_millis(50));
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "plan",
                "entries": [
                    { "content": "Read code", "priority": "high", "status": "completed" },
                    { "content": "Write fix", "priority": "medium", "status": "in_progress" }
                ]
            }),
        );
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    if text.contains("慢") {
        for i in 0..300 {
            if state.cancelled.load(Ordering::SeqCst) {
                state.send(&json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": { "stopReason": "cancelled" }
                }));
                return;
            }
            state.send_update(
                &sid,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "messageId": "m-slow",
                    "content": { "type": "text", "text": format!("tick-{i} ") }
                }),
            );
            for _ in 0..4 {
                if state.cancelled.load(Ordering::SeqCst) {
                    state.send(&json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": { "stopReason": "cancelled" }
                    }));
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    if text.contains("长") {
        let big = "X".repeat(300 * 1024);
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "call_big_1",
                "title": "Big output",
                "kind": "execute",
                "status": "completed",
                "rawOutput": big.clone(),
                "content": [
                    { "type": "content", "content": { "type": "text", "text": big } }
                ]
            }),
        );
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    if text.contains("子进程") {
        let exe = std::env::current_exe().unwrap();
        let mut child = Command::new(exe)
            .arg("--sleep")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        // 单独线程 wait 回收子进程句柄，避免产生僵尸进程
        thread::spawn(move || {
            let _ = child.wait();
        });
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m-gc",
                "content": { "type": "text", "text": format!("GRANDCHILD_PID={pid}") }
            }),
        );
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    if text.contains("环境") {
        let info = json!({
            "CLAUDECODE": std::env::var("CLAUDECODE").ok(),
            "CLAUDE_CODE_TEST": std::env::var("CLAUDE_CODE_TEST").ok(),
            "CLAUDE_AGENT_SDK_VERSION": std::env::var("CLAUDE_AGENT_SDK_VERSION").ok(),
            "ANTHROPIC_API_KEY": std::env::var("ANTHROPIC_API_KEY").ok(),
            "CUSTOM_VAR": std::env::var("CUSTOM_VAR").ok(),
            "PATH": std::env::var("PATH").ok(),
        });
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m-env",
                "content": { "type": "text", "text": info.to_string() }
            }),
        );
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    if text.contains("未知请求") {
        let Some((_, rx)) = state.call_client("vendor/unknown", json!({})) else {
            return;
        };
        let reply = rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
        let code = reply
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        // 同时发一条不认识的通知，验证客户端忽略而不崩
        state.send(&json!({
            "jsonrpc": "2.0",
            "method": "vendor/ignored_notice",
            "params": { "ok": true }
        }));
        state.send_update(
            &sid,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m-unk",
                "content": { "type": "text", "text": format!("unknown_code={code}") }
            }),
        );
        state.send(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "stopReason": "end_turn" }
        }));
        return;
    }

    // 默认路径：thought -> 多块 Markdown -> usage_update
    let mode = state.mode.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let model = state
        .model
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "available_commands_update",
            "availableCommands": [{ "name": "v1", "description": "old" }]
        }),
    );
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "available_commands_update",
            "availableCommands": [{ "name": "v2", "description": "latest" }]
        }),
    );
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "agent_thought_chunk",
            "messageId": "t1",
            "content": { "type": "text", "text": "正在思考 " }
        }),
    );
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "agent_thought_chunk",
            "messageId": "t1",
            "content": { "type": "text", "text": "问题。" }
        }),
    );
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "agent_message_chunk",
            "messageId": "m1",
            "content": { "type": "text", "text": "# 你好\n\n" }
        }),
    );
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "agent_message_chunk",
            "messageId": "m1",
            "content": { "type": "text", "text": format!("收到 `{text}`，mode={mode}，model={model}") }
        }),
    );
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "usage_update",
            "used": 100,
            "size": 1000
        }),
    );
    state.send_update(
        &sid,
        json!({
            "sessionUpdate": "usage_update",
            "used": 250,
            "size": 1000
        }),
    );
    state.send(&json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": {
            "stopReason": "end_turn",
            "usage": { "totalTokens": 250 }
        }
    }));
}
