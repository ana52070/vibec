//! 基于 portable-pty（ConPTY）的真终端会话管理，含输出合并、背压与进程树清理。

use crate::detect::{default_shell, find_cmd, find_pwsh, find_windows_powershell, resolve_program};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// 输出合并窗口：约 10 ms 一批。
const COALESCE_WINDOW: Duration = Duration::from_millis(10);
/// 输出合并大小上限：32 KB。
const COALESCE_MAX_BYTES: usize = 32 * 1024;
/// 单次读取块大小。
const READ_CHUNK_BYTES: usize = 16 * 1024;
/// 背压高水位：未确认字节达到 512 KB 时暂停读取。
const BACKPRESSURE_HIGH_BYTES: usize = 512 * 1024;
/// 背压低水位：未确认字节降到 128 KB 以下时恢复读取。
const BACKPRESSURE_LOW_BYTES: usize = 128 * 1024;

/// 打开终端的参数。
#[derive(Debug, Clone)]
pub struct Open {
    pub program: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub cols: u16,
    pub rows: u16,
    pub env: Vec<(String, String)>,
}

/// 运行中终端的只读快照。
#[derive(Debug, Clone, Serialize)]
pub struct TermInfo {
    pub id: u32,
    pub program: String,
    pub cwd: Option<String>,
    pub cols: u16,
    pub rows: u16,
    pub pid: Option<u32>,
}

struct FlowControl {
    unacked: usize,
    killed: bool,
}

struct FlowGate {
    state: Mutex<FlowControl>,
    cvar: Condvar,
}

impl FlowGate {
    fn new() -> Self {
        Self {
            state: Mutex::new(FlowControl {
                unacked: 0,
                killed: false,
            }),
            cvar: Condvar::new(),
        }
    }

    /// 读取前等待背压释放；返回 false 表示会话已被终止。
    fn wait_can_read(&self) -> bool {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if st.killed {
            return false;
        }
        if st.unacked >= BACKPRESSURE_HIGH_BYTES {
            while st.unacked >= BACKPRESSURE_LOW_BYTES && !st.killed {
                st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
            }
        }
        !st.killed
    }

    fn add_sent(&self, bytes: usize) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.unacked = st.unacked.saturating_add(bytes);
    }

    fn ack(&self, bytes: usize) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.unacked = st.unacked.saturating_sub(bytes);
        if st.unacked < BACKPRESSURE_LOW_BYTES {
            self.cvar.notify_all();
        }
    }

    fn mark_killed(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.killed = true;
        self.cvar.notify_all();
    }

    fn is_killed(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).killed
    }
}

