//! vibec-acp 离线集成测试：全部使用临时目录，绝不联网、不碰真实 data_dir。

use base64::Engine;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use vibec_acp::install::{
    cleanup_old_versions, extract_tar_gz_safe_with_limits, extract_zip_safe_with_limits,
    uninstall_agent, verify_sha256, InstallGuard,
};
use vibec_acp::registry::{
    parse_and_filter_registry, RawAgent, RawBinaryTarget, RawDistribution, RawRegistry,
    INSTALL_META_FILE,
};
use vibec_acp::store::{self, MAX_TOOL_OUTPUT_BYTES};
use vibec_acp::svg::sanitize_svg;
use vibec_acp::types::{
    AgentCan, Chat, ChatEventEnvelope, ChatMarkChange, CustomAgentInput, ImportSessionItem,
};
use vibec_acp::util::{parse_iso8601_ms, sha256_hex};
use vibec_acp::AcpManager;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "vibec-acp-test-{prefix}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 定位 `target/<profile>/examples/fake_agent.exe`（由 Cargo 自动编译或通过 env 触发）。
fn locate_fake_agent() -> PathBuf {
    let test_exe = std::env::current_exe().unwrap();
    let deps_dir = test_exe.parent().unwrap();
    let profile_dir = deps_dir.parent().unwrap();
    let candidate = profile_dir.join("examples").join(if cfg!(windows) {
        "fake_agent.exe"
    } else {
        "fake_agent"
    });
    if candidate.is_file() {
        return candidate;
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let status = Command::new("cargo")
        .args(["build", "--example", "fake_agent"])
        .current_dir(manifest_dir)
        .status()
        .unwrap();
    assert!(status.success(), "building fake_agent example failed");
    assert!(
        candidate.is_file(),
        "fake_agent binary missing at {candidate:?}"
    );
    candidate
}

fn make_mgr(
    data: &Path,
    init_timeout: Duration,
) -> (AcpManager, Arc<Mutex<Vec<ChatEventEnvelope>>>) {
    let mgr = AcpManager::with_options(Some(data.to_path_buf()), false, init_timeout);
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    mgr.listen(Arc::new(move |ev| {
        sink.lock().unwrap().push(ev);
    }));
    (mgr, events)
}

fn wait_for<F>(timeout: Duration, desc: &str, mut pred: F)
where
    F: FnMut() -> bool,
{
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for: {desc}");
}

fn register_fake(mgr: &AcpManager, name: &str, args: &[&str], env: Vec<(&str, &str)>) -> String {
    let exe = locate_fake_agent();
    let a = mgr
        .custom(CustomAgentInput {
            id: None,
            name: name.to_string(),
            command: exe.to_string_lossy().into_owned(),
            args: args.iter().map(|s| (*s).to_string()).collect(),
            env: env
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        })
        .unwrap();
    a.id
}

fn events_of(events: &Arc<Mutex<Vec<ChatEventEnvelope>>>, chat_id: &str) -> Vec<Value> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter(|x| x.chat == chat_id)
        .map(|x| x.e.clone())
        .collect()
}

#[test]
fn fake_default_reply_merge_log_bad_line_and_dedup() {
    let data = TempDir::new("default-data");
    let proj = TempDir::new("default-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Default", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();

    // 确认 ensure_gitignore 已写入 .vibec/.gitignore
    let gi = fs::read_to_string(proj.path().join(".vibec/.gitignore")).unwrap();
    assert!(gi.contains("issues/"));

    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "你好世界"})],
    )
    .unwrap();

    wait_for(Duration::from_secs(10), "turn end", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });

    // 推送给界面的消息片段不合并（thought 2 条 + message 2 条）
    let pushed = events_of(&events, &chat.id);
    let pushed_msgs = pushed
        .iter()
        .filter(|e| e["k"] == "up" && e["u"]["sessionUpdate"] == "agent_message_chunk")
        .count();
    let pushed_thoughts = pushed
        .iter()
        .filter(|e| e["k"] == "up" && e["u"]["sessionUpdate"] == "agent_thought_chunk")
        .count();
    assert_eq!(pushed_msgs, 2);
    assert_eq!(pushed_thoughts, 2);

    // 往 log.jsonl 追加一条坏行，验证 chat_open 跳过坏行
    let log_path = store::chat_log_path(proj.path(), &chat.id);
    {
        let mut f = fs::OpenOptions::new().append(true).open(&log_path).unwrap();
        writeln!(f, "{{this is corrupted json").unwrap();
    }

    let opened = mgr.open_chat(proj.path(), &chat.id).unwrap();
    assert_eq!(opened.live.as_deref(), Some("ready"));
    let log_msgs: Vec<_> = opened
        .events
        .iter()
        .filter(|e| e["k"] == "up" && e["u"]["sessionUpdate"] == "agent_message_chunk")
        .collect();
    assert_eq!(
        log_msgs.len(),
        1,
        "adjacent message chunks must be merged on disk"
    );
    let merged_text = log_msgs[0]["u"]["content"]["text"].as_str().unwrap();
    assert!(merged_text.contains("# 你好"));
    assert!(merged_text.contains("你好世界"));

    // usage_update 与 available_commands_update 各只留最后一条
    let usages: Vec<_> = opened
        .events
        .iter()
        .filter(|e| e["k"] == "up" && e["u"]["sessionUpdate"] == "usage_update")
        .collect();
    assert_eq!(usages.len(), 1);
    assert_eq!(usages[0]["u"]["used"], 250);

    let cmds: Vec<_> = opened
        .events
        .iter()
        .filter(|e| e["k"] == "up" && e["u"]["sessionUpdate"] == "available_commands_update")
        .collect();
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0]["u"]["availableCommands"][0]["name"], "v2");

    // 未知请求回 -32601、未知通知被忽略
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "未知请求"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "unknown request reply", || {
        events_of(&events, &chat.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["sessionUpdate"] == "agent_message_chunk"
                && e["u"]["content"]["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("unknown_code=-32601"))
        })
    });

    mgr.stop(&chat.id);
}

#[test]
fn user_image_is_saved_to_pics_and_replaced_with_path() {
    let data = TempDir::new("img-data");
    let proj = TempDir::new("img-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Img", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();

    let png_bytes = b"\x89PNG\r\n\x1a\nfake";
    let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
    mgr.send(
        proj.path(),
        &chat.id,
        vec![
            json!({"type": "text", "text": "看图"}),
            json!({"type": "image", "mimeType": "image/png", "data": b64}),
        ],
    )
    .unwrap();

    wait_for(Duration::from_secs(10), "turn end", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });

    let evs = events_of(&events, &chat.id);
    let user_ev = evs.iter().find(|e| e["k"] == "user").unwrap();
    let img_block = &user_ev["blocks"][1];
    assert!(img_block.get("data").is_none());
    let rel_path = img_block["path"].as_str().unwrap();
    assert!(rel_path.contains("/pics/1.png"));
    assert_eq!(fs::read(proj.path().join(rel_path)).unwrap(), png_bytes);
    mgr.stop(&chat.id);
}

#[test]
fn permission_allow_reject_and_cancel_flows() {
    let data = TempDir::new("perm-data");
    let proj = TempDir::new("perm-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Perm", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();

    // 1. allow_once -> completed
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "权限1"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "perm ask 1", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "ask" && e["method"] == "session/request_permission")
    });
    let req1 = events_of(&events, &chat.id)
        .iter()
        .find(|e| e["k"] == "ask")
        .unwrap()["req"]
        .as_str()
        .unwrap()
        .to_string();
    mgr.answer(
        &chat.id,
        &req1,
        json!({"outcome": {"outcome": "selected", "optionId": "allow_once"}}),
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "perm completed", || {
        events_of(&events, &chat.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["sessionUpdate"] == "tool_call_update"
                && e["u"]["status"] == "completed"
        })
    });

    // 2. reject_once -> failed
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "权限2"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "perm ask 2", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "ask")
            .count()
            >= 2
    });
    let req2 = events_of(&events, &chat.id)
        .iter()
        .filter(|e| e["k"] == "ask")
        .nth(1)
        .unwrap()["req"]
        .as_str()
        .unwrap()
        .to_string();
    mgr.answer(
        &chat.id,
        &req2,
        json!({"outcome": {"outcome": "selected", "optionId": "reject_once"}}),
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "perm failed", || {
        events_of(&events, &chat.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["sessionUpdate"] == "tool_call_update"
                && e["u"]["status"] == "failed"
        })
    });

    // 3. cancel_request from agent -> answered pushed
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "取消询问"})],
    )
    .unwrap();
    wait_for(
        Duration::from_secs(10),
        "server cancel_request answered",
        || {
            events_of(&events, &chat.id)
                .iter()
                .filter(|e| e["k"] == "answered")
                .count()
                >= 3
        },
    );
    let ans3 = events_of(&events, &chat.id)
        .into_iter()
        .filter(|e| e["k"] == "answered")
        .nth(2)
        .unwrap();
    assert_eq!(ans3["result"]["outcome"]["outcome"], "cancelled");

    mgr.stop(&chat.id);
}

