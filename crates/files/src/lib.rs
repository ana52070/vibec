//! vibec-files：工程文件读写、变更状态、差异对比、选择性 Git 提交、日志和轻量指纹。

mod diff;
mod fs_ops;
mod git;
mod git_ext;
mod hash;
mod history;
mod path;
mod search;
mod shell;
mod stamp;
mod symbols;
mod text;

pub use fs_ops::{copy, empty_dirs, make, rename, trash};
pub use git_ext::{git_user, head_text, set_git_user, GitUser};
pub use search::{find, Find, Found, FoundFile, Hit};
pub use shell::{reveal, terminal};
pub use symbols::{symbols, Symbol};

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use vibec_lang::tr;

static INDEX_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub root: String,
    pub name: String,
    pub is_git: bool,
    pub has_commit: bool,
    pub branch: String,
    pub head: String,
    pub dirty: usize,
    pub has_canvas: bool,
    pub canvas_dirty: bool,
    pub file_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub hash: String,
    pub encoding: String,
    pub eol: String,
    pub bom: bool,
    pub readonly: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub path: String,
    pub kind: String,
    pub add: usize,
    pub cut: usize,
    pub vibec: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Row(pub String, pub Option<usize>, pub String);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hash: String,
    pub title: String,
    pub author: String,
    pub at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub canvas: String,
    pub issues: String,
    pub git: String,
    pub refs: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub name: String,
    pub kind: String,
    pub current: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub hash: String,
    pub short: String,
    pub parents: Vec<String>,
    pub title: String,
    pub author: String,
    pub at: i64,
    pub refs: Vec<Ref>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    pub hash: String,
    pub short: String,
    pub parents: Vec<String>,
    pub title: String,
    pub body: String,
    pub author: String,
    pub at: i64,
    pub files: Vec<Changed>,
}

pub fn open(dir: &Path) -> Result<Project, String> {
    path::ensure_dir(dir)?;
    git::ensure_git_version()?;
    let abs_dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let Some(dirs) = git::rev_parse_git_dirs(&abs_dir)? else {
        let name = dir_name(&abs_dir);
        let file_count = list(&abs_dir)?.len();
        let has_canvas = abs_dir.join(".vibec").join("canvas.json").is_file();
        return Ok(Project {
            root: path::display_path(&abs_dir),
            name,
            is_git: false,
            has_commit: false,
            branch: String::new(),
            head: String::new(),
            dirty: 0,
            has_canvas,
            canvas_dirty: false,
            file_count,
        });
    };

    let root_path = git::main_worktree_root(&dirs);
    let has_commit = git::has_head(&root_path);
    let branch = git::run_git(&root_path, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let head = if has_commit {
        git::run_git(&root_path, &["rev-parse", "--short", "HEAD"])
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };

    let st_out = git::run_git(&root_path, &["status", "--porcelain=v1", "-z", "-uall"])?;
    let mut dirty = 0usize;
    let mut canvas_dirty = false;
    if st_out.status.success() {
        for e in git::parse_porcelain_z(&st_out.stdout) {
            if e.path == ".vibec/canvas.json" {
                canvas_dirty = true;
            }
            if !path::is_vibec_path(&e.path) {
                dirty += 1;
            }
        }
    }

    let has_canvas = root_path.join(".vibec").join("canvas.json").is_file();
    let file_count = list(&root_path)?.len();
    Ok(Project {
        root: path::display_path(&root_path),
        name: dir_name(&root_path),
        is_git: true,
        has_commit,
        branch,
        head,
        dirty,
        has_canvas,
        canvas_dirty,
        file_count,
    })
}

pub fn init(root: &Path) -> Result<(), String> {
    path::ensure_dir(root)?;
    git::ensure_git_version()?;
    if let Some(existing) = git::rev_parse_git_dirs(root)? {
        if git::has_head(root) {
            let repo_root = path::display_path(&git::main_worktree_root(&existing));
            return Err(tr!(
                "这个目录已经在包含提交的 Git 仓库里了（{repo_root}），不用再初始化。",
                "This folder is already inside a Git repository with commits ({repo_root}). No initialization needed."
            ));
        }
    }
    let init_out = git::run_git(root, &["init", "-b", "main"])?;
    if !init_out.status.success() {
        let err = git::git_stderr(&init_out);
        return Err(git::classify_git_err(root, &err)
            .unwrap_or_else(|| tr!("git init 失败：{err}", "git init failed: {err}")));
    }
    let add_out = git::run_git(root, &["add", "-A"])?;
    if !add_out.status.success() {
        let err = git::git_stderr(&add_out);
        return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
            tr!(
                "暂存初始文件失败：{err}",
                "Could not stage initial files: {err}"
            )
        }));
    }

    // 仅在缺少 git 身份时为本次提交临时注入默认身份，不修改任何全局或本地配置。
    let mut commit_cmd = git::git_cmd(root);
    if !has_git_config(root, "user.name") {
        commit_cmd.args(["-c", "user.name=Vibec"]);
    }
    if !has_git_config(root, "user.email") {
        commit_cmd.args(["-c", "user.email=vibec@local"]);
    }
    let init_msg = tr!("初始提交", "Initial commit");
    let commit_out = commit_cmd
        .args(["commit", "--allow-empty", "-m", &init_msg])
        .output()
        .map_err(|e| git::map_spawn_err(e, "git commit"))?;
    if !commit_out.status.success() {
        let err = git::git_stderr(&commit_out);
        return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
            tr!(
                "创建初始提交失败：{err}",
                "Could not create initial commit: {err}"
            )
        }));
    }
    Ok(())
}