#[cfg(windows)]
struct JobObject(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for JobObject {}
#[cfg(windows)]
unsafe impl Sync for JobObject {}

#[cfg(windows)]
impl JobObject {
    /// 创建带 KILL_ON_JOB_CLOSE 标志的作业对象，确保关闭时连子进程树一起退出。
    fn new() -> Result<Self, String> {
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(vibec_lang::tr!(
                "无法创建进程组：{err}",
                "Failed to create job object: {err}",
                err = std::io::Error::last_os_error()
            ));
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(handle);
            }
            return Err(vibec_lang::tr!(
                "无法配置进程组限制：{err}",
                "Failed to configure job object: {err}"
            ));
        }
        Ok(Self(handle))
    }

    fn assign(&self, proc_handle: *mut std::ffi::c_void) -> bool {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        unsafe { AssignProcessToJobObject(self.0, proc_handle) != 0 }
    }

    fn terminate(&self) {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        unsafe {
            let _ = TerminateJobObject(self.0, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for JobObject {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

struct Session {
    program: String,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
    pid: Option<u32>,
    writer: Option<Box<dyn Write + Send>>,
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    #[cfg(windows)]
    job: Option<JobObject>,
    flow: Arc<FlowGate>,
}

/// 终端会话管理器。Drop 时自动结束全部会话及其子进程树。
#[derive(Default)]
pub struct Manager {
    next_id: AtomicU32,
    sessions: Arc<Mutex<HashMap<u32, Arc<Mutex<Session>>>>>,
}

impl Manager {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU32::new(1),
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// 打开一个新终端会话，返回唯一 id。
    pub fn open(
        &self,
        opts: Open,
        on_data: impl Fn(Vec<u8>) + Send + 'static,
        on_exit: impl FnOnce(Option<i32>) + Send + 'static,
    ) -> Result<u32, String> {
        let cols = opts.cols.max(1);
        let rows = opts.rows.max(1);

        // 在拉起 ConPTY 前校验工作目录，避免 portable-pty 静默回退到 USERPROFILE
        let cwd_checked = if let Some(cwd) = &opts.cwd {
            if !cwd.exists() {
                return Err(vibec_lang::tr!(
                    "工作目录不存在：{dir}",
                    "Working directory does not exist: {dir}",
                    dir = cwd.display()
                ));
            }
            if !cwd.is_dir() {
                return Err(vibec_lang::tr!(
                    "工作路径不是文件夹：{dir}",
                    "Working path is not a directory: {dir}",
                    dir = cwd.display()
                ));
            }
            Some(cwd.clone())
        } else {
            None
        };

        let program_raw = match opts.program.as_deref().map(str::trim) {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => default_shell().ok_or_else(|| {
                vibec_lang::tr!(
                    "本机找不到可用的终端（pwsh、powershell 或 cmd）",
                    "No available shell found on this system (pwsh, powershell, or cmd)"
                )
            })?,
        };

        let resolved = resolve_program(&program_raw);
        let mut cmd = build_command(&resolved, &opts.args)?;
        if let Some(cwd) = &cwd_checked {
            cmd.cwd(cwd);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Vibec");
        for (k, v) in &opts.env {
            cmd.env(k, v);
        }

        // “忽略 Ctrl+C”会从启动 Vibec 的程序那里一路继承下来，里面的程序就停不掉了，开终端前先还原
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0);
        }

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| {
                vibec_lang::tr!("无法创建伪终端：{e}", "Failed to open pseudo-terminal: {e}")
            })?;

        let mut child = pair.slave.spawn_command(cmd).map_err(|e| {
            vibec_lang::tr!(
                "启动终端程序失败（{prog}）：{e}",
                "Failed to start terminal program ({prog}): {e}",
                prog = program_raw
            )
        })?;
        // 立刻释放 slave 端句柄，确保只有 master 端持有 ConPTY 引用
        drop(pair.slave);

        let pid = child.process_id();
        let killer = child.clone_killer();

        #[cfg(windows)]
        let job = match JobObject::new() {
            Ok(j) => {
                if let Some(handle) = child.as_raw_handle() {
                    if j.assign(handle.cast()) {
                        Some(j)
                    } else {
                        // 某些受限环境可能拒绝嵌套绑定，此时保留 killer 兜底
                        None
                    }
                } else {
                    None
                }
            }
            Err(_) => None,
        };

        let mut reader = pair.master.try_clone_reader().map_err(|e| {
            vibec_lang::tr!(
                "无法读取终端输出：{e}",
                "Failed to open terminal reader: {e}"
            )
        })?;
        let writer = pair.master.take_writer().map_err(|e| {
            vibec_lang::tr!(
                "无法写入终端输入：{e}",
                "Failed to open terminal writer: {e}"
            )
        })?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let flow = Arc::new(FlowGate::new());
        let master = Arc::new(Mutex::new(Some(pair.master)));

        let session = Arc::new(Mutex::new(Session {
            program: resolved.to_string_lossy().into_owned(),
            cwd: cwd_checked.map(|p| p.to_string_lossy().into_owned()),
            cols,
            rows,
            pid,
            writer: Some(writer),
            master: master.clone(),
            killer,
            #[cfg(windows)]
            job,
            flow: flow.clone(),
        }));

        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, session);

        // 等待线程：子进程退出后关闭 ConPTY（master），触发输出管道刷出最后一批字节并到达 EOF
        let exit_slot: Arc<Mutex<Option<Option<i32>>>> = Arc::new(Mutex::new(None));
        let exit_slot_wait = exit_slot.clone();
        let master_wait = master.clone();
        let waiter = std::thread::Builder::new()
            .name(format!("vibec-term-wait-{id}"))
            .spawn(move || {
                let code = child.wait().ok().map(|s| s.exit_code() as i32);
                *exit_slot_wait.lock().unwrap_or_else(|e| e.into_inner()) = Some(code);
                let taken = master_wait.lock().unwrap_or_else(|e| e.into_inner()).take();
                drop(taken);
            })
            .map_err(|e| {
                self.sessions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                vibec_lang::tr!(
                    "无法启动终端等待线程：{e}",
                    "Failed to spawn terminal waiter thread: {e}"
                )
            })?;

        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(8);
        let flow_read = flow.clone();
        let _reader_thread = std::thread::Builder::new()
            .name(format!("vibec-term-read-{id}"))
            .spawn(move || {
                let mut buf = vec![0u8; READ_CHUNK_BYTES];
                loop {
                    if !flow_read.wait_can_read() {
                        break;
                    }
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if flow_read.is_killed() {
                                break;
                            }
                            flow_read.add_sent(n);
                            if tx.send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                // 显式释放读端，避免 kill 时 ConPTY ClosePseudoConsole 卡住
                drop(reader);
                drop(tx);
            })
            .map_err(|e| {
                flow.mark_killed();
                self.kill(id);
                vibec_lang::tr!(
                    "无法启动终端读取线程：{e}",
                    "Failed to spawn terminal reader thread: {e}"
                )
            })?;

        let sessions_exit = self.sessions.clone();
        let flow_coalesce = flow;
        std::thread::Builder::new()
            .name(format!("vibec-term-out-{id}"))
            .spawn(move || {
                let mut batch: Vec<u8> = Vec::with_capacity(COALESCE_MAX_BYTES);
                let mut deadline: Option<Instant> = None;
                let mut disconnected = false;

                while !disconnected {
                    if flow_coalesce.is_killed() {
                        batch.clear();
                        break;
                    }
                    let timeout = deadline
                        .map(|d| d.saturating_duration_since(Instant::now()))
                        .unwrap_or(Duration::from_millis(50));

                    match rx.recv_timeout(timeout) {
                        Ok(chunk) => {
                            if deadline.is_none() {
                                deadline = Some(Instant::now() + COALESCE_WINDOW);
                            }
                            batch.extend_from_slice(&chunk);
                            if batch.len() >= COALESCE_MAX_BYTES {
                                let out = std::mem::take(&mut batch);
                                on_data(out);
                                deadline = None;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if !batch.is_empty() && deadline.is_some_and(|d| Instant::now() >= d) {
                                let out = std::mem::take(&mut batch);
                                on_data(out);
                                deadline = None;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            disconnected = true;
                        }
                    }
                }

                // 正常退出前确保最后一批输出已送到前端
                if !batch.is_empty() && !flow_coalesce.is_killed() {
                    on_data(batch);
                }

                // 等 waiter 把 exit_code 写回后再触发 on_exit
                let exit_code = if flow_coalesce.is_killed() {
                    // kill 后子进程已在进程组中被终止，短暂等待即可拿退出码，不无限阻塞
                    let limit = Instant::now() + Duration::from_secs(2);
                    loop {
                        if let Some(code) = *exit_slot.lock().unwrap_or_else(|e| e.into_inner()) {
                            break code;
                        }
                        if Instant::now() >= limit {
                            break None;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                } else {
                    let _ = waiter.join();
                    exit_slot
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .flatten()
                };

                sessions_exit
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                on_exit(exit_code);
            })
            .map_err(|e| {
                self.kill(id);
                vibec_lang::tr!(
                    "无法启动终端输出线程：{e}",
                    "Failed to spawn terminal output thread: {e}"
                )
            })?;

        Ok(id)
    }

    /// 向指定终端写入原始字节。
    pub fn write(&self, id: u32, data: &[u8]) -> Result<(), String> {
        let session = self.get_session(id)?;
        let mut st = session.lock().unwrap_or_else(|e| e.into_inner());
        let writer = st.writer.as_mut().ok_or_else(|| {
            vibec_lang::tr!("终端输入通道已关闭", "Terminal input stream is closed")
        })?;
        writer.write_all(data).map_err(|e| {
            vibec_lang::tr!("写入终端失败：{e}", "Failed to write to terminal: {e}")
        })?;
        writer.flush().map_err(|e| {
            vibec_lang::tr!(
                "刷新终端输入失败：{e}",
                "Failed to flush terminal input: {e}"
            )
        })?;
        Ok(())
    }

    /// 调整终端尺寸。
    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), String> {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let session = self.get_session(id)?;
        let master = {
            let mut st = session.lock().unwrap_or_else(|e| e.into_inner());
            st.cols = cols;
            st.rows = rows;
            st.master.clone()
        };
        let guard = master.lock().unwrap_or_else(|e| e.into_inner());
        let pty = guard
            .as_ref()
            .ok_or_else(|| vibec_lang::tr!("终端已退出", "Terminal has already exited"))?;
        pty.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| vibec_lang::tr!("调整终端尺寸失败：{e}", "Failed to resize terminal: {e}"))
    }

    /// 前端确认已消费指定字节数，用于释放背压。
    pub fn ack(&self, id: u32, bytes: usize) -> Result<(), String> {
        let flow = {
            let session = {
                let sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
                let Some(session) = sessions.get(&id) else {
                    // 会话刚退出时延迟到达的 ack 直接忽略
                    return Ok(());
                };
                session.clone()
            };
            let flow = session
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .flow
                .clone();
            flow
        };
        flow.ack(bytes);
        Ok(())
    }

    /// 强制结束终端会话及其子进程树。
    pub fn kill(&self, id: u32) {
        let session = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        let Some(session) = session else {
            return;
        };
        kill_session(session);
    }

    /// 列出所有仍在运行的终端会话。
    pub fn list(&self) -> Vec<TermInfo> {
        let sessions: Vec<(u32, Arc<Mutex<Session>>)> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(&id, s)| (id, s.clone()))
            .collect();
        sessions
            .into_iter()
            .map(|(id, s)| {
                let st = s.lock().unwrap_or_else(|e| e.into_inner());
                TermInfo {
                    id,
                    program: st.program.clone(),
                    cwd: st.cwd.clone(),
                    cols: st.cols,
                    rows: st.rows,
                    pid: st.pid,
                }
            })
            .collect()
    }

    /// 结束所有终端会话。
    pub fn kill_all(&self) {
        let all: Vec<Arc<Mutex<Session>>> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .map(|(_, s)| s)
            .collect();
        for session in all {
            kill_session(session);
        }
    }

    fn get_session(&self, id: u32) -> Result<Arc<Mutex<Session>>, String> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned()
            .ok_or_else(|| {
                vibec_lang::tr!(
                    "找不到终端会话（id={id}）",
                    "Terminal session not found (id={id})"
                )
            })
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        self.kill_all();
    }
}

fn kill_session(session: Arc<Mutex<Session>>) {
    let (flow, writer, master, mut killer) = {
        let mut st = session.lock().unwrap_or_else(|e| e.into_inner());
        st.flow.mark_killed();
        (
            st.flow.clone(),
            st.writer.take(),
            st.master.clone(),
            st.killer.clone_killer(),
        )
    };
    #[cfg(windows)]
    let job = session.lock().unwrap_or_else(|e| e.into_inner()).job.take();
    flow.mark_killed();
    drop(writer);
    #[cfg(windows)]
    if let Some(job) = job {
        job.terminate();
        drop(job);
    }
    let _ = killer.kill();
    // 稍微等 reader 释放读端后关闭 ConPTY
    std::thread::sleep(Duration::from_millis(10));
    let taken = master.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(taken);
}

/// 构造可执行命令；对 .cmd/.bat/.ps1 垫片做安全封装，防止参数被 shell 当成命令执行。
fn build_command(resolved: &Path, args: &[String]) -> Result<CommandBuilder, String> {
    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    match ext.as_deref() {
        Some("cmd") | Some("bat") => build_cmd_shim_command(resolved, args),
        Some("ps1") => {
            let shell = find_pwsh()
                .or_else(find_windows_powershell)
                .ok_or_else(|| {
                    vibec_lang::tr!(
                        "运行 .ps1 脚本需要 PowerShell，但本机未找到 pwsh 或 powershell",
                        "PowerShell is required to run .ps1 scripts, but neither pwsh nor powershell was found"
                    )
                })?;
            let mut cmd = CommandBuilder::new(shell);
            cmd.args([
                "-NoLogo",
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ]);
            cmd.arg(resolved);
            for arg in args {
                cmd.arg(arg);
            }
            Ok(cmd)
        }
        _ => {
            let mut cmd = CommandBuilder::new(resolved);
            for arg in args {
                cmd.arg(arg);
            }
            Ok(cmd)
        }
    }
}

/// 对 .cmd/.bat 垫片使用环境变量单次展开（/d /v:off /c）并做双引号加倍编码，
/// 防止空格、&、|、>、<、^、%、! 和 BatBadBut 引号逃逸导致命令注入。
fn build_cmd_shim_command(script: &Path, args: &[String]) -> Result<CommandBuilder, String> {
    let script_str = script.to_string_lossy();
    if contains_cmd_forbidden_ctrl(&script_str) {
        return Err(vibec_lang::tr!(
            "脚本路径包含非法换行或空字符",
            "Script path contains illegal newline or NUL character"
        ));
    }
    for (i, arg) in args.iter().enumerate() {
        if contains_cmd_forbidden_ctrl(arg) {
            return Err(vibec_lang::tr!(
                "第 {n} 个参数包含非法换行或空字符，无法安全传给批处理脚本",
                "Argument {n} contains illegal newline or NUL character and cannot be passed safely to a batch script",
                n = i + 1
            ));
        }
    }

    let cmd_exe = find_cmd().unwrap_or_else(|| PathBuf::from("cmd.exe"));
    let mut cmd = CommandBuilder::new(cmd_exe);
    cmd.arg("/d");
    cmd.arg("/v:off");
    cmd.arg("/c");

    // 环境变量名只包含 ASCII 字母数字和下划线；逐个作为独立 arg 传递，portable-pty 会原样输出不加引号
    cmd.env("__VIBEC_Q", "\"");
    cmd.env("__VIBEC_A0", script_str.as_ref());
    cmd.arg("%__VIBEC_Q%%__VIBEC_A0%%__VIBEC_Q%");

    for (idx, arg) in args.iter().enumerate() {
        if arg.is_empty() {
            cmd.arg("%__VIBEC_Q%%__VIBEC_Q%");
        } else {
            let var = format!("__VIBEC_A{}", idx + 1);
            cmd.env(&var, encode_cmd_shim_arg(arg));
            cmd.arg(format!("%__VIBEC_Q%%{var}%%__VIBEC_Q%"));
        }
    }
    Ok(cmd)
}

fn contains_cmd_forbidden_ctrl(s: &str) -> bool {
    s.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n')
}

/// 编码传给外层 `"..."` 的单个参数：
/// - 每个 `"` 替换为 `""`，保持 cmd.exe 引号奇偶平衡，且在 MSVC CRT 解析中输出字面量 `"`；
/// - `"` 前的连续 `\` 翻倍，避免 `\"` 被解释成转义引号；
/// - 末尾连续 `\` 翻倍，避免转义外层闭合引号。
pub(crate) fn encode_cmd_shim_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 8);
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2) {
                out.push('\\');
            }
            backslashes = 0;
            out.push_str("\"\"");
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out
}
