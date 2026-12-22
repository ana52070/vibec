use std::collections::HashMap;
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

pub fn git_cmd(repo: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotepath=false", "-C"])
        .arg(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        // 查状态时不顺手改写 .git/index，否则会触发自己的刷新，也会和用户的 git 抢锁
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_EDITOR", "true")
        // 文件名里的 [ ] * 就是普通字符，不当通配符
        .env("GIT_LITERAL_PATHSPECS", "1")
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

pub fn classify_git_err(repo: &Path, stderr: &str) -> Option<String> {
    let lower = stderr.to_ascii_lowercase();
    let p = crate::path::display_path(repo);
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
        let err = git_stderr(&out);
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

pub fn run_git(repo: &Path, args: &[&str]) -> Result<Output, String> {
    git_cmd(repo)
        .args(args)
        .output()
        .map_err(|e| map_spawn_err(e, "git"))
}

pub fn git_stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).trim().to_string()
}

pub fn has_head(repo: &Path) -> bool {
    run_git(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok_and(|o| o.status.success())
}

pub struct GitDirs {
    pub toplevel: PathBuf,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
}

/// 返回仓库顶层、当前 git_dir 和 common_dir；非 git 仓库返回 `Ok(None)`。
pub fn rev_parse_git_dirs(dir: &Path) -> Result<Option<GitDirs>, String> {
    let out = run_git(
        dir,
        &[
            "rev-parse",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
        ],
    )?;
    if !out.status.success() {
        let stderr = git_stderr(&out);
        if let Some(msg) = classify_git_err(dir, &stderr) {
            return Err(msg);
        }
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines();
    let (Some(top), Some(gd), Some(cd)) = (lines.next(), lines.next(), lines.next()) else {
        return Ok(None);
    };
    let resolve = |p: &str| {
        let pb = PathBuf::from(p);
        let abs = if pb.is_absolute() { pb } else { dir.join(pb) };
        let canon = std::fs::canonicalize(&abs).unwrap_or(abs);
        // 去掉 Windows `\\?\` 前缀，避免 git 拒绝 GIT_INDEX_FILE 等路径。
        PathBuf::from(crate::path::display_path(&canon))
    };
    Ok(Some(GitDirs {
        toplevel: resolve(top),
        git_dir: resolve(gd),
        common_dir: resolve(cd),
    }))
}

pub fn main_worktree_root(dirs: &GitDirs) -> PathBuf {
    if dirs.git_dir == dirs.common_dir {
        return dirs.toplevel.clone();
    }
    // linked worktree：common_dir 通常是主工作区的 `.git` 目录。
    if dirs
        .common_dir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
    {
        if let Some(parent) = dirs.common_dir.parent() {
            return std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        }
    }
    if let Ok(out) = run_git(&dirs.toplevel, &["worktree", "list", "--porcelain"]) {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(p) = line.strip_prefix("worktree ") {
                    let pb = PathBuf::from(p);
                    return std::fs::canonicalize(&pb).unwrap_or(pb);
                }
            }
        }
    }
    dirs.toplevel.clone()
}

pub struct PorcelainEntry {
    pub x: char,
    pub y: char,
    pub path: String,
    pub orig_path: Option<String>,
}

/// 解析 `git status --porcelain=v1 -z -uall`。
pub fn parse_porcelain_z(raw: &[u8]) -> Vec<PorcelainEntry> {
    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let end = raw[pos..]
            .iter()
            .position(|&b| b == 0)
            .map(|i| pos + i)
            .unwrap_or(raw.len());
        let item = &raw[pos..end];
        pos = (end + 1).min(raw.len());
        if item.len() < 4 {
            continue;
        }
        let x = item[0] as char;
        let y = item[1] as char;
        let path = String::from_utf8_lossy(&item[3..]).into_owned();
        let orig_path = if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            let o_end = raw[pos..]
                .iter()
                .position(|&b| b == 0)
                .map(|i| pos + i)
                .unwrap_or(raw.len());
            let orig = String::from_utf8_lossy(&raw[pos..o_end]).into_owned();
            pos = (o_end + 1).min(raw.len());
            Some(orig)
        } else {
            None
        };
        entries.push(PorcelainEntry {
            x,
            y,
            path,
            orig_path,
        });
    }
    entries
}