#[test]
fn elicitation_plan_slow_cancel_and_long_truncation() {
    let data = TempDir::new("flows-data");
    let proj = TempDir::new("flows-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Flows", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();

    // 提问 (elicitation/create)
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "提问"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "elicitation ask", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "ask" && e["method"] == "elicitation/create")
    });
    let ask_req = events_of(&events, &chat.id)
        .iter()
        .find(|e| e["k"] == "ask" && e["method"] == "elicitation/create")
        .unwrap()["req"]
        .as_str()
        .unwrap()
        .to_string();
    mgr.answer(
        &chat.id,
        &ask_req,
        json!({"action": "accept", "content": {"choice": "b", "tags": ["rust"], "note": "ok"}}),
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "elicitation turn end", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });

    // 计划（两次）
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "计划"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "two plan updates", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "up" && e["u"]["sessionUpdate"] == "plan")
            .count()
            >= 2
    });
    wait_for(Duration::from_secs(10), "plan turn end", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 2
    });

    // 慢 + chat_cancel
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "慢"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "slow tick", || {
        events_of(&events, &chat.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["content"]["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("tick-0"))
        })
    });
    mgr.cancel(&chat.id).unwrap();
    wait_for(Duration::from_secs(10), "cancelled turn end", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end" && e["stop"] == "cancelled")
    });

    // 长（300 KB 截断到 200 KB 并注明）
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "长"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "long tool_call", || {
        events_of(&events, &chat.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["sessionUpdate"] == "tool_call"
                && e["u"]["toolCallId"] == "call_big_1"
        })
    });
    let big_ev = events_of(&events, &chat.id)
        .into_iter()
        .find(|e| e["k"] == "up" && e["u"]["toolCallId"] == "call_big_1")
        .unwrap();
    let txt = big_ev["u"]["content"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(txt.len() < MAX_TOOL_OUTPUT_BYTES + 256);
    assert!(txt.contains("200 KB"));
    let raw_out = big_ev["u"]["rawOutput"].as_str().unwrap();
    assert!(raw_out.len() < MAX_TOOL_OUTPUT_BYTES + 256);

    mgr.stop(&chat.id);
}

#[test]
fn crash_bad_json_and_init_timeout_give_readable_errors() {
    let data = TempDir::new("err-data");
    let proj = TempDir::new("err-proj");

    // 1. 崩（退出码 3 + stderr）
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let crash_id = register_fake(&mgr, "Fake Crash", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &crash_id, None).unwrap();
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "崩"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "closed after crash", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "closed")
    });
    let closed = events_of(&events, &chat.id)
        .into_iter()
        .find(|e| e["k"] == "state" && e["state"] == "closed")
        .unwrap();
    let text = closed["text"].as_str().unwrap();
    assert!(text.contains('3'), "missing exit code: {text}");
    assert!(
        text.contains("intentional crash"),
        "missing stderr tail: {text}"
    );

    // 2. 非 JSON 输出
    let bad_id = register_fake(&mgr, "Fake BadJson", &["--bad-json"], vec![]);
    let chat2 = mgr.new_chat(proj.path(), &bad_id, None).unwrap();
    mgr.start(proj.path(), &chat2.id).unwrap();
    wait_for(Duration::from_secs(10), "closed on non-json", || {
        events_of(&events, &chat2.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "closed")
    });
    let closed2 = events_of(&events, &chat2.id)
        .into_iter()
        .find(|e| e["k"] == "state" && e["state"] == "closed")
        .unwrap();
    assert!(closed2["text"].as_str().unwrap().contains("JSON"));

    // 3. 握手超时（测试缩短到 1 秒）
    let (mgr_fast, events_fast) = make_mgr(data.path(), Duration::from_secs(1));
    let hang_id = register_fake(&mgr_fast, "Fake Hang", &["--hang-init"], vec![]);
    let chat3 = mgr_fast.new_chat(proj.path(), &hang_id, None).unwrap();
    mgr_fast.start(proj.path(), &chat3.id).unwrap();
    wait_for(
        Duration::from_secs(5),
        "closed on handshake timeout",
        || {
            events_of(&events_fast, &chat3.id)
                .iter()
                .any(|e| e["k"] == "state" && e["state"] == "closed")
        },
    );
    mgr_fast.kill_all();
    mgr.kill_all();
}

#[test]
fn stray_output_is_tolerated_and_user_stop_is_not_an_error() {
    let data = TempDir::new("noise-data");
    let proj = TempDir::new("noise-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let id = register_fake(&mgr, "Fake Noise", &[], vec![("FAKE_NOISE", "1")]);
    let chat = mgr.new_chat(proj.path(), &id, None).unwrap();
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "慢"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "first words", || {
        events_of(&events, &chat.id).iter().any(|e| e["k"] == "up")
    });
    let named = mgr
        .rename_chat(proj.path(), &chat.id, "改过的名字")
        .unwrap();
    assert!(!named.session.is_empty(), "改名不能冲掉会话号");
    mgr.stop(&chat.id);
    wait_for(Duration::from_secs(5), "turn ended", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });
    let end = events_of(&events, &chat.id)
        .into_iter()
        .find(|e| e["k"] == "turn" && e["state"] == "end")
        .unwrap();
    assert_eq!(end["stop"], "cancelled");
    assert!(end["error"].is_null());
}

#[test]
fn changing_env_or_version_keeps_agent_enabled() {
    let data = TempDir::new("enabled-data");
    let (mgr, _) = make_mgr(data.path(), Duration::from_secs(5));
    let on = || {
        let list = mgr.agents(false);
        list.iter().find(|a| a.id == "goose").unwrap().enabled
    };
    mgr.set_env("goose", vec![("A".into(), "1".into())])
        .unwrap();
    assert!(on());
    mgr.enable("goose", false).unwrap();
    mgr.set_env("goose", vec![]).unwrap();
    assert!(!on(), "用户关掉的不会自己打开");
}

#[test]
fn auth_required_agent_and_terminal_login_flow() {
    let data = TempDir::new("auth-data");
    let proj = TempDir::new("auth-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Auth", &["--require-auth"], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();

    mgr.start(proj.path(), &chat.id).unwrap();
    wait_for(Duration::from_secs(10), "auth required state", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "state" && e["auth"] == true)
    });

    // terminal 方式返回命令并过滤危险 env（PATH）
    let term_cmd = mgr.login(&chat.id, "fake-term").unwrap().unwrap();
    assert!(term_cmd.args.contains(&"--login-demo".to_string()));
    assert!(!term_cmd
        .env
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("PATH") && v.contains("evil")));

    // 重新启动后用 agent 方式 authenticate，能继续建会话并发消息
    mgr.start(proj.path(), &chat.id).unwrap();
    wait_for(Duration::from_secs(10), "auth required again", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "state" && e["auth"] == true)
            .count()
            >= 2
    });
    assert!(mgr.login(&chat.id, "fake-login").unwrap().is_none());
    wait_for(Duration::from_secs(10), "ready after login", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "ready")
    });
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "登录测试"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn ok after login", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end" && e["error"].is_null())
    });
    mgr.stop(&chat.id);
}

