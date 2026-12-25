//! 命令汇总、语言与基础应用信息、安全外链与 IPC 调用来源守卫。

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::ipc::Invoke;
use tauri::Manager;
use url::Url;
use vibec_canvas as canvas;
use vibec_files as files;
use vibec_flow as flow;

pub type Out = Result<Value, String>;

fn out<T: serde::Serialize>(v: Result<T, String>) -> Out {
    serde_json::to_value(v?).map_err(|e| e.to_string())
}

/// 给 AI 用的命令行，和主程序放在同一个目录。
pub fn vbc_path() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.with_file_name("vbc.exe")
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
}

/// 某个命令里程序自己出了错，记录日志并报给界面，别让它一直等着。
pub fn guard(f: impl FnOnce() -> Out) -> Out {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
        crate::log::write_line("COMMAND_PANIC", "caught panic inside IPC command");
        Err(vibec_lang::tr!(
            "程序内部出错了，这一步没有做成",
            "An internal error occurred; this step could not be completed"
        ))
    })
}

macro_rules! commands {
    ($($name:ident($($arg:ident: $ty:ty),*) => $body:expr;)*) => {
        mod cmd {
            use super::*;
            $(
                #[tauri::command(async)]
                pub fn $name($($arg: $ty),*) -> Out {
                    guard(move || $body)
                }
            )*
        }

        /// 注册全部命令，并在分发前校验调用来源必须是主界面自身。
        pub fn handler() -> impl Fn(Invoke) -> bool {
            let inner: Box<dyn Fn(Invoke) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
                $(cmd::$name),*,
                image,
                uat_pic,
                app_info,
                sample,
                crate::term::term_shells,
                crate::term::term_tools,
                crate::term::term_open,
                crate::term::term_write,
                crate::term::term_resize,
                crate::term::term_ack,
                crate::term::term_kill,
                crate::term::term_list,
                crate::term::ssh_hosts,
                crate::term::ssh_conns,
                crate::term::ssh_save,
                crate::term::ssh_remove,
                crate::term::ssh_open,
                crate::plugins::plugins,
                crate::plugins::plugin_inspect,
                crate::plugins::plugin_install,
                crate::plugins::plugin_uninstall,
                crate::plugins::plugin_enable,
                crate::plugins::plugin_storage_get,
                crate::plugins::plugin_storage_set,
                crate::plugins::plugin_settings_get,
                crate::plugins::plugin_settings_set,
                crate::plugins::plugin_folder,
                crate::update::update_check,
                crate::update::update_install,
                crate::acp::acp_agents,
                crate::acp::acp_install,
                crate::acp::acp_uninstall,
                crate::acp::acp_enable,
                crate::acp::acp_trust,
                crate::acp::acp_env,
                crate::acp::acp_custom,
                crate::acp::acp_remove,
                crate::acp::chat_listen,
                crate::acp::chat_list,
                crate::acp::chat_new,
                crate::acp::chat_open,
                crate::acp::chat_start,
                crate::acp::chat_send,
                crate::acp::chat_cancel,
                crate::acp::chat_option,
                crate::acp::chat_answer,
                crate::acp::chat_login,
                crate::acp::chat_stop,
                crate::acp::chat_rename,
                crate::acp::chat_delete,
                crate::acp::chat_mark,
                crate::acp::chat_search,
                crate::acp::chat_fork,
                crate::acp::chat_sessions,
                crate::acp::chat_import,
            ]);
            move |invoke| {
                if !is_trusted_ipc(&invoke.message) {
                    let url_str = invoke
                        .message
                        .webview_ref()
                        .url()
                        .map(|u| u.to_string())
                        .unwrap_or_else(|_| "<unknown>".to_string());
                    crate::log::write_line(
                        "SECURITY",
                        &format!("blocked IPC command={} url={url_str}", invoke.message.command()),
                    );
                    invoke.resolver.reject(vibec_lang::tr!(
                        "已拒绝来自非主界面的调用",
                        "Rejected IPC call from an untrusted origin"
                    ));
                    return true;
                }
                inner(invoke)
            }
        }
    };
}