pub fn list(root: &Path) -> Result<Vec<String>, String> {
    if git::rev_parse_git_dirs(root)?.is_none() {
        let mut files = BTreeSet::new();
        walk_dir_files(root, root, &mut files)?;
        return Ok(files.into_iter().collect());
    }

    let out = git::run_git(root, &["ls-files", "-co", "--exclude-standard", "-z"])?;
    if !out.status.success() {
        let err = git::git_stderr(&out);
        return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
            tr!(
                "列出仓库文件失败：{err}",
                "Could not list repository files: {err}"
            )
        }));
    }
    let mut files = BTreeSet::new();
    for raw in out.stdout.split(|&b| b == 0) {
        if raw.is_empty() {
            continue;
        }
        let rel = String::from_utf8_lossy(raw).into_owned();
        if let Ok(norm) = path::validate_rel_path(&rel) {
            let full = path::join_rel(root, &norm);
            if let Ok(meta) = fs::symlink_metadata(&full) {
                if !meta.is_dir() {
                    files.insert(norm);
                }
            }
        }
    }
    Ok(files.into_iter().collect())
}

/// 原始字节，给图片预览用；最大 20 MB。
pub fn bytes(root: &Path, rel_path: &str) -> Result<Vec<u8>, String> {
    text::bytes(root, rel_path)
}

pub fn read(root: &Path, rel_path: &str) -> Result<Text, String> {
    text::read(root, rel_path)
}

pub fn save(root: &Path, rel_path: &str, content: &str, hash: &str) -> Result<Text, String> {
    text::save(root, rel_path, content, hash)
}

pub fn status(root: &Path) -> Result<Vec<Changed>, String> {
    let st_out = git::run_git(root, &["status", "--porcelain=v1", "-z", "-uall"])?;
    if !st_out.status.success() {
        let err = git::git_stderr(&st_out);
        return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
            tr!(
                "获取 git status 失败：{err}",
                "Could not run git status: {err}"
            )
        }));
    }
    let entries = git::parse_porcelain_z(&st_out.stdout);
    let has_head = git::has_head(root);
    let numstat = if has_head {
        let ns_out = git::run_git(root, &["diff", "--numstat", "-M", "-z", "HEAD", "--"])?;
        if !ns_out.status.success() {
            let err = git::git_stderr(&ns_out);
            return Err(tr!(
                "获取改动行数失败：{err}",
                "Could not get changed line counts: {err}"
            ));
        }
        git::parse_numstat_z(&ns_out.stdout)
    } else {
        std::collections::HashMap::new()
    };

    let mut changed = Vec::with_capacity(entries.len());
    for e in entries {
        let kind = if e.x == '?' && e.y == '?' {
            "new"
        } else if e.x == 'R' || e.y == 'R' {
            "ren"
        } else if e.x == 'D' || e.y == 'D' {
            "del"
        } else if e.x == 'A' {
            "new"
        } else {
            "mod"
        };
        let (add, cut) = if let Some(&(a, c)) = numstat.get(&e.path) {
            (a, c)
        } else if kind == "new" || !has_head {
            (count_worktree_lines(root, &e.path), 0)
        } else {
            (0, 0)
        };
        let vibec = path::is_vibec_path(&e.path);
        changed.push(Changed {
            path: e.path,
            kind: kind.to_string(),
            add,
            cut,
            vibec,
        });
    }
    Ok(changed)
}

