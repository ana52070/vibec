//! Git 审阅与用户手动暂存、提交。

use crate::cpp;
use crate::store::Config;
use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::io::Write;

const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const EXTS: &[&str] = &["c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx", "ino"];

fn git_command(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(root).args(["--literal-pathspecs", "-c", "core.quotepath=false"]).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW：GUI 里调用时不闪黑框
    }
    c
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = git_command(root, args).output()?;
    if !out.status.success() {
        bail!("git {}：{}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

fn git_s(root: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&git(root, args)?).trim().to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStatus {
    /// 相对 HEAD 的整体工作区统计；二进制为 None。
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub path: String,
    pub status: String,
    pub original_path: Option<String>,
}

#[derive(Debug, Serialize, Default)]
pub struct GitStatus {
    pub staged: Vec<FileStatus>,
    pub unstaged: Vec<FileStatus>,
}

pub fn status(root: &Path) -> Result<GitStatus> {
    if git(root, &["rev-parse", "--is-inside-work-tree"]).is_err() {
        return Ok(GitStatus::default());
    }
    let prefix = String::from_utf8(git(root, &["rev-parse", "--show-prefix"])?)?.trim_end_matches('\n').to_string();
    let raw = git(root, &["status", "--porcelain=v1", "-z", "--untracked-files=all", "--", "."])?;
    let mut records = raw.split(|&b| b == 0).filter(|r| !r.is_empty());
    let mut result = GitStatus::default();
    while let Some(record) = records.next() {
        if record.len() < 4 { bail!("无法解析 Git 文件状态"); }
        let (mut x, mut y) = (record[0] as char, record[1] as char);
        let full_path = String::from_utf8(record[3..].to_vec())?;
        // -z 的重命名记录先给目标路径，随后单独给出原路径。
        let full_original = if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            Some(String::from_utf8(records.next().ok_or_else(|| anyhow::anyhow!("重命名缺少原路径"))?.to_vec())?)
        } else { None };
        let path = full_path.strip_prefix(&prefix).map(String::from);
        let original = full_original.as_deref().and_then(|p| p.strip_prefix(&prefix)).map(String::from);
        let (path, original) = match (path, original) {
            (Some(path), Some(original)) => (path, Some(original)),
            (Some(path), None) => {
                if full_original.is_some() {
                    if matches!(x, 'R' | 'C') { x = 'A'; }
                    if matches!(y, 'R' | 'C') { y = 'A'; }
                }
                (path, None)
            }
            (None, Some(original)) => {
                // 移出工程只显示工程内删除；副本源文件没有被删除。
                if x == 'C' || y == 'C' { continue; }
                x = if x == 'R' { 'D' } else { ' ' };
                y = if y == 'R' { 'D' } else { ' ' };
                (original, None)
            }
            (None, None) => continue,
        };
        let conflict = x == 'U' || y == 'U' || matches!((x, y), ('A', 'A') | ('D', 'D'));
        if x == '?' || conflict {
            result.unstaged.push(FileStatus { additions: None, deletions: None, path, status: "U".into(), original_path: original });
            continue;
        }
        if x != ' ' && x != '!' {
            result.staged.push(FileStatus { additions: None, deletions: None, path: path.clone(), status: x.to_string(), original_path: original.clone() });
        }
        if y != ' ' && y != '!' {
            result.unstaged.push(FileStatus { additions: None, deletions: None, path, status: y.to_string(), original_path: if matches!(y, 'R' | 'C') { original } else { None } });
        }
    }
    let base = if git(root, &["rev-parse", "--verify", "HEAD"]).is_ok() { "HEAD" } else { EMPTY_TREE };
    let raw = git(root, &["diff", "--no-ext-diff", "--no-textconv", "--no-renames", "--numstat", "-z", base, "--", "."])?;
    let mut stats = HashMap::new();
    for record in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let fields: Vec<_> = record.splitn(3, |b| *b == b'\t').collect();
        if fields.len() != 3 { continue; }
        let full = String::from_utf8_lossy(fields[2]);
        if let Some(path) = full.strip_prefix(&prefix) {
            let count = |b: &[u8]| String::from_utf8_lossy(b).parse::<u64>().ok();
            stats.insert(path.to_string(), (count(fields[0]), count(fields[1])));
        }
    }
    for file in result.staged.iter_mut().chain(result.unstaged.iter_mut()) {
        let stat = if let Some(stat) = stats.get(&file.path) { *stat }
        else if file.status == "U" {
            let bytes = std::fs::read(root.join(&file.path)).unwrap_or_default();
            if bytes.contains(&0) { (None, None) } else { (Some(crate::text::decode(&bytes).0.lines().count() as u64), Some(0)) }
        } else { (Some(0), Some(0)) };
        file.additions = stat.0; file.deletions = stat.1;
    }
    Ok(result)
}

