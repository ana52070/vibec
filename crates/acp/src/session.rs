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
    Agent, Chat, ChatEventEnvelope, CustomAgentInput, OpenChatResult, Progress, TerminalCommand,
};
use crate::util::{now_ms, resolve_main_root, truncate_utf8, validate_chat_id};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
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
    opts: SessionOptionsState,
    closed_reason: Option<String>,
    active_turn: bool,
    stopped_by_user: bool,
    how: String,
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

/// 跨线程共享的 ACP 管理器。Drop 时终止全部子进程树。
pub struct AcpManager {
    data_dir_override: Option<PathBuf>,
    allow_network: bool,
    init_timeout: Duration,
    listener: Arc<Mutex<Option<EventSink>>>,
    log_cb: Arc<Mutex<Option<LogSink>>>,
    sessions: Arc<Mutex<HashMap<String, Arc<LiveSession>>>>,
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

    fn clone_arc_for_thread(&self) -> Self {
        Self {
            data_dir_override: self.data_dir_override.clone(),
            allow_network: self.allow_network,
            init_timeout: self.init_timeout,
            listener: self.listener.clone(),
            log_cb: self.log_cb.clone(),
            sessions: self.sessions.clone(),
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
        let chat = store::load_chat(&main_root, id)?;
        let (live, asks) = if let Some(sess) = self.get_session(id) {
            let _ = sess.flush_log();
            let phase = sess.phase();
            (phase.as_live_str().map(str::to_string), sess.current_asks())
        } else {
            (None, Vec::new())
        };
        let events = store::read_chat_log(&main_root, id);
        Ok(OpenChatResult {
            chat,
            events,
            live,
            asks,
        })
    }

    pub fn rename_chat(&self, root: &Path, id: &str, title: &str) -> Result<Chat, String> {
        let main_root = resolve_main_root(root)?;
        store::rename_chat(&main_root, id, title)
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
            state: (
                Mutex::new(LiveState {
                    phase: Phase::Starting,
                    session_id: chat.session.clone(),
                    caps: AgentCaps::default(),
                    opts: SessionOptionsState::default(),
                    closed_reason: None,
                    active_turn: false,
                    stopped_by_user: false,
                    how: String::new(),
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

        let session_id = {
            let (lock, cvar) = &sess.state;
            let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
            if st.phase != Phase::Ready {
                return Err(tr!(
                    "当前会话状态不允许发送消息",
                    "Session is not ready to accept messages"
                ));
            }
            st.phase = Phase::Running;
            st.active_turn = true;
            cvar.notify_all();
            st.session_id.clone()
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
        });
        self.emit_and_log(&sess, user_ev, true);
        self.emit_and_log(&sess, turn_start_ev, true);

        let _ = store::edit_chat(&sess.main_root, &sess.chat_id, |chat| {
            chat.turns = chat.turns.saturating_add(1);
            chat.updated = now;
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

        let snapshot = {
            let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(arr) = result.get("configOptions").and_then(Value::as_array) {
                st.opts.update_from_config_options(arr);
            } else {
                st.opts.apply_local_value(option, &value);
            }
            st.opts.options.clone()
        };

        let opts_ev = json!({
            "k": "opts",
            "t": now_ms(),
            "options": snapshot,
        });
        self.emit_and_log(&sess, opts_ev, true);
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
    }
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
    {
        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
        st.caps = caps;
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

    let (how, resp_res) = if !prev_session.is_empty() {
        if caps.supports_resume {
            let r = sess.call_rpc(
                "session/resume",
                json!({
                    "sessionId": prev_session,
                    "cwd": cwd_str,
                    "mcpServers": [],
                }),
                Some(mgr.init_timeout),
            );
            match r {
                Ok(mut v) => {
                    if v.get("sessionId").and_then(Value::as_str).is_none() {
                        v["sessionId"] = Value::String(prev_session.clone());
                    }
                    ("resumed", Ok(v))
                }
                Err(err) if err.is_auth() => ("resumed", Err(err)),
                Err(_) => create_fresh_session(mgr, sess, &cwd_str, "fresh"),
            }
        } else if caps.supports_load {
            sess.suppress_load_replay.store(true, Ordering::SeqCst);
            let r = sess.call_rpc(
                "session/load",
                json!({
                    "sessionId": prev_session,
                    "cwd": cwd_str,
                    "mcpServers": [],
                }),
                Some(mgr.init_timeout),
            );
            sess.suppress_load_replay.store(false, Ordering::SeqCst);
            match r {
                Ok(mut v) => {
                    if v.get("sessionId").and_then(Value::as_str).is_none() {
                        v["sessionId"] = Value::String(prev_session.clone());
                    }
                    ("loaded", Ok(v))
                }
                Err(err) if err.is_auth() => ("loaded", Err(err)),
                Err(_) => create_fresh_session(mgr, sess, &cwd_str, "fresh"),
            }
        } else {
            create_fresh_session(mgr, sess, &cwd_str, "fresh")
        }
    } else {
        create_fresh_session(mgr, sess, &cwd_str, "new")
    };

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
    let _ = store::edit_chat(&sess.main_root, &sess.chat_id, |chat| {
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
    {
        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
        if st.stopped_by_user || st.phase == Phase::Closed {
            return;
        }
        st.session_id = session_id;
        st.opts = opts;
        st.how = how.to_string();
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

fn close_session_with_error(
    mgr: &AcpManager,
    sess: &Arc<LiveSession>,
    code: Option<i64>,
    msg: &str,
    auth: bool,
    methods: &[Value],
) {
    let was_active_turn = {
        let (lock, cvar) = &sess.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        let stopped = st.stopped_by_user;
        st.phase = Phase::Closed;
        st.closed_reason = Some(msg.to_string());
        let active = st.active_turn;
        st.active_turn = false;
        cvar.notify_all();
        if stopped {
            return;
        }
        active
    };
    sess.fail_all_rpcs(msg);
    sess.kill_process();
    if was_active_turn {
        let end_ev = json!({
            "k": "turn",
            "t": now_ms(),
            "state": "end",
            "stop": "error",
            "usage": Value::Null,
            "error": { "text": msg, "auth": auth },
        });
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
    {
        let (lock, cvar) = &sess.state;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !st.active_turn {
            return;
        }
        st.active_turn = false;
        if st.phase == Phase::Running {
            st.phase = Phase::Ready;
        }
        cvar.notify_all();
    }
    sess.cancel_all_asks(mgr);
    let stop = result
        .get("stopReason")
        .and_then(Value::as_str)
        .unwrap_or("end_turn");
    let usage = result.get("usage").cloned().unwrap_or(Value::Null);
    let end_ev = json!({
        "k": "turn",
        "t": now_ms(),
        "state": "end",
        "stop": stop,
        "usage": usage,
        "error": Value::Null,
    });
    mgr.emit_and_log(sess, end_ev, true);
    let _ = sess.flush_log();
    let _ = store::edit_chat(&sess.main_root, &sess.chat_id, |chat| {
        chat.updated = now_ms()
    });
}

fn finish_turn_error(mgr: &AcpManager, sess: &Arc<LiveSession>, err: RpcError) {
    let is_auth = err.is_auth();
    let msg = err.display_text();
    let (stopped, auth_methods) = {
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
        let methods = st.caps.auth_methods.clone();
        cvar.notify_all();
        (st.stopped_by_user, methods)
    };
    sess.cancel_all_asks(mgr);
    let end_ev = json!({
        "k": "turn",
        "t": now_ms(),
        "state": "end",
        "stop": if stopped { "cancelled" } else { "error" },
        "usage": Value::Null,
        "error": if stopped { Value::Null } else { json!({ "text": msg, "auth": is_auth }) },
    });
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
        let _ = sess.flush_log();
        mgr.remove_session_if_matches(&sess.chat_id, sess.instance_id);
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
    match method {
        "session/request_permission" | "elicitation/create" => {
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
            let opts_snapshot = if update_kind == "config_option_update" {
                update
                    .get("configOptions")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
                        st.opts.update_from_config_options(arr);
                        st.opts.options.clone()
                    })
            } else if update_kind == "current_mode_update" {
                update
                    .get("currentModeId")
                    .and_then(Value::as_str)
                    .and_then(|mid| {
                        let mut st = sess.state.0.lock().unwrap_or_else(|e| e.into_inner());
                        if st.opts.apply_current_mode_update(mid) {
                            Some(st.opts.options.clone())
                        } else {
                            None
                        }
                    })
            } else {
                None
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
