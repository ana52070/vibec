use crate::{git, Desc};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use vibec_lang::tr;

mod bundle {
    include!(concat!(env!("OUT_DIR"), "/sample_bundle.rs"));
}

#[derive(Deserialize)]
struct SampleIssueSpec {
    title: String,
    body: String,
}

struct CleanupGuard {
    dir: Option<PathBuf>,
}

impl CleanupGuard {
    fn new(dir: PathBuf) -> Self {
        Self { dir: Some(dir) }
    }

    fn disarm(&mut self) -> PathBuf {
        self.dir.take().expect("cleanup guard already disarmed")
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        if let Some(dir) = self.dir.take() {
            clear_readonly_recursive(&dir);
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

fn clear_readonly_recursive(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if let Ok(meta) = fs::symlink_metadata(&p) {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        perms.set_mode(perms.mode() | 0o200);
                    }
                    #[cfg(not(unix))]
                    #[allow(clippy::permissions_set_readonly_false)]
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(&p, perms);
                }
                if meta.is_dir() {
                    clear_readonly_recursive(&p);
                }
            }
        }
    }
}

/// 在 `parent` 下创建可体验、可审 PR 的示例工程（`vibec-demo`、`vibec-demo-2`……），不覆盖已有目录。
pub fn sample(parent: &Path, lang: &str) -> Result<PathBuf, String> {
    git::ensure_git_version()?;

    let is_zh = lang.trim().to_ascii_lowercase().starts_with("zh");
    let entries = if is_zh {
        bundle::SAMPLE_ZH
    } else {
        bundle::SAMPLE_EN
    };
    if entries.is_empty() {
        return Err(tr!(
            "当前构建没有内嵌示例工程资源，无法生成示例。",
            "No sample project assets are bundled in this build."
        ));
    }

    if parent.exists() && !parent.is_dir() {
        let p = git::norm_slash(parent);
        return Err(tr!(
            "目标路径不是文件夹：{p}。请选一个目录后再生成示例工程。",
            "Target path is not a folder: {p}. Choose a directory for the sample project."
        ));
    }
    if !parent.exists() {
        fs::create_dir_all(parent).map_err(|e| {
            let p = git::norm_slash(parent);
            if e.kind() == io::ErrorKind::PermissionDenied {
                tr!(
                    "目录只读，无法创建 {p}。请检查权限或换一个目录。",
                    "No write permission to create {p}. Check permissions or pick another folder."
                )
            } else {
                tr!("无法创建目录 {p}：{e}", "Could not create folder {p}: {e}")
            }
        })?;
    }

    let target = create_unique_demo_dir(parent)?;
    let mut guard = CleanupGuard::new(target.clone());

    build_sample_repo(&target, entries, is_zh)?;

    Ok(guard.disarm())
}

fn create_unique_demo_dir(parent: &Path) -> Result<PathBuf, String> {
    for n in 1..=10_000u32 {
        let name = if n == 1 {
            "vibec-demo".to_string()
        } else {
            format!("vibec-demo-{n}")
        };
        let cand = parent.join(name);
        match fs::create_dir(&cand) {
            Ok(()) => return Ok(cand),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                let p = git::norm_slash(parent);
                return Err(tr!(
                    "目录只读，无法在 {p} 下创建示例工程。请检查权限或换一个目录。",
                    "No write permission to create the sample project in {p}. Check permissions or pick another folder."
                ));
            }
            Err(e) => {
                let p = git::norm_slash(&cand);
                return Err(tr!(
                    "创建示例目录失败（{p}）：{e}",
                    "Could not create sample folder ({p}): {e}"
                ));
            }
        }
    }
    Err(tr!(
        "无法在目标目录下找到可用的 vibec-demo 名称",
        "Could not find an available vibec-demo folder name"
    ))
}