commands! {
    vbc() => Ok(json!(vbc_path()));
    lang() => Ok(json!(vibec_lang::code()));
    set_lang(code: String) => {
        vibec_lang::save(&code).map_err(|e| vibec_lang::tr!(
            "保存语言设置失败：{e}",
            "Failed to save language preference: {e}"
        ))?;
        Ok(json!(vibec_lang::code()))
    };
    log_error(text: String) => {
        crate::log::log_frontend_error(&text)?;
        Ok(json!(true))
    };
    open_logs() => {
        let dir = crate::log::logs_dir();
        std::fs::create_dir_all(&dir).map_err(|e| vibec_lang::tr!(
            "无法创建日志目录：{e}",
            "Failed to create logs directory: {e}"
        ))?;
        open_in_explorer(&dir)?;
        Ok(json!(true))
    };
    open_url(url: String) => {
        let safe = validate_external_https_url(&url)?;
        open_url_with_shell(&safe)?;
        Ok(json!(true))
    };
    open(path: PathBuf) => out(files::open(&path));
    init(root: PathBuf) => out(files::init(&root));
    list(root: PathBuf) => out(files::list(&root));
    read(root: PathBuf, path: String) => out(files::read(&root, &path));
    save(root: PathBuf, path: String, text: String, hash: String) => out(files::save(&root, &path, &text, &hash));
    status(root: PathBuf) => out(files::status(&root));
    diff(root: PathBuf, path: String, base: Option<String>, head: Option<String>) => out(files::diff(&root, &path, base.as_deref(), head.as_deref()));
    commit(root: PathBuf, paths: Vec<String>, message: String) => out(files::commit(&root, &paths, &message));
    graph(root: PathBuf, n: usize) => out(files::graph(&root, n));
    show(root: PathBuf, hash: String) => out(files::show(&root, &hash));
    commits(root: PathBuf, base: String, head: String) => out(files::commits(&root, &base, &head));
    make(root: PathBuf, path: String, dir: bool) => out(files::make(&root, &path, dir));
    rename(root: PathBuf, from: String, to: String) => out(files::rename(&root, &from, &to));
    copy(root: PathBuf, from: String, to_dir: String) => out(files::copy(&root, &from, &to_dir));
    trash(root: PathBuf, path: String) => out(files::trash(&root, &path));
    reveal(root: PathBuf, path: String) => out(files::reveal(&root, &path));
    terminal(root: PathBuf, path: String) => out(files::terminal(&root, &path));
    empty_dirs(root: PathBuf) => out(files::empty_dirs(&root));
    find(root: PathBuf, q: files::Find) => out(files::find(&root, &q));
    symbols(root: PathBuf) => out(files::symbols(&root));
    head_text(root: PathBuf, path: String) => out(files::head_text(&root, &path));
    git_user(root: PathBuf) => out(files::git_user(&root));
    set_git_user(root: PathBuf, name: String, email: String) => out(files::set_git_user(&root, &name, &email).and_then(|_| files::git_user(&root)));
    stamp(root: PathBuf) => out(files::stamp(&root));
    canvas(root: PathBuf) => canvas::load(&canvas::Tree::Dir(root)).map(|l| json!({"graph": l.graph, "problems": l.problems}));
    review(root: PathBuf, id: u64, n: u32) => review_pr(&root, id, n);
    issues(root: PathBuf) => out(flow::issues(&root));
    create(root: PathBuf, title: String, body: String, drawing: Option<Value>, unnamed: bool) => out(flow::create_with(&root, &title, &body, drawing.as_ref(), unnamed));
    drawing(root: PathBuf, id: u64) => out(flow::drawing(&root, id));
    close(root: PathBuf, id: u64) => out(flow::close(&root, id));
    reopen(root: PathBuf, id: u64) => out(flow::reopen(&root, id));
    comment(root: PathBuf, id: u64, n: u32, func: String, step: String, label: String, text: String) => out(flow::comment(&root, id, n, &func, &step, &label, &text));
    uncomment(root: PathBuf, id: u64, n: u32, comment_id: String) => out(flow::uncomment(&root, id, n, &comment_id));
    seen(root: PathBuf, id: u64, n: u32, func: String, on: bool) => out(flow::seen(&root, id, n, &func, on));
    reject(root: PathBuf, id: u64, n: u32, head: String) => out(flow::reject(&root, id, n, &head));
    merge(root: PathBuf, id: u64, n: u32, head: String) => out(flow::merge(&root, id, n, &head));
    finish(root: PathBuf, id: u64) => out(flow::finish(&root, id));
    uat_save(root: PathBuf, id: u64, steps: Vec<flow::UatItem>, say: String) => out(flow::uat_save(&root, id, steps, &say));
    uat_submit(root: PathBuf, id: u64, steps: Vec<flow::UatItem>, say: String, status: String, head: String) => out(flow::uat_submit(&root, id, steps, &say, &status, &head));
    uat_head(root: PathBuf, id: u64) => out(flow::uat_head(&root, id));
    outside(root: PathBuf, id: u64, n: u32) => out(flow::outside(&root, id, n));
    rules(root: PathBuf) => out(flow::rules(&root));
    set_rules(root: PathBuf, rules: flow::Rules) => out(flow::set_rules(&root, &rules).and_then(|_| flow::rules(&root)));
    prompt(root: PathBuf, kind: String, id: u64, n: u32) => out(flow::prompt(&root, &kind, id, n, &vbc_path()));
    prompt_file(root: PathBuf, kind: String, id: u64, n: u32, extra: String) => out(flow::prompt_file(&root, &kind, id, n, &extra, &vbc_path()));
    has_git() => Ok(json!(flow::has_git()));
}