#[test]
fn resume_load_fresh_and_option_memory_and_legacy_modes() {
    let data = TempDir::new("resume-data");
    let proj = TempDir::new("resume-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));

    // 1. resume + 选项记忆
    let id_resume = register_fake(&mgr, "Fake Resume", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &id_resume, None).unwrap();
    mgr.start(proj.path(), &chat.id).unwrap();
    wait_for(Duration::from_secs(10), "first ready", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "ready" && e["how"] == "new")
    });
    mgr.option(&chat.id, "model", json!("big")).unwrap();
    mgr.option(&chat.id, "mode", json!("auto")).unwrap();
    mgr.stop(&chat.id);

    // 再次打开应 resume 且保留默认选项
    events.lock().unwrap().clear();
    mgr.start(proj.path(), &chat.id).unwrap();
    wait_for(Duration::from_secs(10), "resumed ready", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "ready" && e["how"] == "resumed")
    });
    let opts_ev = events_of(&events, &chat.id)
        .into_iter()
        .find(|e| e["k"] == "opts")
        .unwrap();
    assert_eq!(opts_ev["options"][0]["currentValue"], "auto");
    assert_eq!(opts_ev["options"][1]["currentValue"], "big");
    mgr.stop(&chat.id);

    // 2. load 重放丢弃
    let id_load = register_fake(&mgr, "Fake Load", &["--load-only"], vec![]);
    let chat_load = mgr.new_chat(proj.path(), &id_load, None).unwrap();
    mgr.start(proj.path(), &chat_load.id).unwrap();
    wait_for(Duration::from_secs(10), "load chat new", || {
        events_of(&events, &chat_load.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "ready")
    });
    mgr.stop(&chat_load.id);
    events.lock().unwrap().clear();
    mgr.start(proj.path(), &chat_load.id).unwrap();
    wait_for(Duration::from_secs(10), "loaded ready", || {
        events_of(&events, &chat_load.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "ready" && e["how"] == "loaded")
    });
    assert!(
        !events_of(&events, &chat_load.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["content"]["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("REPLAYED_OLD_HISTORY"))
        }),
        "session/load replayed updates must be discarded"
    );
    mgr.stop(&chat_load.id);

    // 3. resume 失败回退 fresh
    let id_fail = register_fake(&mgr, "Fake FailResume", &["--fail-resume"], vec![]);
    let mut chat_fail = mgr.new_chat(proj.path(), &id_fail, None).unwrap();
    chat_fail.session = "fake-sess-999".to_string();
    store::save_chat(proj.path(), &chat_fail).unwrap();
    mgr.start(proj.path(), &chat_fail.id).unwrap();
    wait_for(Duration::from_secs(10), "fresh fallback", || {
        events_of(&events, &chat_fail.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "ready" && e["how"] == "fresh")
    });
    mgr.stop(&chat_fail.id);

    // 4. 旧式 modes / models
    let id_legacy = register_fake(&mgr, "Fake Legacy", &["--legacy-opts"], vec![]);
    let chat_leg = mgr.new_chat(proj.path(), &id_legacy, None).unwrap();
    mgr.start(proj.path(), &chat_leg.id).unwrap();
    wait_for(Duration::from_secs(10), "legacy opts ready", || {
        events_of(&events, &chat_leg.id)
            .iter()
            .any(|e| e["k"] == "opts")
    });
    mgr.option(&chat_leg.id, "mode", json!("auto")).unwrap();
    mgr.option(&chat_leg.id, "model", json!("big")).unwrap();
    mgr.stop(&chat_leg.id);
}

#[test]
fn env_filtering_and_job_object_kills_grandchild() {
    let data = TempDir::new("env-data");
    let proj = TempDir::new("env-proj");

    // 临时设置嵌套变量与 ANTHROPIC_* 测试过滤
    std::env::set_var("CLAUDECODE", "1");
    std::env::set_var("CLAUDE_CODE_TEST", "nested");
    std::env::set_var("CLAUDE_AGENT_SDK_VERSION", "0.9.0");
    std::env::set_var("ANTHROPIC_API_KEY", "sk-keep-me");

    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Env", &[], vec![]);
    mgr.set_env(
        &agent_id,
        vec![("CUSTOM_VAR".to_string(), "v123".to_string())],
    )
    .unwrap();
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "环境"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "env reply", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });
    let env_text = events_of(&events, &chat.id)
        .into_iter()
        .find(|e| e["k"] == "up" && e["u"]["sessionUpdate"] == "agent_message_chunk")
        .unwrap()["u"]["content"]["text"]
        .as_str()
        .unwrap()
        .to_string();
    let env_json: Value = serde_json::from_str(&env_text).unwrap();
    assert!(env_json["CLAUDECODE"].is_null());
    assert!(env_json["CLAUDE_CODE_TEST"].is_null());
    assert!(env_json["CLAUDE_AGENT_SDK_VERSION"].is_null());
    assert_eq!(env_json["ANTHROPIC_API_KEY"], "sk-keep-me");
    assert_eq!(env_json["CUSTOM_VAR"], "v123");
    let exe_dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_string_lossy()
        .to_ascii_lowercase();
    assert!(env_json["PATH"]
        .as_str()
        .unwrap()
        .to_ascii_lowercase()
        .starts_with(&exe_dir));

    // 启动孙进程并 kill_all，确认无残留
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "子进程"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "grandchild pid", || {
        events_of(&events, &chat.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["content"]["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("GRANDCHILD_PID="))
        })
    });
    let gc_text = events_of(&events, &chat.id)
        .into_iter()
        .find(|e| {
            e["k"] == "up"
                && e["u"]["content"]["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("GRANDCHILD_PID="))
        })
        .unwrap()["u"]["content"]["text"]
        .as_str()
        .unwrap()
        .to_string();
    let gc_pid: u32 = gc_text
        .split("GRANDCHILD_PID=")
        .nth(1)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    mgr.kill_all();
    thread::sleep(Duration::from_millis(300));
    #[cfg(windows)]
    {
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {gc_pid}"), "/NH"])
            .output()
            .unwrap();
        let s = String::from_utf8_lossy(&out.stdout);
        assert!(
            !s.contains(&gc_pid.to_string()),
            "grandchild pid {gc_pid} still alive: {s}"
        );
    }
}