/// 解析 `git diff --numstat -M -z HEAD --`，键为目标路径（改名取新路径）。
pub fn parse_numstat_z(raw: &[u8]) -> HashMap<String, (usize, usize)> {
    let mut map = HashMap::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let end = raw[pos..]
            .iter()
            .position(|&b| b == 0)
            .map(|i| pos + i)
            .unwrap_or(raw.len());
        let rec = &raw[pos..end];
        pos = (end + 1).min(raw.len());
        if rec.is_empty() {
            continue;
        }
        let mut parts = rec.splitn(3, |&b| b == b'\t');
        let (Some(add_b), Some(cut_b), Some(path_b)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let add = parse_num(add_b);
        let cut = parse_num(cut_b);
        let path = if path_b.is_empty() {
            // 改名/复制条目格式：`<add>\t<cut>\t\0<old>\0<new>\0`。
            let old_end = raw[pos..]
                .iter()
                .position(|&b| b == 0)
                .map(|i| pos + i)
                .unwrap_or(raw.len());
            pos = (old_end + 1).min(raw.len());
            let new_end = raw[pos..]
                .iter()
                .position(|&b| b == 0)
                .map(|i| pos + i)
                .unwrap_or(raw.len());
            let new_path = String::from_utf8_lossy(&raw[pos..new_end]).into_owned();
            pos = (new_end + 1).min(raw.len());
            new_path
        } else {
            String::from_utf8_lossy(path_b).into_owned()
        };
        map.insert(path, (add, cut));
    }
    map
}

fn parse_num(b: &[u8]) -> usize {
    std::str::from_utf8(b)
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0)
}

/// 校验提交 hash（仅允许 4..=64 位十六进制字符，防止被当作 git 参数）。
pub fn validate_hash(rev: &str) -> Result<(), String> {
    if (4..=64).contains(&rev.len()) && rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(tr!(
            "无效的提交 hash（只允许十六进制）：{rev}",
            "Invalid commit hash (expected hex): {rev}"
        ))
    }
}

/// 解析 `git diff-tree -M -z --name-status` 输出，返回 `(path, kind)`，改名取新路径。
pub fn parse_name_status_z(raw: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let Some(status_bytes) = next_nul_slice(raw, &mut pos) else {
            break;
        };
        if status_bytes.is_empty() {
            continue;
        }
        let code = status_bytes[0] as char;
        let Some(p1_bytes) = next_nul_slice(raw, &mut pos) else {
            break;
        };
        let path_bytes = if matches!(code, 'R' | 'C') {
            match next_nul_slice(raw, &mut pos) {
                Some(p2_bytes) => p2_bytes,
                None => break,
            }
        } else {
            p1_bytes
        };
        let kind = match code {
            'A' | 'C' => "new",
            'D' => "del",
            'R' => "ren",
            _ => "mod",
        };
        out.push((
            String::from_utf8_lossy(path_bytes).into_owned(),
            kind.to_string(),
        ));
    }
    out
}

fn next_nul_slice<'a>(raw: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    if *pos >= raw.len() {
        return None;
    }
    let end = raw[*pos..]
        .iter()
        .position(|&b| b == 0)
        .map(|i| *pos + i)
        .unwrap_or(raw.len());
    let slice = &raw[*pos..end];
    *pos = (end + 1).min(raw.len());
    Some(slice)
}

/// 读取某提交中的文件字节；不存在返回 `Ok(None)`。
pub fn git_show_blob(repo: &Path, rev: &str, rel_path: &str) -> Result<Option<Vec<u8>>, String> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(tr!("无效的版本标识：{rev}", "Invalid revision: {rev}"));
    }
    let spec = format!("{rev}:{rel_path}");
    let out = run_git(repo, &["cat-file", "-e", &spec])?;
    if !out.status.success() {
        return Ok(None);
    }
    let show = run_git(repo, &["show", &spec])?;
    if !show.status.success() {
        let err = git_stderr(&show);
        return Err(tr!(
            "读取版本文件失败（{spec}）：{err}",
            "Could not read {spec}: {err}"
        ));
    }
    Ok(Some(show.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_git_versions() {
        assert_eq!(
            parse_git_version("git version 2.48.1.windows.1"),
            Some((2, 48))
        );
        assert_eq!(parse_git_version("git version 2.38.0"), Some((2, 38)));
        assert_eq!(
            parse_git_version("git version 2.25.1 (Apple Git-128)"),
            Some((2, 25))
        );
        assert_eq!(parse_git_version("unknown"), None);
    }

    #[test]
    fn classifies_ownership_identity_and_permission_errors() {
        let p = Path::new("repo/demo");
        vibec_lang::set("en");
        let own = classify_git_err(p, "fatal: detected dubious ownership in repository").unwrap();
        assert!(own.contains("safe.directory"));
        let ident =
            classify_git_err(p, "Author identity unknown\nPlease tell me who you are.").unwrap();
        assert!(ident.contains("user.name"));
        let perm = classify_git_err(
            p,
            "error: insufficient permission for adding an object; Permission denied",
        )
        .unwrap();
        assert!(perm.contains("read-only") || perm.contains("permission"));
        vibec_lang::set("zh");
        let own_zh = classify_git_err(p, "fatal: detected dubious ownership").unwrap();
        assert!(own_zh.contains("safe.directory"));
    }
}