fn build_sample_repo(target: &Path, entries: &[(&str, &[u8])], is_zh: bool) -> Result<(), String> {
    let find = |key: &str| -> Option<&[u8]> {
        entries
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, data)| *data)
    };

    // 1. 原样拷贝 main/（文本文件换行固定 LF）
    let mut wrote_main = false;
    for (k, data) in entries {
        if let Some(rel) = k.strip_prefix("main/") {
            write_sample_file(target, rel, data)?;
            wrote_main = true;
        }
    }
    if !wrote_main {
        return Err(tr!(
            "示例资源缺少 main/ 目录，无法生成工程。",
            "Sample bundle is missing main/ files."
        ));
    }

    // 2. 初始化 Git 仓库，仅在本仓库设置身份与 LF
    git::ok(target, &["init", "-b", "main"]).map_err(|e| {
        tr!(
            "初始化示例仓库失败：{e}",
            "Could not initialize sample repo: {e}"
        )
    })?;
    git::ok(target, &["config", "--local", "user.name", "Vibec Demo"])?;
    git::ok(
        target,
        &["config", "--local", "user.email", "demo@vibec.local"],
    )?;
    git::ok(target, &["config", "--local", "core.autocrlf", "false"])?;
    git::ok(target, &["config", "--local", "core.eol", "lf"])?;
    git::ok(target, &["config", "--local", "commit.gpgsign", "false"])?;
    git::ok(target, &["add", "-A"])?;
    let init_msg = if is_zh {
        "初始提交"
    } else {
        "Initial commit"
    };
    git::ok(target, &["commit", "--allow-empty", "-m", init_msg])?;

    // 3. 建需求并起名
    let issue_bytes = find("issue.json").ok_or_else(|| {
        tr!(
            "示例资源缺少 issue.json，无法生成示例。",
            "Sample bundle is missing issue.json."
        )
    })?;
    let issue_raw = String::from_utf8(issue_bytes.to_vec()).map_err(|e| {
        tr!(
            "示例 issue.json 不是有效 UTF-8：{e}",
            "Sample issue.json is not valid UTF-8: {e}"
        )
    })?;
    let issue_spec: SampleIssueSpec = serde_json::from_str(
        issue_raw.strip_prefix('\u{feff}').unwrap_or(&issue_raw),
    )
    .map_err(|e| {
        tr!(
            "示例 issue.json 格式有误：{e}",
            "Sample issue.json is invalid: {e}"
        )
    })?;

    let created = crate::create_with(target, &issue_spec.title, &issue_spec.body, None, true)?;
    crate::name(target, created.id, &issue_spec.title)?;

    // 4. 收集 prs/<n>/ 编号并按数值升序执行真实 flow
    let mut pr_nums = BTreeSet::new();
    for (k, _) in entries {
        if let Some(rest) = k.strip_prefix("prs/") {
            if let Some((num_str, _)) = rest.split_once('/') {
                if let Ok(num) = num_str.parse::<u32>() {
                    pr_nums.insert(num);
                }
            }
        }
    }

    for num in pr_nums {
        let prefix = format!("prs/{num}/");
        let desc_bytes = find(&format!("{prefix}desc.json")).ok_or_else(|| {
            tr!(
                "示例 PR {num} 缺少 desc.json。",
                "Sample PR {num} is missing desc.json."
            )
        })?;
        let desc_raw = String::from_utf8(desc_bytes.to_vec()).map_err(|e| {
            tr!(
                "示例 PR {num} 的 desc.json 不是有效 UTF-8：{e}",
                "Sample PR {num} desc.json is not valid UTF-8: {e}"
            )
        })?;
        let desc: Desc = serde_json::from_str(
            desc_raw.strip_prefix('\u{feff}').unwrap_or(&desc_raw),
        )
        .map_err(|e| {
            tr!(
                "示例 PR {num} 的 desc.json 格式有误：{e}",
                "Sample PR {num} desc.json is invalid: {e}"
            )
        })?;

        let start_title = find(&format!("{prefix}start.txt"))
            .and_then(|b| String::from_utf8(b.to_vec()).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| desc.title.clone());

        let started = crate::start_named(target, created.id, &start_title)?;
        let wt = PathBuf::from(&started.dir);

        let files_prefix = format!("{prefix}files/");
        for (k, data) in entries {
            if let Some(rel) = k.strip_prefix(&files_prefix) {
                write_sample_file(&wt, rel, data)?;
            }
        }

        let commit_msg = find(&format!("{prefix}commit.txt"))
            .and_then(|b| String::from_utf8(b.to_vec()).ok())
            .map(|s| normalize_lf_text(&s).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| start_title.clone());

        git::ok(&wt, &["add", "-A"])?;
        git::ok(&wt, &["commit", "-m", &commit_msg])?;

        let submitted = crate::submit(target, created.id, started.n, desc)?;
        if find(&format!("{prefix}merge")).is_some() {
            let head = submitted
                .issue
                .prs
                .iter()
                .find(|p| p.n == started.n)
                .map(|p| p.head.clone())
                .unwrap_or_default();
            crate::merge(target, created.id, started.n, &head)?;
        }
    }

    Ok(())
}

fn write_sample_file(root: &Path, rel: &str, data: &[u8]) -> Result<(), String> {
    let dest = join_safe_rel(root, rel)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            let p = git::norm_slash(parent);
            tr!("无法创建目录 {p}：{e}", "Could not create folder {p}: {e}")
        })?;
    }
    if data.contains(&0) {
        fs::write(&dest, data).map_err(|e| {
            tr!(
                "写入示例文件失败（{rel}）：{e}",
                "Could not write sample file ({rel}): {e}"
            )
        })
    } else {
        let normalized = normalize_lf_bytes(data);
        fs::write(&dest, normalized).map_err(|e| {
            tr!(
                "写入示例文件失败（{rel}）：{e}",
                "Could not write sample file ({rel}): {e}"
            )
        })
    }
}

fn normalize_lf_bytes(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i] == b'\r' {
            out.push(b'\n');
            if data.get(i + 1) == Some(&b'\n') {
                i += 2;
            } else {
                i += 1;
            }
        } else {
            out.push(data[i]);
            i += 1;
        }
    }
    out
}

fn normalize_lf_text(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn join_safe_rel(root: &Path, raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(tr!(
            "示例资源路径非法：{raw}",
            "Invalid path in sample bundle: {raw}"
        ));
    }
    let bytes = raw.as_bytes();
    if bytes[0] == b'/' || bytes[0] == b'\\' || (bytes.len() >= 2 && bytes[1] == b':') {
        return Err(tr!(
            "示例资源路径必须是相对路径：{raw}",
            "Sample bundle path must be relative: {raw}"
        ));
    }
    let mut out = root.to_path_buf();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => {
                return Err(tr!(
                    "示例资源路径不允许包含 .. 或绝对路径：{raw}",
                    "Sample bundle path cannot contain .. or absolute segments: {raw}"
                ));
            }
        }
    }
    Ok(out)
}
