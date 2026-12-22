use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, OnceLock};
use vibec_lang::tr;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MIN_GIT_VERSION: (u32, u32) = (2, 38);

type CachedGitVersion = Option<(OsString, (u32, u32))>;

static GIT_VERSION_CACHE: OnceLock<Mutex<CachedGitVersion>> = OnceLock::new();

/// 构造统一配置的 git 命令（不弹窗、不交互、不转义中文路径）。
pub fn git_cmd(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-c")
        .arg("core.quotepath=false")
        .arg("-C")
        .arg(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn map_spawn_err(e: io::Error, op: &str) -> String {
    if e.kind() == io::ErrorKind::NotFound {
        tr!(
            "找不到 Git。请先安装 Git（2.38 或以上版本），确认 git 在 PATH 中后重试。",
            "Git was not found. Install Git 2.38 or later, make sure git is in your PATH, and try again."
        )
    } else {
        tr!(
            "无法启动 {op}：{e}。请检查 Git 是否安装正常。",
            "Could not start {op}: {e}. Check that Git is installed properly."
        )
    }
}

pub fn classify_git_err(dir: &Path, stderr: &str) -> Option<String> {
    let lower = stderr.to_ascii_lowercase();
    let p = norm_slash(dir);
    if lower.contains("dubious ownership") || lower.contains("safe.directory") {
        return Some(tr!(
            "Git 拒绝访问这个仓库，因为目录属主与当前用户不同。请在终端运行：git config --global --add safe.directory \"{p}\"",
            "Git blocked access because this repository is owned by another user. Run: git config --global --add safe.directory \"{p}\""
        ));
    }
    if lower.contains("author identity unknown")
        || lower.contains("please tell me who you are")
        || lower.contains("unable to auto-detect email")
        || lower.contains("empty ident name")
    {
        return Some(tr!(
            "还没有设置 Git 用户名或邮箱，无法创建提交。请在 Vibec 设置里填写提交身份，或运行 git config --global user.name \"你的名字\" 和 git config --global user.email \"you@example.com\"。",
            "Git user.name or user.email is not set, so the commit could not be created. Set your Git identity in Vibec Settings, or run git config --global user.name \"Your Name\" and git config --global user.email \"you@example.com\"."
        ));
    }
    if lower.contains("permission denied")
        || lower.contains("access is denied")
        || lower.contains("read-only file system")
    {
        return Some(tr!(
            "目录或文件只读，没有写入权限（{p}）。请检查权限或取消只读属性后重试。",
            "No write permission for {p} (it may be read-only). Check permissions and try again."
        ));
    }
    None
}

pub fn parse_git_version(raw: &str) -> Option<(u32, u32)> {
    let token = raw.split_whitespace().find(|part| {
        let mut segs = part.split('.');
        segs.next()
            .is_some_and(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()))
            && segs
                .next()
                .is_some_and(|b| !b.is_empty() && b.bytes().all(|b| b.is_ascii_digit()))
    })?;
    let mut segs = token.split('.');
    let major = segs.next()?.parse::<u32>().ok()?;
    let minor = segs.next()?.parse::<u32>().ok()?;
    Some((major, minor))
}

pub fn ensure_git_version() -> Result<(), String> {
    let path_env = std::env::var_os("PATH").unwrap_or_default();
    let cache = GIT_VERSION_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_path, ver)) = guard.as_ref() {
            if cached_path == &path_env {
                if *ver < MIN_GIT_VERSION {
                    let (maj, min) = ver;
                    return Err(tr!(
                        "Git 版本过低（当前 {maj}.{min}，需要 2.38 或以上）。请升级 Git 后重试。",
                        "Git {maj}.{min} is too old (Vibec requires 2.38 or later). Upgrade Git and try again."
                    ));
                }
                return Ok(());
            }
        }
    }

    let mut cmd = Command::new("git");
    cmd.arg("--version").env("LC_ALL", "C");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| map_spawn_err(e, "git"))?;
    if !out.status.success() {
        let err = format_err(&out);
        return Err(tr!(
            "无法读取 Git 版本：{err}。请检查 Git 安装是否完整。",
            "Could not check Git version: {err}. Check that Git is installed properly."
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let ver = parse_git_version(&stdout).ok_or_else(|| {
        let raw = stdout.trim();
        tr!(
            "无法识别 Git 版本输出：{raw}。请确认 git 是官方 Git（2.38 或以上）。",
            "Could not parse Git version output: {raw}. Make sure Git 2.38 or later is installed."
        )
    })?;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((path_env, ver));
    }
    if ver < MIN_GIT_VERSION {
        let (maj, min) = ver;
        return Err(tr!(
            "Git 版本过低（当前 {maj}.{min}，需要 2.38 或以上）。请升级 Git 后重试。",
            "Git {maj}.{min} is too old (Vibec requires 2.38 or later). Upgrade Git and try again."
        ));
    }
    Ok(())
}

pub fn run(dir: &Path, args: &[&str]) -> Result<Output, String> {
    git_cmd(dir)
        .args(args)
        .output()
        .map_err(|e| map_spawn_err(e, "git"))
}

pub fn ok(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = run(dir, args)?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout);
        Ok(s.trim_end_matches(&['\r', '\n'][..]).to_string())
    } else {
        let raw = format_err(&out);
        Err(classify_git_err(dir, &raw).unwrap_or(raw))
    }
}

