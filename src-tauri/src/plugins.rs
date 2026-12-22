//! 插件系统的 Tauri 命令与 `vibec-plugin` 自定义协议处理。

use serde_json::{json, Value};
use std::path::Path;
use tauri::http::{HeaderName, HeaderValue, Request, Response, StatusCode};

const PLUGIN_SDK_JS: &str = include_str!("../assets/plugin-sdk.js");
const PLUGIN_UI_CSS: &str = include_str!("../assets/plugin-ui.css");

/// 处理 `vibec-plugin` 自定义协议请求（Windows 上映射为 `http://vibec-plugin.localhost/...`）。
pub fn handle_protocol(request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let asset = vibec_plugins::asset(request.uri().path(), PLUGIN_SDK_JS, PLUGIN_UI_CSS);
    let mut builder = Response::builder()
        .status(StatusCode::from_u16(asset.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR));
    for (k, v) in asset.headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&v),
        ) {
            builder = builder.header(name, val);
        }
    }
    builder
        .body(asset.body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

#[tauri::command(async)]
pub fn plugins() -> Result<Value, String> {
    crate::commands::guard(|| {
        serde_json::to_value(vibec_plugins::list()).map_err(|e| e.to_string())
    })
}

#[tauri::command(async)]
pub fn plugin_inspect(path: String) -> Result<Value, String> {
    crate::commands::guard(move || {
        let manifest = vibec_plugins::inspect(Path::new(&path))?;
        serde_json::to_value(manifest).map_err(|e| e.to_string())
    })
}

#[tauri::command(async)]
pub fn plugin_install(path: String, permissions: Vec<String>) -> Result<Value, String> {
    crate::commands::guard(move || {
        let plugin = vibec_plugins::install(Path::new(&path), &permissions)?;
        serde_json::to_value(plugin).map_err(|e| e.to_string())
    })
}

#[tauri::command(async)]
pub fn plugin_uninstall(id: String) -> Result<Value, String> {
    crate::commands::guard(move || {
        vibec_plugins::uninstall(&id)?;
        Ok(json!(true))
    })
}

#[tauri::command(async)]
pub fn plugin_enable(id: String, on: bool) -> Result<Value, String> {
    crate::commands::guard(move || {
        vibec_plugins::set_enabled(&id, on)?;
        Ok(json!(true))
    })
}

#[tauri::command(async)]
pub fn plugin_storage_get(id: String, key: String) -> Result<Value, String> {
    crate::commands::guard(move || vibec_plugins::storage_get(&id, &key))
}

#[tauri::command(async)]
pub fn plugin_storage_set(id: String, key: String, value: Value) -> Result<Value, String> {
    crate::commands::guard(move || {
        vibec_plugins::storage_set(&id, &key, value)?;
        Ok(json!(true))
    })
}

#[tauri::command(async)]
pub fn plugin_settings_get(id: String) -> Result<Value, String> {
    crate::commands::guard(move || vibec_plugins::settings_get(&id))
}

#[tauri::command(async)]
pub fn plugin_settings_set(id: String, key: String, value: Value) -> Result<Value, String> {
    crate::commands::guard(move || vibec_plugins::settings_set(&id, &key, value))
}

#[tauri::command(async)]
pub fn plugin_folder() -> Result<Value, String> {
    crate::commands::guard(|| {
        let dir = vibec_plugins::plugins_dir();
        std::fs::create_dir_all(&dir).map_err(|e| {
            vibec_lang::tr!(
                "无法创建插件目录：{e}",
                "Failed to create plugins directory: {e}"
            )
        })?;
        crate::commands::open_in_explorer(&dir)?;
        Ok(json!(true))
    })
}