/// 在“文档\Vibec”下建一份示例工程，返回它的路径。
#[tauri::command(async)]
fn sample(app: tauri::AppHandle) -> Out {
    guard(move || {
        let docs = app.path().document_dir().map_err(|e| {
            vibec_lang::tr!(
                "找不到“文档”文件夹：{e}",
                "Could not find your Documents folder: {e}"
            )
        })?;
        let dir = flow::sample(&docs.join("Vibec"), vibec_lang::code())?;
        Ok(json!(dir.to_string_lossy().replace('\\', "/")))
    })
}

/// 返回客户端版本、操作系统、WebView 版本、数据目录和日志目录。
#[tauri::command(async)]
fn app_info(app: tauri::AppHandle) -> Out {
    guard(move || {
        let webview = tauri::webview_version().unwrap_or_default();
        Ok(json!({
            "version": app.package_info().version.to_string(),
            "os": std::env::consts::OS,
            "webview": webview,
            "data_dir": vibec_lang::data_dir().to_string_lossy().into_owned(),
            "logs_dir": crate::log::logs_dir().to_string_lossy().into_owned(),
        }))
    })
}

/// 图片直接传字节，不绕 json。
#[tauri::command(async)]
fn image(root: PathBuf, path: String) -> Result<tauri::ipc::Response, String> {
    files::bytes(&root, &path).map(tauri::ipc::Response::new)
}

/// 验收图片直接传原始字节，元信息通过请求头传递。
#[tauri::command]
fn uat_pic(request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes,
        _ => {
            return Err(vibec_lang::tr!(
                "验收图片请求体必须是原始字节",
                "Acceptance image body must be raw bytes"
            ));
        }
    };
    let headers = request.headers();
    let root_raw = header_str(headers, "root")?;
    let root = PathBuf::from(percent_decode_utf8(root_raw)?);
    let id_raw = header_str(headers, "id")?;
    let id = id_raw.trim().parse::<u64>().map_err(|_| {
        vibec_lang::tr!(
            "请求头 id 必须是正整数：{id_raw}",
            "Header id must be a positive integer: {id_raw}"
        )
    })?;
    let ext = header_str(headers, "ext")?;
    flow::uat_pic(&root, id, ext, bytes)
}