#[test]
fn registry_security_filtering_and_svg_sanitizer() {
    let raw = RawRegistry {
        version: "1.0.0".to_string(),
        agents: vec![
            RawAgent {
                id: "claude-acp".to_string(),
                name: "Claude Agent".to_string(),
                version: "1.0.0".to_string(),
                description: "ok".to_string(),
                website: "https://example.com".to_string(),
                icon: String::new(),
                distribution: RawDistribution {
                    binary: Some(
                        [(
                            "windows-x86_64".to_string(),
                            RawBinaryTarget {
                                archive: "https://example.com/a.zip".to_string(),
                                cmd: "./a.exe".to_string(),
                                sha256: None,
                                args: vec![],
                                env: Default::default(),
                            },
                        )]
                        .into_iter()
                        .collect(),
                    ),
                    ..Default::default()
                },
            },
            // 旧条目必须被过滤
            RawAgent {
                id: "opencode-v2".to_string(),
                name: "OpenCode (legacy ID)".to_string(),
                version: "1.0.0".to_string(),
                description: String::new(),
                website: String::new(),
                icon: String::new(),
                distribution: RawDistribution {
                    npx: Some(vibec_acp::registry::RawPkgDist {
                        package: "opencode@1.0.0".to_string(),
                        args: vec![],
                        env: Default::default(),
                    }),
                    ..Default::default()
                },
            },
            RawAgent {
                id: "kimi".to_string(),
                name: "Kimi CLI (Legacy)".to_string(),
                version: "1.0.0".to_string(),
                description: String::new(),
                website: String::new(),
                icon: String::new(),
                distribution: RawDistribution {
                    npx: Some(vibec_acp::registry::RawPkgDist {
                        package: "kimi@1.0.0".to_string(),
                        args: vec![],
                        env: Default::default(),
                    }),
                    ..Default::default()
                },
            },
            // 非法 id
            RawAgent {
                id: "../evil".to_string(),
                name: "Evil".to_string(),
                version: "1.0.0".to_string(),
                description: String::new(),
                website: String::new(),
                icon: String::new(),
                distribution: RawDistribution::default(),
            },
            // 非 https 下载地址
            RawAgent {
                id: "http-only".to_string(),
                name: "Http".to_string(),
                version: "1.0.0".to_string(),
                description: String::new(),
                website: String::new(),
                icon: String::new(),
                distribution: RawDistribution {
                    binary: Some(
                        [(
                            "windows-x86_64".to_string(),
                            RawBinaryTarget {
                                archive: "http://example.com/a.zip".to_string(),
                                cmd: "a.exe".to_string(),
                                sha256: None,
                                args: vec![],
                                env: Default::default(),
                            },
                        )]
                        .into_iter()
                        .collect(),
                    ),
                    ..Default::default()
                },
            },
            // 越界 cmd
            RawAgent {
                id: "bad-cmd".to_string(),
                name: "BadCmd".to_string(),
                version: "1.0.0".to_string(),
                description: String::new(),
                website: String::new(),
                icon: String::new(),
                distribution: RawDistribution {
                    binary: Some(
                        [(
                            "windows-x86_64".to_string(),
                            RawBinaryTarget {
                                archive: "https://example.com/a.zip".to_string(),
                                cmd: "../evil.exe".to_string(),
                                sha256: None,
                                args: vec![],
                                env: Default::default(),
                            },
                        )]
                        .into_iter()
                        .collect(),
                    ),
                    ..Default::default()
                },
            },
        ],
    };

    let filtered = parse_and_filter_registry(&raw);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, "claude-acp");
    assert_eq!(filtered[0].name, "Claude Code");

    // 内置快照与图标均能解析且图标全部通过净化
    let data = TempDir::new("snap-data");
    let mgr = AcpManager::with_options(
        Some(data.path().to_path_buf()),
        false,
        Duration::from_secs(5),
    );
    let agents = mgr.agents(false);
    assert!(agents
        .iter()
        .any(|a| a.id == "claude-acp" && a.name == "Claude Code"));
    assert!(!agents
        .iter()
        .any(|a| a.id == "opencode-v2" || a.id == "kimi"));

    // SVG 净化用例
    assert!(!sanitize_svg(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><defs><linearGradient id="g"><stop offset="0%"/></linearGradient></defs><path d="M0 0h16v16H0z" fill="url(#g)"/></svg>"#).is_empty());
    assert!(sanitize_svg(r#"<svg viewBox="0 0 16 16"><script>alert(1)</script></svg>"#).is_empty());
    assert!(
        sanitize_svg(r#"<svg viewBox="0 0 16 16" onload="alert(1)"><path d="M0 0"/></svg>"#)
            .is_empty()
    );
    assert!(sanitize_svg(
        r#"<svg viewBox="0 0 16 16"><use href="https://evil.com/x.svg#a"/></svg>"#
    )
    .is_empty());
    assert!(sanitize_svg(
        r#"<svg viewBox="0 0 16 16"><path fill="url(https://evil.com/g)"/></svg>"#
    )
    .is_empty());
    assert!(sanitize_svg(
        r#"<svg viewBox="0 0 16 16"><use href="&#x6a;avascript:alert(1)"/></svg>"#
    )
    .is_empty());
}

#[test]
fn install_security_sha_traversal_limits_concurrency_and_old_version_cleanup() {
    let tmp = TempDir::new("inst");

    // 1. SHA-256 校验失败
    assert!(verify_sha256(
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
    )
    .is_err());

    // 2. zip 路径穿越
    let evil_zip = tmp.path().join("evil.zip");
    {
        let mut z = ZipWriter::new(File::create(&evil_zip).unwrap());
        z.start_file("../escape.txt", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"boom").unwrap();
        z.finish().unwrap();
    }
    let out_dir = tmp.path().join("out_zip");
    fs::create_dir_all(&out_dir).unwrap();
    assert!(extract_zip_safe_with_limits(&evil_zip, &out_dir, 10, 1024, 2048).is_err());

    // 3. zip 超出总大小上限
    let big_zip = tmp.path().join("big.zip");
    {
        let mut z = ZipWriter::new(File::create(&big_zip).unwrap());
        z.start_file("a.bin", SimpleFileOptions::default()).unwrap();
        z.write_all(&vec![b'A'; 4096]).unwrap();
        z.finish().unwrap();
    }
    assert!(extract_zip_safe_with_limits(&big_zip, &out_dir, 10, 8192, 1024).is_err());

    // 4. tar.gz 路径穿越（直接写原始 header 绕过 tar::Builder 的校验）
    let evil_tgz = tmp.path().join("evil.tar.gz");
    {
        let f = File::create(&evil_tgz).unwrap();
        let enc = GzEncoder::new(f, Compression::default());
        let mut builder = tar::Builder::new(enc);
        let mut hdr = tar::Header::new_gnu();
        let bad_name = b"../escape.txt";
        hdr.as_mut_bytes()[..bad_name.len()].copy_from_slice(bad_name);
        hdr.set_size(4);
        hdr.set_mode(0o644);
        hdr.set_cksum();
        builder.append(&hdr, &b"boom"[..]).unwrap();
        builder.into_inner().unwrap().finish().unwrap();
    }
    let out_tgz = tmp.path().join("out_tgz");
    fs::create_dir_all(&out_tgz).unwrap();
    assert!(extract_tar_gz_safe_with_limits(&evil_tgz, &out_tgz, 10, 1024, 2048).is_err());

    // 5. 同时安装两次同一 id 拒绝
    let set = Arc::new(Mutex::new(HashSet::new()));
    let g1 = InstallGuard::acquire(set.clone(), "demo-agent").unwrap();
    assert!(InstallGuard::acquire(set.clone(), "demo-agent").is_err());
    drop(g1);
    assert!(InstallGuard::acquire(set.clone(), "demo-agent").is_ok());

    // 6. 升级清旧版，不删正在使用的旧版本；正在使用时拒绝卸载
    let agent_root = tmp.path().join("agents").join("demo-agent");
    let v1 = agent_root.join("1.0.0");
    let v2 = agent_root.join("2.0.0");
    let v3 = agent_root.join("3.0.0");
    for v in [&v1, &v2, &v3] {
        fs::create_dir_all(v).unwrap();
        fs::write(
            v.join(INSTALL_META_FILE),
            json!({"kind":"uvx","version":"1","package":"demo"}).to_string(),
        )
        .unwrap();
    }
    cleanup_old_versions(&agent_root, "3.0.0", std::slice::from_ref(&v1));
    assert!(v1.is_dir(), "in-use old version must be kept");
    assert!(!v2.exists(), "unused old version must be deleted");
    assert!(v3.is_dir(), "new version must be kept");

    assert!(uninstall_agent(tmp.path(), &set, &[v1], "demo-agent").is_err());
}

#[test]
fn legacy_chat_json_compat_and_defaults() {
    let old_zero = json!({
        "id": "c-old-0",
        "agent": "fake",
        "title": "旧空对话",
        "issue": null,
        "created": 1000,
        "updated": 1000
    });
    let c0: Chat = serde_json::from_value(old_zero).unwrap();
    assert_eq!(c0.status, "doing");
    assert_eq!(c0.turns, 0);
    assert_eq!(c0.pinned, 0);
    assert_eq!(c0.ended, 0);
    assert_eq!(c0.seen, 0);
    assert_eq!(c0.model, "");
    assert_eq!(c0.branch, "");
    assert_eq!(c0.tokens.total, 0);
    assert_eq!(c0.context.used, 0);
    assert_eq!(c0.spent, 0);
    assert!(c0.from.is_none());
    assert_eq!(c0.source, "");
    assert!(!c0.named);

    let old_many = json!({
        "id": "c-old-2",
        "agent": "fake",
        "title": "旧有轮对话",
        "issue": 7,
        "created": 1000,
        "updated": 2000,
        "session": "s-1",
        "turns": 2
    });
    let c2: Chat = serde_json::from_value(old_many).unwrap();
    assert_eq!(c2.status, "review");
    assert_eq!(c2.issue, Some(7));
    assert_eq!(c2.session, "s-1");
}

#[test]
fn status_flow_chat_events_grouped_model_branch_tokens_and_usage_throttle() {
    let data = TempDir::new("flow-data");
    let proj = TempDir::new("flow-proj");
    // 初始化 Git 仓库，验证 branch 记录
    let _ = Command::new("git")
        .args(["init", "-b", "feat/chat-mgmt"])
        .current_dir(proj.path())
        .status();

    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Flow", &["--grouped-models"], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();
    assert_eq!(chat.title, "新对话");
    assert_eq!(chat.status, "doing");

    // 1. 正常发送（带 usage-burst 验证限流推送与结束落盘）
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "usage-burst 第一行\n第二行"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 1 end", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });

    let evs1 = events_of(&events, &chat.id);
    let turn_start = evs1
        .iter()
        .find(|e| e["k"] == "turn" && e["state"] == "start")
        .unwrap();
    assert_eq!(turn_start["model"], "Small Grouped");

    let chat_evs1: Vec<_> = evs1.iter().filter(|e| e["k"] == "chat").collect();
    assert!(
        chat_evs1.iter().any(|e| e["chat"]["status"] == "doing"),
        "must emit doing status"
    );
    assert!(
        chat_evs1.iter().any(|e| e["chat"]["status"] == "review"),
        "must emit review status"
    );
    // usage-burst 在 ~50ms 内发 5 条 usage_update，限流下中途最多推 1 次 context!=0
    let mid_usage_emits = chat_evs1
        .iter()
        .filter(|e| {
            e["chat"]["status"] == "doing" && e["chat"]["context"]["used"].as_u64().unwrap_or(0) > 0
        })
        .count();
    assert!(
        mid_usage_emits <= 1,
        "usage_update chat emits must be throttled, got {mid_usage_emits}"
    );

    let after1 = store::load_chat(proj.path(), &chat.id).unwrap();
    assert_eq!(after1.status, "review");
    assert!(after1.ended > 0);
    assert_eq!(after1.model, "Small Grouped");
    assert_eq!(after1.branch, "feat/chat-mgmt");
    assert_eq!(after1.tokens.input, 50);
    assert_eq!(after1.tokens.output, 10);
    assert_eq!(after1.tokens.total, 60);
    assert_eq!(after1.context.used, 50);
    assert_eq!(after1.context.size, 1000);
    assert_eq!(after1.turns, 1);

    // 切换分组模型选项，验证 {k:"chat"} 更新 model
    mgr.option(&chat.id, "llm", json!("big")).unwrap();
    assert_eq!(
        store::load_chat(proj.path(), &chat.id).unwrap().model,
        "Big Grouped"
    );

    // 2. 标为 done 后再发消息回到 doing，并在第二轮出错（无 totalTokens 时按四项之和累加）
    let marked = mgr
        .mark(
            proj.path(),
            vec![chat.id.clone()],
            ChatMarkChange {
                status: Some("done".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(marked[0].status, "done");

    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "nomid-body"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 2 end", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 2
    });
    let after2 = store::load_chat(proj.path(), &chat.id).unwrap();
    assert_eq!(after2.status, "review");
    assert_eq!(after2.tokens.input, 60);
    assert_eq!(after2.tokens.output, 15);
    assert_eq!(after2.tokens.total, 75);
    assert_eq!(after2.model, "Big Grouped");

    // 3. 进程中途崩溃退出 -> 置 review、更新 ended、推 {k:"chat"}
    let prev_ended = after2.ended;
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "崩"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "crash closed", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "state" && e["state"] == "closed")
    });
    let after_crash = store::load_chat(proj.path(), &chat.id).unwrap();
    assert_eq!(after_crash.status, "review");
    assert!(after_crash.ended >= prev_ended);
    assert_eq!(after_crash.turns, 3);

    // 4. RPC 出错路径（require-auth 未登录时发送）
    let auth_id = register_fake(&mgr, "Fake TurnErr", &["--require-auth"], vec![]);
    let c_auth = mgr.new_chat(proj.path(), &auth_id, None).unwrap();
    mgr.start(proj.path(), &c_auth.id).unwrap();
    wait_for(Duration::from_secs(10), "need auth", || {
        events_of(&events, &c_auth.id)
            .iter()
            .any(|e| e["k"] == "state" && e["auth"] == true)
    });
    // 未登录直接 send 会返回错误且不破坏记录
    assert!(mgr
        .send(
            proj.path(),
            &c_auth.id,
            vec![json!({"type": "text", "text": "hi"})]
        )
        .is_err());

    mgr.stop(&chat.id);
}

#[test]
fn auto_naming_rename_and_issue_skip() {
    let data = TempDir::new("name-data");
    let proj = TempDir::new("name-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Name", &[], vec![]);

    // 1. 普通对话：第一行超过 40 字自动截断，session_info_update 覆盖；rename 后不再被覆盖
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();
    let long_first = format!("  {}  \n第二行不要", "甲".repeat(50));
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": long_first})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 1 end", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });
    let after_first = store::load_chat(proj.path(), &chat.id).unwrap();
    assert_eq!(after_first.title.chars().count(), 40);
    assert!(!after_first.named);

    // 发 rich 会推 session_info_update("Rich Demo Title")
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "rich"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "auto title updated", || {
        store::load_chat(proj.path(), &chat.id).unwrap().title == "Rich Demo Title"
    });

    // 用户手动改名 -> named = true，并推 {k:"chat"}
    let renamed = mgr.rename_chat(proj.path(), &chat.id, "我的名字").unwrap();
    assert!(renamed.named);
    assert_eq!(renamed.title, "我的名字");
    assert!(events_of(&events, &chat.id).iter().any(|e| e["k"] == "chat"
        && e["chat"]["title"] == "我的名字"
        && e["chat"]["named"] == true));

    // 再触发 session_info_update 不能覆盖
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "rich"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 3 end", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 3
    });
    assert_eq!(
        store::load_chat(proj.path(), &chat.id).unwrap().title,
        "我的名字"
    );

    // 2. 属于某个需求的对话不自动改名
    let issue_chat = mgr.new_chat(proj.path(), &agent_id, Some(42)).unwrap();
    let orig_title = issue_chat.title.clone();
    mgr.send(
        proj.path(),
        &issue_chat.id,
        vec![json!({"type": "text", "text": "rich"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "issue chat turn end", || {
        events_of(&events, &issue_chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });
    assert_eq!(
        store::load_chat(proj.path(), &issue_chat.id).unwrap().title,
        orig_title
    );

    mgr.stop(&chat.id);
    mgr.stop(&issue_chat.id);
}

#[test]
fn mark_multiple_keeps_updated_and_validates_status() {
    let data = TempDir::new("mark-data");
    let proj = TempDir::new("mark-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(5));
    let mut c1 = mgr.new_chat(proj.path(), "fake", None).unwrap();
    let mut c2 = mgr.new_chat(proj.path(), "fake", None).unwrap();
    c1.updated = 123_456;
    c1.ended = 500_000;
    c2.updated = 234_567;
    c2.ended = 600_000;
    store::save_chat(proj.path(), &c1).unwrap();
    store::save_chat(proj.path(), &c2).unwrap();

    assert!(mgr
        .mark(
            proj.path(),
            vec![c1.id.clone()],
            ChatMarkChange {
                status: Some("invalid".to_string()),
                ..Default::default()
            }
        )
        .is_err());

    let res = mgr
        .mark(
            proj.path(),
            vec![c1.id.clone(), c2.id.clone()],
            ChatMarkChange {
                status: Some("done".to_string()),
                pinned: Some(true),
                seen: Some(true),
            },
        )
        .unwrap();
    assert_eq!(res.len(), 2);
    assert_eq!(res[0].updated, 123_456);
    assert_eq!(res[1].updated, 234_567);
    assert_eq!(res[0].status, "done");
    assert!(res[0].pinned > 0);
    assert!(res[0].seen >= res[0].ended);
    let pin_ts = res[0].pinned;
    let again = mgr
        .mark(
            proj.path(),
            vec![c1.id.clone()],
            ChatMarkChange {
                pinned: Some(true),
                seen: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        again[0].pinned, pin_ts,
        "re-pinning preserves original timestamp"
    );
    assert_eq!(again[0].seen, 0);
    assert!(events_of(&events, &c1.id)
        .iter()
        .any(|e| e["k"] == "chat" && e["chat"]["status"] == "done"));
}

#[test]
fn search_chinese_english_split_chunks_utf8_and_200_chats() {
    let data = TempDir::new("search-data");
    let proj = TempDir::new("search-proj");
    let (mgr, _) = make_mgr(data.path(), Duration::from_secs(5));

    let c = mgr.new_chat(proj.path(), "fake", None).unwrap();
    let prefix = "前置中文测试文本".repeat(12);
    let suffix = "后续中文测试文本".repeat(12);
    let log_lines = vec![
        json!({"k":"user","t":1,"blocks":[{"type":"text","text":"请问 AlphaBeta 怎么用"}]}),
        json!({"k":"up","t":2,"u":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"THINK_SECRET"}}}),
        json!({"k":"up","t":3,"u":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"前半段"}}}),
        json!({"k":"up","t":4,"u":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"后半段"}}}),
        json!({"k":"up","t":5,"u":{"sessionUpdate":"tool_call","toolCallId":"t1","title":"exec","rawOutput":"TOOL_SECRET"}}),
        json!({"k":"up","t":6,"u":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"隔离后片段"}}}),
        json!({"k":"user","t":7,"blocks":[{"type":"text","text": format!("{prefix}关键目标词\n换一行{suffix}")}]}),
        json!({"k":"up","t":8,"u":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hit one ALPHABETA, hit two alphabeta, hit three AlphaBeta, hit four AlphaBeta"}}}),
    ];
    let log_path = store::chat_log_path(proj.path(), &c.id);
    fs::create_dir_all(log_path.parent().unwrap()).unwrap();
    let mut text = String::new();
    for line in log_lines {
        text.push_str(&line.to_string());
        text.push('\n');
    }
    fs::write(&log_path, text).unwrap();

    // 不搜思考和工具输出
    assert!(mgr.search(proj.path(), "THINK_SECRET").unwrap().is_empty());
    assert!(mgr.search(proj.path(), "TOOL_SECRET").unwrap().is_empty());
    // 相邻同类片段先拼再搜
    let merged_hits = mgr.search(proj.path(), "前半段后半段").unwrap();
    assert_eq!(merged_hits.len(), 1);
    assert_eq!(merged_hits[0].hits[0].who, "agent");
    // 被工具调用隔开的片段不能拼在一起搜到
    assert!(mgr
        .search(proj.path(), "后半段隔离后片段")
        .unwrap()
        .is_empty());
    assert_eq!(mgr.search(proj.path(), "隔离后片段").unwrap().len(), 1);
    // 英文不分大小写 + 每对话最多 3 处
    let en_hits = mgr.search(proj.path(), "alphabeta").unwrap();
    assert_eq!(en_hits.len(), 1);
    assert_eq!(en_hits[0].hits.len(), 3);
    assert_eq!(en_hits[0].hits[0].turn, 0);
    assert_eq!(en_hits[0].hits[0].who, "user");
    // 中文摘录按字符边界截断且压成单行
    let zh_hits = mgr.search(proj.path(), "关键目标词").unwrap();
    assert_eq!(zh_hits.len(), 1);
    let excerpt = &zh_hits[0].hits[0].text;
    assert!(excerpt.contains("关键目标词"));
    assert!(!excerpt.contains('\n'));
    assert!(excerpt.starts_with('…') && excerpt.ends_with('…'));

    // 200 个对话性能与 50 个结果上限
    for i in 0..200 {
        let mc = mgr.new_chat(proj.path(), "fake", None).unwrap();
        let p = store::chat_log_path(proj.path(), &mc.id);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let body = format!(
            "{}\n{}\n",
            json!({"k":"user","t":1,"blocks":[{"type":"text","text": format!("needle-{i} 共同关键字")}]}),
            json!({"k":"up","t":2,"u":{"sessionUpdate":"tool_call","toolCallId":"big","rawOutput":"x".repeat(4096)}})
        );
        fs::write(p, body).unwrap();
    }
    let start = Instant::now();
    let many = mgr.search(proj.path(), "共同关键字").unwrap();
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "searching 200 chats took too long: {:?}",
        start.elapsed()
    );
    assert_eq!(many.len(), 50);
}

