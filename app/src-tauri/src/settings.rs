//! 全局偏好设置和独立设置窗口。
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use serde_json::{json, Value};

static SAVE_LOCK: Mutex<()> = Mutex::new(());
fn settings_file(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    Ok(directory.join("settings.json"))
}
fn read(app: &AppHandle) -> Result<Value, String> {
    let file = settings_file(app)?;
    match std::fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("设置文件格式错误：{e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}
#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<Value, String> { read(&app) }
#[tauri::command]
pub async fn save_settings(app: AppHandle, value: Value) -> Result<(), String> {
    if !value.is_object() { return Err("设置必须是 JSON 对象".into()); }
    let _guard = SAVE_LOCK.lock().map_err(|e| e.to_string())?;
    let file = settings_file(&app)?;
    let temporary = file.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(temporary, file).map_err(|e| e.to_string())?;
    app.emit("settings-changed", value).map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn open_settings(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        window.show().map_err(|e| e.to_string())?;
        window.unminimize().map_err(|e| e.to_string())?;
        return window.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("index.html?settings=1".into()))
        .visible(false)
        .background_color(window_background(&app))
        .disable_drag_drop_handler()
        .title("设置 - vibec").decorations(false).inner_size(880.0, 620.0)
        .min_inner_size(720.0, 480.0).center().build().map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub async fn settings_info(app: AppHandle) -> Result<Value, String> {
    Ok(json!({ "version": app.package_info().version.to_string(), "directory": settings_file(&app)?.parent().unwrap().to_string_lossy() }))
}
#[tauri::command]
pub async fn open_settings_directory(app: AppHandle) -> Result<(), String> {
    let file = settings_file(&app)?;
    #[cfg(target_os = "windows")]
    let mut command = std::process::Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(file.parent().unwrap()).spawn().map_err(|e| e.to_string())?;
    Ok(())
}
pub fn show_launcher_on_close(app: &AppHandle) -> bool {
    read(app).ok().and_then(|v| v.get("general.showLauncherOnClose").and_then(Value::as_bool)).unwrap_or(true)
}

/// 窗口首帧背景：dark（或 system 且系统深色）用 #18181B，warm 用 #FAF9F5，light/contrast 及未设置回退白色 #FFFFFF。
pub fn window_background(app: &AppHandle) -> tauri::window::Color {
    let theme = read(app).ok().and_then(|v| v.get("appearance.theme").and_then(Value::as_str).map(str::to_owned));
    let dark = theme.as_deref() == Some("dark") || (theme.as_deref() == Some("system") && app.webview_windows().values().any(|w| w.theme().ok() == Some(tauri::Theme::Dark)));
    if dark { tauri::window::Color(24,24,27,255) }
    else if theme.as_deref() == Some("warm") { tauri::window::Color(250,249,245,255) }
    else { tauri::window::Color(255,255,255,255) }
}