fn header_str<'a>(headers: &'a tauri::http::HeaderMap, name: &str) -> Result<&'a str, String> {
    headers
        .get(name)
        .ok_or_else(|| vibec_lang::tr!("缺少请求头 {name}", "Missing header {name}"))?
        .to_str()
        .map_err(|_| {
            vibec_lang::tr!(
                "请求头 {name} 必须是合法 ASCII 字符串",
                "Header {name} must be a valid ASCII string"
            )
        })
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 解码等同 JS encodeURIComponent 的 percent 编码并校验 UTF-8（不把 '+' 转成空格）。
fn percent_decode_utf8(input: &str) -> Result<String, String> {
    let src = input.as_bytes();
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        if src[i] == b'%' {
            if i + 2 >= src.len() {
                return Err(vibec_lang::tr!(
                    "请求头 root 的 percent 编码不完整",
                    "Incomplete percent-encoding in header root"
                ));
            }
            let hi = hex_val(src[i + 1]).ok_or_else(|| {
                vibec_lang::tr!(
                    "请求头 root 的 percent 编码无效",
                    "Invalid percent-encoding in header root"
                )
            })?;
            let lo = hex_val(src[i + 2]).ok_or_else(|| {
                vibec_lang::tr!(
                    "请求头 root 的 percent 编码无效",
                    "Invalid percent-encoding in header root"
                )
            })?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(src[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out).map_err(|_| {
        vibec_lang::tr!(
            "请求头 root 不是有效的 UTF-8 编码",
            "Header root is not valid UTF-8"
        )
    })?;
    if decoded.trim().is_empty() {
        return Err(vibec_lang::tr!(
            "请求头 root 不能为空",
            "Header root cannot be empty"
        ));
    }
    Ok(decoded)
}

fn review_pr(root: &Path, id: u64, n: u32) -> Out {
    let list = flow::issues(root)?;
    let pr = list
        .iter()
        .filter(|i| i.id == id)
        .flat_map(|i| &i.prs)
        .find(|p| p.n == n)
        .ok_or_else(|| vibec_lang::tr!("找不到这个 PR", "PR not found"))?;
    canvas::review(root, &pr.base, &pr.head)
}

/// 严格校验 IPC 来源：阻止任何插件子框架（http://vibec-plugin.localhost）或未知源调用应用命令。
pub fn is_trusted_ipc(message: &tauri::ipc::InvokeMessage) -> bool {
    let Ok(webview_url) = message.webview_ref().url() else {
        return false;
    };
    if !is_trusted_app_origin(&webview_url) {
        return false;
    }
    if let Some(origin_val) = message.headers().get(tauri::http::header::ORIGIN) {
        let Ok(origin_str) = origin_val.to_str() else {
            return false;
        };
        let Ok(origin_url) = Url::parse(origin_str) else {
            return false;
        };
        if !is_trusted_app_origin(&origin_url) {
            return false;
        }
    }
    true
}

/// 判断给定 URL 是否属于 Vibec 主界面自身来源（排除 vibec-plugin.localhost 及其他外部站点）。
pub fn is_trusted_app_origin(url: &Url) -> bool {
    let scheme = url.scheme();
    let host = url.host_str().unwrap_or("");
    let port = url.port();

    if scheme == "tauri" && host.eq_ignore_ascii_case("localhost") && port.is_none() {
        return true;
    }
    if (scheme == "http" || scheme == "https")
        && host.eq_ignore_ascii_case("tauri.localhost")
        && port.is_none()
    {
        return true;
    }
    #[cfg(debug_assertions)]
    if scheme == "http"
        && (host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1")
        && port == Some(1437)
    {
        return true;
    }
    false
}

/// 严格校验外链地址：仅允许合法的 `https://` URL。
pub fn validate_external_https_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(vibec_lang::tr!(
            "网址为空或包含非法字符",
            "URL is empty or contains invalid characters"
        ));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| vibec_lang::tr!("网址格式无效：{trimmed}", "Invalid URL format: {trimmed}"))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err(vibec_lang::tr!(
            "出于安全考虑，只允许打开 https:// 链接",
            "For security reasons, only https:// links are allowed"
        ));
    }
    Ok(parsed.to_string())
}

/// 在系统资源管理器中打开指定目录。
pub fn open_in_explorer(dir: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(dir)
            .spawn()
            .map_err(|e| {
                vibec_lang::tr!(
                    "打开资源管理器失败：{e}",
                    "Failed to open File Explorer: {e}"
                )
            })?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        Err(vibec_lang::tr!(
            "当前系统不支持打开资源管理器",
            "Opening File Explorer is not supported on this OS"
        ))
    }
}

#[cfg(windows)]
fn open_url_with_shell(url: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let target: Vec<u16> = OsStr::new(url).encode_wide().chain(Some(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if res as isize <= 32 {
        return Err(vibec_lang::tr!(
            "无法打开浏览器链接（错误码 {code}）",
            "Failed to open link in browser (code {code})",
            code = res as isize
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn open_url_with_shell(_url: &str) -> Result<(), String> {
    Err(vibec_lang::tr!(
        "当前系统不支持打开外链",
        "Opening external URLs is not supported on this OS"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_trusted_app_origins() {
        assert!(is_trusted_app_origin(
            &Url::parse("http://tauri.localhost/").unwrap()
        ));
        assert!(is_trusted_app_origin(
            &Url::parse("https://tauri.localhost/index.html").unwrap()
        ));
        assert!(is_trusted_app_origin(
            &Url::parse("tauri://localhost/").unwrap()
        ));
        assert!(!is_trusted_app_origin(
            &Url::parse("http://vibec-plugin.localhost/a.b/__main__").unwrap()
        ));
        assert!(!is_trusted_app_origin(
            &Url::parse("http://tauri.localhost:8080/").unwrap()
        ));
        assert!(!is_trusted_app_origin(
            &Url::parse("https://example.com/").unwrap()
        ));
        assert!(!is_trusted_app_origin(&Url::parse("about:blank").unwrap()));
    }

    #[test]
    fn rejects_non_https_urls() {
        assert!(validate_external_https_url("https://github.com/ana52070/vibec").is_ok());
        assert!(validate_external_https_url("http://example.com").is_err());
        assert!(validate_external_https_url("javascript:alert(1)").is_err());
        assert!(validate_external_https_url("file:///C:/Windows/System32/cmd.exe").is_err());
        assert!(validate_external_https_url("https://example.com/\r\ncalc").is_err());
    }
}
