//! Tauri 后端：打开工程、实时解析、监听文件变化、读源码、存布局。
//! 只读原则：除 .vibec/layout.json 外不写任何文件。

use notify::{RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use vibec_core::{Project, ProjectView, store};

#[derive(Default)]
struct AppState {
    root: Mutex<Option<PathBuf>>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
}

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn current_root(st: &State<AppState>) -> R<PathBuf> {
    st.root.lock().unwrap().clone().ok_or_else(|| "还没有打开工程".to_string())
}

/// 变化是否值得刷新：源码或 annotations.json；忽略 layout.json（自己写的）和排除目录
fn relevant(root: &Path, p: &Path, exclude: &[String]) -> bool {
    let Ok(rel) = p.strip_prefix(root) else { return false };
    let rel_s = rel.to_string_lossy().replace('\\', "/");
    if rel_s.starts_with(".vibec/") {
        return rel_s.ends_with("annotations.json") || rel_s.ends_with("config.json");
    }
    if rel.components().any(|c| exclude.iter().any(|x| x.eq_ignore_ascii_case(&c.as_os_str().to_string_lossy()))) {
        return false;
    }
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("c" | "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp" | "hxx" | "ino")
    )
}

fn start_watch(app: AppHandle, st: &State<AppState>, root: PathBuf, exclude: Vec<String>) -> R<()> {
    let last = std::sync::Arc::new(Mutex::new(Instant::now() - Duration::from_secs(10)));
    let root2 = root.clone();
    let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        if matches!(ev.kind, notify::EventKind::Access(_)) {
            return;
        }
        if !ev.paths.iter().any(|p| relevant(&root2, p, &exclude)) {
            return;
        }
        // 节流：前端自己再防抖
        let mut l = last.lock().unwrap();
        if l.elapsed() > Duration::from_millis(300) {
            *l = Instant::now();
            let _ = app.emit("vibec://changed", ());
        }
    })
    .map_err(err)?;
    w.watch(&root, RecursiveMode::Recursive).map_err(err)?;
    *st.watcher.lock().unwrap() = Some(w);
    Ok(())
}

#[tauri::command]
async fn open_project(app: AppHandle, st: State<'_, AppState>, path: String) -> R<ProjectView> {
    let p = Project::open(&path).map_err(err)?;
    let view = p.view();
    *st.root.lock().unwrap() = Some(p.root.clone());
    start_watch(app, &st, p.root.clone(), p.config.exclude.clone())?;
    Ok(view)
}

#[tauri::command]
async fn reload(st: State<'_, AppState>) -> R<ProjectView> {
    let root = current_root(&st)?;
    Ok(Project::open(&root).map_err(err)?.view())
}

#[tauri::command]
async fn read_file(st: State<'_, AppState>, rel: String) -> R<String> {
    let root = current_root(&st)?;
    let p = root.join(&rel);
    if !p.starts_with(&root) || rel.contains("..") {
        return Err("路径越界".into());
    }
    let bytes = std::fs::read(&p).map_err(err)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[tauri::command]
async fn function_blocks(st: State<'_, AppState>, id: String) -> R<Vec<vibec_core::blocks::Block>> {
    let root = current_root(&st)?;
    let p = Project::open(&root).map_err(err)?;
    let f = p.find(&id).map_err(err)?;
    p.blocks(f).map_err(err)
}

#[tauri::command]
async fn save_layout(st: State<'_, AppState>, view: String, positions: std::collections::BTreeMap<String, [f64; 2]>) -> R<()> {
    let root = current_root(&st)?;
    let mut l = store::load_layout(&root).unwrap_or_default();
    if positions.is_empty() {
        l.views.remove(&view);
    } else {
        l.views.insert(view, positions);
    }
    store::save_layout(&root, &l).map_err(err)
}

#[tauri::command]
async fn save_notes(st: State<'_, AppState>, notes: std::collections::BTreeMap<String, String>, stickies: Vec<store::Sticky>) -> R<()> {
    let root = current_root(&st)?;
    let mut l = store::load_layout(&root).unwrap_or_default();
    l.notes = notes.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect();
    l.stickies = stickies;
    store::save_layout(&root, &l).map_err(err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![open_project, reload, read_file, save_layout, save_notes, function_blocks])
        .run(tauri::generate_context!())
        .expect("启动 vibec 失败");
}
