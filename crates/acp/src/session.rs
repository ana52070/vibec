//! ACP 会话管理器：单对话单子进程、握手/接回/选项记忆、流式转发、取消与登录、Job Object 清理。

use crate::env_tools::build_spawn_command;
use crate::job::ManagedChild;
use crate::protocol::{
    build_terminal_login_command, format_rpc_error, initialize_params, is_auth_error, AgentCaps,
    SessionOptionsState,
};
use crate::registry::{self, LaunchSpec};
use crate::store::{self, prepare_user_blocks, state_event, truncate_tool_update, ChatLogWriter};
use crate::types::{
    Agent, Chat, ChatContext, ChatEventEnvelope, ChatMarkChange, ChatSearchResult, ChatTokens,
    CustomAgentInput, ImportFailed, ImportProgress, ImportResult, ImportSessionItem,
    OpenChatResult, Progress, RemoteSession, TerminalCommand,
};
use crate::util::{
    current_branch, now_ms, parse_iso8601_ms, paths_same_dir, resolve_main_root, truncate_utf8,
    validate_chat_id, TempDirGuard,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use vibec_lang::tr;

pub const DEFAULT_INIT_TIMEOUT: Duration = Duration::from_secs(60);
const OPTION_TIMEOUT: Duration = Duration::from_secs(30);
const AUTH_TIMEOUT: Duration = Duration::from_secs(300);
const CLOSE_FORK_TIMEOUT: Duration = Duration::from_secs(5);
const IMPORT_IDLE_AFTER_REPLY: Duration = Duration::from_millis(300);
const MAX_LIST_PAGES: usize = 20;
const MAX_LIST_SESSIONS: usize = 1000;
const USAGE_CHAT_EMIT_INTERVAL: Duration = Duration::from_secs(1);
const CANCEL_REPLY_PERMISSION: &str = "cancelled";

pub type EventSink = Arc<dyn Fn(ChatEventEnvelope) + Send + Sync + 'static>;
pub type LogSink = Arc<dyn Fn(&str, &str) + Send + Sync + 'static>;

static INSTANCE_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
enum RpcError {
    Remote {
        code: i64,
        message: String,
        data: Option<Value>,
    },
    Local(String),
}

impl RpcError {
    fn is_auth(&self) -> bool {
        match self {
            Self::Remote { code, message, .. } => is_auth_error(*code, message),
            Self::Local(_) => false,
        }
    }

    fn display_text(&self) -> String {
        match self {
            Self::Remote {
                code,
                message,
                data,
            } => format_rpc_error(*code, message, data.as_ref()),
            Self::Local(s) => s.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Starting,
    NeedAuth,
    Ready,
    Running,
    Closed,
}

impl Phase {
    fn as_live_str(self) -> Option<&'static str> {
        match self {
            Self::Starting => Some("starting"),
            Self::Ready => Some("ready"),
            Self::Running => Some("running"),
            Self::NeedAuth | Self::Closed => None,
        }
    }
}

struct LiveState {
    phase: Phase,
    session_id: String,
    caps: AgentCaps,
    caps_known: bool,
    opts: SessionOptionsState,
    closed_reason: Option<String>,
    active_turn: bool,
    stopped_by_user: bool,
    how: String,
    turn_started_at: Option<Instant>,
    context: Option<ChatContext>,
    last_usage_chat_emit: Option<Instant>,
    last_model: String,
}

struct PendingAsk {
    req: String,
    raw_id: Value,
    method: String,
    event: Value,
}

struct LiveSession {
    instance_id: u64,
    chat_id: String,
    agent_id: String,
    main_root: PathBuf,
    data_dir: PathBuf,
    install_dir: Option<PathBuf>,
    launch_spec: LaunchSpec,
    is_ephemeral: bool,
    replay_tx: Mutex<Option<mpsc::Sender<Value>>>,
    state: (Mutex<LiveState>, Condvar),
    stdin: Mutex<Option<ChildStdin>>,
    pending_rpcs: Mutex<HashMap<u64, mpsc::Sender<Result<Value, RpcError>>>>,
    pending_asks: Mutex<Vec<PendingAsk>>,
    next_rpc_id: AtomicU64,
    next_ask_seq: AtomicU64,
    suppress_load_replay: AtomicBool,
    stopped: AtomicBool,
    log_writer: Mutex<ChatLogWriter>,
    child: ManagedChild,
}

impl LiveSession {
    fn set_phase(&self, phase: Phase) {
        let (lock, cvar) = &self.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.phase = phase;
        cvar.notify_all();
    }

    fn phase(&self) -> Phase {
        let (lock, _) = &self.state;
        lock.lock().unwrap_or_else(|e| e.into_inner()).phase
    }

    fn wait_until_not_starting(&self, timeout: Duration) -> Phase {
        let deadline = Instant::now() + timeout;
        let (lock, cvar) = &self.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        while st.phase == Phase::Starting {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (next, _) = cvar
                .wait_timeout(st, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            st = next;
        }
        st.phase
    }

    fn write_json(&self, msg: &Value) -> Result<(), String> {
        let line = serde_json::to_string(msg)
            .map_err(|e| tr!("序列化消息失败：{e}", "Failed to serialize message: {e}"))?;
        let mut guard = self.stdin.lock().unwrap_or_else(|e| e.into_inner());
        let Some(stdin) = guard.as_mut() else {
            return Err(tr!(
                "Agent 进程已关闭，无法发送消息",
                "Agent process is closed"
            ));
        };
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
            .map_err(|e| {
                tr!(
                    "发送消息给 Agent 失败：{e}",
                    "Failed to write to agent: {e}"
                )
            })
    }

    fn send_rpc_begin(
        &self,
        method: &str,
        params: Value,
    ) -> Result<(u64, mpsc::Receiver<Result<Value, RpcError>>), RpcError> {
        let id = self.next_rpc_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.pending_rpcs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, tx);
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        if let Err(e) = self.write_json(&msg) {
            self.pending_rpcs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
            return Err(RpcError::Local(e));
        }
        Ok((id, rx))
    }

    fn call_rpc(
        &self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<Value, RpcError> {
        let (id, rx) = self.send_rpc_begin(method, params)?;
        match timeout {
            Some(wait) => match rx.recv_timeout(wait) {
                Ok(res) => res,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.pending_rpcs
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&id);
                    let secs = wait.as_secs();
                    Err(RpcError::Local(tr!(
                        "等待 Agent 响应 {method} 超时（{secs} 秒）",
                        "Timed out waiting for {method} after {secs}s"
                    )))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => Err(RpcError::Local(tr!(
                    "Agent 进程已退出，没有回应 {method}",
                    "Agent exited before replying to {method}"
                ))),
            },
            None => match rx.recv() {
                Ok(res) => res,
                Err(_) => Err(RpcError::Local(tr!(
                    "Agent 进程已退出，没有回应 {method}",
                    "Agent exited before replying to {method}"
                ))),
            },
        }
    }

    fn fail_all_rpcs(&self, reason: &str) {
        let drained: Vec<_> = self
            .pending_rpcs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .map(|(_, tx)| tx)
            .collect();
        for tx in drained {
            let _ = tx.send(Err(RpcError::Local(reason.to_string())));
        }
    }

    fn close_stdin(&self) {
        let _ = self.stdin.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    fn kill_process(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.close_stdin();
        self.child.kill_tree();
    }

    fn log_event(&self, event: &Value) -> Option<String> {
        self.log_writer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event)
    }

    fn flush_log(&self) -> Option<String> {
        self.log_writer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .flush()
    }

    fn current_asks(&self) -> Vec<Value> {
        self.pending_asks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|a| a.event.clone())
            .collect()
    }

    fn cancel_all_asks(&self, mgr: &AcpManager) {
        let drained: Vec<PendingAsk> = self
            .pending_asks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect();
        for ask in drained {
            let result = cancelled_result_for_method(&ask.method);
            let _ = self.write_json(&json!({
                "jsonrpc": "2.0",
                "id": ask.raw_id,
                "result": result,
            }));
            let answered = json!({
                "k": "answered",
                "t": now_ms(),
                "req": ask.req,
                "result": result,
            });
            mgr.emit_and_log(self, answered, true);
        }
    }
}

fn cancelled_result_for_method(method: &str) -> Value {
    if method == "elicitation/create" {
        json!({ "action": "cancel" })
    } else {
        json!({ "outcome": { "outcome": CANCEL_REPLY_PERMISSION } })
    }
}

/// 自动同意权限请求时选出的选项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

/// 按规则选出应自动同意的权限选项：
/// `switch_mode` 返回 `None`；优先唯一的 `allow_once`；其次在无 `allow_once` 时选唯一的 `allow_always`；其余返回 `None`。
pub fn pick_auto_permission_option(params: &Value) -> Option<PermissionOption> {
    if params
        .get("toolCall")
        .and_then(|tc| tc.get("kind"))
        .and_then(Value::as_str)
        == Some("switch_mode")
    {
        return None;
    }

    let options = params.get("options").and_then(Value::as_array)?;
    let mut allow_once = Vec::new();
    let mut allow_always = Vec::new();
    for opt in options {
        match opt.get("kind").and_then(Value::as_str) {
            Some("allow_once") => allow_once.push(opt),
            Some("allow_always") => allow_always.push(opt),
            _ => {}
        }
    }

    let chosen = if allow_once.len() == 1 {
        allow_once[0]
    } else if allow_once.is_empty() && allow_always.len() == 1 {
        allow_always[0]
    } else {
        return None;
    };

    let option_id = chosen
        .get("optionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?
        .to_string();
    let name = chosen
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let kind = chosen.get("kind").and_then(Value::as_str)?.to_string();

    Some(PermissionOption {
        option_id,
        name,
        kind,
    })
}

fn permission_selected_result(option_id: &str) -> Value {
    json!({
        "outcome": {
            "outcome": "selected",
            "optionId": option_id,
        }
    })
}

/// 跨线程共享的 ACP 管理器。Drop 时终止全部子进程树。
pub struct AcpManager {
    data_dir_override: Option<PathBuf>,
    allow_network: bool,
    init_timeout: Duration,
    listener: Arc<Mutex<Option<EventSink>>>,
    log_cb: Arc<Mutex<Option<LogSink>>>,
    sessions: Arc<Mutex<HashMap<String, Arc<LiveSession>>>>,
    ephemeral: Arc<Mutex<HashMap<u64, Arc<LiveSession>>>>,
    installing: Arc<Mutex<HashSet<String>>>,
    /// 只有顶层所有者 Drop 时才清理全部子进程，避免后台线程退出时误杀会话。
    is_owner: bool,
}

impl Default for AcpManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AcpManager {
    pub fn new() -> Self {
        Self {
            data_dir_override: None,
            allow_network: true,
            init_timeout: DEFAULT_INIT_TIMEOUT,
            listener: Arc::new(Mutex::new(None)),
            log_cb: Arc::new(Mutex::new(None)),
            sessions: Arc::new(Mutex::new(HashMap::new())),
            ephemeral: Arc::new(Mutex::new(HashMap::new())),
            installing: Arc::new(Mutex::new(HashSet::new())),
            is_owner: true,
        }
    }

    /// 供离线测试或隔离环境使用：显式指定数据目录、是否允许联网与握手超时。
    pub fn with_options(
        data_dir: Option<PathBuf>,
        allow_network: bool,
        init_timeout: Duration,
    ) -> Self {
        Self {
            data_dir_override: data_dir,
            allow_network,
            init_timeout,
            listener: Arc::new(Mutex::new(None)),
            log_cb: Arc::new(Mutex::new(None)),
            sessions: Arc::new(Mutex::new(HashMap::new())),
            ephemeral: Arc::new(Mutex::new(HashMap::new())),
            installing: Arc::new(Mutex::new(HashSet::new())),
            is_owner: true,
        }
    }

    pub fn set_logger(&self, cb: LogSink) {
        *self.log_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    fn log_diag(&self, level: &str, msg: &str) {
        if let Some(cb) = self
            .log_cb
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            cb(level, msg);
        }
    }

    fn data_dir(&self) -> PathBuf {
        self.data_dir_override
            .clone()
            .unwrap_or_else(vibec_lang::data_dir)
    }

    fn emit_raw(&self, chat_id: &str, event: Value) {
        let sink = self
            .listener
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(cb) = sink {
            cb(ChatEventEnvelope {
                chat: chat_id.to_string(),
                e: event,
            });
        }
    }

    /// 推送 `{k:"chat", t, chat}` 给界面（不存盘）。
    fn emit_chat(&self, chat: &Chat) {
        if let Ok(val) = serde_json::to_value(chat) {
            self.emit_raw(
                &chat.id,
                json!({
                    "k": "chat",
                    "t": now_ms(),
                    "chat": val,
                }),
            );
        }
    }

    fn edit_and_emit_chat(
        &self,
        main_root: &Path,
        chat_id: &str,
        change: impl FnOnce(&mut Chat),
    ) -> Result<Chat, String> {
        let chat = store::edit_chat(main_root, chat_id, change)?;
        self.emit_chat(&chat);
        Ok(chat)
    }

    fn edit_if_and_emit_chat(
        &self,
        main_root: &Path,
        chat_id: &str,
        change: impl FnOnce(&mut Chat) -> bool,
    ) -> Result<Option<Chat>, String> {
        let updated = store::edit_chat_if(main_root, chat_id, change)?;
        if let Some(chat) = &updated {
            self.emit_chat(chat);
        }
        Ok(updated)
    }

    fn emit_and_log(&self, session: &LiveSession, event: Value, persist: bool) {
        if persist {
            if let Some(err_msg) = session.log_event(&event) {
                self.log_diag("ACP_LOG", &err_msg);
                let phase_str = match session.phase() {
                    Phase::Starting => "starting",
                    Phase::Running => "running",
                    Phase::Ready => "ready",
                    Phase::NeedAuth | Phase::Closed => "closed",
                };
                self.emit_raw(
                    &session.chat_id,
                    state_event(phase_str, "", None, &err_msg, false, &[]),
                );
            }
        }
        self.emit_raw(&session.chat_id, event);
    }

    fn in_use_install_dirs(&self) -> Vec<PathBuf> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter_map(|s| s.install_dir.clone())
            .collect()
    }

    fn get_session(&self, chat_id: &str) -> Option<Arc<LiveSession>> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(chat_id)
            .cloned()
    }

    fn remove_session_if_matches(&self, chat_id: &str, instance_id: u64) {
        let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if map
            .get(chat_id)
            .is_some_and(|s| s.instance_id == instance_id)
        {
            map.remove(chat_id);
        }
    }

    fn remove_ephemeral(&self, instance_id: u64) {
        self.ephemeral
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&instance_id);
    }

    fn clone_arc_for_thread(&self) -> Self {
        Self {
            data_dir_override: self.data_dir_override.clone(),
            allow_network: self.allow_network,
            init_timeout: self.init_timeout,
            listener: self.listener.clone(),
            log_cb: self.log_cb.clone(),
            sessions: self.sessions.clone(),
            ephemeral: self.ephemeral.clone(),
            installing: self.installing.clone(),
            is_owner: false,
        }
    }

    // ---------- Agent 清单与安装命令 ----------

    pub fn agents(&self, refresh: bool) -> Vec<Agent> {
        // 平时只读本地：启动客户端、断网时都不等网络。只有明确要刷新时才联网
        registry::list_agents(&self.data_dir(), refresh, self.allow_network && refresh)
    }

    pub fn install(
        &self,
        id: &str,
        on_progress: impl Fn(Progress) + Send + Sync + 'static,
    ) -> Result<Agent, String> {
        let in_use = self.in_use_install_dirs();
        crate::install::install_agent(
            &self.data_dir(),
            self.installing.clone(),
            &in_use,
            id,
            self.allow_network,
            on_progress,
        )
    }

    pub fn uninstall(&self, id: &str) -> Result<(), String> {
        let in_use = self.in_use_install_dirs();
        crate::install::uninstall_agent(&self.data_dir(), &self.installing, &in_use, id)
    }

    pub fn enable(&self, id: &str, on: bool) -> Result<(), String> {
        registry::set_enabled(&self.data_dir(), id, on)
    }

    pub fn set_trust(&self, id: &str, on: bool) -> Result<(), String> {
        registry::set_trust(&self.data_dir(), id, on)?;
        if on {
            self.approve_pending_permissions(id);
        }
        Ok(())
    }

    fn approve_pending_permissions(&self, agent_id: &str) {
        let target_sessions: Vec<Arc<LiveSession>> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|s| !s.is_ephemeral && s.agent_id == agent_id)
            .cloned()
            .collect();

        let mut to_answer: Vec<(String, String, String)> = Vec::new();
        for sess in target_sessions {
            if sess.phase() == Phase::Closed {
                continue;
            }
            let asks = sess.pending_asks.lock().unwrap_or_else(|e| e.into_inner());
            for ask in asks.iter() {
                if ask.method != "session/request_permission" {
                    continue;
                }
                if let Some(opt) = ask
                    .event
                    .get("params")
                    .and_then(pick_auto_permission_option)
                {
                    to_answer.push((sess.chat_id.clone(), ask.req.clone(), opt.option_id));
                }
            }
        }

        for (chat_id, req, option_id) in to_answer {
            if let Err(err) = self.answer(&chat_id, &req, permission_selected_result(&option_id)) {
                self.log_diag("ACP_AUTO", &err);
            }
        }
    }

    pub fn set_env(&self, id: &str, env: Vec<(String, String)>) -> Result<(), String> {
        registry::set_env(&self.data_dir(), id, env)
    }

    pub fn custom(&self, agent: CustomAgentInput) -> Result<Agent, String> {
        registry::upsert_custom_agent(&self.data_dir(), agent)
    }

    pub fn remove_custom(&self, id: &str) -> Result<(), String> {
        let active = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .any(|s| s.agent_id == id && s.phase() != Phase::Closed);
        if active {
            return Err(tr!(
                "这个自定义 Agent 正在对话中使用，请先停止相关对话再删除",
                "This custom agent is currently in use; stop active chats first"
            ));
        }
        registry::remove_custom_agent(&self.data_dir(), id)
    }

    // ---------- 对话与会话命令 ----------

    pub fn listen(&self, sink: EventSink) {
        *self.listener.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
    }

    pub fn list(&self, root: &Path) -> Result<Vec<Chat>, String> {
        let main_root = resolve_main_root(root)?;
        Ok(store::list_chats(&main_root))
    }

    pub fn new_chat(&self, root: &Path, agent: &str, issue: Option<u64>) -> Result<Chat, String> {
        let main_root = resolve_main_root(root)?;
        store::create_chat(&main_root, agent, issue)
    }

    pub fn open_chat(&self, root: &Path, id: &str) -> Result<OpenChatResult, String> {
        let main_root = resolve_main_root(root)?;
        let mut chat = store::load_chat(&main_root, id)?;
        let (live, asks, live_can) = if let Some(sess) = self.get_session(id) {
            let _ = sess.flush_log();
            let (phase, live_can, live_ctx) = {
                let st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
                let can = st.caps_known.then(|| st.caps.to_can());
                (st.phase, can, st.context)
            };
            if let Some(ctx) = live_ctx {
                chat.context = ctx;
            }
            (
                phase.as_live_str().map(str::to_string),
                sess.current_asks(),
                live_can,
            )
        } else {
            (None, Vec::new(), None)
        };
        let can = live_can.or_else(|| registry::get_agent_caps(&self.data_dir(), &chat.agent));
        let events = store::read_chat_log(&main_root, id);
        Ok(OpenChatResult {
            chat,
            events,
            live,
            asks,
            can,
        })
    }

    pub fn rename_chat(&self, root: &Path, id: &str, title: &str) -> Result<Chat, String> {
        let main_root = resolve_main_root(root)?;
        let chat = store::rename_chat(&main_root, id, title)?;
        self.emit_chat(&chat);
        Ok(chat)
    }

    pub fn mark(
        &self,
        root: &Path,
        ids: Vec<String>,
        change: ChatMarkChange,
    ) -> Result<Vec<Chat>, String> {
        if let Some(status) = change.status.as_deref() {
            store::validate_chat_status(status)?;
        }
        let main_root = resolve_main_root(root)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let chat = store::mark_chat(&main_root, &id, &change)?;
            self.emit_chat(&chat);
            out.push(chat);
        }
        Ok(out)
    }

    pub fn search(&self, root: &Path, q: &str) -> Result<Vec<ChatSearchResult>, String> {
        let main_root = resolve_main_root(root)?;
        let live_sessions: Vec<Arc<LiveSession>> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect();
        for sess in live_sessions {
            let _ = sess.flush_log();
        }
        Ok(store::search_chats(&main_root, q))
    }

    pub fn delete_chat(&self, root: &Path, id: &str) -> Result<(), String> {
        validate_chat_id(id)?;
        self.stop(id);
        let main_root = resolve_main_root(root)?;
        store::delete_chat(&main_root, id)
    }

    pub fn start(&self, root: &Path, id: &str) -> Result<(), String> {
        if let Some(existing) = self.get_session(id) {
            match existing.phase() {
                Phase::Starting | Phase::Ready | Phase::Running => return Ok(()),
                Phase::NeedAuth | Phase::Closed => {
                    existing.kill_process();
                    self.remove_session_if_matches(id, existing.instance_id);
                }
            }
        }

        let main_root = resolve_main_root(root)?;
        let chat = store::load_chat(&main_root, id)?;
        let data_dir = self.data_dir();
        let spec = registry::resolve_launch_spec(&data_dir, &chat.agent, self.allow_network)?;

        let mut cmd = build_spawn_command(&spec.program, &spec.args, &main_root, &spec.env)?;
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let child = cmd.spawn().map_err(|e| {
            tr!(
                "无法启动 Agent（{prog}）：{e}。请检查程序是否存在且可运行。",
                "Failed to start agent ({prog}): {e}",
                prog = spec.program
            )
        })?;
        let managed = ManagedChild::wrap(child);
        let stdin = managed.take_stdin();
        let stdout = managed.take_stdout();

        let instance_id = INSTANCE_SEQ.fetch_add(1, Ordering::Relaxed);
        let session = Arc::new(LiveSession {
            instance_id,
            chat_id: chat.id.clone(),
            agent_id: chat.agent.clone(),
            main_root: main_root.clone(),
            data_dir,
            install_dir: spec.install_dir.clone(),
            launch_spec: spec,
            is_ephemeral: false,
            replay_tx: Mutex::new(None),
            state: (
                Mutex::new(LiveState {
                    phase: Phase::Starting,
                    session_id: chat.session.clone(),
                    caps: AgentCaps::default(),
                    caps_known: false,
                    opts: SessionOptionsState::default(),
                    closed_reason: None,
                    active_turn: false,
                    stopped_by_user: false,
                    how: String::new(),
                    turn_started_at: None,
                    context: None,
                    last_usage_chat_emit: None,
                    last_model: chat.model.clone(),
                }),
                Condvar::new(),
            ),
            stdin: Mutex::new(stdin),
            pending_rpcs: Mutex::new(HashMap::new()),
            pending_asks: Mutex::new(Vec::new()),
            next_rpc_id: AtomicU64::new(1),
            next_ask_seq: AtomicU64::new(1),
            suppress_load_replay: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            log_writer: Mutex::new(ChatLogWriter::new(store::chat_log_path(&main_root, id))),
            child: managed,
        });

        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(chat.id.clone(), session.clone());

        self.emit_raw(&chat.id, state_event("starting", "", None, "", false, &[]));

        // 读取线程
        let mgr_rd = self.clone_arc_for_thread();
        let sess_rd = session.clone();
        thread::Builder::new()
            .name(format!("vibec-acp-rd-{instance_id}"))
            .spawn(move || reader_loop(mgr_rd, sess_rd, stdout))
            .map_err(|e| {
                session.kill_process();
                self.remove_session_if_matches(&chat.id, instance_id);
                tr!(
                    "创建读取线程失败：{e}",
                    "Failed to spawn reader thread: {e}"
                )
            })?;

        // 握手与建会话线程
        let mgr_init = self.clone_arc_for_thread();
        let sess_init = session.clone();
        let prev_session = chat.session;
        thread::Builder::new()
            .name(format!("vibec-acp-init-{instance_id}"))
            .spawn(move || handshake_and_setup(mgr_init, sess_init, prev_session))
            .map_err(|e| {
                session.kill_process();
                self.remove_session_if_matches(&chat.id, instance_id);
                tr!("创建握手线程失败：{e}", "Failed to spawn init thread: {e}")
            })?;

        Ok(())
    }

    pub fn send(&self, root: &Path, id: &str, blocks: Vec<Value>) -> Result<(), String> {
        let sess = match self.get_session(id) {
            Some(s) if s.phase() != Phase::Closed => s,
            _ => {
                self.start(root, id)?;
                self.get_session(id).ok_or_else(|| {
                    tr!(
                        "会话启动后立即退出了",
                        "Session exited immediately after start"
                    )
                })?
            }
        };

        let phase = sess.wait_until_not_starting(self.init_timeout + Duration::from_secs(5));
        match phase {
            Phase::Ready => {}
            Phase::Running => {
                return Err(tr!(
                    "上一轮对话还没结束，请等它完成或先停止",
                    "Previous turn is still running"
                ));
            }
            Phase::NeedAuth => {
                return Err(tr!(
                    "请先登录这个 Agent 再发送消息",
                    "Please sign in to this agent before sending messages"
                ));
            }
            Phase::Starting => {
                return Err(tr!(
                    "Agent 还在启动中，请稍候再试",
                    "Agent is still starting; please try again shortly"
                ));
            }
            Phase::Closed => {
                let reason = sess
                    .state
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .closed_reason
                    .clone()
                    .unwrap_or_default();
                return Err(if reason.is_empty() {
                    tr!(
                        "Agent 连接已断开，请重新启动会话",
                        "Agent connection is closed"
                    )
                } else {
                    reason
                });
            }
        }

        // 先保存图片并构造发给 Agent 与落盘的两套 blocks
        let (prompt_blocks, log_blocks) =
            prepare_user_blocks(&sess.main_root, &sess.chat_id, blocks)?;
        // 读分支失败就留空，不能因为 git 问题发不出去
        let branch = current_branch(&sess.main_root);

        let (session_id, model_name) = {
            let (lock, cvar) = &sess.state;
            let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
            if st.phase != Phase::Ready {
                return Err(tr!(
                    "当前会话状态不允许发送消息",
                    "Session is not ready to accept messages"
                ));
            }
            let model_name = st.opts.current_model_name();
            st.phase = Phase::Running;
            st.active_turn = true;
            st.turn_started_at = Some(Instant::now());
            if !model_name.is_empty() {
                st.last_model = model_name.clone();
            }
            cvar.notify_all();
            (st.session_id.clone(), model_name)
        };

        let now = now_ms();
        let user_ev = json!({
            "k": "user",
            "t": now,
            "blocks": log_blocks,
        });
        let turn_start_ev = json!({
            "k": "turn",
            "t": now,
            "state": "start",
            "model": model_name,
        });
        self.emit_and_log(&sess, user_ev, true);
        self.emit_and_log(&sess, turn_start_ev, true);

        let auto_title = store::extract_first_line_title(&log_blocks);
        let _ = self.edit_and_emit_chat(&sess.main_root, &sess.chat_id, |chat| {
            if chat.turns == 0 && !chat.named && chat.issue.is_none() {
                if let Some(title) = &auto_title {
                    chat.title = title.clone();
                }
            }
            chat.turns = chat.turns.saturating_add(1);
            chat.updated = now;
            chat.status = "doing".to_string();
            chat.branch = branch.clone();
            if !model_name.is_empty() {
                chat.model = model_name.clone();
            }
        });

        let prompt_params = json!({
            "sessionId": session_id,
            "prompt": prompt_blocks,
        });
        let (rpc_id, rx) = match sess.send_rpc_begin("session/prompt", prompt_params) {
            Ok(pair) => pair,
            Err(err) => {
                finish_turn_error(&self.clone_arc_for_thread(), &sess, err);
                return Ok(());
            }
        };

        // 后台等待这一轮结束（不设总时限）
        let mgr_turn = self.clone_arc_for_thread();
        let sess_turn = sess.clone();
        thread::Builder::new()
            .name(format!("vibec-acp-turn-{}", sess.instance_id))
            .spawn(move || {
                let _ = rpc_id;
                match rx.recv() {
                    Ok(Ok(result)) => finish_turn_ok(&mgr_turn, &sess_turn, result),
                    Ok(Err(err)) => finish_turn_error(&mgr_turn, &sess_turn, err),
                    Err(_) => {
                        let reason = sess_turn
                            .state
                            .0
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .closed_reason
                            .clone()
                            .unwrap_or_else(|| tr!("Agent 进程已退出", "Agent process exited"));
                        finish_turn_error(&mgr_turn, &sess_turn, RpcError::Local(reason));
                    }
                }
            })
            .map_err(|e| tr!("创建对话线程失败：{e}", "Failed to spawn turn thread: {e}"))?;

        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let Some(sess) = self.get_session(id) else {
            return Ok(());
        };
        let session_id = sess
            .state
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .session_id
            .clone();
        if !session_id.is_empty() {
            let _ = sess.write_json(&json!({
                "jsonrpc": "2.0",
                "method": "session/cancel",
                "params": { "sessionId": session_id },
            }));
        }
        sess.cancel_all_asks(self);
        Ok(())
    }

    pub fn option(&self, id: &str, option: &str, value: Value) -> Result<(), String> {
        let sess = self
            .get_session(id)
            .ok_or_else(|| tr!("对话还没启动", "Chat session is not running"))?;
        let phase = sess.wait_until_not_starting(self.init_timeout);
        if !matches!(phase, Phase::Ready | Phase::Running) {
            return Err(tr!(
                "当前会话状态无法修改选项",
                "Cannot change option in current session state"
            ));
        }

        let (session_id, has_native, is_bool, has_legacy_modes, has_legacy_models) = {
            let st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
            (
                st.session_id.clone(),
                st.opts.has_native_config_options,
                st.opts.option_is_boolean(option) || value.is_boolean(),
                st.opts.has_legacy_modes,
                st.opts.has_legacy_models,
            )
        };

        let result = if option == "mode" && has_legacy_modes {
            let mode_id = value
                .as_str()
                .ok_or_else(|| tr!("模式值必须是字符串", "Mode value must be a string"))?;
            sess.call_rpc(
                "session/set_mode",
                json!({ "sessionId": session_id, "modeId": mode_id }),
                Some(OPTION_TIMEOUT),
            )
            .map_err(|e| e.display_text())?
        } else if has_native {
            let mut params = json!({
                "sessionId": session_id,
                "configId": option,
                "value": value,
            });
            if is_bool {
                params["type"] = Value::String("boolean".to_string());
            }
            sess.call_rpc("session/set_config_option", params, Some(OPTION_TIMEOUT))
                .map_err(|e| e.display_text())?
        } else if option == "model" && has_legacy_models {
            let model_id = value
                .as_str()
                .ok_or_else(|| tr!("模型值必须是字符串", "Model value must be a string"))?;
            sess.call_rpc(
                "session/set_model",
                json!({ "sessionId": session_id, "modelId": model_id }),
                Some(OPTION_TIMEOUT),
            )
            .map_err(|e| e.display_text())?
        } else {
            return Err(tr!(
                "当前 Agent 不支持选项：{option}",
                "Option not supported by this agent: {option}"
            ));
        };

        let (snapshot, changed_model) = {
            let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(arr) = result.get("configOptions").and_then(Value::as_array) {
                st.opts.update_from_config_options(arr);
            } else {
                st.opts.apply_local_value(option, &value);
            }
            let model_name = st.opts.current_model_name();
            let changed_model = if !model_name.is_empty() && model_name != st.last_model {
                st.last_model = model_name.clone();
                Some(model_name)
            } else {
                None
            };
            (st.opts.options.clone(), changed_model)
        };

        let opts_ev = json!({
            "k": "opts",
            "t": now_ms(),
            "options": snapshot,
        });
        self.emit_and_log(&sess, opts_ev, true);
        if let Some(model_name) = changed_model {
            let _ = self.edit_if_and_emit_chat(&sess.main_root, &sess.chat_id, |chat| {
                if chat.model != model_name {
                    chat.model = model_name.clone();
                    true
                } else {
                    false
                }
            });
        }
        let _ = registry::save_default_option(&sess.data_dir, &sess.agent_id, option, value);
        Ok(())
    }

    pub fn answer(&self, id: &str, req: &str, result: Value) -> Result<(), String> {
        let sess = self
            .get_session(id)
            .ok_or_else(|| tr!("对话已关闭，无法回答询问", "Chat session is closed"))?;
        let ask = {
            let mut asks = sess.pending_asks.lock().unwrap_or_else(|e| e.into_inner());
            let Some(pos) = asks.iter().position(|a| a.req == req) else {
                return Err(tr!(
                    "这条询问已经处理或取消了",
                    "This request has already been answered or cancelled"
                ));
            };
            asks.remove(pos)
        };
        sess.write_json(&json!({
            "jsonrpc": "2.0",
            "id": ask.raw_id,
            "result": result,
        }))?;
        let answered = json!({
            "k": "answered",
            "t": now_ms(),
            "req": req,
            "result": result,
        });
        self.emit_and_log(&sess, answered, true);
        Ok(())
    }

    pub fn login(&self, id: &str, method_id: &str) -> Result<Option<TerminalCommand>, String> {
        let sess = self.get_session(id).ok_or_else(|| {
            tr!(
                "对话还没启动，请先打开对话再登录",
                "Chat session is not started"
            )
        })?;
        let (method_obj, prev_session, phase) = {
            let st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
            let found = st
                .caps
                .auth_methods
                .iter()
                .find(|m| m.get("id").and_then(Value::as_str) == Some(method_id))
                .cloned();
            (found, st.session_id.clone(), st.phase)
        };

        let method = method_obj.ok_or_else(|| {
            tr!(
                "找不到指定的登录方式：{method_id}",
                "Unknown auth method: {method_id}"
            )
        })?;
        let kind = method
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("agent");

        if kind == "terminal" {
            let cmd = build_terminal_login_command(&sess.launch_spec, &method)?;
            // 终端登录后需要重新拉起并初始化，先停掉当前未登录进程
            self.stop(id);
            return Ok(Some(cmd));
        }

        sess.call_rpc(
            "authenticate",
            json!({ "methodId": method_id }),
            Some(AUTH_TIMEOUT),
        )
        .map_err(|e| {
            tr!(
                "登录失败：{msg}",
                "Authentication failed: {msg}",
                msg = e.display_text()
            )
        })?;

        if phase == Phase::NeedAuth {
            sess.set_phase(Phase::Starting);
            let mgr_setup = self.clone_arc_for_thread();
            let sess_setup = sess.clone();
            setup_session_and_defaults(&mgr_setup, &sess_setup, prev_session);
        }
        Ok(None)
    }

    pub fn stop(&self, id: &str) {
        let removed = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        let Some(sess) = removed else {
            return;
        };
        {
            let (lock, cvar) = &sess.state;
            let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
            st.stopped_by_user = true;
            st.phase = Phase::Closed;
            st.closed_reason = Some(tr!("已停止", "Stopped"));
            cvar.notify_all();
        }
        sess.fail_all_rpcs(&tr!("会话已停止", "Session stopped"));
        sess.cancel_all_asks(self);
        sess.kill_process();
        let _ = sess.flush_log();
    }

    pub fn fork(&self, root: &Path, id: &str, turn: Option<u32>) -> Result<Chat, String> {
        let main_root = resolve_main_root(root)?;
        let orig_chat = store::load_chat(&main_root, id)?;

        let sess = match self.get_session(id) {
            Some(s) if s.phase() == Phase::Running => {
                return Err(tr!(
                    "这个对话正在回复中，请先等它做完或停止后再分叉",
                    "This chat is still running; wait for it to finish or stop it before forking"
                ));
            }
            Some(s) if matches!(s.phase(), Phase::Starting | Phase::Ready) => s,
            _ => {
                self.start(root, id)?;
                self.get_session(id).ok_or_else(|| {
                    tr!(
                        "会话启动后立即退出了",
                        "Session exited immediately after start"
                    )
                })?
            }
        };

        let phase = sess.wait_until_not_starting(self.init_timeout + Duration::from_secs(5));
        match phase {
            Phase::Ready => {}
            Phase::Running => {
                return Err(tr!(
                    "这个对话正在回复中，请先等它做完或停止后再分叉",
                    "This chat is still running; wait for it to finish or stop it before forking"
                ));
            }
            Phase::NeedAuth => {
                return Err(tr!(
                    "请先登录这个 Agent 再分叉对话",
                    "Please sign in to this agent before forking"
                ));
            }
            Phase::Starting => {
                return Err(tr!(
                    "Agent 还在启动中，请稍候再试",
                    "Agent is still starting; please try again shortly"
                ));
            }
            Phase::Closed => {
                let reason = sess
                    .state
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .closed_reason
                    .clone()
                    .unwrap_or_default();
                return Err(if reason.is_empty() {
                    tr!(
                        "Agent 连接已断开，无法分叉对话",
                        "Agent connection is closed"
                    )
                } else {
                    reason
                });
            }
        }

        let (session_id, caps) = {
            let st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
            (st.session_id.clone(), st.caps.clone())
        };
        if !caps.supports_fork {
            return Err(tr!(
                "当前 Agent 不支持分叉会话",
                "This agent does not support forking sessions"
            ));
        }

        let _ = sess.flush_log();
        let plan = store::prepare_fork_plan(&main_root, id, turn)?;
        let cwd_str = crate::util::normalize_slash(&main_root);
        let mut params = json!({
            "sessionId": session_id,
            "cwd": cwd_str,
            "mcpServers": [],
        });
        if let Some(meta_fork) = &plan.meta_fork {
            params["_meta"] = json!({
                "jetbrains": {
                    "air": {
                        "fork": meta_fork,
                    }
                }
            });
        }

        let resp = sess
            .call_rpc("session/fork", params, Some(self.init_timeout))
            .map_err(|e| {
                tr!(
                    "分叉会话失败：{msg}",
                    "Failed to fork session: {msg}",
                    msg = e.display_text()
                )
            })?;
        let new_session_id = resp
            .get("sessionId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if new_session_id.is_empty() {
            return Err(tr!(
                "Agent 没有返回新的会话编号",
                "Agent did not return a new sessionId"
            ));
        }

        if caps.supports_close {
            let _ = sess.call_rpc(
                "session/close",
                json!({ "sessionId": new_session_id }),
                Some(CLOSE_FORK_TIMEOUT),
            );
        }

        let new_chat = store::create_forked_chat(&main_root, &orig_chat, &plan, new_session_id)?;
        self.emit_chat(&new_chat);
        Ok(new_chat)
    }

    pub fn sessions(&self, root: &Path, agent_id: &str) -> Result<Vec<RemoteSession>, String> {
        let main_root = resolve_main_root(root)?;
        let cwd_str = crate::util::normalize_slash(&main_root);
        let guard = self.spawn_ephemeral_session(&main_root, agent_id)?;
        if !guard.caps.supports_list {
            return Err(tr!(
                "当前 Agent 不支持列出历史会话",
                "This agent does not support listing sessions"
            ));
        }

        let known_map: HashMap<String, String> = store::list_chats(&main_root)
            .into_iter()
            .filter(|c| c.agent == agent_id && !c.session.is_empty())
            .map(|c| (c.session, c.id))
            .collect();

        let mut out = Vec::new();
        let mut seen_sessions = HashSet::new();
        let mut cursor: Option<String> = None;

        for _ in 0..MAX_LIST_PAGES {
            let mut params = json!({ "cwd": cwd_str });
            if let Some(c) = &cursor {
                params["cursor"] = Value::String(c.clone());
            }
            let resp = guard
                .sess
                .call_rpc("session/list", params, Some(self.init_timeout))
                .map_err(|err| {
                    if err.is_auth() {
                        tr!(
                            "需要先登录这个 Agent 才能查看历史会话：{msg}",
                            "Sign in to this agent to list sessions: {msg}",
                            msg = err.display_text()
                        )
                    } else {
                        tr!(
                            "列出历史会话失败：{msg}",
                            "Failed to list sessions: {msg}",
                            msg = err.display_text()
                        )
                    }
                })?;

            if let Some(list) = resp.get("sessions").and_then(Value::as_array) {
                for item in list {
                    let Some(sid) = item
                        .get("sessionId")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    // 没有这一项的，当它自己已经按目录筛过；写了却是空的，不知道属于谁，不要
                    if let Some(item_cwd) = item.get("cwd").and_then(Value::as_str) {
                        if !paths_same_dir(item_cwd, &cwd_str) {
                            continue;
                        }
                    }
                    if !seen_sessions.insert(sid.to_string()) {
                        continue;
                    }
                    let title = item
                        .get("title")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("")
                        .to_string();
                    let updated = item
                        .get("updatedAt")
                        .and_then(|v| v.as_str().and_then(parse_iso8601_ms).or_else(|| v.as_i64()))
                        .unwrap_or(0);
                    let known = known_map.get(sid).cloned();
                    out.push(RemoteSession {
                        session: sid.to_string(),
                        title,
                        updated,
                        known,
                    });
                    if out.len() >= MAX_LIST_SESSIONS {
                        break;
                    }
                }
            }
            if out.len() >= MAX_LIST_SESSIONS {
                break;
            }
            let next = resp
                .get("nextCursor")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            match next {
                Some(next_cur) if cursor.as_deref() != Some(next_cur.as_str()) => {
                    cursor = Some(next_cur);
                }
                _ => break,
            }
        }

        out.sort_by_key(|b| std::cmp::Reverse(b.updated));
        Ok(out)
    }

    pub fn import_sessions(
        &self,
        root: &Path,
        agent_id: &str,
        items: Vec<ImportSessionItem>,
        on_progress: impl Fn(ImportProgress),
    ) -> Result<ImportResult, String> {
        let main_root = resolve_main_root(root)?;
        let cwd_str = crate::util::normalize_slash(&main_root);
        let total = items.len();
        if total == 0 {
            return Ok(ImportResult {
                done: Vec::new(),
                failed: Vec::new(),
            });
        }

        let mut known_map: HashMap<String, Chat> = HashMap::new();
        for chat in store::list_chats(&main_root) {
            if chat.agent == agent_id && !chat.session.is_empty() {
                known_map.entry(chat.session.clone()).or_insert(chat);
            }
        }

        let need_spawn = items
            .iter()
            .any(|it| !it.session.trim().is_empty() && !known_map.contains_key(it.session.trim()));
        let guard = if need_spawn {
            let g = self.spawn_ephemeral_session(&main_root, agent_id)?;
            if !g.caps.supports_load {
                return Err(tr!(
                    "当前 Agent 不支持加载历史会话，无法导入",
                    "This agent does not support loading sessions and cannot be imported"
                ));
            }
            Some(g)
        } else {
            None
        };

        let mut done = Vec::new();
        let mut failed = Vec::new();
        for (idx, item) in items.iter().enumerate() {
            let sid = item.session.trim();
            if sid.is_empty() {
                failed.push(ImportFailed {
                    session: String::new(),
                    error: tr!("会话编号为空", "Session ID is empty"),
                });
            } else if let Some(existing) = known_map.get(sid) {
                done.push(existing.clone());
            } else if let Some(g) = guard.as_ref() {
                match import_one_session(
                    &g.sess,
                    self.init_timeout,
                    &main_root,
                    agent_id,
                    &cwd_str,
                    item,
                ) {
                    Ok(chat) => {
                        self.emit_chat(&chat);
                        known_map.insert(sid.to_string(), chat.clone());
                        done.push(chat);
                    }
                    Err(error) => {
                        failed.push(ImportFailed {
                            session: sid.to_string(),
                            error,
                        });
                    }
                }
            }
            on_progress(ImportProgress {
                done: idx + 1,
                total,
            });
        }

        Ok(ImportResult { done, failed })
    }

    fn spawn_ephemeral_session(
        &self,
        main_root: &Path,
        agent_id: &str,
    ) -> Result<EphemeralGuard, String> {
        let data_dir = self.data_dir();
        let spec = registry::resolve_launch_spec(&data_dir, agent_id, self.allow_network)?;
        let mut cmd = build_spawn_command(&spec.program, &spec.args, main_root, &spec.env)?;
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let child = cmd.spawn().map_err(|e| {
            tr!(
                "无法启动 Agent（{prog}）：{e}。请检查程序是否存在且可运行。",
                "Failed to start agent ({prog}): {e}",
                prog = spec.program
            )
        })?;
        let managed = ManagedChild::wrap(child);
        let stdin = managed.take_stdin();
        let stdout = managed.take_stdout();

        let instance_id = INSTANCE_SEQ.fetch_add(1, Ordering::Relaxed);
        let sess = Arc::new(LiveSession {
            instance_id,
            chat_id: String::new(),
            agent_id: agent_id.to_string(),
            main_root: main_root.to_path_buf(),
            data_dir: data_dir.clone(),
            install_dir: spec.install_dir.clone(),
            launch_spec: spec,
            is_ephemeral: true,
            replay_tx: Mutex::new(None),
            state: (
                Mutex::new(LiveState {
                    phase: Phase::Starting,
                    session_id: String::new(),
                    caps: AgentCaps::default(),
                    caps_known: false,
                    opts: SessionOptionsState::default(),
                    closed_reason: None,
                    active_turn: false,
                    stopped_by_user: false,
                    how: String::new(),
                    turn_started_at: None,
                    context: None,
                    last_usage_chat_emit: None,
                    last_model: String::new(),
                }),
                Condvar::new(),
            ),
            stdin: Mutex::new(stdin),
            pending_rpcs: Mutex::new(HashMap::new()),
            pending_asks: Mutex::new(Vec::new()),
            next_rpc_id: AtomicU64::new(1),
            next_ask_seq: AtomicU64::new(1),
            suppress_load_replay: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            log_writer: Mutex::new(ChatLogWriter::new(PathBuf::new())),
            child: managed,
        });

        self.ephemeral
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(instance_id, sess.clone());

        let mut guard = EphemeralGuard {
            mgr: self.clone_arc_for_thread(),
            sess: sess.clone(),
            caps: AgentCaps::default(),
        };

        let mgr_rd = self.clone_arc_for_thread();
        let sess_rd = sess.clone();
        thread::Builder::new()
            .name(format!("vibec-acp-tmp-rd-{instance_id}"))
            .spawn(move || reader_loop(mgr_rd, sess_rd, stdout))
            .map_err(|e| {
                tr!(
                    "创建读取线程失败：{e}",
                    "Failed to spawn reader thread: {e}"
                )
            })?;

        let init_val = sess
            .call_rpc("initialize", initialize_params(), Some(self.init_timeout))
            .map_err(|err| {
                let tail = sess.child.stderr_tail().tail();
                append_stderr(
                    &tr!(
                        "握手失败：{e}",
                        "Handshake failed: {e}",
                        e = err.display_text()
                    ),
                    &tail,
                )
            })?;

        let caps = AgentCaps::from_initialize_result(&init_val);
        let _ = registry::save_agent_caps(&data_dir, agent_id, caps.to_can());
        {
            let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
            st.caps = caps.clone();
            st.caps_known = true;
            st.phase = Phase::Ready;
        }

        guard.caps = caps;
        Ok(guard)
    }

    pub fn kill_all(&self) {
        let all: Vec<Arc<LiveSession>> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .map(|(_, s)| s)
            .collect();
        for sess in all {
            {
                let (lock, cvar) = &sess.state;
                let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                st.stopped_by_user = true;
                st.phase = Phase::Closed;
                cvar.notify_all();
            }
            sess.fail_all_rpcs(&tr!("客户端已关闭会话", "Client closed session"));
            sess.kill_process();
            let _ = sess.flush_log();
        }

        let temps: Vec<Arc<LiveSession>> = self
            .ephemeral
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .map(|(_, s)| s)
            .collect();
        for sess in temps {
            {
                let (lock, cvar) = &sess.state;
                let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                st.stopped_by_user = true;
                st.phase = Phase::Closed;
                cvar.notify_all();
            }
            sess.fail_all_rpcs(&tr!("客户端已关闭会话", "Client closed session"));
            sess.kill_process();
        }
    }
}

