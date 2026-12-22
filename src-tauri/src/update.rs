//! 应用自动更新（仅 Rust 侧调用 tauri-plugin-updater，不向前端开放 updater:* 权限）。

use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

/// 检查更新超时时间。
const UPDATE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// 缓存最近一次检查到的待安装更新。
#[derive(Default)]
pub struct PendingUpdate(pub Arc<Mutex<Option<Update>>>);

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgress {
    pub done: u64,
    pub total: Option<u64>,
}

#[tauri::command]
pub async fn update_check(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
    term: State<'_, crate::term::TermState>,
    acp: State<'_, crate::acp::AcpState>,
) -> Result<Value, String> {
    let app_for_exit = app.clone();
    let term_for_exit = term.inner().clone();
    let acp_for_exit = acp.inner().clone();
    let updater = app
        .updater_builder()
        .timeout(UPDATE_CHECK_TIMEOUT)
        .on_before_exit(move || {
            // updater 在 Windows 启动安装器后会直接 process::exit(0)，这里先清理终端/Agent 并释放单开锁
            term_for_exit.kill_all();
            acp_for_exit.kill_all();
            tauri_plugin_single_instance::destroy(&app_for_exit);
        })
        .build()
        .map_err(|e| friendly_updater_error(&e.to_string()))?;

    let update = updater
        .check()
        .await
        .map_err(|e| friendly_updater_error(&e.to_string()))?;

    match update {
        None => {
            *pending.0.lock().await = None;
            Ok(Value::Null)
        }
        Some(u) => {
            let info = UpdateInfo {
                version: u.version.clone(),
                notes: u.body.clone(),
                date: u.date.map(|d| d.to_string()),
            };
            *pending.0.lock().await = Some(u);
            serde_json::to_value(info).map_err(|e| e.to_string())
        }
    }
}

#[tauri::command]
pub async fn update_install(
    pending: State<'_, PendingUpdate>,
    term: State<'_, crate::term::TermState>,
    acp: State<'_, crate::acp::AcpState>,
    on_progress: Channel<UpdateProgress>,
) -> Result<Value, String> {
    let Some(update) = pending.0.lock().await.take() else {
        return Err(vibec_lang::tr!(
            "当前没有可安装的更新，请先检查更新",
            "No update is ready to install; please check for updates first"
        ));
    };

    let mut done: u64 = 0;
    let progress_ch = on_progress.clone();
    let term_clone = term.inner().clone();
    let acp_clone = acp.inner().clone();

    let res = update
        .download_and_install(
            move |chunk_len, total| {
                done = done.saturating_add(chunk_len as u64);
                let _ = progress_ch.send(UpdateProgress { done, total });
            },
            move || {
                // 验签完成、即将启动安装器前再次确保终端与 Agent 已清理
                term_clone.kill_all();
                acp_clone.kill_all();
            },
        )
        .await;

    if let Err(e) = res {
        // 下载或验签失败时把更新对象放回，方便用户重试
        *pending.0.lock().await = Some(update);
        return Err(friendly_updater_error(&e.to_string()));
    }

    Ok(json!(true))
}

fn friendly_updater_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    crate::log::write_line("UPDATER", raw);
    if lower.contains("timeout") || lower.contains("timed out") {
        vibec_lang::tr!(
            "检查或下载更新超时，请检查网络连接后重试",
            "Update request timed out. Please check your network connection and try again."
        )
    } else if lower.contains("dns")
        || lower.contains("failed to lookup")
        || lower.contains("error sending request")
        || lower.contains("connection")
        || lower.contains("network")
    {
        vibec_lang::tr!(
            "无法连接到更新服务器，请检查网络或代理设置",
            "Could not reach the update server. Please check your network or proxy settings."
        )
    } else if lower.contains("signature") {
        vibec_lang::tr!(
            "更新包签名校验失败，已放弃安装",
            "Update signature verification failed; installation aborted."
        )
    } else {
        vibec_lang::tr!("更新操作失败：{raw}", "Update failed: {raw}")
    }
}