#[test]
fn fork_tail_middle_meta_images_close_and_reject_cleanup() {
    let data = TempDir::new("fork-data");
    let proj = TempDir::new("fork-proj");
    let rec_file = data.path().join("fork_records.jsonl");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(
        &mgr,
        "Fake Fork",
        &[],
        vec![("FAKE_RECORD_FILE", rec_file.to_str().unwrap())],
    );

    let chat = mgr.new_chat(proj.path(), &agent_id, Some(9)).unwrap();
    let png = b"\x89PNG\r\n\x1a\nforkpic";
    let b64 = base64::engine::general_purpose::STANDARD.encode(png);

    // turn 0: dup-body (带图片 + messageId "m-dup:segment:2")
    mgr.send(
        proj.path(),
        &chat.id,
        vec![
            json!({"type": "text", "text": "dup-body 0"}),
            json!({"type": "image", "mimeType": "image/png", "data": b64}),
        ],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 0", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 1
    });

    // turn 1: dup-body (重复正文，用于验证 messageOccurrence == 2)
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "dup-body 1"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 1", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 2
    });

    // turn 2: nomid-body (无 messageId 有正文)
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "nomid-body"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 2", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 3
    });

    // turn 3: nomid-empty (既无 messageId 也无正文)
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "nomid-empty"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 3", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 4
    });

    // 停掉后验证 fork 会自动启动
    mgr.stop(&chat.id);
    // 1. 从中间分叉 turn 1（重复正文 -> occurrence=2，去掉 :segment:2）
    let forked_mid = mgr.fork(proj.path(), &chat.id, Some(1)).unwrap();
    assert_eq!(forked_mid.agent, chat.agent);
    assert_eq!(forked_mid.issue, Some(9));
    assert_eq!(forked_mid.turns, 2);
    assert_eq!(forked_mid.tokens.total, 0);
    assert_eq!(forked_mid.spent, 0);
    assert!(forked_mid.title.ends_with("（分叉）"));
    assert_eq!(forked_mid.from.as_ref().unwrap().chat, chat.id);
    assert_eq!(forked_mid.from.as_ref().unwrap().turn, 1);

    // 验证图片已复制且日志里路径改写成了新 id
    let mid_log = store::read_chat_log(proj.path(), &forked_mid.id);
    let user0 = mid_log.iter().find(|e| e["k"] == "user").unwrap();
    let new_pic_path = user0["blocks"][1]["path"].as_str().unwrap();
    assert!(new_pic_path.starts_with(&format!(".vibec/issues/chats/{}/pics/", forked_mid.id)));
    assert_eq!(fs::read(proj.path().join(new_pic_path)).unwrap(), png);
    // 截断只保留 2 轮 user 事件
    assert_eq!(mid_log.iter().filter(|e| e["k"] == "user").count(), 2);

    // 校验发出的 session/fork _meta 和随后的 session/close
    let rec_text = fs::read_to_string(&rec_file).unwrap();
    let recs: Vec<Value> = rec_text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let fork_req = &recs[0];
    assert_eq!(fork_req["method"], "session/fork");
    let meta = &fork_req["params"]["_meta"]["jetbrains"]["air"]["fork"];
    assert_eq!(meta["version"], 1);
    assert_eq!(meta["messageId"], "m-dup");
    assert_eq!(
        meta["messageFingerprint"],
        format!("sha256:{}", sha256_hex(b"duplicate-text"))
    );
    assert_eq!(meta["messageOccurrence"], 2);
    assert_eq!(recs[1]["method"], "session/close");
    assert_eq!(recs[1]["params"]["sessionId"], forked_mid.session);

    // 2. 无 messageId 但有正文 -> messageId = "turn-2"
    let _forked_nomid = mgr.fork(proj.path(), &chat.id, Some(2)).unwrap();
    let recs2: Vec<Value> = fs::read_to_string(&rec_file)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let f2 = recs2
        .iter()
        .filter(|r| r["method"] == "session/fork")
        .nth(1)
        .unwrap();
    assert_eq!(
        f2["params"]["_meta"]["jetbrains"]["air"]["fork"]["messageId"],
        "turn-2"
    );

    // 3. 无 messageId 也无正文（先把 turn 4 追加在后面，让 turn 3 成为中间轮）
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "nomid-body"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 4", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 5
    });
    assert!(mgr.fork(proj.path(), &chat.id, Some(3)).is_err());

    // 4. 从最后分叉（turn=None）不带 _meta
    let forked_tail = mgr.fork(proj.path(), &chat.id, None).unwrap();
    let recs3: Vec<Value> = fs::read_to_string(&rec_file)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let tail_req = recs3
        .iter()
        .rfind(|r| r["method"] == "session/fork")
        .unwrap();
    assert!(tail_req["params"].get("_meta").is_none());

    // 对已经带（分叉）后缀的对话再分叉不重复加后缀
    let forked_twice = mgr.fork(proj.path(), &forked_tail.id, None).unwrap();
    assert_eq!(forked_twice.title, forked_tail.title);

    // 5. 正在 Running 时拒绝分叉
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "慢"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "slow started", || {
        events_of(&events, &chat.id).iter().any(|e| {
            e["k"] == "up"
                && e["u"]["content"]["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("tick-0"))
        })
    });
    assert!(mgr.fork(proj.path(), &chat.id, None).is_err());
    mgr.stop(&chat.id);
    mgr.stop(&forked_tail.id);

    // 6. Agent 不支持 fork -> 报错
    let no_fork_id = register_fake(&mgr, "Fake NoFork", &["--no-fork"], vec![]);
    let c_nf = mgr.new_chat(proj.path(), &no_fork_id, None).unwrap();
    assert!(mgr.fork(proj.path(), &c_nf.id, None).is_err());
    mgr.stop(&c_nf.id);

    // 7. Agent 拒绝 fork -> 报错且不留半成品目录
    let rej_id = register_fake(&mgr, "Fake RejectFork", &["--reject-fork"], vec![]);
    let c_rej = mgr.new_chat(proj.path(), &rej_id, None).unwrap();
    let before_count = mgr.list(proj.path()).unwrap().len();
    assert!(mgr.fork(proj.path(), &c_rej.id, None).is_err());
    assert_eq!(mgr.list(proj.path()).unwrap().len(), before_count);
    let dir_count = fs::read_dir(store::chats_dir(proj.path())).unwrap().count();
    assert_eq!(dir_count, before_count);
    mgr.stop(&c_rej.id);
}