pub fn diff(
    root: &Path,
    rel_path: &str,
    base: Option<&str>,
    head: Option<&str>,
) -> Result<Vec<Row>, String> {
    diff::diff(root, rel_path, base, head)
}

pub fn commit(root: &Path, paths: &[String], message: &str) -> Result<String, String> {
    if paths.is_empty() {
        return Err(tr!("没有选中要提交的文件", "No files selected to commit"));
    }
    if message.trim().is_empty() {
        return Err(tr!("提交说明不能为空", "Commit message cannot be empty"));
    }
    git::ensure_git_version()?;
    let dirs = git::rev_parse_git_dirs(root)?.ok_or_else(|| {
        tr!(
            "当前目录不是 Git 仓库，无法提交。请先初始化仓库。",
            "This folder is not a Git repository. Initialize it first before committing."
        )
    })?;

    // 合并或变基做到一半时，只提交部分文件会把没解决完的合并当成已完成
    if [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
    ]
    .iter()
    .any(|n| dirs.git_dir.join(n).exists())
    {
        return Err(tr!(
            "仓库正停在合并或变基的中间，先在命令行里做完或取消，再回来提交",
            "This repository is in the middle of a merge or rebase. Finish or abort it in the terminal before committing."
        ));
    }

    let mut targets = Vec::new();
    let mut seen = HashSet::new();
    for raw in paths {
        let rel = path::validate_rel_path(raw)?;
        let _ = path::resolve_safe_dir_file(root, &rel)?;
        if seen.insert(rel.clone()) {
            targets.push(rel);
        }
    }

    // 若选中了已暂存改名的新路径，自动带上旧路径以便完整提交改名。
    let st_out = git::run_git(root, &["status", "--porcelain=v1", "-z", "-uall"])?;
    if !st_out.status.success() {
        let err = git::git_stderr(&st_out);
        return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
            tr!(
                "获取 git status 失败：{err}",
                "Could not run git status: {err}"
            )
        }));
    }
    for e in git::parse_porcelain_z(&st_out.stdout) {
        if e.x == 'R' && seen.contains(&e.path) {
            if let Some(orig) = e.orig_path {
                if seen.insert(orig.clone()) {
                    targets.push(orig);
                }
            }
        }
    }

    // 使用独立临时索引只提交选中文件，确保用户已暂存的其他文件保持原样。
    let seq = INDEX_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_index = dirs
        .git_dir
        .join(format!("vibec_index_{}_{}", std::process::id(), seq));
    let _guard = TempFileGuard(tmp_index.clone());

    let has_head = git::has_head(root);
    if has_head {
        let rt_out = git::git_cmd(root)
            .env("GIT_INDEX_FILE", &tmp_index)
            .args(["read-tree", "HEAD"])
            .output()
            .map_err(|e| git::map_spawn_err(e, "git read-tree"))?;
        if !rt_out.status.success() {
            let err = git::git_stderr(&rt_out);
            return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
                tr!(
                    "准备临时索引失败：{err}",
                    "Could not prepare temporary index: {err}"
                )
            }));
        }
    }

    let mut add_cmd = git::git_cmd(root);
    add_cmd
        .env("GIT_INDEX_FILE", &tmp_index)
        .args(["add", "-A", "--"]);
    for p in &targets {
        add_cmd.arg(p);
    }
    let add_out = add_cmd
        .output()
        .map_err(|e| git::map_spawn_err(e, "git add"))?;
    if !add_out.status.success() {
        let err = git::git_stderr(&add_out);
        return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
            tr!(
                "暂存选中文件失败：{err}",
                "Could not stage selected files: {err}"
            )
        }));
    }

    // 不传 --no-verify，尊重用户仓库的 hook。
    let commit_out = git::git_cmd(root)
        .env("GIT_INDEX_FILE", &tmp_index)
        .args(["commit", "-m", message])
        .output()
        .map_err(|e| git::map_spawn_err(e, "git commit"))?;
    if !commit_out.status.success() {
        let err = git::git_stderr(&commit_out);
        return Err(git::classify_git_err(root, &err)
            .unwrap_or_else(|| tr!("提交失败：{err}", "Commit failed: {err}")));
    }

    // 仅把刚提交的路径同步到真实索引，保留其余已暂存改动。
    let mut reset_cmd = git::git_cmd(root);
    reset_cmd.args(["reset", "-q", "HEAD", "--"]);
    for p in &targets {
        reset_cmd.arg(p);
    }
    let reset_out = reset_cmd
        .output()
        .map_err(|e| git::map_spawn_err(e, "git reset"))?;
    if !reset_out.status.success() {
        let err = git::git_stderr(&reset_out);
        return Err(tr!(
            "提交已完成，但同步暂存区失败：{err}",
            "Commit succeeded, but syncing the staging area failed: {err}"
        ));
    }

    let head_out = git::run_git(root, &["rev-parse", "--short", "HEAD"])?;
    if !head_out.status.success() {
        let err = git::git_stderr(&head_out);
        return Err(tr!(
            "读取新提交 hash 失败：{err}",
            "Could not read the new commit hash: {err}"
        ));
    }
    Ok(String::from_utf8_lossy(&head_out.stdout).trim().to_string())
}