struct EphemeralGuard {
    mgr: AcpManager,
    sess: Arc<LiveSession>,
    caps: AgentCaps,
}

impl Drop for EphemeralGuard {
    fn drop(&mut self) {
        self.mgr.remove_ephemeral(self.sess.instance_id);
        {
            let (lock, cvar) = &self.sess.state;
            let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
            st.stopped_by_user = true;
            st.phase = Phase::Closed;
            cvar.notify_all();
        }
        self.sess
            .fail_all_rpcs(&tr!("临时会话已关闭", "Temporary session closed"));
        self.sess.kill_process();
    }
}

struct ReplayClearGuard<'a>(&'a LiveSession);

impl Drop for ReplayClearGuard<'_> {
    fn drop(&mut self) {
        *self.0.replay_tx.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn import_one_session(
    sess: &Arc<LiveSession>,
    timeout: Duration,
    main_root: &Path,
    agent_id: &str,
    cwd_str: &str,
    item: &ImportSessionItem,
) -> Result<Chat, String> {
    let sid = item.session.trim();
    let (tx, rx) = mpsc::channel::<Value>();
    *sess.replay_tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    let _clear = ReplayClearGuard(sess);

    let (_rpc_id, resp_rx) = sess
        .send_rpc_begin(
            "session/load",
            json!({
                "sessionId": sid,
                "cwd": cwd_str,
                "mcpServers": [],
            }),
        )
        .map_err(|err| err.display_text())?;

    let mut updates = Vec::new();
    let mut rpc_res: Option<Result<Value, RpcError>> = None;
    let mut last_activity = Instant::now();

    loop {
        while let Ok(u) = rx.try_recv() {
            updates.push(u);
            last_activity = Instant::now();
        }

        if rpc_res.is_none() {
            match resp_rx.try_recv() {
                Ok(res) => {
                    rpc_res = Some(res);
                    last_activity = Instant::now();
                    if let Some(Err(err)) = &rpc_res {
                        return Err(format_import_rpc_err(err));
                    }
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err(tr!(
                        "Agent 进程已退出，没有回应 session/load",
                        "Agent exited before replying to session/load"
                    ));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(u) => {
                    updates.push(u);
                    last_activity = Instant::now();
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if last_activity.elapsed() >= timeout {
                        return Err(tr!(
                            "等待 Agent 导入会话超时（{secs} 秒）",
                            "Timed out importing session after {secs}s",
                            secs = timeout.as_secs()
                        ));
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            // 响应已到达：连续 300ms 无新 update 才认为重放结束
            let elapsed = last_activity.elapsed();
            if elapsed >= IMPORT_IDLE_AFTER_REPLY {
                break;
            }
            let wait = (IMPORT_IDLE_AFTER_REPLY - elapsed).min(Duration::from_millis(40));
            match rx.recv_timeout(wait) {
                Ok(u) => {
                    updates.push(u);
                    last_activity = Instant::now();
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if last_activity.elapsed() >= IMPORT_IDLE_AFTER_REPLY {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    if let Some(Err(err)) = rpc_res {
        return Err(format_import_rpc_err(&err));
    }

    write_imported_chat(main_root, agent_id, item, updates)
}

fn format_import_rpc_err(err: &RpcError) -> String {
    if err.is_auth() {
        tr!(
            "需要先登录这个 Agent 才能导入会话：{msg}",
            "Sign in to this agent before importing sessions: {msg}",
            msg = err.display_text()
        )
    } else {
        err.display_text()
    }
}

fn extract_update_timestamp(update: &Value) -> Option<i64> {
    let candidates = [
        update.get("timestamp"),
        update.get("_meta").and_then(|m| m.get("timestamp")),
        update.get("_meta").and_then(|m| m.get("ts")),
        update.get("_meta").and_then(|m| m.get("time")),
        update.get("_meta").and_then(|m| m.get("createdAt")),
    ];
    for c in candidates.into_iter().flatten() {
        if let Some(s) = c.as_str() {
            if let Some(ms) = parse_iso8601_ms(s) {
                return Some(ms);
            }
        } else if let Some(n) = c.as_i64() {
            if n > 0 {
                // 兼容秒级时间戳
                return Some(if n < 10_000_000_000 { n * 1000 } else { n });
            }
        }
    }
    None
}

struct ImportTurnState<'a> {
    main_root: &'a Path,
    chat_id: &'a str,
    writer: ChatLogWriter,
    pending_blocks: Vec<Value>,
    pending_user_t: i64,
    first_title: Option<String>,
    turns: u32,
    in_turn: bool,
}

impl ImportTurnState<'_> {
    fn flush_user_turn(&mut self) -> Result<(), String> {
        if self.pending_blocks.is_empty() {
            return Ok(());
        }
        let raw_blocks = std::mem::take(&mut self.pending_blocks);
        let (_, log_blocks) = prepare_user_blocks(self.main_root, self.chat_id, raw_blocks)?;
        if self.first_title.is_none() {
            self.first_title = store::extract_first_line_title(&log_blocks);
        }
        if let Some(err) = self.writer.push(&json!({
            "k": "user",
            "t": self.pending_user_t,
            "blocks": log_blocks,
        })) {
            return Err(err);
        }
        if let Some(err) = self.writer.push(&json!({
            "k": "turn",
            "t": self.pending_user_t,
            "state": "start",
        })) {
            return Err(err);
        }
        self.turns = self.turns.saturating_add(1);
        self.in_turn = true;
        Ok(())
    }
}

fn write_imported_chat(
    main_root: &Path,
    agent_id: &str,
    item: &ImportSessionItem,
    updates: Vec<Value>,
) -> Result<Chat, String> {
    vibec_flow::ensure_gitignore(main_root)?;
    let new_id = store::next_chat_id(now_ms());
    let new_dir = store::chat_dir(main_root, &new_id);
    fs::create_dir_all(&new_dir).map_err(|e| {
        tr!(
            "创建导入对话目录失败：{e}",
            "Failed to create import chat dir: {e}"
        )
    })?;
    let guard = TempDirGuard::new(new_dir);

    let fallback_t = item.updated;
    let mut last_t = fallback_t;
    let mut model = String::new();
    let mut opts = SessionOptionsState::default();
    let (turns, first_title) = {
        let mut st = ImportTurnState {
            main_root,
            chat_id: &new_id,
            writer: ChatLogWriter::new(store::chat_log_path(main_root, &new_id)),
            pending_blocks: Vec::new(),
            pending_user_t: fallback_t,
            first_title: None,
            turns: 0,
            in_turn: false,
        };
        for mut update in updates {
            let ev_t = extract_update_timestamp(&update).unwrap_or(fallback_t);
            let kind = update
                .get("sessionUpdate")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            if kind == "user_message_chunk" {
                if st.in_turn {
                    if let Some(err) = st.writer.push(&json!({
                        "k": "turn",
                        "t": last_t,
                        "state": "end",
                        "stop": "end_turn",
                        "usage": Value::Null,
                        "error": Value::Null,
                    })) {
                        return Err(err);
                    }
                    st.in_turn = false;
                }
                if st.pending_blocks.is_empty() {
                    st.pending_user_t = ev_t;
                }
                if let Some(content) = update.get("content") {
                    push_imported_user_block(&mut st.pending_blocks, content);
                }
                last_t = ev_t;
                continue;
            }

            if !st.pending_blocks.is_empty() {
                st.flush_user_turn()?;
            }

            if kind == "config_option_update" {
                if let Some(arr) = update.get("configOptions").and_then(Value::as_array) {
                    opts.update_from_config_options(arr);
                    let m = opts.current_model_name();
                    if !m.is_empty() {
                        model = m;
                    }
                }
            }

            truncate_tool_update(&mut update);
            if let Some(err) = st.writer.push(&json!({
                "k": "up",
                "t": ev_t,
                "u": update,
            })) {
                return Err(err);
            }
            last_t = ev_t;
        }

        if !st.pending_blocks.is_empty() {
            st.flush_user_turn()?;
        }
        if st.in_turn {
            if let Some(err) = st.writer.push(&json!({
                "k": "turn",
                "t": last_t,
                "state": "end",
                "stop": "end_turn",
                "usage": Value::Null,
                "error": Value::Null,
            })) {
                return Err(err);
            }
        }
        if let Some(err) = st.writer.flush() {
            return Err(err);
        }
        (st.turns, st.first_title)
    };

    let trimmed_title = item.title.trim();
    let title = if !trimmed_title.is_empty() {
        trimmed_title.chars().take(120).collect()
    } else {
        first_title.unwrap_or_else(|| tr!("新对话", "New chat"))
    };

    let chat = Chat {
        id: new_id,
        agent: agent_id.to_string(),
        title,
        issue: None,
        created: fallback_t,
        updated: fallback_t,
        session: item.session.trim().to_string(),
        turns,
        status: "review".to_string(),
        pinned: 0,
        ended: fallback_t,
        seen: fallback_t,
        model,
        branch: String::new(),
        tokens: ChatTokens::default(),
        context: ChatContext::default(),
        spent: 0,
        from: None,
        source: "import".to_string(),
        named: false,
    };
    store::save_chat(main_root, &chat)?;
    let _ = guard.defuse();
    Ok(chat)
}

fn push_imported_user_block(blocks: &mut Vec<Value>, content: &Value) {
    let btype = content.get("type").and_then(Value::as_str).unwrap_or("");
    if !matches!(btype, "text" | "image" | "resource_link") {
        return;
    }
    if btype == "text" {
        let text = content.get("text").and_then(Value::as_str).unwrap_or("");
        if let Some(last) = blocks.last_mut() {
            if last.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(prev) = last.get("text").and_then(Value::as_str).map(str::to_string) {
                    if let Some(obj) = last.as_object_mut() {
                        obj.insert("text".to_string(), Value::String(format!("{prev}{text}")));
                        return;
                    }
                }
            }
        }
    }
    blocks.push(content.clone());
}

impl Drop for AcpManager {
    fn drop(&mut self) {
        if self.is_owner {
            self.kill_all();
        }
    }
}

fn handshake_and_setup(mgr: AcpManager, sess: Arc<LiveSession>, prev_session: String) {
    let init_res = sess.call_rpc("initialize", initialize_params(), Some(mgr.init_timeout));
    let init_val = match init_res {
        Ok(v) => v,
        Err(err) => {
            let tail = sess.child.stderr_tail().tail();
            let msg = append_stderr(
                &tr!(
                    "握手失败：{e}",
                    "Handshake failed: {e}",
                    e = err.display_text()
                ),
                &tail,
            );
            close_session_with_error(&mgr, &sess, None, &msg, false, &[]);
            return;
        }
    };

    let caps = AgentCaps::from_initialize_result(&init_val);
    let _ = registry::save_agent_caps(&sess.data_dir, &sess.agent_id, caps.to_can());
    {
        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
        st.caps = caps;
        st.caps_known = true;
    }

    setup_session_and_defaults(&mgr, &sess, prev_session);
}

fn setup_session_and_defaults(mgr: &AcpManager, sess: &Arc<LiveSession>, prev_session: String) {
    let cwd_str = crate::util::normalize_slash(&sess.main_root);
    let caps = sess
        .state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .caps
        .clone();

    // 先续上，续不上再整段加载，都不行才开新的（那样它就不记得前面的内容了）
    let mut back = None;
    if !prev_session.is_empty() {
        for (method, how, can) in [
            ("session/resume", "resumed", caps.supports_resume),
            ("session/load", "loaded", caps.supports_load),
        ] {
            if !can {
                continue;
            }
            let load = method == "session/load";
            if load {
                sess.suppress_load_replay.store(true, Ordering::SeqCst);
            }
            let r = sess.call_rpc(
                method,
                json!({
                    "sessionId": prev_session,
                    "cwd": cwd_str,
                    "mcpServers": [],
                }),
                Some(mgr.init_timeout),
            );
            if load {
                sess.suppress_load_replay.store(false, Ordering::SeqCst);
            }
            match r {
                Ok(mut v) => {
                    if v.get("sessionId").and_then(Value::as_str).is_none() {
                        v["sessionId"] = Value::String(prev_session.clone());
                    }
                    back = Some((how, Ok(v)));
                    break;
                }
                Err(err) if err.is_auth() => {
                    back = Some((how, Err(err)));
                    break;
                }
                Err(_) => {}
            }
        }
    }
    let (how, resp_res) = back.unwrap_or_else(|| {
        let how = if prev_session.is_empty() {
            "new"
        } else {
            "fresh"
        };
        create_fresh_session(mgr, sess, &cwd_str, how)
    });

    let result = match resp_res {
        Ok(v) => v,
        Err(err) => {
            if err.is_auth() {
                enter_need_auth(mgr, sess, &err.display_text(), &caps.auth_methods);
                return;
            }
            let tail = sess.child.stderr_tail().tail();
            let msg = append_stderr(
                &tr!(
                    "创建会话失败：{e}",
                    "Failed to create session: {e}",
                    e = err.display_text()
                ),
                &tail,
            );
            close_session_with_error(mgr, sess, None, &msg, false, &[]);
            return;
        }
    };

    let session_id = result
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if session_id.is_empty() {
        let msg = tr!(
            "Agent 没有返回有效的会话编号",
            "Agent did not return a valid sessionId"
        );
        close_session_with_error(mgr, sess, None, &msg, false, &[]);
        return;
    }

    let mut opts = SessionOptionsState::from_session_response(&result);
    let _ = mgr.edit_and_emit_chat(&sess.main_root, &sess.chat_id, |chat| {
        chat.session = session_id.clone();
    });

    // 套用上次选过的默认选项；不支持的静默忽略
    let defaults = registry::get_agent_defaults(&sess.data_dir, &sess.agent_id);
    for (opt_id, val) in defaults {
        if opt_id == "mode" && opts.has_legacy_modes {
            if let Some(mode_id) = val.as_str() {
                if sess
                    .call_rpc(
                        "session/set_mode",
                        json!({ "sessionId": session_id, "modeId": mode_id }),
                        Some(Duration::from_secs(10)),
                    )
                    .is_ok()
                {
                    opts.apply_local_value("mode", &val);
                }
            }
        } else if opts.has_native_config_options {
            if !opts.option_exists(&opt_id) {
                continue;
            }
            let mut params = json!({
                "sessionId": session_id,
                "configId": opt_id,
                "value": val,
            });
            if opts.option_is_boolean(&opt_id) || val.is_boolean() {
                params["type"] = Value::String("boolean".to_string());
            }
            if let Ok(res) = sess.call_rpc(
                "session/set_config_option",
                params,
                Some(Duration::from_secs(10)),
            ) {
                if let Some(arr) = res.get("configOptions").and_then(Value::as_array) {
                    opts.update_from_config_options(arr);
                } else {
                    opts.apply_local_value(&opt_id, &val);
                }
            }
        } else if opt_id == "model" && opts.has_legacy_models {
            if let Some(model_id) = val.as_str() {
                if sess
                    .call_rpc(
                        "session/set_model",
                        json!({ "sessionId": session_id, "modelId": model_id }),
                        Some(Duration::from_secs(10)),
                    )
                    .is_ok()
                {
                    opts.apply_local_value("model", &val);
                }
            }
        }
    }

    let final_options = opts.options.clone();
    let final_model = opts.current_model_name();
    {
        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
        if st.stopped_by_user || st.phase == Phase::Closed {
            return;
        }
        st.session_id = session_id;
        st.opts = opts;
        st.how = how.to_string();
        if !final_model.is_empty() {
            st.last_model = final_model.clone();
        }
    }
    if !final_model.is_empty() {
        let _ = mgr.edit_if_and_emit_chat(&sess.main_root, &sess.chat_id, |chat| {
            if chat.model != final_model {
                chat.model = final_model.clone();
                true
            } else {
                false
            }
        });
    }

    // 先把“准备好了”告诉界面，再放行等着发送的那一句。反过来的话，
    // “准备好了”会排在“开始这一轮”后面，界面就以为这一轮已经结束
    let opts_ev = json!({
        "k": "opts",
        "t": now_ms(),
        "options": final_options,
    });
    mgr.emit_and_log(sess, opts_ev, true);
    let ready_ev = state_event("ready", how, None, "", false, &[]);
    mgr.emit_and_log(sess, ready_ev, how == "fresh");

    let (lock, cvar) = &sess.state;
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    if st.phase == Phase::Starting {
        st.phase = Phase::Ready;
        cvar.notify_all();
    }
}

fn create_fresh_session(
    mgr: &AcpManager,
    sess: &Arc<LiveSession>,
    cwd_str: &str,
    how: &'static str,
) -> (&'static str, Result<Value, RpcError>) {
    let r = sess.call_rpc(
        "session/new",
        json!({
            "cwd": cwd_str,
            "mcpServers": [],
        }),
        Some(mgr.init_timeout),
    );
    (how, r)
}

fn enter_need_auth(mgr: &AcpManager, sess: &Arc<LiveSession>, text: &str, methods: &[Value]) {
    let msg = if text.trim().is_empty() {
        tr!("需要登录后才能使用这个 Agent", "Authentication required")
    } else {
        text.to_string()
    };
    {
        let (lock, cvar) = &sess.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.phase = Phase::NeedAuth;
        st.closed_reason = Some(msg.clone());
        cvar.notify_all();
    }
    let ev = state_event("closed", "", Some(-32000), &msg, true, methods);
    mgr.emit_raw(&sess.chat_id, ev);
}

fn finalize_turn_chat(
    mgr: &AcpManager,
    sess: &LiveSession,
    ended_at: i64,
    elapsed_ms: u64,
    usage: Option<&Value>,
    ctx: Option<ChatContext>,
) {
    let _ = mgr.edit_and_emit_chat(&sess.main_root, &sess.chat_id, |chat| {
        chat.status = "review".to_string();
        chat.ended = ended_at;
        chat.updated = ended_at;
        chat.spent = chat.spent.saturating_add(elapsed_ms);
        if let Some(u) = usage {
            store::add_usage_to_tokens(&mut chat.tokens, u);
        }
        if let Some(c) = ctx {
            chat.context = c;
        }
    });
}

fn close_session_with_error(
    mgr: &AcpManager,
    sess: &Arc<LiveSession>,
    code: Option<i64>,
    msg: &str,
    auth: bool,
    methods: &[Value],
) {
    if sess.is_ephemeral {
        let (lock, cvar) = &sess.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.phase = Phase::Closed;
        st.closed_reason = Some(msg.to_string());
        cvar.notify_all();
        sess.fail_all_rpcs(msg);
        sess.kill_process();
        mgr.remove_ephemeral(sess.instance_id);
        return;
    }

    let (was_active_turn, elapsed_ms, ctx) = {
        let (lock, cvar) = &sess.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        let stopped = st.stopped_by_user;
        st.phase = Phase::Closed;
        st.closed_reason = Some(msg.to_string());
        let active = st.active_turn;
        st.active_turn = false;
        let elapsed = st
            .turn_started_at
            .take()
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        let ctx = st.context;
        cvar.notify_all();
        if stopped {
            return;
        }
        (active, elapsed, ctx)
    };
    sess.fail_all_rpcs(msg);
    sess.kill_process();
    if was_active_turn {
        let now = now_ms();
        let end_ev = json!({
            "k": "turn",
            "t": now,
            "state": "end",
            "stop": "error",
            "usage": Value::Null,
            "error": { "text": msg, "auth": auth },
        });
        // 先落盘并推 {k:"chat"}，保证收到 turn end 时对话状态已更新为 review
        finalize_turn_chat(mgr, sess, now, elapsed_ms, None, ctx);
        mgr.emit_and_log(sess, end_ev, true);
    }
    let _ = sess.flush_log();
    mgr.emit_raw(
        &sess.chat_id,
        state_event("closed", "", code, msg, auth, methods),
    );
    mgr.remove_session_if_matches(&sess.chat_id, sess.instance_id);
}

fn finish_turn_ok(mgr: &AcpManager, sess: &Arc<LiveSession>, result: Value) {
    let (elapsed_ms, ctx) = {
        let (lock, cvar) = &sess.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !st.active_turn {
            return;
        }
        st.active_turn = false;
        if st.phase == Phase::Running {
            st.phase = Phase::Ready;
        }
        let elapsed = st
            .turn_started_at
            .take()
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        let ctx = st.context;
        cvar.notify_all();
        (elapsed, ctx)
    };
    sess.cancel_all_asks(mgr);
    let stop = result
        .get("stopReason")
        .and_then(Value::as_str)
        .unwrap_or("end_turn");
    let usage = result.get("usage").cloned().unwrap_or(Value::Null);
    let now = now_ms();
    let end_ev = json!({
        "k": "turn",
        "t": now,
        "state": "end",
        "stop": stop,
        "usage": usage,
        "error": Value::Null,
    });
    finalize_turn_chat(mgr, sess, now, elapsed_ms, Some(&usage), ctx);
    mgr.emit_and_log(sess, end_ev, true);
    let _ = sess.flush_log();
}

fn finish_turn_error(mgr: &AcpManager, sess: &Arc<LiveSession>, err: RpcError) {
    let is_auth = err.is_auth();
    let msg = err.display_text();
    let (stopped, auth_methods, elapsed_ms, ctx) = {
        let (lock, cvar) = &sess.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !st.active_turn {
            return;
        }
        st.active_turn = false;
        if is_auth {
            st.phase = Phase::NeedAuth;
            st.closed_reason = Some(msg.clone());
        } else if st.phase == Phase::Running {
            st.phase = Phase::Ready;
        }
        let elapsed = st
            .turn_started_at
            .take()
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        let ctx = st.context;
        let methods = st.caps.auth_methods.clone();
        cvar.notify_all();
        (st.stopped_by_user, methods, elapsed, ctx)
    };
    sess.cancel_all_asks(mgr);
    let now = now_ms();
    let end_ev = json!({
        "k": "turn",
        "t": now,
        "state": "end",
        "stop": if stopped { "cancelled" } else { "error" },
        "usage": Value::Null,
        "error": if stopped { Value::Null } else { json!({ "text": msg, "auth": is_auth }) },
    });
    finalize_turn_chat(mgr, sess, now, elapsed_ms, None, ctx);
    mgr.emit_and_log(sess, end_ev, true);
    let _ = sess.flush_log();
    if is_auth {
        mgr.emit_raw(
            &sess.chat_id,
            state_event("closed", "", Some(-32000), &msg, true, &auth_methods),
        );
    }
}

fn reader_loop(mgr: AcpManager, sess: Arc<LiveSession>, stdout: Option<std::process::ChildStdout>) {
    let Some(stdout) = stdout else {
        close_session_with_error(
            &mgr,
            &sess,
            None,
            &tr!("无法读取 Agent 输出管道", "Cannot read agent stdout"),
            false,
            &[],
        );
        return;
    };

    let reader = BufReader::new(stdout);

    for raw_line in reader.split(b'\n') {
        let line = match raw_line {
            Ok(l) => String::from_utf8_lossy(&l).into_owned(),
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str::<Value>(trimmed) {
            Ok(v) if v.is_object() => v,
            _ => {
                // 有的程序会往标准输出里混一两行提示，不为这个断开；记下来，真出错时一起给用户看
                let preview = truncate_utf8(trimmed, 300);
                sess.child.stderr_tail().note(&tr!(
                    "不是 JSON 的输出：{preview}",
                    "Output that is not JSON: {preview}"
                ));
                continue;
            }
        };
        handle_incoming_message(&mgr, &sess, parsed);
    }

    // 进程正常/异常退出：短暂等 stderr 排空并拿退出码
    let stopped_by_user = sess
        .state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .stopped_by_user
        || sess.stopped.load(Ordering::SeqCst);
    let exit_code = sess
        .child
        .wait_timeout(Duration::from_millis(500))
        .and_then(|st| st.code());
    sess.child
        .stderr_tail()
        .wait_done(Duration::from_millis(300));
    let tail = sess.child.stderr_tail().tail();

    if stopped_by_user {
        if sess.is_ephemeral {
            mgr.remove_ephemeral(sess.instance_id);
        } else {
            let _ = sess.flush_log();
            mgr.remove_session_if_matches(&sess.chat_id, sess.instance_id);
        }
        return;
    }

    let reason = match exit_code {
        Some(code) => append_stderr(
            &tr!(
                "Agent 进程已退出（退出码 {code}）",
                "Agent process exited (code {code})"
            ),
            &tail,
        ),
        None => append_stderr(
            &tr!("Agent 进程意外退出", "Agent process exited unexpectedly"),
            &tail,
        ),
    };
    close_session_with_error(
        &mgr,
        &sess,
        exit_code.map(|c| c as i64),
        &reason,
        false,
        &[],
    );
}

fn handle_incoming_message(mgr: &AcpManager, sess: &Arc<LiveSession>, msg: Value) {
    let has_method = msg.get("method").and_then(Value::as_str);
    let has_id = msg.get("id").filter(|v| !v.is_null());

    match (has_method, has_id) {
        // 1. Agent -> Client 的请求
        (Some(method), Some(raw_id)) => {
            handle_agent_request(
                mgr,
                sess,
                method,
                raw_id.clone(),
                msg.get("params").cloned(),
            );
        }
        // 2. Agent -> Client 的通知
        (Some(method), None) => {
            handle_agent_notification(mgr, sess, method, msg.get("params").cloned());
        }
        // 3. Agent 对 Client 请求的响应
        (None, Some(raw_id)) => {
            let Some(rpc_id) = raw_id
                .as_u64()
                .or_else(|| raw_id.as_str().and_then(|s| s.parse::<u64>().ok()))
            else {
                return;
            };
            let sender = sess
                .pending_rpcs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&rpc_id);
            if let Some(tx) = sender {
                if let Some(err) = msg.get("error") {
                    let code = err.get("code").and_then(Value::as_i64).unwrap_or(-32603);
                    let message = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let data = err.get("data").cloned();
                    let _ = tx.send(Err(RpcError::Remote {
                        code,
                        message,
                        data,
                    }));
                } else {
                    let result = msg.get("result").cloned().unwrap_or(Value::Null);
                    let _ = tx.send(Ok(result));
                }
            }
        }
        (None, None) => {}
    }
}

fn handle_agent_request(
    mgr: &AcpManager,
    sess: &Arc<LiveSession>,
    method: &str,
    raw_id: Value,
    params_opt: Option<Value>,
) {
    let mut params = params_opt.unwrap_or_else(|| json!({}));
    if sess.is_ephemeral {
        match method {
            "session/request_permission" | "elicitation/create" => {
                let _ = sess.write_json(&json!({
                    "jsonrpc": "2.0",
                    "id": raw_id,
                    "result": cancelled_result_for_method(method),
                }));
            }
            _ => {
                let _ = sess.write_json(&json!({
                    "jsonrpc": "2.0",
                    "id": raw_id,
                    "error": {
                        "code": -32601,
                        "message": "Method not found"
                    }
                }));
            }
        }
        return;
    }
    match method {
        "session/request_permission" | "elicitation/create" => {
            if method == "session/request_permission"
                && registry::is_trusted(&sess.data_dir, &sess.agent_id)
            {
                if let Some(opt) = pick_auto_permission_option(&params) {
                    let result = permission_selected_result(&opt.option_id);
                    if let Err(err) = sess.write_json(&json!({
                        "jsonrpc": "2.0",
                        "id": raw_id,
                        "result": result,
                    })) {
                        mgr.log_diag("ACP_AUTO", &err);
                        return;
                    }
                    let seq = sess.next_ask_seq.fetch_add(1, Ordering::Relaxed);
                    let req = format!("r{seq}");
                    let tool = params
                        .get("toolCall")
                        .and_then(|tc| tc.get("toolCallId"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    // 有的 Agent 只在请求里才说要做什么，记录里带上，界面才显示得出这一步
                    if let Some(tc) = params.get_mut("toolCall") {
                        truncate_tool_update(tc);
                    }
                    let auto_ev = json!({
                        "k": "auto",
                        "t": now_ms(),
                        "req": req,
                        "tool": tool,
                        "call": params.get("toolCall"),
                        "option": {
                            "optionId": opt.option_id,
                            "name": opt.name,
                            "kind": opt.kind,
                        },
                    });
                    mgr.emit_and_log(sess, auto_ev, true);
                    return;
                }
            }
            if let Some(tc) = params.get_mut("toolCall") {
                truncate_tool_update(tc);
            }
            let seq = sess.next_ask_seq.fetch_add(1, Ordering::Relaxed);
            let req = format!("r{seq}");
            let ask_ev = json!({
                "k": "ask",
                "t": now_ms(),
                "req": req,
                "method": method,
                "params": params,
            });
            sess.pending_asks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(PendingAsk {
                    req,
                    raw_id,
                    method: method.to_string(),
                    event: ask_ev.clone(),
                });
            mgr.emit_and_log(sess, ask_ev, true);
        }
        _ => {
            // 不认识的请求回 -32601 Method not found
            let _ = sess.write_json(&json!({
                "jsonrpc": "2.0",
                "id": raw_id,
                "error": {
                    "code": -32601,
                    "message": "Method not found"
                }
            }));
        }
    }
}

fn handle_agent_notification(
    mgr: &AcpManager,
    sess: &Arc<LiveSession>,
    method: &str,
    params_opt: Option<Value>,
) {
    let params = params_opt.unwrap_or_else(|| json!({}));
    match method {
        "session/update" => {
            if sess.is_ephemeral {
                if let Some(update) = params.get("update").cloned() {
                    if let Some(tx) = sess
                        .replay_tx
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                    {
                        let _ = tx.send(update);
                    }
                }
                return;
            }
            if sess.suppress_load_replay.load(Ordering::SeqCst) {
                return;
            }
            let Some(mut update) = params.get("update").cloned() else {
                return;
            };
            truncate_tool_update(&mut update);

            // 若是选项变更通知，同步更新会话状态并额外发送 opts 事件
            let update_kind = update
                .get("sessionUpdate")
                .and_then(Value::as_str)
                .unwrap_or("");
            let (opts_snapshot, changed_model) = if update_kind == "config_option_update" {
                update
                    .get("configOptions")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
                        st.opts.update_from_config_options(arr);
                        let m = st.opts.current_model_name();
                        let chg = if !m.is_empty() && m != st.last_model {
                            st.last_model = m.clone();
                            Some(m)
                        } else {
                            None
                        };
                        (Some(st.opts.options.clone()), chg)
                    })
                    .unwrap_or((None, None))
            } else if update_kind == "current_mode_update" {
                update
                    .get("currentModeId")
                    .and_then(Value::as_str)
                    .and_then(|mid| {
                        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
                        if st.opts.apply_current_mode_update(mid) {
                            Some((Some(st.opts.options.clone()), None))
                        } else {
                            None
                        }
                    })
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };

            let up_ev = json!({
                "k": "up",
                "t": now_ms(),
                "u": update,
            });
            mgr.emit_and_log(sess, up_ev, true);

            if let Some(options) = opts_snapshot {
                let opts_ev = json!({
                    "k": "opts",
                    "t": now_ms(),
                    "options": options,
                });
                mgr.emit_and_log(sess, opts_ev, true);
            }
            if let Some(model_name) = changed_model {
                let _ = mgr.edit_if_and_emit_chat(&sess.main_root, &sess.chat_id, |chat| {
                    if chat.model != model_name {
                        chat.model = model_name.clone();
                        true
                    } else {
                        false
                    }
                });
            }
            if update_kind == "usage_update" {
                // usage_update 很频繁：只改内存，一轮结束再落盘，推送限流约每秒 1 次
                let emit_ctx = {
                    let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
                    let prev = st.context.unwrap_or_default();
                    let ctx = ChatContext {
                        used: update
                            .get("used")
                            .and_then(Value::as_u64)
                            .unwrap_or(prev.used),
                        size: update
                            .get("size")
                            .and_then(Value::as_u64)
                            .unwrap_or(prev.size),
                    };
                    st.context = Some(ctx);
                    let due = st
                        .last_usage_chat_emit
                        .is_none_or(|t| t.elapsed() >= USAGE_CHAT_EMIT_INTERVAL);
                    if due {
                        st.last_usage_chat_emit = Some(Instant::now());
                        Some(ctx)
                    } else {
                        None
                    }
                };
                if let Some(ctx) = emit_ctx {
                    if let Ok(mut chat) = store::load_chat(&sess.main_root, &sess.chat_id) {
                        chat.context = ctx;
                        mgr.emit_chat(&chat);
                    }
                }
            } else if update_kind == "session_info_update" {
                if let Some(title) = update
                    .get("title")
                    .and_then(Value::as_str)
                    .and_then(store::normalize_auto_title)
                {
                    let _ = mgr.edit_if_and_emit_chat(&sess.main_root, &sess.chat_id, |chat| {
                        if !chat.named && chat.issue.is_none() && chat.title != title {
                            chat.title = title.clone();
                            true
                        } else {
                            false
                        }
                    });
                }
            }
        }
        "$/cancel_request" => {
            let Some(req_id) = params.get("requestId") else {
                return;
            };
            let removed = {
                let mut asks = sess.pending_asks.lock().unwrap_or_else(|e| e.into_inner());
                let pos = asks.iter().position(|a| ids_equal(&a.raw_id, req_id));
                pos.map(|i| asks.remove(i))
            };
            if let Some(ask) = removed {
                let _ = sess.write_json(&json!({
                    "jsonrpc": "2.0",
                    "id": ask.raw_id,
                    "error": {
                        "code": -32800,
                        "message": "Request cancelled"
                    }
                }));
                let result = cancelled_result_for_method(&ask.method);
                let answered = json!({
                    "k": "answered",
                    "t": now_ms(),
                    "req": ask.req,
                    "result": result,
                });
                mgr.emit_and_log(sess, answered, true);
            }
        }
        _ => {
            // 不认识的通知忽略
        }
    }
}

fn ids_equal(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::Number(n), Value::String(s)) => n.to_string() == *s,
        (Value::String(s), Value::Number(n)) => *s == n.to_string(),
        _ => false,
    }
}

fn append_stderr(base: &str, stderr_tail: &str) -> String {
    let tail = stderr_tail.trim();
    if tail.is_empty() {
        base.to_string()
    } else {
        format!("{base}\n{tail}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_auto_permission_option_rules() {
        // claude 式：allow_always + allow_once + reject_once → 优先选 allow_once
        let claude = json!({
            "toolCall": { "toolCallId": "c1", "kind": "edit" },
            "options": [
                { "optionId": "always", "name": "Always allow", "kind": "allow_always" },
                { "optionId": "once", "name": "Allow once", "kind": "allow_once" },
                { "optionId": "reject", "name": "Reject", "kind": "reject_once" }
            ]
        });
        assert_eq!(
            pick_auto_permission_option(&claude),
            Some(PermissionOption {
                option_id: "once".to_string(),
                name: "Allow once".to_string(),
                kind: "allow_once".to_string(),
            })
        );

        // 只有 allow_always + reject_once → 选 allow_always
        let always_only = json!({
            "toolCall": { "toolCallId": "c2", "kind": "execute" },
            "options": [
                { "optionId": "always", "name": "Allow always", "kind": "allow_always" },
                { "optionId": "reject", "name": "Reject", "kind": "reject_once" }
            ]
        });
        assert_eq!(
            pick_auto_permission_option(&always_only),
            Some(PermissionOption {
                option_id: "always".to_string(),
                name: "Allow always".to_string(),
                kind: "allow_always".to_string(),
            })
        );

        // switch_mode（Agent 交计划）→ None
        let switch_mode = json!({
            "toolCall": { "toolCallId": "c3", "kind": "switch_mode" },
            "options": [
                { "optionId": "once", "name": "Approve", "kind": "allow_once" }
            ]
        });
        assert_eq!(pick_auto_permission_option(&switch_mode), None);

        // 两个 allow_once（单独）→ None
        let two_once = json!({
            "options": [
                { "optionId": "once1", "name": "Allow A", "kind": "allow_once" },
                { "optionId": "once2", "name": "Allow B", "kind": "allow_once" }
            ]
        });
        assert_eq!(pick_auto_permission_option(&two_once), None);

        // 两个 allow_once + 唯一 allow_always → None
        let two_once_and_always = json!({
            "options": [
                { "optionId": "once1", "name": "Allow A", "kind": "allow_once" },
                { "optionId": "once2", "name": "Allow B", "kind": "allow_once" },
                { "optionId": "always", "name": "Allow always", "kind": "allow_always" }
            ]
        });
        assert_eq!(pick_auto_permission_option(&two_once_and_always), None);

        // 两个 allow_always（无 allow_once）→ None
        let two_always = json!({
            "options": [
                { "optionId": "a1", "name": "Always A", "kind": "allow_always" },
                { "optionId": "a2", "name": "Always B", "kind": "allow_always" }
            ]
        });
        assert_eq!(pick_auto_permission_option(&two_always), None);

        // 唯一 allow_once + 两个 allow_always → 选唯一 allow_once
        let one_once_two_always = json!({
            "options": [
                { "optionId": "a1", "name": "Always A", "kind": "allow_always" },
                { "optionId": "a2", "name": "Always B", "kind": "allow_always" },
                { "optionId": "once", "name": "Allow once", "kind": "allow_once" }
            ]
        });
        assert_eq!(
            pick_auto_permission_option(&one_once_two_always),
            Some(PermissionOption {
                option_id: "once".to_string(),
                name: "Allow once".to_string(),
                kind: "allow_once".to_string(),
            })
        );

        // 无选项、缺 options、仅有 reject 类、空 optionId → None
        assert_eq!(pick_auto_permission_option(&json!({ "options": [] })), None);
        assert_eq!(pick_auto_permission_option(&json!({})), None);
        assert_eq!(
            pick_auto_permission_option(&json!({
                "options": [
                    { "optionId": "r1", "name": "Reject once", "kind": "reject_once" },
                    { "optionId": "r2", "name": "Reject always", "kind": "reject_always" }
                ]
            })),
            None
        );
        assert_eq!(
            pick_auto_permission_option(&json!({
                "options": [
                    { "optionId": "", "name": "Empty", "kind": "allow_once" }
                ]
            })),
            None
        );
    }
}