#[test]
fn sessions_pagination_cwd_filter_known_and_auth() {
    let data = TempDir::new("list-data");
    let proj = TempDir::new("list-proj");
    let list_file = data.path().join("sessions.json");
    let proj_slash = vibec_acp::util::normalize_slash(proj.path());
    let proj_variant = if cfg!(windows) {
        proj_slash.replace('/', "\\").to_ascii_lowercase() + "\\"
    } else {
        proj_slash.clone() + "/"
    };
    let entries = json!([
        { "sessionId": "import-sess-1", "cwd": proj_variant, "title": "第一条", "updatedAt": "2026-01-02T03:04:05.000Z" },
        { "sessionId": "import-other", "cwd": "C:/other/workspace", "title": "别的项目", "updatedAt": "2026-01-05T00:00:00Z" },
        { "sessionId": "import-sess-2", "cwd": proj_slash, "title": "", "updatedAt": "2026-01-03T04:05:06Z" }
    ]);
    fs::write(&list_file, entries.to_string()).unwrap();

    let (mgr, _) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(
        &mgr,
        "Fake List",
        &[],
        vec![
            ("FAKE_LIST_FILE", list_file.to_str().unwrap()),
            ("FAKE_LIST_PAGE_SIZE", "1"),
        ],
    );

    // 已有对话匹配 known
    let mut existing = mgr.new_chat(proj.path(), &agent_id, None).unwrap();
    existing.session = "import-sess-1".to_string();
    store::save_chat(proj.path(), &existing).unwrap();

    let list = mgr.sessions(proj.path(), &agent_id).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].session, "import-sess-2");
    assert_eq!(
        list[0].updated,
        parse_iso8601_ms("2026-01-03T04:05:06Z").unwrap()
    );
    assert!(list[0].known.is_none());
    assert_eq!(list[1].session, "import-sess-1");
    assert_eq!(list[1].known.as_deref(), Some(existing.id.as_str()));

    // 需要登录时返回可读错误
    let auth_id = register_fake(&mgr, "Fake ListAuth", &["--require-list-auth"], vec![]);
    let err = mgr.sessions(proj.path(), &auth_id).unwrap_err();
    assert!(err.contains("登录"), "expected login error, got: {err}");
}