pub fn ok_raw(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = run(dir, args)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        let raw = format_err(&out);
        Err(classify_git_err(dir, &raw).unwrap_or(raw))
    }
}

pub fn format_err(out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = stderr.trim();
    let stdout = stdout.trim();
    if !stderr.is_empty() && !stdout.is_empty() {
        format!("{stderr}\n{stdout}")
    } else if !stderr.is_empty() {
        stderr.to_string()
    } else if !stdout.is_empty() {
        stdout.to_string()
    } else {
        let code = out.status.code();
        tr!("git 退出码：{code:?}", "git exit code: {code:?}")
    }
}

/// 路径统一使用正斜杠，并去掉 Windows `\\?\` 前缀。
pub fn norm_slash(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/") {
        rest.to_string()
    } else {
        s
    }
}

fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p
    }
}

/// 从任意目录（包括 `.vibec/work/<id>` 子工作树）找到主工作区根目录。
pub fn main_root(dir: &Path) -> Result<PathBuf, String> {
    ensure_git_version()?;
    let bare_out = run(dir, &["rev-parse", "--is-bare-repository"])?;
    if !bare_out.status.success() {
        let raw = format_err(&bare_out);
        if let Some(msg) = classify_git_err(dir, &raw) {
            return Err(msg);
        }
        return Err(tr!(
            "这里不是 Git 仓库：{raw}。请先打开或初始化一个 Git 仓库。",
            "This folder is not a Git repository: {raw}. Open or initialize a Git repository first."
        ));
    }
    if String::from_utf8_lossy(&bare_out.stdout).trim() == "true" {
        return Err(tr!(
            "这是一个裸仓库（没有工作区文件）。请在带工作区的克隆目录里打开。",
            "This is a bare Git repository with no working tree. Open a regular clone instead."
        ));
    }

    let common = ok(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map_err(|e| {
        tr!(
            "这里不是 Git 仓库：{e}",
            "This folder is not a Git repository: {e}"
        )
    })?;
    let common_path = strip_verbatim(PathBuf::from(common));
    let common_path = std::fs::canonicalize(&common_path)
        .map(strip_verbatim)
        .unwrap_or(common_path);
    if common_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case(".git"))
        .unwrap_or(false)
    {
        if let Some(parent) = common_path.parent() {
            return Ok(parent.to_path_buf());
        }
    }
    if let Ok(wt_out) = run(dir, &["worktree", "list", "--porcelain"]) {
        if wt_out.status.success() {
            for line in String::from_utf8_lossy(&wt_out.stdout).lines() {
                if let Some(p) = line.strip_prefix("worktree ") {
                    let wt_path = strip_verbatim(PathBuf::from(p));
                    return Ok(std::fs::canonicalize(&wt_path)
                        .map(strip_verbatim)
                        .unwrap_or(wt_path));
                }
            }
        }
    }
    // 兼容非标准 gitdir 名称：退回 show-toplevel
    let top = ok(dir, &["rev-parse", "--show-toplevel"]).map_err(|e| {
        tr!(
            "无法定位主工作区：{e}",
            "Could not locate main worktree: {e}"
        )
    })?;
    let top_path = strip_verbatim(PathBuf::from(top));
    Ok(std::fs::canonicalize(&top_path)
        .map(strip_verbatim)
        .unwrap_or(top_path))
}

pub fn git_dir(dir: &Path) -> Result<PathBuf, String> {
    let g = ok(dir, &["rev-parse", "--path-format=absolute", "--git-dir"])?;
    Ok(strip_verbatim(PathBuf::from(g)))
}

pub fn current_branch(dir: &Path) -> Result<Option<String>, String> {
    let out = run(dir, &["symbolic-ref", "--short", "-q", "HEAD"])?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout)
            .trim_end_matches(&['\r', '\n'][..])
            .to_string();
        if s.is_empty() {
            Ok(None)
        } else {
            Ok(Some(s))
        }
    } else if out.status.code() == Some(1) {
        Ok(None)
    } else {
        let err = format_err(&out);
        Err(tr!(
            "无法读取当前分支：{err}",
            "Could not read the current branch: {err}"
        ))
    }
}

pub fn rev_parse(dir: &Path, rev: &str) -> Result<String, String> {
    let target = format!("{rev}^{{commit}}");
    ok(dir, &["rev-parse", "--verify", &target])
}

pub fn tree_of(dir: &Path, rev: &str) -> Result<String, String> {
    let target = format!("{rev}^{{tree}}");
    ok(dir, &["rev-parse", "--verify", &target])
}

