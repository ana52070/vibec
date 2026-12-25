//! ACP Agent 与对话系统的 Tauri 命令封装。

use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;
use vibec_acp::{
    AcpManager, ChatEventEnvelope, ChatMarkChange, CustomAgentInput, ImportProgress,
    ImportSessionItem, Progress,
};

/// 共享的 ACP 会话管理器，供命令、页面重载、窗口关闭与更新前清理复用。
#[derive(Clone)]
pub struct AcpState(pub Arc<AcpManager>);

impl Default for AcpState {
    fn default() -> Self {
        let mgr = AcpManager::new();
        mgr.set_logger(Arc::new(|level, msg| {
            crate::log::write_line(level, msg);
        }));
        Self(Arc::new(mgr))
    }
}

impl AcpState {
    pub fn kill_all(&self) {
        self.0.kill_all();
    }
}

/// 启动、联网、等登录都可能要很久，放到专门的线程里：占着异步线程会拖住别的命令，阻塞式的联网在那里还会直接崩。
async fn away(f: impl FnOnce() -> Result<Value, String> + Send + 'static) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || crate::commands::guard(f))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn acp_agents(state: State<'_, AcpState>, refresh: bool) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || serde_json::to_value(mgr.agents(refresh)).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn acp_install(
    state: State<'_, AcpState>,
    id: String,
    on: Channel<Progress>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let agent = mgr.install(&id, move |p| {
            let _ = on.send(p);
        })?;
        serde_json::to_value(agent).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn acp_uninstall(state: State<'_, AcpState>, id: String) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.uninstall(&id)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn acp_enable(state: State<'_, AcpState>, id: String, on: bool) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.enable(&id, on)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn acp_trust(state: State<'_, AcpState>, id: String, on: bool) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.set_trust(&id, on)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn acp_env(
    state: State<'_, AcpState>,
    id: String,
    env: Vec<(String, String)>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.set_env(&id, env)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn acp_custom(
    state: State<'_, AcpState>,
    agent: CustomAgentInput,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let saved = mgr.custom(agent)?;
        serde_json::to_value(saved).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn acp_remove(state: State<'_, AcpState>, id: String) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.remove_custom(&id)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_listen(
    state: State<'_, AcpState>,
    on: Channel<ChatEventEnvelope>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.listen(Arc::new(move |ev| {
            let _ = on.send(ev);
        }));
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_list(state: State<'_, AcpState>, root: PathBuf) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let list = mgr.list(&root)?;
        serde_json::to_value(list).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_new(
    state: State<'_, AcpState>,
    root: PathBuf,
    agent: String,
    issue: Option<u64>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let chat = mgr.new_chat(&root, &agent, issue)?;
        serde_json::to_value(chat).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_open(
    state: State<'_, AcpState>,
    root: PathBuf,
    id: String,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let opened = mgr.open_chat(&root, &id)?;
        serde_json::to_value(opened).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_start(
    state: State<'_, AcpState>,
    root: PathBuf,
    id: String,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.start(&root, &id)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_send(
    state: State<'_, AcpState>,
    root: PathBuf,
    id: String,
    blocks: Vec<Value>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.send(&root, &id, blocks)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_cancel(state: State<'_, AcpState>, id: String) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.cancel(&id)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_option(
    state: State<'_, AcpState>,
    id: String,
    option: String,
    value: Value,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.option(&id, &option, value)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_answer(
    state: State<'_, AcpState>,
    id: String,
    req: String,
    result: Value,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.answer(&id, &req, result)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_login(
    state: State<'_, AcpState>,
    id: String,
    method: String,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let cmd = mgr.login(&id, &method)?;
        serde_json::to_value(cmd).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_stop(state: State<'_, AcpState>, id: String) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.stop(&id);
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_rename(
    state: State<'_, AcpState>,
    root: PathBuf,
    id: String,
    title: String,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let chat = mgr.rename_chat(&root, &id, &title)?;
        serde_json::to_value(chat).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_delete(
    state: State<'_, AcpState>,
    root: PathBuf,
    id: String,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        mgr.delete_chat(&root, &id)?;
        Ok(json!(true))
    })
    .await
}

#[tauri::command]
pub async fn chat_mark(
    state: State<'_, AcpState>,
    root: PathBuf,
    ids: Vec<String>,
    change: ChatMarkChange,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let updated = mgr.mark(&root, ids, change)?;
        serde_json::to_value(updated).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_search(
    state: State<'_, AcpState>,
    root: PathBuf,
    q: String,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let hits = mgr.search(&root, &q)?;
        serde_json::to_value(hits).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_fork(
    state: State<'_, AcpState>,
    root: PathBuf,
    id: String,
    turn: Option<u32>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let chat = mgr.fork(&root, &id, turn)?;
        serde_json::to_value(chat).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_sessions(
    state: State<'_, AcpState>,
    root: PathBuf,
    agent: String,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let list = mgr.sessions(&root, &agent)?;
        serde_json::to_value(list).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_import(
    state: State<'_, AcpState>,
    root: PathBuf,
    agent: String,
    items: Vec<ImportSessionItem>,
    on: Channel<ImportProgress>,
) -> Result<Value, String> {
    let mgr = state.0.clone();
    away(move || {
        let res = mgr.import_sessions(&root, &agent, items, move |p| {
            let _ = on.send(p);
        })?;
        serde_json::to_value(res).map_err(|e| e.to_string())
    })
    .await
}