#[test]
fn import_multiple_partial_fail_images_timestamps_and_late_updates() {
    let data = TempDir::new("imp-data");
    let proj = TempDir::new("imp-proj");
    let (mgr, _) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(
        &mgr,
        "Fake Import",
        &[],
        vec![("FAKE_LOAD_FAIL", "import-sess-fail")],
    );

    let mut existing = mgr.new_chat(proj.path(), &agent_id, None).unwrap();
    existing.session = "import-sess-known".to_string();
    store::save_chat(proj.path(), &existing).unwrap();

    let progress = Arc::new(Mutex::new(Vec::new()));
    let prog_cb = progress.clone();
    let ts1 = parse_iso8601_ms("2026-01-02T03:04:05Z").unwrap();
    let ts2 = parse_iso8601_ms("2026-01-03T04:05:06Z").unwrap();
    let res = mgr
        .import_sessions(
            proj.path(),
            &agent_id,
            vec![
                ImportSessionItem {
                    session: "import-sess-known".to_string(),
                    title: "ignored".to_string(),
                    updated: ts1,
                },
                ImportSessionItem {
                    session: "import-sess-ts".to_string(),
                    title: String::new(),
                    updated: ts1,
                },
                ImportSessionItem {
                    session: "import-sess-late".to_string(),
                    title: "Late Tail".to_string(),
                    updated: ts2,
                },
                ImportSessionItem {
                    session: "import-sess-fail".to_string(),
                    title: "Should Fail".to_string(),
                    updated: ts2,
                },
            ],
            move |p| prog_cb.lock().unwrap().push((p.done, p.total)),
        )
        .unwrap();

    assert_eq!(res.done.len(), 3);
    assert_eq!(res.failed.len(), 1);
    assert_eq!(res.failed[0].session, "import-sess-fail");
    assert_eq!(
        *progress.lock().unwrap(),
        vec![(1, 4), (2, 4), (3, 4), (4, 4)]
    );
    // 失败的不留半成品目录：原有 1 个 + 成功新建 2 个 = 3 个
    assert_eq!(
        fs::read_dir(store::chats_dir(proj.path())).unwrap().count(),
        3
    );

    // known 返回已有的那个
    assert_eq!(res.done[0].id, existing.id);

    // import-sess-ts：无标题时用第一句话；时间戳不写成现在；图片已落盘
    let c_ts = &res.done[1];
    assert_eq!(c_ts.source, "import");
    assert_eq!(c_ts.status, "review");
    assert_eq!(c_ts.created, ts1);
    assert_eq!(c_ts.updated, ts1);
    assert_eq!(c_ts.ended, ts1);
    assert_eq!(c_ts.seen, ts1);
    assert_eq!(c_ts.turns, 2);
    assert!(c_ts.title.contains("导入第一句"));
    let log_ts = store::read_chat_log(proj.path(), &c_ts.id);
    let u0 = log_ts.iter().find(|e| e["k"] == "user").unwrap();
    assert_eq!(
        u0["t"].as_i64(),
        Some(parse_iso8601_ms("2026-01-02T01:00:00Z").unwrap())
    );
    let blocks = u0["blocks"].as_array().unwrap();
    assert_eq!(blocks[0]["text"], "导入第一句 补充说明");
    assert_eq!(blocks[1]["type"], "image");
    let pic_path = blocks[1]["path"].as_str().unwrap();
    assert!(proj.path().join(pic_path).is_file());
    assert_eq!(blocks[2]["type"], "resource_link");

    // import-sess-late：响应先于最后 update 到达（120ms < 300ms 静默窗）仍能收齐
    let c_late = &res.done[2];
    let log_late = store::read_chat_log(proj.path(), &c_late.id);
    assert!(log_late.iter().any(|e| {
        e["k"] == "up"
            && e["u"]["content"]["text"]
                .as_str()
                .is_some_and(|t| t.contains("LATE_REPLAY_TAIL"))
    }));

    // 不支持 load 的 Agent 导入报错
    let no_load_id = register_fake(&mgr, "Fake NoLoad", &["--no-resume"], vec![]);
    let err = mgr
        .import_sessions(
            proj.path(),
            &no_load_id,
            vec![ImportSessionItem {
                session: "import-sess-1".to_string(),
                title: "x".to_string(),
                updated: ts1,
            }],
            |_| {},
        )
        .unwrap_err();
    assert!(err.contains("不支持加载"), "unexpected err: {err}");
}

#[test]
fn path_image_blocks_same_cross_and_reject_traversal() {
    let proj = TempDir::new("pathimg-proj");
    let c1 = store::create_chat(proj.path(), "fake", None).unwrap();
    let c2 = store::create_chat(proj.path(), "fake", None).unwrap();
    let png = b"\x89PNG\r\n\x1a\nhello";
    let pics1 = store::chat_pics_dir(proj.path(), &c1.id);
    fs::create_dir_all(&pics1).unwrap();
    fs::write(pics1.join("1.png"), png).unwrap();
    let rel = format!(".vibec/issues/chats/{}/pics/1.png", c1.id);

    // 同对话引用
    let (agent1, log1) = store::prepare_user_blocks(
        proj.path(),
        &c1.id,
        vec![json!({"type": "image", "mimeType": "image/png", "path": rel})],
    )
    .unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(agent1[0]["data"].as_str().unwrap())
            .unwrap(),
        png
    );
    assert!(agent1[0].get("path").is_none());
    assert_eq!(log1[0]["path"].as_str(), Some(rel.as_str()));

    // 跨对话引用 -> 复制到 c2 的 pics
    let (_, log2) = store::prepare_user_blocks(
        proj.path(),
        &c2.id,
        vec![json!({"type": "image", "mimeType": "image/png", "path": rel})],
    )
    .unwrap();
    let copied = log2[0]["path"].as_str().unwrap();
    assert!(copied.starts_with(&format!(".vibec/issues/chats/{}/pics/", c2.id)));
    assert_eq!(fs::read(proj.path().join(copied)).unwrap(), png);

    // 越界 / 非法路径一律拒绝
    let abs = proj.path().join(&rel).to_string_lossy().into_owned();
    let bad_paths = [
        format!(".vibec/issues/chats/{}/pics/../chat.json", c1.id),
        format!(".vibec/issues/chats/{}/chat.json", c1.id),
        "../secret.png".to_string(),
        abs,
    ];
    for bad in bad_paths {
        assert!(
            store::prepare_user_blocks(
                proj.path(),
                &c1.id,
                vec![json!({"type": "image", "mimeType": "image/png", "path": bad})],
            )
            .is_err(),
            "should reject bad image path: {bad}"
        );
    }
}