/// 相对 HEAD 的已保存内容（包含暂存、删除和未跟踪文件）。
pub fn file_patch(root: &Path, rel: &str) -> Result<String> {
    validate_paths(root, &[rel.to_string()])?;
    let base = if git(root, &["rev-parse", "--verify", "HEAD"]).is_ok() { "HEAD" } else { EMPTY_TREE };
    let full = root.join(rel);
    let known = git(root, &["ls-files", "--error-unmatch", "--", rel]).is_ok()
        || git(root, &["cat-file", "-e", &format!("{base}:{}", git_s(root, &["rev-parse", "--show-prefix"])? + rel)]).is_ok();
    if known {
        return Ok(String::from_utf8_lossy(&git(root, &["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--no-renames", "-U3", base, "--", rel])?).into_owned());
    }
    let bytes = std::fs::read(&full)?;
    if bytes.contains(&0) { return Ok("Binary files differ\n".into()); }
    let (text, _) = crate::text::decode(&bytes);
    let mut patch = format!("--- /dev/null\n+++ b/{rel}\n@@ -0,0 +1,{} @@\n", text.lines().count());
    for line in text.lines() { patch.push('+'); patch.push_str(line); patch.push('\n'); }
    if !text.is_empty() && !text.ends_with('\n') { patch.push_str("\\ No newline at end of file\n"); }
    Ok(patch)
}

fn validate_paths(root: &Path, paths: &[String]) -> Result<()> {
    if paths.is_empty() { bail!("请选择要操作的文件"); }
    let root = root.canonicalize()?;
    for rel in paths {
        let p = Path::new(rel);
        if rel.is_empty() || rel.contains(['\\', ':', '\0']) || p.is_absolute()
            || p.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_)))
            || rel.split('/').any(|s| s.eq_ignore_ascii_case(".git")) {
            bail!("路径必须是工程内相对路径：{rel}");
        }
        // 删除的文件不存在，检查最近的现存父目录也能拦截符号链接越界。
        let full = root.join(p);
        let mut existing = full.as_path();
        loop {
            if let Ok(actual) = existing.canonicalize() {
                if !actual.starts_with(&root) { bail!("路径越界：{rel}"); }
                break;
            }
            existing = existing.parent().ok_or_else(|| anyhow::anyhow!("无效路径：{rel}"))?;
        }
    }
    Ok(())
}

pub fn stage(root: &Path, paths: &[String]) -> Result<()> {
    validate_paths(root, paths)?;
    let mut args = vec!["add", "-A", "--"];
    args.extend(paths.iter().map(String::as_str));
    git(root, &args)?;
    Ok(())
}

pub fn unstage(root: &Path, paths: &[String]) -> Result<()> {
    validate_paths(root, paths)?;
    let mut args = if git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok() {
        vec!["restore", "--staged", "--"]
    } else {
        vec!["rm", "--cached", "-r", "-f", "--"]
    };
    args.extend(paths.iter().map(String::as_str));
    git(root, &args)?;
    Ok(())
}

