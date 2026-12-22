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
use vibec_acp::types::{ChatEventEnvelope, CustomAgentInput};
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
