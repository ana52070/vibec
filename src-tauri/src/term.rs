//! 终端与 SSH 的 Tauri 命令封装。

use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::State;
use vibec_term::{Conn, Manager, Open, SshTarget};

/// 共享的终端会话管理器，供命令、页面重载、窗口关闭和更新前清理复用。
#[derive(Clone, Default)]
pub struct TermState(pub Arc<Manager>);

impl TermState {
    pub fn kill_all(&self) {
        self.0.kill_all();
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TermOpenOpts {
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub cwd: Option<String>,
    pub cols: u16,
    pub rows: u16,
    #[serde(default)]
    pub env: Option<Vec<(String, String)>>,
}

#[tauri::command(async)]
pub fn term_shells() -> Result<Value, String> {
    crate::commands::guard(|| serde_json::to_value(vibec_term::shells()).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
pub fn term_tools() -> Result<Value, String> {
    crate::commands::guard(|| serde_json::to_value(vibec_term::tools()).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
pub fn term_open(
    state: State<'_, TermState>,
    opts: TermOpenOpts,
    on_data: Channel<InvokeResponseBody>,
    on_exit: Channel<Option<i32>>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    crate::commands::guard(move || {
        let open = Open {
            program: opts.program,
            args: opts.args.unwrap_or_default(),
            cwd: opts
                .cwd
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
            cols: opts.cols,
            rows: opts.rows,
            env: opts.env.unwrap_or_default(),
        };
        let id = mgr.open(
            open,
            move |bytes| {
                // 直接以原始字节流回传，避免 UTF-8 拆分损坏和 JSON 数组开销
                let _ = on_data.send(InvokeResponseBody::Raw(bytes));
            },
            move |code| {
                let _ = on_exit.send(code);
            },
        )?;
        Ok(json!(id))
    })
}

#[tauri::command(async)]
pub fn term_write(state: State<'_, TermState>, id: u32, data: String) -> Result<Value, String> {
    let mgr = state.0.clone();
    crate::commands::guard(move || {
        mgr.write(id, data.as_bytes())?;
        Ok(json!(true))
    })
}

#[tauri::command(async)]
pub fn term_resize(
    state: State<'_, TermState>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    crate::commands::guard(move || {
        mgr.resize(id, cols, rows)?;
        Ok(json!(true))
    })
}

#[tauri::command(async)]
pub fn term_ack(state: State<'_, TermState>, id: u32, bytes: usize) -> Result<Value, String> {
    let mgr = state.0.clone();
    crate::commands::guard(move || {
        mgr.ack(id, bytes)?;
        Ok(json!(true))
    })
}

#[tauri::command(async)]
pub fn term_kill(state: State<'_, TermState>, id: u32) -> Result<Value, String> {
    let mgr = state.0.clone();
    crate::commands::guard(move || {
        mgr.kill(id);
        Ok(json!(true))
    })
}

#[tauri::command(async)]
pub fn term_list(state: State<'_, TermState>) -> Result<Value, String> {
    let mgr = state.0.clone();
    crate::commands::guard(move || serde_json::to_value(mgr.list()).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
pub fn ssh_hosts() -> Result<Value, String> {
    crate::commands::guard(|| {
        serde_json::to_value(vibec_term::ssh_hosts()).map_err(|e| e.to_string())
    })
}

#[tauri::command(async)]
pub fn ssh_conns() -> Result<Value, String> {
    crate::commands::guard(|| serde_json::to_value(vibec_term::conns()).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
pub fn ssh_save(conn: Conn) -> Result<Value, String> {
    crate::commands::guard(move || {
        let list = vibec_term::save_conn(conn)?;
        serde_json::to_value(list).map_err(|e| e.to_string())
    })
}

#[tauri::command(async)]
pub fn ssh_remove(id: String) -> Result<Value, String> {
    crate::commands::guard(move || {
        let list = vibec_term::remove_conn(&id)?;
        serde_json::to_value(list).map_err(|e| e.to_string())
    })
}

#[tauri::command(async)]
pub fn ssh_open(
    state: State<'_, TermState>,
    target: SshTarget,
    cols: u16,
    rows: u16,
    on_data: Channel<InvokeResponseBody>,
    on_exit: Channel<Option<i32>>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    crate::commands::guard(move || {
        let (program, args) = vibec_term::build_ssh_command(&target)?;
        let open = Open {
            program: Some(program),
            args,
            cwd: None,
            cols,
            rows,
            env: Vec::new(),
        };
        let id = mgr.open(
            open,
            move |bytes| {
                let _ = on_data.send(InvokeResponseBody::Raw(bytes));
            },
            move |code| {
                let _ = on_exit.send(code);
            },
        )?;
        Ok(json!(id))
    })
}