pub fn commit(root: &Path, message: &str) -> Result<String> {
    if message.trim().is_empty() { bail!("请填写提交说明"); }
    let mut child = git_command(root, &["-c", "i18n.commitEncoding=UTF-8", "commit", "-F", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let write = child.stdin.take().unwrap().write_all(message.as_bytes());
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let error = String::from_utf8_lossy(&out.stderr);
        if error.contains("identity unknown") || error.contains("user.name") || error.contains("user.email") || error.contains("empty ident") || error.contains("auto-detect email") {
            bail!("请先配置 git 用户名和邮箱\n{}", error.trim());
        }
        bail!("提交失败：{}", error.trim());
    }
    write?;
    git_s(root, &["rev-parse", "HEAD"])
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub actor: String,
    pub sha: String,
    pub short: String,
    pub subject: String,
    pub author: String,
    pub time: i64,
    pub parents: Vec<String>,
    /// 本地分支名、HEAD 和带「tag: 」前缀的标签名。
    pub refs: Vec<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    pub is_repo: bool,
    pub branch: Option<String>,
    /// 主线分支（main / master），当前就在主线上时为 None
    pub base: Option<String>,
    /// 未提交的文件数
    pub dirty: usize,
    /// 正在查看的历史，默认全部本地分支和 HEAD，按拓扑顺序由新到旧。
    pub commits: Vec<Commit>,
    /// 本地分支
    pub branches: Vec<String>,
    /// 最近提交里出现过的作者
    pub authors: Vec<String>,
    /// 当前分支相对主线多出来的提交数
    pub ahead: usize,
}

/// log_ref：查看哪个分支的提交（默认全部本地分支及 HEAD）；author：只看这个作者。
pub fn info(root: &Path, log_ref: Option<&str>, author: Option<&str>) -> GitInfo {
    if git(root, &["rev-parse", "--is-inside-work-tree"]).is_err() {
        return GitInfo::default();
    }
    let branch = git_s(root, &["symbolic-ref", "--short", "-q", "HEAD"]).ok();
    let base = ["main", "master"]
        .iter()
        .find(|b| git(root, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{b}")]).is_ok())
        .map(|s| s.to_string())
        .filter(|_| !matches!(branch.as_deref(), Some("main" | "master")))
        .filter(|_| git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok());
    let dirty = status(root).map(|s| s.staged.iter().chain(&s.unstaged).map(|f| &f.path).collect::<std::collections::HashSet<_>>().len()).unwrap_or(0);
    let mut refs: HashMap<String, Vec<String>> = HashMap::new();
    // 独立读取引用，避免用逗号分隔 decoration 时误拆合法分支名；带注释标签取剥离后的对象。
    for line in git_s(root, &["for-each-ref", "--format=%(objectname)%00%(*objectname)%00%(refname)", "refs/heads", "refs/tags"]).unwrap_or_default().lines() {
        let fields: Vec<_> = line.split('\0').collect();
        if fields.len() != 3 { continue; }
        let sha = if fields[1].is_empty() { fields[0] } else { fields[1] };
        let name = if let Some(name) = fields[2].strip_prefix("refs/heads/") { name.to_string() }
            else if let Some(name) = fields[2].strip_prefix("refs/tags/") { format!("tag: {name}") }
            else { continue; };
        refs.entry(sha.to_string()).or_default().push(name);
    }
    let head = git_s(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok();
    if let Some(sha) = &head { refs.entry(sha.clone()).or_default().insert(0, "HEAD".into()); }
    let au = author.filter(|a| !a.is_empty()).map(|a| format!("--author={a}"));
    let mut args = vec!["log", "--topo-order", "--format=%H%x1f%h%x1f%s%x1f%an%x1f%ct%x1f%P%x1f%(trailers:key=Vibec-Actor,valueonly,separator=%x20)%x1f%ae", "-n", "300"];
    if let Some(rf) = log_ref.filter(|r| !r.is_empty()) { args.push(rf); }
    else {
        args.push("--branches");
        if head.is_some() { args.push("HEAD"); }
    }
    if let Some(a) = &au {
        args.push(a);
    }
    args.push("--");
    let commits = String::from_utf8_lossy(&git(root, &args).unwrap_or_default())
        .lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('\x1f').collect();
            (p.len() == 8).then(|| Commit { actor: commit_actor(p[6], p[3], p[7]), sha: p[0].into(), short: p[1].into(), subject: p[2].into(), author: p[3].into(), time: p[4].parse().unwrap_or(0), parents: p[5].split_whitespace().map(String::from).collect(), refs: refs.remove(p[0]).unwrap_or_default() })
        })
        .collect();
    let branches = git_s(root, &["for-each-ref", "--format=%(refname:short)", "refs/heads"]).unwrap_or_default().lines().map(String::from).collect();
    let mut authors: Vec<String> = vec![];
    for a in git_s(root, &["log", "--format=%an", "-n", "300", "--all"]).unwrap_or_default().lines() {
        if !authors.iter().any(|x| x == a) {
            authors.push(a.to_string());
        }
    }
    let ahead = base.as_ref().and_then(|b| git_s(root, &["rev-list", "--count", &format!("{b}..HEAD")]).ok()).and_then(|n| n.parse().ok()).unwrap_or(0);
    GitInfo { is_repo: true, branch, base, dirty, commits, branches, authors, ahead }
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFn {
    /// 新版本里的 ID（删除的函数是旧版本的 ID）
    pub id: String,
    pub file: String,
    pub qual: String,
    pub name: String,
    pub kind: ChangeKind,
    /// 新版本里的起始行
    pub line: Option<u32>,
    pub old_line: Option<u32>,
    pub old: Option<String>,
    pub new: Option<String>,
    /// 新函数体哈希（删除时为旧的），用来记“已审”
    pub hash: String,
    /// 新版本里改动的行，相对函数首行的偏移 [起, 止]（给函数逻辑视图标出改了哪几行）
    pub ranges: Vec<[u32; 2]>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub target: String,
    pub label: String,
    /// 改动的源码文件
    pub files: Vec<String>,
    pub functions: Vec<ChangedFn>,
}

fn wanted(rel: &str, cfg: &Config) -> bool {
    let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if !EXTS.contains(&ext.as_str()) {
        return false;
    }
    let dirs: Vec<&str> = rel.split('/').collect();
    if dirs[..dirs.len() - 1].iter().any(|d| cfg.exclude.iter().any(|x| x.eq_ignore_ascii_case(d))) {
        return false;
    }
    cfg.include.is_empty() || cfg.include.iter().any(|i| rel.starts_with(i.trim_end_matches('/')))
}

/// `@@ -a,b +c,d @@` → (旧行区间, 新行区间)
fn hunks(diff: &str) -> (Vec<(u32, u32)>, Vec<(u32, u32)>) {
    let range = |s: &str| -> Option<(u32, u32)> {
        let mut it = s.split(',');
        let a: u32 = it.next()?.parse().ok()?;
        let n: u32 = it.next().map(|x| x.parse().unwrap_or(1)).unwrap_or(1);
        (n > 0).then(|| (a, a + n - 1))
    };
    let (mut old, mut new) = (vec![], vec![]);
    for l in diff.lines().filter(|l| l.starts_with("@@ ")) {
        let mut parts = l.split_whitespace().skip(1);
        if let Some(o) = parts.next().and_then(|s| s.strip_prefix('-')).and_then(range) {
            old.push(o);
        }
        if let Some(n) = parts.next().and_then(|s| s.strip_prefix('+')).and_then(range) {
            new.push(n);
        }
    }
    (old, new)
}

fn overlaps(rs: &[(u32, u32)], a: u32, b: u32) -> bool {
    rs.iter().any(|&(x, y)| x <= b && a <= y)
}

fn rel_ranges(rs: &[(u32, u32)], a: u32, b: u32) -> Vec<[u32; 2]> {
    rs.iter().filter(|&&(x, y)| x <= b && a <= y).map(|&(x, y)| [x.max(a) - a, y.min(b) - a]).collect()
}

fn body(src: &str, a: u32, b: u32) -> String {
    src.lines().skip(a.saturating_sub(1) as usize).take((b + 1 - a) as usize).collect::<Vec<_>>().join("\n")
}

/// target：`worktree`（未提交的改动）、`branch`（本分支相对主线的全部改动，含未提交）、或某个提交的 sha
pub fn changes(root: &Path, cfg: &Config, target: &str) -> Result<Changes> {
    let gi = info(root, None, None);
    if !gi.is_repo {
        bail!("这个工程不是 git 仓库");
    }
    let has_head = git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    let (from, to, label): (String, Option<String>, String) = match target {
        range if range.starts_with("range:") => {
            let (base,head)=range.strip_prefix("range:").unwrap().split_once("...").ok_or_else(||anyhow::anyhow!("范围应为 range:<base>...<head>"))?;
            let from=git_s(root,&["merge-base",base,head])?;
            let to=git_s(root,&["rev-parse","--verify",&format!("{head}^{{commit}}")])?;
            (from,Some(to),format!("{base} → {head}"))
        }
        "worktree" => (if has_head { "HEAD".into() } else { EMPTY_TREE.into() }, None, "未提交的改动".into()),
        "branch" => {
            let Some(base) = &gi.base else { bail!("当前就在主线分支上，没有“本分支”可比") };
            let mb = git_s(root, &["merge-base", base, "HEAD"])?;
            (mb, None, format!("本分支相对 {base} 的全部改动"))
        }
        sha => {
            let parent = git_s(root, &["rev-parse", "--verify", "--quiet", &format!("{sha}^")]).unwrap_or_else(|_| EMPTY_TREE.into());
            let subject = git_s(root, &["log", "-1", "--format=%s", sha]).unwrap_or_default();
            (parent, Some(sha.to_string()), subject)
        }
    };

    // 改了哪些文件
    let mut args = vec!["diff", "--no-renames", "--name-status", "-z", from.as_str()];
    if let Some(t) = &to {
        args.push(t);
    }
    let raw = git(root, &args)?;
    let parts: Vec<String> = raw.split(|&b| b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).to_string()).collect();
    let mut files: Vec<(char, String)> = parts.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].chars().next().unwrap_or('M'), c[1].clone())).collect();
    if to.is_none() {
        // 工作区里还没被 git 跟踪的新文件
        let un = git(root, &["ls-files", "--full-name", "--others", "--exclude-standard", "-z"])?;
        for f in un.split(|&b| b == 0).filter(|s| !s.is_empty()) {
            files.push(('A', String::from_utf8_lossy(f).to_string()));
        }
    }
    let prefix = git_s(root, &["rev-parse", "--show-prefix"])?;
    files = files.into_iter().filter_map(|(st, f)| f.strip_prefix(&prefix).map(|rel| (st, rel.to_string()))).collect();
    files.retain(|(_, f)| wanted(f, cfg));

    let show = |rev: &str, path: &str| -> String { git(root, &["show", &format!("{rev}:{prefix}{path}")]).map(|b| crate::text::decode(&b).0).unwrap_or_default() };
    let scope = crate::scope::detect(root, cfg);
    let mut out = vec![];
    for (st, path) in &files {
        if scope.is_library(path) { continue; }
        let old_src = if *st == 'A' { String::new() } else { show(&from, path) };
        let new_src = match (&to, *st) {
            (_, 'D') => String::new(),
            (Some(t), _) => show(t, path),
            (None, _) => std::fs::read(root.join(path)).map(|b| crate::text::decode(&b).0).unwrap_or_default(),
        };
        let (old_r, new_r) = if *st == 'A' {
            (vec![], vec![(1, u32::MAX)])
        } else if *st == 'D' {
            (vec![(1, u32::MAX)], vec![])
        } else {
            let mut a = vec!["diff", "--no-renames", "-U0", from.as_str()];
            if let Some(t) = &to {
                a.push(t);
            }
            a.push("--");
            a.push(path);
            hunks(&String::from_utf8_lossy(&git(root, &a)?))
        };
        let old_fns = cpp::outline(path, &old_src);
        let new_fns = cpp::outline(path, &new_src);
        let old_by: HashMap<&str, &cpp::FnOutline> = old_fns.iter().map(|f| (f.id.as_str(), f)).collect();
        let new_ids: std::collections::HashSet<&str> = new_fns.iter().map(|f| f.id.as_str()).collect();
        for f in &new_fns {
            if !overlaps(&new_r, f.line, f.end_line) {
                continue;
            }
            match old_by.get(f.id.as_str()) {
                // 只改了注释 / 空白：哈希不变，不算改动
                Some(o) if o.hash == f.hash => {}
                Some(o) => out.push(ChangedFn {
                    id: f.id.clone(),
                    file: path.clone(),
                    qual: f.qual.clone(),
                    name: f.name.clone(),
                    kind: ChangeKind::Modified,
                    line: Some(f.line),
                    old_line: Some(o.line),
                    old: Some(body(&old_src, o.line, o.end_line)),
                    new: Some(body(&new_src, f.line, f.end_line)),
                    hash: f.hash.clone(),
                    ranges: rel_ranges(&new_r, f.line, f.end_line),
                }),
                None => out.push(ChangedFn {
                    id: f.id.clone(),
                    file: path.clone(),
                    qual: f.qual.clone(),
                    name: f.name.clone(),
                    kind: ChangeKind::Added,
                    line: Some(f.line),
                    old_line: None,
                    old: None,
                    new: Some(body(&new_src, f.line, f.end_line)),
                    hash: f.hash.clone(),
                    ranges: rel_ranges(&new_r, f.line, f.end_line),
                }),
            }
        }
        for o in &old_fns {
            if !new_ids.contains(o.id.as_str()) && overlaps(&old_r, o.line, o.end_line) {
                out.push(ChangedFn {
                    id: o.id.clone(),
                    file: path.clone(),
                    qual: o.qual.clone(),
                    name: o.name.clone(),
                    kind: ChangeKind::Deleted,
                    line: None,
                    old_line: Some(o.line),
                    old: Some(body(&old_src, o.line, o.end_line)),
                    new: None,
                    hash: o.hash.clone(),
                    ranges: vec![],
                });
            }
        }
    }
    Ok(Changes { target: target.to_string(), label, files: files.into_iter().map(|(_, f)| f).collect(), functions: out })
}