pub fn log(root: &Path, n: usize) -> Result<Vec<Entry>, String> {
    if n == 0 || !git::has_head(root) {
        return Ok(Vec::new());
    }
    let limit = n.to_string();
    let out = git::run_git(
        root,
        &["log", "-n", &limit, "--format=%h%x1f%s%x1f%an%x1f%at%x1e"],
    )?;
    if !out.status.success() {
        let err = git::git_stderr(&out);
        return Err(tr!(
            "读取提交历史失败：{err}",
            "Could not read commit log: {err}"
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut entries = Vec::new();
    for rec in text.split('\x1e') {
        let rec = rec.trim_matches(['\r', '\n']);
        if rec.is_empty() {
            continue;
        }
        let mut fields = rec.splitn(4, '\x1f');
        let (Some(h), Some(title), Some(author), Some(at_str)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let at = at_str
            .trim()
            .parse::<i64>()
            .unwrap_or(0)
            .saturating_mul(1000);
        entries.push(Entry {
            hash: h.to_string(),
            title: title.to_string(),
            author: author.to_string(),
            at,
        });
    }
    Ok(entries)
}

pub fn graph(root: &Path, n: usize) -> Result<Vec<Node>, String> {
    history::graph(root, n)
}

pub fn show(root: &Path, hash: &str) -> Result<Detail, String> {
    history::show(root, hash)
}

pub fn commits(root: &Path, base: &str, head: &str) -> Result<Vec<Node>, String> {
    history::commits(root, base, head)
}

pub fn stamp(root: &Path) -> Result<Stamp, String> {
    stamp::stamp(root)
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn has_git_config(root: &Path, key: &str) -> bool {
    git::run_git(root, &["config", "--get", key])
        .is_ok_and(|o| o.status.success() && !o.stdout.iter().all(u8::is_ascii_whitespace))
}

fn dir_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path::display_path(p))
}

fn walk_dir_files(root: &Path, cur: &Path, out: &mut BTreeSet<String>) -> Result<(), String> {
    let rd = fs::read_dir(cur).map_err(|e| {
        let p = cur.display();
        tr!("读取目录失败（{p}）：{e}", "Could not read folder {p}: {e}")
    })?;
    for entry in rd {
        let entry =
            entry.map_err(|e| tr!("读取目录项失败：{e}", "Could not read directory entry: {e}"))?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let p = entry.path();
        let meta = fs::symlink_metadata(&p).map_err(|e| {
            let ps = p.display();
            tr!(
                "读取文件信息失败（{ps}）：{e}",
                "Could not read file info for {ps}: {e}"
            )
        })?;
        if meta.is_dir() {
            walk_dir_files(root, &p, out)?;
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.insert(path::display_path(rel));
        }
    }
    Ok(())
}

fn count_worktree_lines(root: &Path, rel: &str) -> usize {
    let Ok(full) = path::resolve_safe_dir_file(root, rel) else {
        return 0;
    };
    let Ok(meta) = fs::symlink_metadata(&full) else {
        return 0;
    };
    if meta.is_dir() || meta.len() > 2 * 1024 * 1024 {
        return 0;
    }
    let Ok(bytes) = fs::read(&full) else {
        return 0;
    };
    if bytes.is_empty() || bytes.contains(&0) {
        return 0;
    }
    let text = text::decode_for_diff(&bytes);
    let trimmed = text.strip_suffix('\n').unwrap_or(&text);
    if trimmed.is_empty() {
        1
    } else {
        trimmed.split('\n').count()
    }
}
