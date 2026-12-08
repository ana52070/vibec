//! Tauri 后端：启动器（最近工程 / 初始化工程 / 安装 CLI）+ 每个工程一个窗口。
//! 工程配置、布局及资源管理器文件操作均通过对应命令写入。

use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use vibec_core::{Project, ProjectView, store};

mod files;
mod settings;
mod term;

const LAUNCHER: &str = "launcher";
// 卡片、便签、审阅信息共用 layout.json，读改写必须串行。
static LAYOUT_WRITE: Mutex<()> = Mutex::new(());

#[tauri::command]
async fn ai_config() -> R<vibec_core::ai::PublicConfig> {
    tauri::async_runtime::spawn_blocking(|| vibec_core::ai::load_public().map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn ai_save(config: vibec_core::ai::SaveConfig) -> R<vibec_core::ai::PublicConfig> {
    tauri::async_runtime::spawn_blocking(move || vibec_core::ai::save(config).map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn ai_test() -> R<()> {
    tauri::async_runtime::spawn_blocking(|| vibec_core::ai::test().map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn ai_slugs(title: String, body: String) -> R<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || vibec_core::ai::suggest_slugs(&title, &body).map_err(err)).await.map_err(err)?
}

#[tauri::command]
async fn loop_state(window: WebviewWindow, st: State<'_, AppState>) -> R<vibec_core::flow::FlowState> {
    let root=root_of(&st,&window)?;
    tauri::async_runtime::spawn_blocking(move ||vibec_core::flow::state(&root).map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn loop_init_preview(window: WebviewWindow, st: State<'_, AppState>, gitignore_text: Option<String>) -> R<vibec_core::flow::InitPreview> {
    let root = root_of(&st, &window)?;
    tauri::async_runtime::spawn_blocking(move || vibec_core::flow::init_preview(&root, gitignore_text.as_deref()).map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn loop_init_repo(window: WebviewWindow, st: State<'_, AppState>, gitignore_text: String, message: String, preview_fingerprint: String) -> R<vibec_core::flow::FlowState> {
    let root = root_of(&st, &window)?;
    tauri::async_runtime::spawn_blocking(move || vibec_core::flow::init_repo_checked(&root, &gitignore_text, &message, &preview_fingerprint).map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn loop_act(window: WebviewWindow, st: State<'_, AppState>, action: serde_json::Value) -> R<vibec_core::flow::FlowState> {
    let root=root_of(&st,&window)?;
    tauri::async_runtime::spawn_blocking(move ||vibec_core::flow::act(&root,action).map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn loop_prompt(window: WebviewWindow, st: State<'_, AppState>, issues: Vec<u32>, comments: Vec<String>, extra: String, annotate: Option<vibec_core::flow::AnnotateTask>, include_drafts: Option<bool>) -> R<String> {
    let root=root_of(&st,&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut text = vibec_core::flow::build_prompt_with_annotate(&root,issues,comments,extra,annotate).map_err(err)?;
        if include_drafts.unwrap_or(false) {
            // [INTEGRATION] switch to vibec_core::flow::build_prompt_full after merging refactor/backend-core
            let drafts = vibec_core::flow::read_drafts(&root).map_err(err)?;
            text.push_str(&drafts_prompt(&drafts));
        }
        Ok(text)
    }).await.map_err(err)?
}

/// 尚未提交为 issue 的画布草稿：只提供意图，不让 AI 把画布坐标当成执行顺序。
fn drafts_prompt(drafts: &[vibec_core::flow::Draft]) -> String {
    if drafts.is_empty() {
        return String::new();
    }
    let mut out = String::from("## 未提交的画布草稿与自由卡片\n用户留在画布上、还没提交为本轮 issue 的内容。结合卡片文字与它连接的函数/步骤理解意图；画布坐标只表示摆放位置，不代表代码执行顺序。\n");
    for d in drafts {
        match d.kind.as_str() {
            "free_card" => out.push_str(&format!(
                "- [{}] 自由卡片：{}\n",
                d.id,
                d.text.as_deref().unwrap_or("").trim()
            )),
            "free_link" => out.push_str(&format!(
                "- [{}] 自由连线：{} → {}\n",
                d.id,
                d.from.as_deref().unwrap_or(""),
                d.to.as_deref().unwrap_or("")
            )),
            kind => {
                let target = d.fn_id.as_deref().or(d.step_key.as_deref()).unwrap_or("未指定函数");
                let change = match (&d.before, &d.after) {
                    (Some(before), Some(after)) => format!("{before} → {after}"),
                    (_, Some(after)) => format!("→ {after}"),
                    _ => d.name.clone().unwrap_or_default(),
                };
                out.push_str(&format!("- [{}] {}：{target}；{change}\n", d.id, kind));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::drafts_prompt;

    fn draft(kind: &str, id: &str) -> vibec_core::flow::Draft {
        serde_json::from_value(serde_json::json!({ "id": id, "kind": kind })).unwrap()
    }

    #[test]
    fn no_drafts_means_no_section() {
        assert_eq!(drafts_prompt(&[]), "");
    }

    #[test]
    fn drafts_section_lists_cards_and_function_changes() {
        let mut card = draft("free_card", "d1");
        card.text = Some("把超时改成 50ms".into());
        let mut modify = draft("modify", "d2");
        modify.fn_id = Some("a.cpp:1-3".into());
        modify.before = Some("old()".into());
        modify.after = Some("new()".into());
        let text = drafts_prompt(&[card, modify]);
        assert!(text.starts_with("## 未提交的画布草稿与自由卡片\n"), "{text}");
        assert!(text.contains("- [d1] 自由卡片：把超时改成 50ms"), "{text}");
        assert!(text.contains("- [d2] modify：a.cpp:1-3；old() → new()"), "{text}");
        assert!(text.contains("不代表代码执行顺序"), "{text}");
    }
}

#[tauri::command]
async fn loop_changes(window: WebviewWindow, st: State<'_, AppState>, pr_id: String) -> R<vibec_core::git::Changes> {
    let root=root_of(&st,&window)?;
    tauri::async_runtime::spawn_blocking(move ||vibec_core::flow::pr_changes(&root,&pr_id).map_err(err)).await.map_err(err)?
}
#[tauri::command]
async fn loop_file(window: WebviewWindow, st: State<'_, AppState>, pr_id: String, rel: String) -> R<vibec_core::flow::PrFile> {
    vibec_core::flow::pr_file(&root_of(&st,&window)?,&pr_id,&rel).map_err(err)
}
#[tauri::command]
async fn loop_save_image(window: WebviewWindow, st: State<'_, AppState>, issue_id: u32, name: String, data_base64: String) -> R<String> {
    vibec_core::flow::save_image(&root_of(&st,&window)?,issue_id,&name,&data_base64).map_err(err)
}
#[tauri::command]
async fn loop_image(window: WebviewWindow, st: State<'_, AppState>, issue_id: u32, name: String) -> R<String> {
    vibec_core::flow::read_image(&root_of(&st,&window)?,issue_id,&name).map_err(err)
}

#[tauri::command]
async fn search_text(window: WebviewWindow, st: State<'_, AppState>, q: vibec_core::search::SearchQuery) -> R<vibec_core::search::SearchResult> {
    let root = root_of(&st, &window)?;
    vibec_core::search::compile_query(&q).map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || vibec_core::search::search(&root, &q)).await.map_err(err)
}

#[tauri::command]
async fn complete(window: WebviewWindow, st: State<'_, AppState>, prefix: String, limit: Option<usize>) -> R<Vec<vibec_core::symbols::Symbol>> {
    let root = root_of(&st, &window)?;
    let caches = st.symbols.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut caches = caches.lock().map_err(err)?;
        let items = caches.entry(root.clone()).or_default().scan(&root).map_err(err)?;
        Ok(vibec_core::symbols::matching(items, &prefix, limit.unwrap_or(100).min(500)))
    }).await.map_err(err)?
}

struct Opened {
    root: PathBuf,
    _watcher: Option<notify::RecommendedWatcher>,
}

#[derive(Default)]
struct AppState {
    /// 窗口 label → 该窗口打开的工程
    projects: Mutex<HashMap<String, Opened>>,
    symbols: std::sync::Arc<Mutex<HashMap<PathBuf, vibec_core::symbols::SymbolCache>>>,
}

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn root_of(st: &State<AppState>, w: &WebviewWindow) -> R<PathBuf> {
    st.projects.lock().unwrap().get(w.label()).map(|o| o.root.clone()).ok_or_else(|| "这个窗口还没有打开工程".to_string())
}

fn canon(path: &str) -> R<PathBuf> {
    let p = PathBuf::from(path);
    if !p.is_dir() {
        return Err(format!("不是目录：{path}"));
    }
    Ok(dunce(p.canonicalize().map_err(err)?))
}

/// 去掉 Windows 的 `\\?\` 前缀；UNC 路径原样保留（与 vibec-core 的实现一致）。
fn dunce(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

// ---------- 最近工程 ----------

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Recent {
    path: String,
    opened: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentView {
    path: String,
    name: String,
    opened: u64,
    exists: bool,
    initialized: bool,
}

fn recent_file(app: &AppHandle) -> R<PathBuf> {
    let d = app.path().app_config_dir().map_err(err)?;
    std::fs::create_dir_all(&d).map_err(err)?;
    Ok(d.join("recent.json"))
}

fn load_recent(app: &AppHandle) -> Vec<Recent> {
    recent_file(app).ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_recent(app: &AppHandle, v: &[Recent]) -> R<()> {
    std::fs::write(recent_file(app)?, serde_json::to_string_pretty(v).map_err(err)?).map_err(err)
}

fn touch_recent(app: &AppHandle, path: &Path) {
    let p = path.to_string_lossy().to_string();
    let mut v = load_recent(app);
    v.retain(|r| !r.path.eq_ignore_ascii_case(&p));
    v.insert(0, Recent { path: p, opened: store::now() });
    v.truncate(30);
    let _ = save_recent(app, &v);
}

#[tauri::command]
async fn recent_list(app: AppHandle) -> Vec<RecentView> {
    load_recent(&app)
        .into_iter()
        .map(|r| {
            let p = PathBuf::from(&r.path);
            RecentView {
                name: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| r.path.clone()),
                exists: p.is_dir(),
                initialized: p.join(store::DIR).is_dir(),
                path: r.path,
                opened: r.opened,
            }
        })
        .collect()
}

#[tauri::command]
async fn recent_remove(app: AppHandle, path: String) -> R<()> {
    let mut v = load_recent(&app);
    v.retain(|r| r.path != path);
    save_recent(&app, &v)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Brief {
    files: usize,
    total: usize,
    fresh: usize,
    stale: usize,
    missing: usize,
    threads: usize,
}

/// 启动器上显示的工程概况（要解析一遍，前端异步逐个取）
#[tauri::command]
async fn project_brief(path: String) -> R<Brief> {
    let p = Project::open(canon(&path)?).map_err(err)?;
    let v = p.view();
    Ok(Brief { files: v.stats.files, total: v.stats.total, fresh: v.stats.fresh, stale: v.stats.stale, missing: v.stats.missing, threads: v.thread_map.roots.len() })
}

// ---------- 初始化工程 ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DirInfo {
    name: String,
    files: usize,
    /// 默认完全跳过的构建和工具目录
    excluded: bool,
    library: bool,
    reason: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanResult {
    path: String,
    initialized: bool,
    dirs: Vec<DirInfo>,
}

/// 列出一级子目录里各有多少 C/C++ 文件，给“初始化”时勾选扫描范围
#[tauri::command]
async fn scan_dirs(path: String) -> R<ScanResult> {
    let root = canon(&path)?;
    let cfg = store::Config { include: vec![], exclude: [".git", ".vibec", "node_modules", ".idea", ".vscode", "target"].iter().map(|s| s.to_string()).collect(), ..Default::default() };
    let files = vibec_core::scan_files(&root, &cfg);
    let default_ex = store::default_exclude();
    let scope = vibec_core::scope::detect(&root, &cfg);
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for f in &files {
        let top = if f.contains('/') { f.split('/').next().unwrap().to_string() } else { ".".to_string() };
        *by.entry(top).or_default() += 1;
    }
    let dirs = by
        .into_iter()
        .map(|(name, files)| DirInfo {
            excluded: default_ex.iter().any(|x| x.eq_ignore_ascii_case(&name)),
            library: scope.is_library(&name),
            reason: scope.decision(&name).map(|r| r.reason.clone()).unwrap_or_default(), name, files,
        })
        .collect();
    Ok(ScanResult { initialized: root.join(store::DIR).is_dir(), path: root.to_string_lossy().to_string(), dirs })
}

#[tauri::command]
async fn init_project(path: String, include: Vec<String>, library: Option<Vec<String>>, not_library: Option<Vec<String>>) -> R<()> {
    let root = canon(&path)?;
    let mut c = store::load_config(&root).unwrap_or_default();
    // 空 = 扫描全部（跳过构建目录）；否则只扫描勾选的子目录
    c.include = include.into_iter().filter(|i| i != ".").collect();
    if let Some(library) = library { c.library = library; }
    if let Some(not_library) = not_library { c.not_library = not_library; }
    store::save_config(&root, &c).map_err(err)?;
    store::ensure_skill(&root).map_err(err)?;
    Ok(())
}

// ---------- 窗口 ----------

#[tauri::command]
async fn set_library(window: WebviewWindow, st: State<'_, AppState>, path: String, library: bool) -> R<()> {
    vibec_core::scope::set_library(&root_of(&st, &window)?, &path, library).map_err(err)
}

fn label_for(path: &Path) -> String {
    // FNV-1a，窗口 label 只能用字母数字
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("p-{h:016x}")
}

fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

#[tauri::command]
async fn open_project_window(app: AppHandle, path: String) -> R<()> {
    let root = canon(&path)?;
    let label = label_for(&root);
    touch_recent(&app, &root);
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        return w.set_focus().map_err(err);
    }
    let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let url = format!("index.html?root={}", pct(&root.to_string_lossy()));
    WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
        .visible(false)
        .background_color(settings::window_background(&app))
        .disable_drag_drop_handler()
        .title(format!("{name} — vibec"))
        .inner_size(1600.0, 960.0)
        .min_inner_size(1000.0, 600.0)
        .decorations(false)
        .build()
        .map_err(err)?;
    if let Some(l) = app.get_webview_window(LAUNCHER) {
        let _ = l.hide();
    }
    Ok(())
}

fn show_launcher(app: &AppHandle) -> R<()> {
    if let Some(w) = app.get_webview_window(LAUNCHER) {
        w.show().map_err(err)?;
        let _ = w.unminimize();
        return w.set_focus().map_err(err);
    }
    WebviewWindowBuilder::new(app, LAUNCHER, WebviewUrl::App("index.html?launcher=1".into()))
        .visible(false)
        .background_color(settings::window_background(app))
        .disable_drag_drop_handler()
        .title("vibec")
        .inner_size(860.0, 540.0)
        .resizable(false)
        .decorations(false)
        .center()
        .build()
        .map_err(err)?;
    Ok(())
}

#[tauri::command]
async fn open_launcher(app: AppHandle) -> R<()> {
    show_launcher(&app)
}

/// 启动页「在文件资源管理器中显示」：没有工程窗口时也能打开最近工程所在目录。
/// 只接受目录路径，且路径来自 canonicalize，不做任何命令插值。
#[tauri::command]
async fn launcher_reveal(path: String) -> R<()> {
    if path.trim().is_empty() {
        return Err("没有指定要打开的目录".into());
    }
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("目录不存在：{path}"));
    }
    if !p.is_dir() {
        return Err(format!("不是目录：{path}"));
    }
    let p = dunce(p.canonicalize().map_err(|e| format!("无法访问目录 {path}：{e}"))?);
    if !p.is_dir() {
        return Err(format!("不是目录：{}", p.display()));
    }
    #[cfg(windows)]
    let mut cmd = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(&p);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map_err(|e| format!("打开文件资源管理器失败：{e}"))?;
    Ok(())
}

/// 界面与主题就绪后才显示，避免 WebView 初始化的白底窗口。
#[tauri::command]
async fn window_ready(window: WebviewWindow) -> R<()> {
    window.show().map_err(err)
}

/// 前端完成未保存文件确认后调用；先隐藏，再销毁原生窗口。
#[tauri::command]
async fn close_project_window(window: WebviewWindow) -> R<()> {
    window.hide().map_err(err)?;
    if let Err(e) = window.destroy() {
        let _ = window.show();
        return Err(err(e));
    }
    Ok(())
}

// ---------- 工程窗口里的命令 ----------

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

fn watch(app: AppHandle, label: String, root: PathBuf, exclude: Vec<String>) -> Option<notify::RecommendedWatcher> {
    let last = std::sync::Arc::new(Mutex::new(Instant::now() - Duration::from_secs(10)));
    let root2 = root.clone();
    let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        if matches!(ev.kind, notify::EventKind::Access(_)) || !ev.paths.iter().any(|p| relevant(&root2, p, &exclude)) {
            return;
        }
        // 节流：前端自己再防抖
        let mut l = last.lock().unwrap();
        if l.elapsed() > Duration::from_millis(300) {
            *l = Instant::now();
            let _ = app.emit_to(label.as_str(), "vibec://changed", ());
        }
    })
    .ok()?;
    w.watch(&root, RecursiveMode::Recursive).ok()?;
    Some(w)
}

#[tauri::command]
async fn open_project(app: AppHandle, window: WebviewWindow, st: State<'_, AppState>, path: String) -> R<ProjectView> {
    let p = Project::open(canon(&path)?).map_err(err)?;
    let mut view = p.view();
    // 工程的 skill 跟着软件版本走（git 仓库写入公共目录 vibec/SKILL.md，不弄脏工作区）：缺了补上，旧了覆盖
    view.skill = store::ensure_skill(&p.root).unwrap_or("same").to_string();
    let label = window.label().to_string();
    let w = watch(app.clone(), label.clone(), p.root.clone(), p.config.exclude.clone());
    st.projects.lock().unwrap().insert(label, Opened { root: p.root.clone(), _watcher: w });
    touch_recent(&app, &p.root);
    Ok(view)
}

#[tauri::command]
async fn reload(window: WebviewWindow, st: State<'_, AppState>) -> R<ProjectView> {
    let root = root_of(&st, &window)?;
    Ok(Project::open(&root).map_err(err)?.view())
}

#[tauri::command]
async fn read_file(window: WebviewWindow, st: State<'_, AppState>, rel: String) -> R<String> {
    let root = root_of(&st, &window)?;
    let p = root.join(&rel);
    if !p.starts_with(&root) || rel.contains("..") {
        return Err("路径越界".into());
    }
    let bytes = std::fs::read(&p).map_err(err)?;
    Ok(vibec_core::text::decode(&bytes).0)
}

#[tauri::command]
async fn read_file_meta(window: WebviewWindow, st: State<'_, AppState>, rel: String, encoding: Option<vibec_core::text::Enc>) -> R<vibec_core::text::FileMeta> {
    vibec_core::text::read_file(&root_of(&st, &window)?, &rel, encoding).map_err(err)
}
#[tauri::command]
async fn write_file(window: WebviewWindow, st: State<'_, AppState>, rel: String, content: String, expected_mtime: Option<u64>, encoding: Option<vibec_core::text::Enc>) -> R<u64> {
    vibec_core::text::write_file(&root_of(&st, &window)?, &rel, &content, encoding.unwrap_or_default(), expected_mtime).map_err(err)
}
#[tauri::command]
async fn file_line_changes(window: WebviewWindow, st: State<'_, AppState>, rel: String) -> R<vibec_core::git::LineChanges> {
    vibec_core::git::file_line_changes(&root_of(&st, &window)?, &rel).map_err(err)
}

#[tauri::command]
async fn function_blocks(window: WebviewWindow, st: State<'_, AppState>, id: String) -> R<Vec<vibec_core::blocks::Block>> {
    let root = root_of(&st, &window)?;
    let p = Project::open(&root).map_err(err)?;
    let f = p.find(&id).map_err(err)?;
    p.blocks(f).map_err(err)
}

#[tauri::command]
async fn save_layout(window: WebviewWindow, st: State<'_, AppState>, view: String, positions: serde_json::Value) -> R<()> {
    let root = root_of(&st, &window)?;
    let _write = LAYOUT_WRITE.lock().map_err(err)?;
    let mut l = store::load_layout(&root).unwrap_or_default();
    if positions.as_object().is_some_and(|value| value.is_empty()) {
        l.views.remove(&view);
    } else {
        l.views.insert(view, positions);
    }
    store::save_layout(&root, &l).map_err(err)
}

#[tauri::command]
async fn save_notes(window: WebviewWindow, st: State<'_, AppState>, notes: BTreeMap<String, String>, stickies: Vec<store::Sticky>) -> R<()> {
    let root = root_of(&st, &window)?;
    let _write = LAYOUT_WRITE.lock().map_err(err)?;
    let mut l = store::load_layout(&root).unwrap_or_default();
    l.notes = notes.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect();
    l.stickies = stickies;
    store::save_layout(&root, &l).map_err(err)
}

// ---------- git 审阅、暂存与提交 ----------

#[tauri::command]
async fn git_file_patch(window: WebviewWindow, st: State<'_, AppState>, rel: String) -> R<String> {
    vibec_core::git::file_patch(&root_of(&st, &window)?, &rel).map_err(err)
}

#[tauri::command]
async fn git_status(window: WebviewWindow, st: State<'_, AppState>) -> R<vibec_core::git::GitStatus> {
    vibec_core::git::status(&root_of(&st, &window)?).map_err(err)
}

#[tauri::command]
async fn git_stage(window: WebviewWindow, st: State<'_, AppState>, paths: Vec<String>) -> R<()> {
    vibec_core::git::stage(&root_of(&st, &window)?, &paths).map_err(err)
}

#[tauri::command]
async fn git_unstage(window: WebviewWindow, st: State<'_, AppState>, paths: Vec<String>) -> R<()> {
    vibec_core::git::unstage(&root_of(&st, &window)?, &paths).map_err(err)
}

#[tauri::command]
async fn git_commit(window: WebviewWindow, st: State<'_, AppState>, message: String) -> R<String> {
    vibec_core::git::commit(&root_of(&st, &window)?, &message).map_err(err)
}

#[tauri::command]
async fn git_info(window: WebviewWindow, st: State<'_, AppState>, log_ref: Option<String>, author: Option<String>) -> R<vibec_core::git::GitInfo> {
    let root = root_of(&st, &window)?;
    Ok(vibec_core::git::info(&root, log_ref.as_deref(), author.as_deref()))
}

#[tauri::command]
async fn git_changes(window: WebviewWindow, st: State<'_, AppState>, target: String) -> R<vibec_core::git::Changes> {
    let root = root_of(&st, &window)?;
    let cfg = store::load_config(&root).unwrap_or_default();
    vibec_core::git::changes(&root, &cfg, &target).map_err(err)
}

#[tauri::command]
async fn save_answers(window: WebviewWindow, st: State<'_, AppState>, answers: BTreeMap<String, store::Answer>) -> R<()> {
    let root = root_of(&st, &window)?;
    let _write = LAYOUT_WRITE.lock().map_err(err)?;
    let mut l = store::load_layout(&root).map_err(err)?;
    l.answers = answers;
    store::save_layout(&root, &l).map_err(err)
}

// ---------- 安装 CLI ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Tools {
    /// PATH 里能找到 vibec 命令
    cli_on_path: bool,
    /// 随软件一起安装的 vibec.exe 所在目录
    cli_dir: Option<String>,
}

fn cli_dir() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.to_path_buf();
    d.join(if cfg!(windows) { "vibec.exe" } else { "vibec" }).is_file().then_some(d)
}

fn on_path() -> bool {
    let exe = if cfg!(windows) { "vibec.exe" } else { "vibec" };
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file())).unwrap_or(false)
}

#[tauri::command]
async fn tools_status() -> Tools {
    Tools {
        cli_on_path: on_path(),
        cli_dir: cli_dir().map(|d| d.to_string_lossy().to_string()),
    }
}

/// 把自带 vibec.exe 的目录加进“用户”PATH（只改当前用户，不需要管理员）
#[tauri::command]
async fn install_cli() -> R<String> {
    let dir = cli_dir().ok_or("没有找到随软件安装的 vibec.exe")?;
    let d = dir.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let script = format!(
            "$d='{}'; $p=[Environment]::GetEnvironmentVariable('Path','User'); if(-not $p){{$p=''}}; \
             if(($p -split ';') -notcontains $d){{ [Environment]::SetEnvironmentVariable('Path', ($p.TrimEnd(';') + ';' + $d).TrimStart(';'), 'User') }}",
            d.replace('\'', "''")
        );
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(err)?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        }
    }
    Ok(d)
}

// 笔记路径固定；首次创建时校验目录与文件的真实路径，防止链接指向工程外。
fn project_notes_path(root: &Path) -> R<PathBuf> {
    let base = root.canonicalize().map_err(err)?;
    let directory = base.join(".vibec");
    std::fs::create_dir_all(&directory).map_err(err)?;
    if directory.canonicalize().map_err(err)? != directory { return Err("笔记目录不能是符号链接".into()); }
    let file = directory.join("notes.md");
    if std::fs::symlink_metadata(&file).is_ok() && file.canonicalize().map_err(err)? != file { return Err("笔记文件不能是符号链接".into()); }
    Ok(file)
}
#[tauri::command]
async fn read_project_notes(window: WebviewWindow, st: State<'_, AppState>) -> R<String> {
    let file = project_notes_path(&root_of(&st, &window)?)?;
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(err(e)),
    }
}
#[tauri::command]
async fn write_project_notes(window: WebviewWindow, st: State<'_, AppState>, content: String) -> R<()> {
    let _guard = LAYOUT_WRITE.lock().map_err(err)?;
    let file = project_notes_path(&root_of(&st, &window)?)?;
    std::fs::write(file, content.as_bytes()).map_err(err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .manage(term::Terminals::default())
        .on_window_event(|w, e| {
            // 工程窗口由前端先确认未保存内容；启动器与设置窗口可立即隐藏。
            if matches!(e, WindowEvent::CloseRequested { .. }) && !w.label().starts_with("p-") {
                let _ = w.hide();
            }
            if let WindowEvent::Destroyed = e {
                let app = w.app_handle();
                app.state::<term::Terminals>().close_window(w.label());
                if w.label().starts_with("p-") {
                    app.state::<AppState>().projects.lock().unwrap().remove(w.label());
                    // 最后一个工程窗口关掉 → 回到启动器（和 JetBrains 一样）
                    let others = app.webview_windows().keys().any(|l| l.starts_with("p-") && l != w.label());
                    if !others && settings::show_launcher_on_close(app) {
                        // 不在窗口事件回调里直接建窗口（Windows 上会死锁），交给异步任务
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = show_launcher(&app);
                        });
                    } else if !others {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Some(launcher) = app.get_webview_window(LAUNCHER) {
                                let _ = launcher.destroy();
                            }
                        });
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            window_ready, close_project_window,
            ai_config, ai_save, ai_test, ai_slugs,
            term::term_spawn,
            term::term_write,
            term::term_resize,
            term::term_kill,
            read_project_notes,
            write_project_notes,
            settings::get_settings,
            settings::save_settings,
            settings::open_settings,
            settings::settings_info,
            settings::open_settings_directory,
            loop_state, loop_act, loop_prompt, loop_changes, loop_file, loop_save_image, loop_image, loop_init_preview, loop_init_repo,
            search_text,
            complete,
            recent_list,
            recent_remove,
            project_brief,
            scan_dirs,
            set_library,
            init_project,
            open_project_window,
            open_launcher,
            launcher_reveal,
            open_project,
            reload,
            read_file,
            files::list_files,
            files::excluded_dirs,
            files::list_dirs,
            files::create_file,
            files::create_dir,
            files::rename_path,
            files::delete_path,
            files::reveal_path,
            read_file_meta,
            write_file,
            file_line_changes,
            function_blocks,
            save_layout,
            save_notes,
            git_info,
            git_status,
            git_file_patch,
            git_stage,
            git_unstage,
            git_commit,
            git_changes,
            save_answers,
            tools_status,
            install_cli
        ])
        .run(tauri::generate_context!())
        .expect("启动 vibec 失败");
}