pub fn is_ancestor(dir: &Path, anc: &str, desc: &str) -> Result<bool, String> {
    let out = run(dir, &["merge-base", "--is-ancestor", anc, desc])?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => {
            let err = format_err(&out);
            Err(tr!(
                "无法检查提交祖先关系：{err}",
                "Could not check commit ancestry: {err}"
            ))
        }
    }
}

pub fn is_clean(dir: &Path) -> Result<bool, String> {
    let s = ok_raw(dir, &["status", "--porcelain", "-z"])?;
    Ok(s.is_empty())
}

pub fn in_rebase(dir: &Path) -> Result<bool, String> {
    let gd = git_dir(dir)?;
    Ok(gd.join("rebase-merge").exists() || gd.join("rebase-apply").exists())
}

pub fn in_merge(dir: &Path) -> Result<bool, String> {
    let gd = git_dir(dir)?;
    Ok(gd.join("MERGE_HEAD").exists())
}

pub fn issue_branch(id: u64) -> String {
    format!("vibec/issue-{id}")
}

pub fn pr_branch(id: u64, n: u32) -> String {
    format!("vibec/issue-{id}-pr-{n}")
}

pub fn worktree_dir(main_root: &Path, id: u64) -> PathBuf {
    main_root.join(".vibec").join("work").join(id.to_string())
}

/// 确保工作目录 `<main>/.vibec/work/<id>` 存在、干净，且切换到指定分支。
pub fn ensure_worktree(main_root: &Path, id: u64, branch: &str) -> Result<PathBuf, String> {
    let wt = worktree_dir(main_root, id);
    if wt.exists() {
        if in_rebase(&wt)? {
            let wt_str = norm_slash(&wt);
            return Err(tr!(
                "工作目录 {wt_str} 正停在 rebase 中间，请先完成或执行 git rebase --abort",
                "Worktree {wt_str} is in the middle of a rebase. Finish it or run git rebase --abort first."
            ));
        }
        if !is_clean(&wt)? {
            let wt_str = norm_slash(&wt);
            return Err(tr!(
                "工作目录 {wt_str} 有未提交的改动，请先提交或清理后再切换分支",
                "Worktree {wt_str} has uncommitted changes. Commit or discard them before switching branches."
            ));
        }
        ok(&wt, &["checkout", branch]).map_err(|e| {
            tr!(
                "无法在工作目录切换到分支 {branch}：{e}",
                "Could not switch worktree to branch {branch}: {e}"
            )
        })?;
        return Ok(wt);
    }

    if let Some(parent) = wt.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            let p = norm_slash(parent);
            if e.kind() == io::ErrorKind::PermissionDenied {
                tr!(
                    "目录只读，无法创建工作目录（{p}）。请检查权限或取消只读属性后重试。",
                    "No write permission to create worktree folder ({p}). Check permissions and try again."
                )
            } else {
                tr!(
                    "无法创建工作目录的父目录：{e}",
                    "Could not create parent folder for worktree: {e}"
                )
            }
        })?;
    }
    let wt_str = wt.to_string_lossy().to_string();
    ok(main_root, &["worktree", "add", "--", &wt_str, branch])
        .map_err(|e| tr!("无法创建工作目录：{e}", "Could not create worktree: {e}"))?;
    Ok(wt)
}

/// 检查两个提交之间在 `.vibec/` 之外是否有实际改动。
pub fn has_non_vibec_changes(dir: &Path, base: &str, head: &str) -> Result<bool, String> {
    let s = ok_raw(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            base,
            head,
            "--",
            ".",
            ":(exclude).vibec",
        ],
    )?;
    Ok(!s.is_empty())
}

/// 预检 `git merge-tree --write-tree`，返回 Ok(()) 表示无冲突，Err(冲突文件列表)。
pub fn check_merge_conflict(dir: &Path, target: &str, branch: &str) -> Result<(), String> {
    let out = run(
        dir,
        &["merge-tree", "--write-tree", "--name-only", target, branch],
    )?;
    if out.status.success() {
        return Ok(());
    }
    if out.status.code() == Some(1) {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut lines = stdout.lines();
        // 第一行是合并后的 tree hash
        let _tree = lines.next();
        let mut files: Vec<&str> = Vec::new();
        for line in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            files.push(trimmed);
        }
        if files.is_empty() {
            let err = format_err(&out);
            return Err(tr!(
                "合入 {target} 时存在冲突，未改动主工作区：\n{err}",
                "Merging into {target} would conflict; your main working tree was not changed:\n{err}"
            ));
        }
        let list = files
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n");
        return Err(tr!(
            "合入 {target} 时以下文件存在冲突，未改动主工作区：\n{list}",
            "Merging into {target} would conflict in these files; your main working tree was not changed:\n{list}"
        ));
    }
    let err = format_err(&out);
    Err(tr!(
        "合并预检失败：{err}",
        "Merge conflict check failed: {err}"
    ))
}