#[cfg(test)]
mod editor_tests {
    use super::*;
    #[test]
    fn 全部分支日志包含合并未合并分支和游离头() {
        let root = std::env::temp_dir().join(format!("vibec-graph-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-b", "master"]).unwrap();
        git(&root, &["config", "user.name", "图测试"]).unwrap();
        git(&root, &["config", "user.email", "graph@example.com"]).unwrap();
        let commit = |message: &str| {
            git(&root, &["commit", "--allow-empty", "-m", message]).unwrap();
            git_s(&root, &["rev-parse", "HEAD"]).unwrap()
        };
        assert!(info(&root, None, None).commits.is_empty());
        let base = commit("起点");
        git(&root, &["checkout", "-b", "feat/merged"]).unwrap();
        let feature = commit("功能");
        git(&root, &["checkout", "master"]).unwrap();
        commit("主线");
        git(&root, &["merge", "--no-ff", "feat/merged", "-m", "合并"]).unwrap();
        let merge = git_s(&root, &["rev-parse", "HEAD"]).unwrap();
        git(&root, &["tag", "-a", "release/一", "-m", "版本"]).unwrap();
        git(&root, &["checkout", "-b", "feat/pending", &base]).unwrap();
        let pending = commit("未合并");
        git(&root, &["checkout", "master"]).unwrap();
        let all = info(&root, None, None);
        assert!(all.commits.iter().any(|c| c.sha == pending), "默认日志遗漏未合并分支");
        let m = all.commits.iter().find(|c| c.sha == merge).unwrap();
        let json = serde_json::to_value(m).unwrap();
        assert_eq!(json["parents"].as_array().unwrap().len(), 2);
        assert!(json["refs"].as_array().unwrap().contains(&serde_json::json!("tag: release/一")));
        assert!(json["refs"].as_array().unwrap().contains(&serde_json::json!("HEAD")));
        assert!(json["refs"].as_array().unwrap().contains(&serde_json::json!("master")));
        assert!(all.commits.iter().position(|c| c.sha == merge).unwrap() < all.commits.iter().position(|c| c.sha == feature).unwrap());
        assert!(!info(&root, Some("master"), None).commits.iter().any(|c| c.sha == pending));
        assert!(info(&root, None, Some("不存在的作者")).commits.is_empty());
        git(&root, &["checkout", "--detach", &base]).unwrap();
        let detached = commit("游离提交");
        let all = info(&root, None, None);
        assert!(all.commits.iter().any(|c| c.sha == pending));
        assert!(all.commits.iter().any(|c| c.sha == detached));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn 文件行改动区分替换新增删除及未跟踪() {
        let root = std::env::temp_dir().join(format!("vibec-lines-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init"]).unwrap();
        std::fs::write(root.join("a.cpp"), "a\nb\nc\nd\ne\nf\ng\n").unwrap();
        git(&root, &["add", "."]).unwrap();
        git(&root, &["-c", "user.name=test", "-c", "user.email=test@example.com", "commit", "-m", "基线"]).unwrap();
        std::fs::write(root.join("a.cpp"), "a\nB\nc\nnew\nd\ne\ng\n").unwrap();
        let c = file_line_changes(&root, "a.cpp").unwrap();
        assert_eq!(c.modified, vec![[2, 2]]);
        assert_eq!(c.added, vec![[4, 4]]);
        assert_eq!(c.deleted, vec![6]);
        std::fs::write(root.join("new.cpp"), "x\ny\n").unwrap();
        assert_eq!(file_line_changes(&root, "new.cpp").unwrap().added, vec![[1, 2]]);
        assert!(file_line_changes(&root, "../outside").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn 非仓库返回空行标记() {
        assert!(file_line_changes(&std::env::temp_dir(), "unused.cpp").unwrap().added.is_empty());
    }
}

/// 当前文件相对 HEAD 的工作区行改动，区间使用从 1 开始的闭区间。
#[derive(Debug, Serialize, Default)]
pub struct LineChanges {
    pub added: Vec<[u32; 2]>,
    pub modified: Vec<[u32; 2]>,
    pub deleted: Vec<u32>,
}

pub fn file_line_changes(root: &Path, rel: &str) -> Result<LineChanges> {
    if Path::new(rel).is_absolute() || Path::new(rel).components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        bail!("路径越界");
    }
    let mut result = LineChanges::default();
    if git(root, &["rev-parse", "--is-inside-work-tree"]).is_err() { return Ok(result); }
    if let Ok(p) = root.join(rel).canonicalize() {
        if !p.starts_with(root.canonicalize()?) { bail!("路径越界"); }
    }
    let tracked = git(root, &["ls-files", "--error-unmatch", "--", rel]).is_ok();
    let head = git(root, &["rev-parse", "--verify", "HEAD"]).is_ok();
    if !tracked || !head {
        let (text, _) = crate::text::decode(&std::fs::read(root.join(rel))?);
        let n = text.lines().count() as u32;
        if n > 0 { result.added.push([1, n]); }
        return Ok(result);
    }
    let patch = String::from_utf8_lossy(&git(root, &["diff", "--no-ext-diff", "--no-textconv", "--no-color", "-U0", "HEAD", "--", rel])?).into_owned();
    for hunk in patch.lines().filter(|l| l.starts_with("@@ ")) {
        let mut fields = hunk.split_whitespace();
        fields.next();
        let parse = |s: &str| -> Result<(u32, u32)> {
            let mut p = s[1..].split(',');
            Ok((p.next().unwrap().parse()?, p.next().unwrap_or("1").parse()?))
        };
        let (_, old) = parse(fields.next().unwrap())?;
        let (start, new) = parse(fields.next().unwrap())?;
        let shared = old.min(new);
        if shared > 0 { result.modified.push([start, start + shared - 1]); }
        if new > shared { result.added.push([start + shared, start + new - 1]); }
        if old > shared { result.deleted.push(start.saturating_add(shared).saturating_sub(if new > 0 { 1 } else { 0 }).max(1)); }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "git_workflow_tests.rs"]
mod workflow_tests;

/// 只根据明确 trailer 或旧版兜底身份判定，不猜测普通用户的提交说明。
pub(crate) fn commit_actor(trailer: &str, author: &str, email: &str) -> String {
    let actor = trailer.trim();
    if !actor.is_empty() { return actor.to_string(); }
    if author == "vibec" && email == "vibec@localhost" { "vibec".into() } else { "user".into() }
}

#[cfg(test)]
mod actor_tests {
    use super::commit_actor;
    #[test]
    fn 显式执行身份优先且旧版兜底必须匹配完整身份() {
        assert_eq!(commit_actor("vibec", "张三", "user@example.com"), "vibec");
        assert_eq!(commit_actor("codex", "张三", "user@example.com"), "codex");
        assert_eq!(commit_actor("", "vibec", "vibec@localhost"), "vibec");
        assert_eq!(commit_actor("", "vibec", "user@example.com"), "user");
        assert_eq!(commit_actor("", "张三", "user@example.com"), "user");
    }
}