#[test]
fn caps_persistence_and_rich_trigger() {
    let data = TempDir::new("caps-data");
    let proj = TempDir::new("caps-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Caps", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();

    // 握手前 can 为 None
    let a_before = mgr
        .agents(false)
        .into_iter()
        .find(|a| a.id == agent_id)
        .unwrap();
    assert!(a_before.can.is_none());
    assert!(mgr.open_chat(proj.path(), &chat.id).unwrap().can.is_none());

    // 发 rich：同时验证 caps.json 落盘与 rich 各种事件/usage
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "rich"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "rich turn end", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });

    let expected = AgentCan {
        fork: true,
        list: true,
        load: true,
        resume: true,
    };
    let a_after = mgr
        .agents(false)
        .into_iter()
        .find(|a| a.id == agent_id)
        .unwrap();
    assert_eq!(a_after.can, Some(expected));
    assert!(data.path().join("agents").join("caps.json").is_file());

    let opened = mgr.open_chat(proj.path(), &chat.id).unwrap();
    assert_eq!(opened.can, Some(expected));
    assert_eq!(opened.chat.title, "Rich Demo Title");
    assert_eq!(opened.chat.tokens.input, 120);
    assert_eq!(opened.chat.tokens.output, 45);
    assert_eq!(opened.chat.tokens.cache_read, 30);
    assert_eq!(opened.chat.tokens.cache_write, 10);
    assert_eq!(opened.chat.tokens.total, 205);
    assert!(opened.events.iter().any(|e| {
        e["k"] == "up"
            && e["u"]["toolCallId"] == "rich_exec_2"
            && e["u"]["status"] == "failed"
            && e["u"]["rawOutput"]["exitCode"] == 1
    }));
    assert!(opened.events.iter().any(|e| {
        e["k"] == "up"
            && e["u"]["toolCallId"] == "rich_edit_1"
            && e["u"]["content"][0]["type"] == "diff"
    }));
    assert!(opened.events.iter().any(|e| {
        e["k"] == "up"
            && e["u"]["toolCallId"] == "rich_sub_1"
            && e["u"]["_meta"]["claudeCode"]["toolName"] == "Task"
    }));
    assert_eq!(
        opened
            .events
            .iter()
            .filter(|e| {
                e["k"] == "up" && e["u"]["_meta"]["claudeCode"]["parentToolUseId"] == "rich_sub_1"
            })
            .count(),
        2
    );
    mgr.stop(&chat.id);
}

#[test]
fn trust_auto_approves_permissions_and_keeps_elicitation_manual() {
    let data = TempDir::new("trust-data");
    let proj = TempDir::new("trust-proj");
    let (mgr, events) = make_mgr(data.path(), Duration::from_secs(10));
    let agent_id = register_fake(&mgr, "Fake Trust", &[], vec![]);
    let chat = mgr.new_chat(proj.path(), &agent_id, None).unwrap();

    // 初始 trust 为 false
    let initial = mgr
        .agents(false)
        .into_iter()
        .find(|a| a.id == agent_id)
        .unwrap();
    assert!(!initial.trust);

    // 1. trust=false 时发起权限请求 -> 进入 pending_asks，打开 trust 后立刻自动答掉
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "权限1"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "pending permission ask 1", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "ask" && e["method"] == "session/request_permission")
    });
    assert_eq!(mgr.open_chat(proj.path(), &chat.id).unwrap().asks.len(), 1);

    mgr.set_trust(&agent_id, true).unwrap();
    wait_for(Duration::from_secs(10), "turn 1 auto answered", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "turn" && e["state"] == "end")
    });
    let evs1 = events_of(&events, &chat.id);
    let ans1 = evs1.iter().find(|e| e["k"] == "answered").unwrap();
    assert_eq!(
        ans1["result"]["outcome"],
        json!({"outcome": "selected", "optionId": "allow_once"})
    );
    assert!(evs1.iter().any(|e| {
        e["k"] == "up"
            && e["u"]["sessionUpdate"] == "tool_call_update"
            && e["u"]["status"] == "completed"
            && e["u"]["content"][0]["content"]["text"]
                .as_str()
                .is_some_and(|t| t.contains("allow_once"))
    }));
    assert!(mgr
        .open_chat(proj.path(), &chat.id)
        .unwrap()
        .asks
        .is_empty());
    let after_on = mgr
        .agents(false)
        .into_iter()
        .find(|a| a.id == agent_id)
        .unwrap();
    assert!(after_on.trust);

    // 编辑自定义 Agent 信息不丢 trust
    let exe = locate_fake_agent();
    let edited = mgr
        .custom(CustomAgentInput {
            id: Some(agent_id.clone()),
            name: "Fake Trust Edited".to_string(),
            command: exe.to_string_lossy().into_owned(),
            args: vec![],
            env: vec![],
        })
        .unwrap();
    assert!(edited.trust);

    // 2. trust=true 时再发权限请求 -> 不推 ask，直接回 allow_once 并记 k="auto"
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "权限2"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 2 end", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 2
    });
    let evs2 = events_of(&events, &chat.id);
    assert_eq!(evs2.iter().filter(|e| e["k"] == "ask").count(), 1);
    let auto_ev = evs2.iter().find(|e| e["k"] == "auto").unwrap();
    assert!(auto_ev["req"].as_str().is_some_and(|r| r.starts_with('r')));
    assert_eq!(auto_ev["tool"], "call_perm_1");
    assert_eq!(auto_ev["call"]["toolCallId"], "call_perm_1");
    assert_eq!(
        auto_ev["option"],
        json!({"optionId": "allow_once", "name": "Allow once", "kind": "allow_once"})
    );
    assert_eq!(
        evs2.iter()
            .filter(|e| {
                e["k"] == "up"
                    && e["u"]["sessionUpdate"] == "tool_call_update"
                    && e["u"]["status"] == "completed"
            })
            .count(),
        2
    );

    // 验证 open_chat、search、fork 处理含 k="auto" 的日志正常，且分叉日志保留该事件
    let opened2 = mgr.open_chat(proj.path(), &chat.id).unwrap();
    assert!(opened2.events.iter().any(|e| {
        e["k"] == "auto" && e["tool"] == "call_perm_1" && e["option"]["optionId"] == "allow_once"
    }));
    let hits = mgr.search(proj.path(), "权限2").unwrap();
    assert_eq!(hits.len(), 1);
    let forked = mgr.fork(proj.path(), &chat.id, None).unwrap();
    let fork_log = store::read_chat_log(proj.path(), &forked.id);
    assert!(fork_log.iter().any(|e| e["k"] == "auto"));

    // 3. trust=true 时 elicitation/create 仍问人；再次 set_trust(true) 也不会自动答掉
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "提问"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "elicitation ask", || {
        events_of(&events, &chat.id)
            .iter()
            .any(|e| e["k"] == "ask" && e["method"] == "elicitation/create")
    });
    mgr.set_trust(&agent_id, true).unwrap();
    assert_eq!(mgr.open_chat(proj.path(), &chat.id).unwrap().asks.len(), 1);
    let ask_req = events_of(&events, &chat.id)
        .iter()
        .find(|e| e["k"] == "ask" && e["method"] == "elicitation/create")
        .unwrap()["req"]
        .as_str()
        .unwrap()
        .to_string();
    mgr.answer(
        &chat.id,
        &ask_req,
        json!({"action": "accept", "content": {"choice": "a"}}),
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 3 end", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 3
    });

    // 4. 关闭 trust 后，同一在跑会话的权限请求重新问人
    mgr.set_trust(&agent_id, false).unwrap();
    let after_off = mgr
        .agents(false)
        .into_iter()
        .find(|a| a.id == agent_id)
        .unwrap();
    assert!(!after_off.trust);
    mgr.send(
        proj.path(),
        &chat.id,
        vec![json!({"type": "text", "text": "权限3"})],
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "permission ask after off", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "ask" && e["method"] == "session/request_permission")
            .count()
            >= 2
    });
    let evs4 = events_of(&events, &chat.id);
    assert_eq!(evs4.iter().filter(|e| e["k"] == "auto").count(), 1);
    let req4 = evs4
        .iter()
        .filter(|e| e["k"] == "ask" && e["method"] == "session/request_permission")
        .nth(1)
        .unwrap()["req"]
        .as_str()
        .unwrap()
        .to_string();
    mgr.answer(
        &chat.id,
        &req4,
        json!({"outcome": {"outcome": "selected", "optionId": "reject_once"}}),
    )
    .unwrap();
    wait_for(Duration::from_secs(10), "turn 4 end", || {
        events_of(&events, &chat.id)
            .iter()
            .filter(|e| e["k"] == "turn" && e["state"] == "end")
            .count()
            >= 4
    });

    mgr.stop(&chat.id);
}
