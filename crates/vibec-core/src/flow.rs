//! Git 协作循环与共享数据存储。
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "flow_init.rs"]
mod init;
#[path = "flow_canvas.rs"]
mod canvas;
#[path = "flow_pr_canvas.rs"]
mod pr_canvas;
#[path = "flow_review_layout.rs"]
mod review_layout;
pub use pr_canvas::{PrCanvas, pr_canvas, pr_canvas_blocks};
pub use canvas::{Draft, Need, Reconcile, ReconcileItem, AnnotateTask, reconcile_needs, read_drafts, save_drafts, build_prompt_with_annotate, build_prompt_full, render_unsubmitted_drafts_prompt};
pub use init::{InitFile, InitPreview, init_preview, init_repo, init_repo_checked};

// ---------- git 基础（与 git.rs 同款写法） ----------

fn git_command(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(root)
        .args(["--literal-pathspecs", "-c", "core.quotepath=false"])
        .args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = git_command(root, args).output()?;
    if !out.status.success() {
        bail!(
            "git {}：{}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

fn git_s(root: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&git(root, args)?)
        .trim()
        .to_string())
}

/// 带额外环境变量跑 git（建提交时用临时索引）
fn ident_env(root: &Path) -> Vec<(String, String)> {
    let mut envs = vec![];
    if git_s(root, &["config", "user.name"])
        .map(|s| s.is_empty())
        .unwrap_or(true)
    {
        envs.push(("GIT_AUTHOR_NAME".into(), "vibec".into()));
        envs.push(("GIT_COMMITTER_NAME".into(), "vibec".into()));
    }
    if git_s(root, &["config", "user.email"])
        .map(|s| s.is_empty())
        .unwrap_or(true)
    {
        envs.push(("GIT_AUTHOR_EMAIL".into(), "vibec@localhost".into()));
        envs.push(("GIT_COMMITTER_EMAIL".into(), "vibec@localhost".into()));
    }
    envs
}

fn is_repo(root: &Path) -> bool {
    git(root, &["rev-parse", "--is-inside-work-tree"]).is_ok()
}

fn branch_exists(root: &Path, name: &str) -> bool {
    git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
    )
    .is_ok()
}

fn branch_head(root: &Path, name: &str) -> Option<String> {
    git_s(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
    )
    .ok()
    .filter(|s| !s.is_empty())
}

fn current_branch(root: &Path) -> Option<String> {
    git_s(root, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .filter(|s| !s.is_empty())
}

/// 主干分支名：main 优先，其次 master，再不行用当前分支
fn main_branch(root: &Path) -> Option<String> {
    for b in ["main", "master"] {
        if branch_exists(root, b) {
            return Some(b.to_string());
        }
    }
    None
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn unique() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{n}", std::process::id())
}

// ---------- 数据模型（与前端的固定契约，camelCase） ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    #[serde(default)]
    pub needs: Vec<Need>,
    pub id: u32,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// 存储值只有 open/closed/cancelled；in_progress/awaiting_uat 由 state 构建时推导
    pub status: String,
    pub branch: String,
    pub base: String,
    pub created: i64,
    #[serde(default)]
    pub final_summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_summary_agent: Option<String>,
    #[serde(default)]
    pub fork_commit: String,
    #[serde(default)]
    pub accepted_commit: Option<String>,
    #[serde(default)]
    pub needs_sync: bool,
    #[serde(default)]
    pub sync_conflict: bool,
    #[serde(default)]
    pub needs_tutorial: bool,
    #[serde(default)]
    pub merged_sha: Option<String>,
    /// 只在 state 输出里有值（feat 分支当前 HEAD），不落盘
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feat_head: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrSections {
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub principle: String,
    #[serde(default)]
    pub impact: String,
    #[serde(default)]
    pub verify: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub fn_name: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub replies: Vec<CommentReply>,
    pub line: Option<u32>,
    pub text: String,
    pub at: i64,
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentReply {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub text: String,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub header: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    pub hunks: Vec<Hunk>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmallPr {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default)]
    pub fulfills: Vec<String>,
    #[serde(default)]
    pub reconcile: Option<Reconcile>,
    pub id: String,
    pub issue_id: u32,
    pub branch: String,
    pub title: String,
    pub sections: PrSections,
    /// open | changes_requested | merged
    pub status: String,
    pub stack_on: Option<String>,
    pub created: i64,
    pub merged_sha: Option<String>,
    #[serde(default)]
    pub comments: Vec<Comment>,
    /// 落盘时是创建那一刻的 diff；state 构建时会按当前分支重新算
    #[serde(default)]
    pub diff: Vec<FileDiff>,
    /// 交 PR 时 vibec 确定性检查的问题数（算不出来为 null，前端改看 sections.verify）
    pub check_findings: Option<i64>,
    #[serde(default)]
    pub check_details: Vec<String>,
    #[serde(default)]
    pub head: String,
    #[serde(default)]
    pub base_commit: String,
    #[serde(default)]
    pub blocked: bool,
    #[serde(default)]
    pub uat_impact: Option<String>,
    #[serde(default)]
    pub uat_note: Option<String>,
    #[serde(default)]
    pub touched_functions: Vec<String>,
}

const MAX_TUTORIAL_STEPS: usize = 6;

fn de_opt_string<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UatStep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(rename = "do")]
    pub do_text: String,
    #[serde(default)]
    pub expect: String,
    #[serde(default, deserialize_with = "de_opt_string")]
    pub fail: String,
    /// ai | user
    #[serde(default = "ai_source")]
    pub source: String,
}

fn tutorial_hash(steps: &[UatStep]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(serde_json::to_vec(steps).expect("可序列化步骤"))
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn ai_source() -> String {
    "ai".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UatStepResult {
    pub ok: Option<bool>,
    #[serde(default)]
    pub note: String,
    /// Git 公共目录 vibec/uat/<issueId>/ 下的图片文件名
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UatReport {
    /// 提交报告时 feat 分支的 HEAD；feat 再合入任何东西这份报告就失效
    pub commit: String,
    /// pass | fail
    pub verdict: String,
    pub submitted_at: i64,
    #[serde(default)]
    pub tutorial_hash: String,
    #[serde(default)]
    pub steps: Vec<UatStepResult>,
}

/// UAT JSON 的落盘结构
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UatData {
    #[serde(default)]
    tutorial: Vec<UatStep>,
    #[serde(default)]
    report: Option<UatReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UatEntry {
    pub tutorial_hash: String,
    pub issue_id: u32,
    pub tutorial: Vec<UatStep>,
    pub report: Option<UatReport>,
    pub valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphCommit {
    #[serde(default)]
    pub actor: String,
    #[serde(default)]
    pub author: String,
    pub sha: String,
    pub short: String,
    pub subject: String,
    pub parents: Vec<String>,
    pub refs: Vec<String>,
    pub time: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphBranch {
    pub name: String,
    pub head: String,
    /// main | feat | pr | other
    pub kind: String,
    pub issue_id: Option<u32>,
    pub pr_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphData {
    pub commits: Vec<GraphCommit>,
    pub branches: Vec<GraphBranch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowState {
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub drafts: Vec<Draft>,
    pub is_repo: bool,
    pub current_branch: Option<String>,
    pub main_head: Option<String>,
    pub issues: Vec<Issue>,
    pub prs: Vec<SmallPr>,
    /// 契约外附加字段：每个 issue 的 UAT 教程/报告/有效性，前端 UAT 区要用
    #[serde(default)]
    pub uats: Vec<UatEntry>,
    pub graph: GraphData,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub user_steps: Vec<UatStep>,
}

// ---------- Git 公共目录落盘 ----------

pub fn data_dir(root: &Path) -> Result<PathBuf> {
    Ok(PathBuf::from(git_s(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?)
    .join("vibec"))
}
fn vibec_dir(root: &Path) -> PathBuf {
    data_dir(root).expect("已验证 git 仓库")
}
struct StoreLock(std::fs::File);
impl StoreLock {
    fn acquire(root: &Path) -> Result<Self> {
        let dir = data_dir(root)?;
        std::fs::create_dir_all(&dir)?;
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("store.lock"))?;
        let start = std::time::Instant::now();
        loop {
            match f.try_lock() {
                Ok(()) => return Ok(Self(f)),
                Err(std::fs::TryLockError::WouldBlock) if start.elapsed().as_secs() < 15 => {
                    std::thread::sleep(std::time::Duration::from_millis(25))
                }
                Err(e) => bail!("协作数据正被使用或无法锁定：{e}"),
            }
        }
    }
}
impl Drop for StoreLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
fn atomic_write(p: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(p.parent().context("没有父目录")?)?;
    let tmp = p.with_extension(format!("tmp-{}", unique()));
    let result = (|| -> Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, p)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(p: &Path) -> Result<T> {
    if !p.exists() {
        return Ok(T::default());
    }
    let s = std::fs::read_to_string(p).with_context(|| format!("读取 {}", p.display()))?;
    let s = s.trim_start_matches('\u{feff}');
    serde_json::from_str(s).with_context(|| format!("解析 {}", p.display()))
}

fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    atomic_write(p, (serde_json::to_string_pretty(v)? + "\n").as_bytes())
}

fn load_issues(root: &Path) -> Result<Vec<Issue>> {
    read_json(&vibec_dir(root).join("issues.json"))
}

fn save_issues(root: &Path, issues: &[Issue]) -> Result<()> {
    // feat_head 是推导值，不落盘
    let stored: Vec<Issue> = issues
        .iter()
        .cloned()
        .map(|mut i| {
            i.feat_head = None;
            i
        })
        .collect();
    write_json(&vibec_dir(root).join("issues.json"), &stored)
}

fn pr_path(root: &Path, pr_id: &str) -> PathBuf {
    vibec_dir(root).join("prs").join(format!("{pr_id}.json"))
}

fn load_pr(root: &Path, pr_id: &str) -> Result<SmallPr> {
    if pr_id.is_empty()
        || !pr_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        bail!("PR 标识不合法");
    }
    let p = pr_path(root, pr_id);
    if !p.exists() {
        bail!("找不到小 PR：{pr_id}");
    }
    read_json(&p)
}

fn save_pr(root: &Path, pr: &SmallPr) -> Result<()> {
    write_json(&pr_path(root, &pr.id), pr)
}

fn load_prs(root: &Path) -> Result<Vec<SmallPr>> {
    let dir = vibec_dir(root).join("prs");
    let mut out: Vec<SmallPr> = vec![];
    if dir.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
            .collect();
        files.sort();
        for f in files {
            out.push(read_json(&f)?);
        }
    }
    out.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
    Ok(out)
}

fn uat_path(root: &Path, issue_id: u32) -> PathBuf {
    vibec_dir(root).join("uat").join(format!("{issue_id}.json"))
}

fn load_uat(root: &Path, issue_id: u32) -> Result<UatData> {
    read_json(&uat_path(root, issue_id))
}

fn save_uat(root: &Path, issue_id: u32, data: &UatData) -> Result<()> {
    write_json(&uat_path(root, issue_id), data)
}

fn find_issue(issues: &[Issue], id: u32) -> Result<Issue> {
    issues
        .iter()
        .find(|i| i.id == id)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("找不到 issue #{id}"))
}

fn ensure_open(issue: &Issue) -> Result<()> {
    if issue.status == "closed" || issue.status == "cancelled" {
        bail!("issue 已结束，历史记录不可修改");
    }
    Ok(())
}

// ---------- diff 解析 ----------

/// `git diff <base>...<branch>`（三点 = 与 merge-base 比）解析成按文件分组的结构
fn compute_diff(root: &Path, base: &str, branch: &str) -> Vec<FileDiff> {
    let Ok(raw) = git_s(root, &["diff", &format!("{base}...{branch}")]) else {
        return vec![];
    };
    let mut files: Vec<FileDiff> = vec![];
    for line in raw.lines() {
        if line.starts_with("diff --git ") {
            // 路径先占位，+++ 行再定稿
            let path = line.rsplit(" b/").next().unwrap_or("").to_string();
            files.push(FileDiff {
                path,
                hunks: vec![],
            });
        } else if let Some(p) = line.strip_prefix("+++ b/") {
            if let Some(f) = files.last_mut() {
                f.path = p.to_string();
            }
        } else if line.starts_with("@@ ") {
            if let Some(f) = files.last_mut() {
                f.hunks.push(Hunk {
                    header: line.to_string(),
                    lines: vec![],
                });
            }
        } else if let Some(f) = files.last_mut() {
            if let Some(h) = f.hunks.last_mut() {
                if line.starts_with(['+', '-', ' ', '\\']) {
                    h.lines.push(line.to_string());
                }
            }
        }
    }
    let prefix = git_s(root, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    files
        .into_iter()
        .filter_map(|mut f| {
            let rel = f.path.strip_prefix(&prefix)?.to_string();
            f.path = rel;
            Some(f)
        })
        .collect()
}

// ---------- 临时 worktree 合并 ----------

fn remove_worktree(root: &Path, wt: &Path) {
    if git(
        root,
        &["worktree", "remove", "--force", &wt.to_string_lossy()],
    )
    .is_err()
    {
        let _ = std::fs::remove_dir_all(wt);
        let _ = git(root, &["worktree", "prune"]);
    }
}

fn is_vibec_rel(p: &str) -> bool {
    p.split('/')
        .next()
        .is_some_and(|first| first.eq_ignore_ascii_case(".vibec"))
}

fn is_vibec_untracked(path: &str, prefix: &str) -> bool {
    is_vibec_rel(path)
        || (!prefix.is_empty() && path.strip_prefix(prefix).is_some_and(is_vibec_rel))
}

fn dirty_worktree_paths(root: &Path, top: &Path) -> Result<Vec<String>> {
    let prefix = git_s(root, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    let raw = git(
        top,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut records = raw.split(|&b| b == 0).filter(|r| !r.is_empty());
    let mut dirty = vec![];
    while let Some(rec) = records.next() {
        if rec.len() < 4 {
            continue;
        }
        let (x, y) = (rec[0] as char, rec[1] as char);
        let path = String::from_utf8_lossy(&rec[3..]).into_owned();
        if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            let _ = records.next();
        }
        if x == '?' && y == '?' && is_vibec_untracked(&path, &prefix) {
            continue;
        }
        dirty.push(path);
    }
    Ok(dirty)
}

/// 把 source 分支以 --no-ff 合进 target 分支，返回 target 的新 HEAD。
/// 全程不碰用户工作区：目标分支正被主工作区检出时除外（要求工作区干净，直接在本工作区合）。
fn merge_branch(
    root: &Path,
    target: &str,
    target_sha: &str,
    source_sha: &str,
    message: &str,
) -> Result<String> {
    if branch_head(root, target).as_deref() != Some(target_sha) {
        bail!("目标分支已变化，请刷新重试：{target}");
    }
    if git(
        root,
        &["merge-base", "--is-ancestor", source_sha, target_sha],
    )
    .is_ok()
    {
        return Ok(target_sha.into());
    }
    let top = PathBuf::from(git_s(root, &["rev-parse", "--show-toplevel"])?);
    let check_owner = || -> Result<bool> {
        if let Some(owner) = checked_out_branches(root)?.get(target) {
            if PathBuf::from(owner).canonicalize()? != top.canonicalize()? {
                bail!("目标分支 {target} 已被其他 worktree 检出：{owner}，请先释放该分支");
            }
            let dirty = dirty_worktree_paths(root, &top)?;
            if !dirty.is_empty() {
                let shown: Vec<&str> = dirty.iter().take(5).map(String::as_str).collect();
                let more = if dirty.len() > 5 {
                    format!(" 等共 {} 个文件", dirty.len())
                } else {
                    String::new()
                };
                bail!(
                    "工作区有未提交的改动，无法合并到当前分支 {target}：{}{more}",
                    shown.join("、")
                );
            }
            return Ok(true);
        }
        Ok(false)
    };
    check_owner()?;
    let wt = std::env::temp_dir().join(format!("vibec-flow-wt-{}", unique()));
    git(
        root,
        &[
            "worktree",
            "add",
            "--detach",
            &wt.to_string_lossy(),
            target_sha,
        ],
    )?;
    let result = (|| -> Result<String> {
        let marked_message = format!("{message}\n\nVibec-Actor: vibec");
        let mut c = git_command(&wt, &["merge", "--no-ff", "-m", &marked_message, source_sha]);
        for (k, v) in ident_env(root) {
            c.env(k, v);
        }
        let out = c.output()?;
        if !out.status.success() {
            bail!(
                "合并失败（临时工作区已中止）：{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        git_s(&wt, &["rev-parse", "HEAD"])
    })();
    remove_worktree(root, &wt);
    let new_sha = result?;
    if branch_head(root, target).as_deref() != Some(target_sha) {
        bail!("目标分支已变化，保留原状态，请刷新重试：{target}");
    }
    if check_owner()? {
        // 合并提交已由两份固定 SHA 生成。只允许快进到它，不能混入窗口期间的新提交。
        let mut c = git_command(&top, &["merge", "--ff-only", "--no-edit", &new_sha]);
        for (k, v) in ident_env(root) {
            c.env(k, v);
        }
        let out = c.output()?;
        if !out.status.success() {
            bail!(
                "更新当前分支失败，请刷新：{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    } else {
        git(
            root,
            &[
                "update-ref",
                &format!("refs/heads/{target}"),
                &new_sha,
                target_sha,
            ],
        )?;
    }
    Ok(new_sha)
}

/// 仅在动作执行期间同步；临时 worktree 合并失败不会移动 feat/main 引用。
fn sync_feat_with_main(root: &Path, issue: &Issue) -> Result<()> {
    let target = branch_head(root, &issue.branch).context("feat 分支不存在")?;
    let source = branch_head(root, &issue.base).context("主干分支不存在")?;
    merge_branch(
        root,
        &issue.branch,
        &target,
        &source,
        &format!("同步主干最新提交进 {}", issue.branch),
    )?;
    Ok(())
}

fn sync_issue(root: &Path, id: u32) -> Result<Vec<String>> {
    let mut issues = load_issues(root)?;
    let issue = find_issue(&issues, id)?;
    ensure_open(&issue)?;
    let result = sync_feat_with_main(root, &issue);
    for i in &mut issues {
        if i.id == id {
            i.sync_conflict = result.is_err();
        }
    }
    save_issues(root, &issues)?;
    Ok(match result {
        Ok(()) => vec![],
        Err(error) => vec![format!("issue #{id} 同步主干未完成，需 AI 处理：{error}")],
    })
}

/// 固定 base/head 快照的函数 ID，全部 worktree 共享缓存。
fn touched_functions(root: &Path, pr: &SmallPr) -> Vec<String> {
    let result = (|| -> Result<Vec<String>> {
        let cache = data_dir(root)?
            .join("cache")
            .join(format!("touched-v1-{}-{}.json", pr.base_commit, pr.head));
        if cache.exists() {
            if let Ok(ids) = read_json::<Vec<String>>(&cache) {
                return Ok(ids);
            }
        }
        let changes = crate::git::changes(
            root,
            &crate::store::load_config(root)?,
            &format!("range:{}...{}", pr.base_commit, pr.head),
        )?;
        let mut ids: Vec<String> = changes.functions.into_iter().map(|f| f.id).collect();
        ids.sort();
        ids.dedup();
        // 缓存写入失败不影响本轮计算结果。
        let _ = write_json(&cache, &ids);
        Ok(ids)
    })();
    result.unwrap_or_default()
}

/// 在新分支的临时 worktree 上跑一遍确定性检查，数问题个数；任何一步失败都返回 None（尽力而为）
fn compute_checks(root: &Path, sha: &str) -> (Option<i64>, Vec<String>) {
    let wt = std::env::temp_dir().join(format!("vibec-flow-check-{}", unique()));
    if let Err(e) = git(
        root,
        &["worktree", "add", "--detach", &wt.to_string_lossy(), sha],
    ) {
        return (None, vec![e.to_string()]);
    }
    let result = (|| -> Result<Vec<String>> {
        let prefix = git_s(root, &["rev-parse", "--show-prefix"])?;
        let p = crate::Project::open(wt.join(prefix))?;
        Ok(p.check()
            .iter()
            .map(|f| format!("{}:{} [{}] {}", f.file, f.line, f.rule, f.message))
            .collect())
    })();
    remove_worktree(root, &wt);
    match result {
        Ok(v) => (Some(v.len() as i64), v),
        Err(e) => (None, vec![e.to_string()]),
    }
}
fn checked_out_branches(root: &Path) -> Result<HashMap<String, String>> {
    let raw = git_s(root, &["worktree", "list", "--porcelain"])?;
    let mut out = HashMap::new();
    let mut path = String::new();
    for line in raw.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            path = p.to_owned();
        }
        if let Some(b) = line.strip_prefix("branch refs/heads/") {
            out.insert(b.to_owned(), path.clone());
        }
    }
    Ok(out)
}
fn cleanup_branches(root: &Path, issue: &Issue) -> Result<Vec<String>> {
    let mut warnings = vec![];
    let owners = checked_out_branches(root)?;
    let mut branches: Vec<(String, String)> = load_prs(root)?
        .into_iter()
        .filter(|p| p.issue_id == issue.id)
        .map(|p| (p.branch, p.head))
        .collect();
    let expected = issue
        .accepted_commit
        .clone()
        .or_else(|| branch_head(root, &issue.branch))
        .unwrap_or_default();
    branches.push((issue.branch.clone(), expected));
    for (b, expected) in branches {
        if let Some(owner) = owners.get(&b) {
            warnings.push(format!("保留已检出的分支 {b}：{owner}"));
            continue;
        }
        if let Some(head) = branch_head(root, &b) {
            if head != expected {
                warnings.push(format!(
                    "保留含新提交的分支 {b}，当前 {head}，登记/验收版本 {expected}"
                ));
                continue;
            }
            if let Err(e) = git(
                root,
                &["update-ref", "-d", &format!("refs/heads/{b}"), &expected],
            ) {
                warnings.push(format!("保留分支 {b}：{e}"));
            }
        }
    }
    Ok(warnings)
}

fn build_graph(root: &Path, prs: &[SmallPr], issues: &[Issue]) -> GraphData {
    // sha → 分支名（给提交标 refs）
    let mut refs: HashMap<String, Vec<String>> = HashMap::new();
    for line in git_s(
        root,
        &[
            "for-each-ref",
            "--format=%(objectname)%00%(refname:short)",
            "refs/heads",
        ],
    )
    .unwrap_or_default()
    .lines()
    {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() == 2 {
            refs.entry(f[0].to_string())
                .or_default()
                .push(f[1].to_string());
        }
    }
    if let Some(head) = git_s(root, &["rev-parse", "--verify", "--quiet", "HEAD"])
        .ok()
        .filter(|s| !s.is_empty())
    {
        refs.entry(head).or_default().insert(0, "HEAD".into());
    }
    let heads: Vec<String> = refs
        .values()
        .flatten()
        .filter(|b| {
            b.as_str() == "main"
                || b.as_str() == "master"
                || b.starts_with("feat/")
                || b.starts_with("pr/")
        })
        .map(|b| format!("refs/heads/{b}"))
        .collect();
    let mut args = vec![
        "log",
        "--topo-order",
        "--format=%H%x1f%h%x1f%s%x1f%P%x1f%ct%x1f%an%x1f%ae%x1f%(trailers:key=Vibec-Actor,valueonly,separator=%x20)%x1fend",
        "-n",
        "400",
    ];
    args.extend(heads.iter().map(String::as_str));
    let raw = if heads.is_empty() {
        String::new()
    } else {
        git_s(root, &args).unwrap_or_default()
    };
    let commits = raw
        .lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('\x1f').collect();
            (p.len() == 9).then(|| GraphCommit {
                actor: if prs.iter().any(|pr| pr.merged_sha.as_deref() == Some(p[0])) || issues.iter().any(|i| i.merged_sha.as_deref() == Some(p[0])) {
                    "vibec".into()
                } else if p[3].split_whitespace().count() > 1 && issues.iter().any(|i| p[2] == format!("同步主干最新提交进 {}", i.branch)) {
                    "vibec".into()
                } else {
                    let actor = crate::git::commit_actor(p[7], p[5], p[6]);
                    if actor == "user" { prs.iter().find(|pr| pr.head == p[0]).and_then(|pr| pr.agent.clone()).unwrap_or(actor) } else { actor }
                },
                author: p[5].into(),
                refs: refs.get(p[0]).cloned().unwrap_or_default(),
                sha: p[0].into(),
                short: p[1].into(),
                subject: p[2].into(),
                parents: p[3].split_whitespace().map(String::from).collect(),
                time: p[4].parse().unwrap_or(0),
            })
        })
        .collect();
    let pr_by_branch: HashMap<&str, &str> = prs
        .iter()
        .map(|p| (p.branch.as_str(), p.id.as_str()))
        .collect();
    let mut branches = vec![];
    for line in git_s(
        root,
        &[
            "for-each-ref",
            "--format=%(refname:short)%00%(objectname)",
            "refs/heads",
        ],
    )
    .unwrap_or_default()
    .lines()
    {
        let f: Vec<&str> = line.split('\0').collect();
        if f.len() != 2 {
            continue;
        }
        let (name, head) = (f[0].to_string(), f[1].to_string());
        let (kind, issue_id) = classify_branch(&name);
        let pr_id = if kind == "pr" {
            pr_by_branch.get(name.as_str()).map(|s| s.to_string())
        } else {
            None
        };
        if kind == "other" {
            continue;
        }
        branches.push(GraphBranch {
            name,
            head,
            kind,
            issue_id,
            pr_id,
        });
    }
    GraphData { commits, branches }
}

/// 按分支名分类：main/master → main；feat/<id>-… → feat；pr/<issue>-… → pr
fn classify_branch(name: &str) -> (String, Option<u32>) {
    if name == "main" || name == "master" {
        return ("main".into(), None);
    }
    for (prefix, kind) in [("feat/", "feat"), ("pr/", "pr")] {
        if let Some(rest) = name.strip_prefix(prefix) {
            let id = rest.split('-').next().and_then(|s| s.parse::<u32>().ok());
            return (kind.into(), id);
        }
    }
    ("other".into(), None)
}

fn build_state(root: &Path) -> Result<FlowState> {
    if !is_repo(root) {
        return Ok(FlowState {
            user_name: git_s(root, &["config", "user.name"]).unwrap_or_default(),
            is_repo: false,
            drafts: vec![],
            current_branch: None,
            main_head: None,
            issues: vec![],
            prs: vec![],
            uats: vec![],
            graph: GraphData::default(),
            warnings: vec![],
            user_steps: vec![],
        });
    }
    let issues = load_issues(root)?;
    let mut prs = load_prs(root)?;
    let by_id: HashMap<String, SmallPr> = prs.iter().map(|p| (p.id.clone(), p.clone())).collect();
    for pr in &mut prs {
        if pr.status == "open" || pr.status == "changes_requested" {
            pr.touched_functions = touched_functions(root, pr);
        }
        let mut parent = pr.stack_on.clone();
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = parent {
            if !seen.insert(id.clone()) {
                bail!("PR 依赖成环");
            }
            let p = by_id.get(&id).context("缺少依赖 PR")?;
            if p.status == "changes_requested" {
                pr.blocked = true;
            }
            parent = p.stack_on.clone();
        }
    }
    let mut out_issues = vec![];
    let mut uats = vec![];
    for mut issue in issues {
        issue.feat_head = branch_head(root, &issue.branch);
        issue.needs_sync = issue
            .feat_head
            .as_ref()
            .map(|head| git(root, &["merge-base", "--is-ancestor", &issue.base, head]).is_err())
            .unwrap_or(false);
        issue.sync_conflict &= issue.needs_sync;
        issue.needs_tutorial = load_uat(root, issue.id)?.tutorial.is_empty();
        // 状态推导：存储的 closed/cancelled 是终局，其余按 PR/分支实况推
        if issue.status != "closed" && issue.status != "cancelled" {
            let mine: Vec<&SmallPr> = prs.iter().filter(|p| p.issue_id == issue.id).collect();
            issue.status = if issue.needs_sync && issue.sync_conflict {
                "awaiting_sync".into()
            } else if !mine.is_empty() && mine.iter().all(|p| p.status == "merged") {
                if issue.needs_sync {
                    "awaiting_sync".into()
                } else {
                    "awaiting_uat".into()
                }
            } else if !mine.is_empty() || issue.feat_head.is_some() {
                "in_progress".into()
            } else {
                "open".into()
            };
        }
        // 同步主干 / 写教程只在“小 PR 全部合完、准备最终 PR”这一步才有意义；
        // 其余阶段置否，避免界面和提示词把还在开发中的 issue 误标成“待同步主干”
        if issue.status != "awaiting_sync" && issue.status != "awaiting_uat" {
            issue.needs_sync = false;
            issue.needs_tutorial = false;
        }
        if uat_path(root, issue.id).exists() {
            let data = load_uat(root, issue.id)?;
            let report_head = if issue.status == "closed" {
                &issue.accepted_commit
            } else {
                &issue.feat_head
            };
            let valid = match (&data.report, report_head) {
                (Some(r), Some(head)) => {
                    r.commit == *head && r.tutorial_hash == tutorial_hash(&data.tutorial)
                }
                _ => false,
            };
            uats.push(UatEntry {
                tutorial_hash: tutorial_hash(&data.tutorial),
                issue_id: issue.id,
                tutorial: data.tutorial,
                report: data.report,
                valid,
            });
        }
        out_issues.push(issue);
    }
    for pr in &mut prs {
        pr.touched_functions = touched_functions(root, pr);
        pr.reconcile = issues_reconcile(root, pr, &out_issues)?;
    }
    let graph = build_graph(root, &prs, &out_issues);
    let main_head = main_branch(root).and_then(|b| branch_head(root, &b));
    Ok(FlowState {
        user_name: git_s(root, &["config", "user.name"]).unwrap_or_default(),
        is_repo: true,
        drafts: canvas::load_drafts(root)?,
        current_branch: current_branch(root),
        main_head,
        issues: out_issues,
        prs,
        uats,
        graph,
        warnings: vec![],
        user_steps: read_json(&vibec_dir(root).join("uat/user-steps.json"))?,
    })
}

/// 读取当前 loop 状态（issue / 小 PR / UAT / Git 树）
pub fn state(root: &Path) -> Result<FlowState> {
    if !is_repo(root) {
        return build_state(root);
    }
    let _lock = StoreLock::acquire(root)?;
    build_state(root)
}

// ---------- 小工具 ----------

/// 标题转 ascii kebab；全是非 ascii 时回退 "feature"
fn slugify(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch.is_whitespace())
            && !out.is_empty()
            && !out.ends_with('-')
        {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    let out: String = out.chars().take(48).collect();
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "feature".to_string()
    } else {
        out.to_string()
    }
}

/// 校验工程内相对路径（照 git.rs validate_paths 的口径，只查形状不查磁盘）
fn validate_rel_path(rel: &str) -> Result<()> {
    let p = Path::new(rel);
    if rel.is_empty()
        || rel.contains(['\\', ':', '\0'])
        || p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
        || rel
            .split('/')
            .any(|s| s.eq_ignore_ascii_case(".git") || s.eq_ignore_ascii_case(".vibec"))
    {
        bail!("路径必须是工程内相对路径：{rel}");
    }
    Ok(())
}

fn req_str(v: &Value, key: &str) -> Result<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow::anyhow!("动作缺少字段：{key}"))
}

fn opt_str(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn req_u32(v: &Value, key: &str) -> Result<u32> {
    v.get(key)
        .and_then(|x| x.as_u64())
        .map(|n| n as u32)
        .ok_or_else(|| anyhow::anyhow!("动作缺少字段：{key}"))
}

fn new_comment_id() -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("c{ms}-{seq}")
}

fn make_comment(v: &Value) -> Comment {
    Comment {
        id: new_comment_id(),
        author: {
            let a = opt_str(v, "author");
            if a.is_empty() { "user".into() } else { a }
        },
        file: v.get("file").and_then(Value::as_str).map(String::from),
        replies: vec![],
        fn_name: v
            .get("fnName")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        line: v.get("line").and_then(|x| x.as_u64()).map(|n| n as u32),
        text: opt_str(v, "text"),
        at: now(),
        resolved: false,
    }
}

// ---------- UAT 图片 ----------

fn b64_decode(s: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    let data = s.split_once("base64,").map(|(_, d)| d).unwrap_or(s);
    Ok(base64::engine::general_purpose::STANDARD
        .decode(data)
        .context("图片 base64 无效")?)
}
fn image_path(root: &Path, issue_id: u32, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        || name.contains("..")
    {
        bail!("图片名不合法");
    }
    Ok(data_dir(root)?
        .join("uat")
        .join(issue_id.to_string())
        .join(name))
}
pub fn save_image(root: &Path, issue_id: u32, name: &str, data: &str) -> Result<String> {
    let _lock = StoreLock::acquire(root)?;
    find_issue(&load_issues(root)?, issue_id)?;
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if !["png", "jpg", "jpeg", "webp", "gif"].contains(&ext.as_str()) {
        bail!("仅支持 PNG/JPEG/WebP/GIF 图片");
    }
    let bytes = b64_decode(data)?;
    if bytes.len() > 12 * 1024 * 1024 {
        bail!("图片超过 12 MiB");
    }
    let saved = format!("{}.{ext}", unique());
    atomic_write(&image_path(root, issue_id, &saved)?, &bytes)?;
    Ok(saved)
}
pub fn read_image(root: &Path, issue_id: u32, name: &str) -> Result<String> {
    use base64::Engine;
    let bytes = std::fs::read(image_path(root, issue_id, name)?)?;
    let ext = name.rsplit('.').next().unwrap_or("png");
    let mime = if ext == "jpg" || ext == "jpeg" {
        "jpeg"
    } else {
        ext
    };
    Ok(format!(
        "data:image/{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

pub fn act(root: &Path, action: Value) -> Result<FlowState> {
    if !is_repo(root) {
        bail!("这个工程不是 git 仓库，无法使用 V2 协作 loop");
    }
    let _lock = StoreLock::acquire(root)?;
    let mut warnings = vec![];
    let ty = req_str(&action, "type")?;
    let review_layouts = if matches!(ty.as_str(), "merge_pr" | "merge_stack") {
        review_layout::read_patches(&action)?
    } else {
        Default::default()
    };
    let mut merged_prs = Vec::new();
    match ty.as_str() {
        "create_issue" => {
            let needs = canvas::parse_needs(&action)?;
            act_create_issue(root, &action)?;
            if !needs.is_empty() { canvas::clear_submitted(root, &needs)?; }
        },
        "append_needs" => canvas::append_needs(root, &action)?,
        "save_drafts" => {
            let drafts: Vec<Draft> = serde_json::from_value(action.get("drafts").cloned().context("缺少 drafts")?)?;
            canvas::write_drafts(root, &drafts)?;
        },
        "submit_pr" => {
            warnings = act_submit_pr(root, &action)?;
        }
        "merge_stack" => merged_prs = act_merge_stack(root, &action)?,
        "add_comment" => {
            let mut pr = load_pr(root, &req_str(&action, "prId")?)?;
            if req_str(&action, "text")?.trim().is_empty() {
                bail!("评论不能为空");
            }
            pr.comments.push(make_comment(&action));
            save_pr(root, &pr)?;
        }
        "request_changes" => {
            let mut pr = load_pr(root, &req_str(&action, "prId")?)?;
            if pr.status == "merged" {
                bail!("小 PR {} 已经合并，不能再打回", pr.id);
            }
            if !opt_str(&action, "text").is_empty() {
                pr.comments.push(make_comment(&action));
            }
            pr.status = "changes_requested".into();
            save_pr(root, &pr)?;
        }
        "resolve_comment" => {
            let mut pr = load_pr(root, &req_str(&action, "prId")?)?;
            let cid = req_str(&action, "commentId")?;
            let c = pr
                .comments
                .iter_mut()
                .find(|c| c.id == cid)
                .ok_or_else(|| anyhow::anyhow!("找不到评论：{cid}"))?;
            c.resolved = true;
            save_pr(root, &pr)?;
        }
        "merge_pr" => {
            act_merge_pr(root, &action)?;
            merged_prs.push(req_str(&action, "prId")?);
        },
        "set_tutorial" => {
            let issue_id = req_u32(&action, "issueId")?;
            ensure_open(&find_issue(&load_issues(root)?, issue_id)?)?;
            let mut steps = parse_tutorial(action.get("steps").unwrap_or(&Value::Null))?;
            inherit_step_agent(&mut steps, &action);
            save_tutorial(root, issue_id, steps)?;
        }

        "add_tutorial_step" => {
            let issue_id = req_u32(&action, "issueId")?;
            ensure_open(&find_issue(&load_issues(root)?, issue_id)?)?;
            let mut step: UatStep =
                serde_json::from_value(action.get("step").cloned().unwrap_or(Value::Null))
                    .context("教程步骤格式不对")?;
            step.source = "user".into();
            step.agent = None;
            let mut data = load_uat(root, issue_id)?;
            if data.tutorial.len() >= MAX_TUTORIAL_STEPS {
                bail!("UAT 教程最多 {MAX_TUTORIAL_STEPS} 条，当前已达上限，请先精简再添加");
            }
            validate_step(&step)?;
            let mut users: Vec<UatStep> = read_json(&vibec_dir(root).join("uat/user-steps.json"))?;
            users.push(step.clone());
            write_json(&vibec_dir(root).join("uat/user-steps.json"), &users)?;
            data.tutorial.push(step);
            save_uat(root, issue_id, &data)?;
        }
        "submit_uat" => act_submit_uat(root, &action)?,
        "merge_final" => {
            warnings = act_merge_final(root, &action)?;
        }
        "sync_main" => {
            warnings.extend(sync_issue(root, req_u32(&action, "issueId")?)?);
        }

        "set_final_summary" => {
            let id = req_u32(&action, "issueId")?;
            let summary = action
                .get("summary")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let mut issues = load_issues(root)?;
            ensure_open(&find_issue(&issues, id)?)?;
            for i in &mut issues {
                if i.id == id {
                    i.final_summary = summary.clone();
                    i.final_summary_agent = action.get("agent").and_then(Value::as_str).map(String::from);
                }
            }
            save_issues(root, &issues)?;
        }
        "cancel_issue" => {
            let id = req_u32(&action, "issueId")?;
            let mut issues = load_issues(root)?;
            let issue = find_issue(&issues, id)?;
            if issue.status == "closed" {
                bail!("已关闭 issue 不能取消");
            }
            warnings = cleanup_branches(root, &issue)?;
            for i in &mut issues {
                if i.id == id {
                    i.status = "cancelled".into();
                }
            }
            save_issues(root, &issues)?;
        }
        other => bail!("未知动作类型：{other}"),
    }
    if ty == "merge_pr" || ty == "merge_stack" {
        let pr = load_pr(root, &req_str(&action, "prId")?)?;
        warnings.extend(sync_issue(root, pr.issue_id)?);
    }
    if let Err(error) = review_layout::apply(root, &review_layouts, &merged_prs) {
        warnings.push(format!("PR 已合并，画布布局保存失败：{error}"));
    }
    if ty == "merge_final" {
        for issue in load_issues(root)? {
            if issue.status != "closed" && issue.status != "cancelled" {
                warnings.extend(sync_issue(root, issue.id)?);
            }
        }
    }
    let mut st = build_state(root)?;
    st.warnings = warnings;
    Ok(st)
}

fn act_create_issue(root: &Path, action: &Value) -> Result<()> {
    let needs = canvas::parse_needs(action)?;
    let title = req_str(action, "title")?;
    if title.trim().is_empty() {
        bail!("issue 标题不能为空");
    }
    let base = main_branch(root)
        .ok_or_else(|| anyhow::anyhow!("仓库还没有任何提交，无法创建 feat 分支"))?;
    let base_sha = branch_head(root, &base)
        .ok_or_else(|| anyhow::anyhow!("仓库还没有任何提交，无法创建 feat 分支"))?;
    let mut issues = load_issues(root)?;
    let id = issues.iter().map(|i| i.id).max().unwrap_or(0) + 1;
    let slug = opt_str(action, "slug");
    let branch = format!(
        "feat/{id}-{}",
        slugify(if slug.is_empty() { &title } else { &slug })
    );
    if branch_exists(root, &branch) {
        bail!("分支已存在：{branch}");
    }
    // 只建分支引用，不切换用户当前分支
    git(root, &["branch", &branch, &base_sha])?;
    issues.push(Issue {
        needs,
        id,
        title,
        body: opt_str(action, "body"),
        status: "open".into(),
        branch,
        base,
        created: now(),
        final_summary: String::new(),
        final_summary_agent: None,
        fork_commit: base_sha.clone(),
        accepted_commit: None,
        needs_sync: false,
        sync_conflict: false,
        needs_tutorial: true,
        merged_sha: None,
        feat_head: None,
    });
    save_issues(root, &issues)
}

fn validate_step(s: &UatStep) -> Result<()> {
    if s.do_text.trim().is_empty() || s.expect.trim().is_empty() {
        bail!("教程每步必须填写 do（操作）和 expect（应看到）");
    }
    if s.source != "ai" && s.source != "user" {
        bail!("步骤来源只能是 ai/user");
    }
    Ok(())
}
fn inherit_step_agent(steps: &mut [UatStep], action: &Value) {
    for step in steps {
        if step.source != "user" && step.agent.is_none() {
            step.agent = action.get("agent").and_then(Value::as_str).map(String::from);
        }
        if step.source == "user" { step.agent = None; }
    }
}

fn parse_tutorial(value: &Value) -> Result<Vec<UatStep>> {
    let steps: Vec<UatStep> = serde_json::from_value(value.clone()).context("教程步骤格式不对")?;
    if steps.is_empty() {
        bail!("教程至少需要 1 条验收步骤");
    }
    if steps.len() > MAX_TUTORIAL_STEPS {
        bail!(
            "UAT 教程最多 {MAX_TUTORIAL_STEPS} 条（推荐 2–4 条行为清单），当前 {} 条，请精简后再保存",
            steps.len()
        );
    }
    for step in &steps {
        validate_step(step)?;
    }
    Ok(steps)
}

fn save_tutorial(root: &Path, issue_id: u32, mut steps: Vec<UatStep>) -> Result<()> {
    let mut users: Vec<UatStep> = read_json(&vibec_dir(root).join("uat/user-steps.json"))?;
    for s in &mut steps {
        if s.source == "user"
            && !users
                .iter()
                .any(|x| x.do_text == s.do_text && x.expect == s.expect && x.fail == s.fail)
        {
            users.push(s.clone());
        }
    }
    write_json(&vibec_dir(root).join("uat/user-steps.json"), &users)?;
    let mut data = load_uat(root, issue_id)?;
    data.tutorial = steps;
    save_uat(root, issue_id, &data)?;
    Ok(())
}

fn act_submit_pr(root: &Path, action: &Value) -> Result<Vec<String>> {
    let issue_id = req_u32(action, "issueId")?;
    let issue = find_issue(&load_issues(root)?, issue_id)?;
    if issue.status == "closed" || issue.status == "cancelled" {
        bail!("issue 已结束");
    }
    let branch = req_str(action, "branch")?;
    if !branch.starts_with(&format!("pr/{issue_id}-")) {
        bail!("PR 分支必须命名为 pr/{issue_id}-<短述>");
    }
    git(root, &["check-ref-format", "--branch", &branch])?;
    let head = branch_head(root, &branch).context("PR 分支不存在")?;
    let title = req_str(action, "title")?;
    if title.trim().is_empty() {
        bail!("PR 标题不能为空");
    }
    let sections: PrSections =
        serde_json::from_value(action.get("sections").cloned().context("缺少 sections")?)?;
    for value in [
        &sections.what,
        &sections.why,
        &sections.principle,
        &sections.impact,
        &sections.verify,
    ] {
        if value.trim().is_empty() {
            bail!("PR 必须填写完整五段说明");
        }
    }
    let mut tutorial = action.get("tutorial").map(parse_tutorial).transpose()?;
    if let Some(steps) = &mut tutorial { inherit_step_agent(steps, action); }
    let summary = action
        .get("summary")
        .map(|v| {
            v.as_str()
                .map(String::from)
                .context("summary 应为 Markdown 字符串")
        })
        .transpose()?;
    let (uat_impact, uat_note) = if let Some(uat) = action.get("uat") {
        let impact = req_str(uat, "impact")?;
        if impact != "none" && impact != "updated" {
            bail!("uat.impact 应为 none 或 updated");
        }
        let note = req_str(uat, "note")?;
        if note.trim().is_empty() {
            bail!("uat.note 不能为空");
        }
        // 允许先通过 uat tutorial 单独更新教程，再登记 PR。
        if impact == "updated"
            && tutorial.is_none()
            && load_uat(root, issue_id)?.tutorial.is_empty()
        {
            bail!("uat 为 updated 时，请同时提供 tutorial 或先设置教程");
        }
        (Some(impact), Some(note))
    } else {
        (None, None)
    };
    let prs = load_prs(root)?;
    let previous = prs.iter().find(|p| p.branch == branch);
    if previous.is_some_and(|p| p.status == "merged") {
        bail!("已合并 PR 不能重新登记，请新建分支");
    }
    let stack_on = action
        .get("stackOn")
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| previous.and_then(|p| p.stack_on.clone()));
    let base = if let Some(id) = &stack_on {
        let parent = load_pr(root, id)?;
        if parent.issue_id != issue_id || parent.branch == branch {
            bail!("叠栈必须属于同一 issue 且不能依赖自身");
        }
        let mut next = parent.stack_on.clone();
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = next {
            if !seen.insert(id.clone()) {
                bail!("依赖成环");
            }
            let p = load_pr(root, &id)?;
            if p.branch == branch {
                bail!("依赖成环");
            }
            next = p.stack_on;
        }
        parent.branch
    } else {
        issue.branch.clone()
    };
    let base_head = branch_head(root, &base).context("base 分支不存在")?;
    let base_commit =
        git_s(root, &["merge-base", &base_head, &head]).context("PR 与 base 没有共同历史")?;
    let fork = issue.fork_commit.clone();
    if git(root, &["merge-base", "--is-ancestor", &fork, &head]).is_err() {
        bail!("PR 不包含功能分支历史");
    }
    if base_commit == head {
        bail!("PR 没有可登记的新提交");
    }
    let mut comments = previous.map(|p| p.comments.clone()).unwrap_or_default();
    if let Some(replies) = action.get("replies") {
        for reply in replies.as_array().context("replies 应为数组")? {
            let id = req_str(reply, "commentId")?;
            let text = req_str(reply, "text")?;
            if text.trim().is_empty() {
                bail!("评论回应不能为空");
            }
            let c = comments
                .iter_mut()
                .find(|c| c.id == id)
                .context("找不到被回应评论")?;
            c.replies.push(CommentReply { text, at: now(), agent: reply.get("agent").or_else(|| action.get("agent")).and_then(Value::as_str).map(String::from) });
            c.resolved = true;
        }
    }
    if comments.iter().any(|c| !c.resolved) {
        bail!("请先逐条回应未处理评论，并在 replies 中提交");
    }
    let id = previous.map(|p| p.id.clone()).unwrap_or_else(|| {
        format!(
            "{}-{}",
            issue_id,
            prs.iter().filter(|p| p.issue_id == issue_id).count() + 1
        )
    });
    let (check_findings, check_details) = compute_checks(root, &head);
    let pr = SmallPr {
        agent: action.get("agent").and_then(Value::as_str).map(String::from).or_else(|| previous.and_then(|p| p.agent.clone())),
        fulfills: serde_json::from_value(action.get("fulfills").cloned().unwrap_or_else(|| serde_json::json!([])))?,
        reconcile: None,
        id,
        issue_id,
        branch: branch.clone(),
        title,
        sections,
        status: "open".into(),
        stack_on,
        created: previous.map(|p| p.created).unwrap_or_else(now),
        merged_sha: None,
        comments,
        diff: compute_diff(root, &base_commit, &head),
        check_findings,
        check_details,
        head,
        base_commit,
        blocked: false,
        uat_impact,
        uat_note,
        touched_functions: vec![],
    };
    if let Some(steps) = tutorial {
        save_tutorial(root, issue_id, steps)?;
    }
    if let Some(summary) = summary {
        let mut issues = load_issues(root)?;
        for issue in &mut issues {
            if issue.id == issue_id {
                issue.final_summary = summary.clone();
                issue.final_summary_agent = action.get("agent").and_then(Value::as_str).map(String::from);
            }
        }
        save_issues(root, &issues)?;
    }
    save_pr(root, &pr)?;
    let count = prs
        .iter()
        .filter(|p| p.issue_id == issue_id && p.status != "merged" && p.branch != branch)
        .count()
        + 1;
    Ok(if count > 3 {
        vec![format!(
            "issue #{issue_id} 已有 {count} 个待审 PR，一轮最多交 3 个，请排队"
        )]
    } else {
        vec![]
    })
}
fn act_merge_stack(root: &Path, action: &Value) -> Result<Vec<String>> {
    let id = req_str(action, "prId")?;
    let expected = action
        .get("expectedHeads")
        .context("需要整摞的 expectedHeads")?;
    let mut chain = vec![];
    let mut next = Some(id);
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = next {
        if !seen.insert(id.clone()) {
            bail!("PR 依赖成环");
        }
        let p = load_pr(root, &id)?;
        next = p.stack_on.clone();
        if p.status != "merged" {
            chain.push(id);
        }
    }
    for id in chain.iter().rev() {
        let p = load_pr(root, id)?;
        if expected.get(id).and_then(Value::as_str) != Some(&p.head) {
            bail!("整摞 PR {id} 版本已变，请刷新重新审阅");
        }
        if p.status != "open" {
            bail!("PR {id} 尚未待审");
        }
        if branch_head(root, &p.branch).as_deref() != Some(&p.head) {
            bail!("PR {id} 分支已变更，请重新登记");
        }
    }
    for id in chain.iter().rev() {
        act_merge_pr(
            root,
            &serde_json::json!({"prId":id,"expectedHead":expected[id]}),
        )?;
    }
    chain.reverse();
    Ok(chain)
}

fn act_merge_pr(root: &Path, action: &Value) -> Result<()> {
    let pr_id = req_str(action, "prId")?;
    let mut pr = load_pr(root, &pr_id)?;
    if req_str(action, "expectedHead")? != pr.head {
        bail!("PR 登记版本已改变，请刷新并重新审阅");
    }
    if pr.status != "open" {
        bail!("PR 必须处于待审状态才能合并");
    }
    if pr.comments.iter().any(|c| !c.resolved) {
        bail!("存在未处理评论");
    }
    if branch_head(root, &pr.branch).as_deref() != Some(&pr.head) {
        bail!("PR 分支提交已变化，请重新登记后审阅");
    }
    // 叠栈：被依赖的 PR 没合之前，上层不许先合（否则上层会悬空）
    if let Some(parent) = &pr.stack_on {
        let parent_pr = load_pr(root, parent)?;
        if parent_pr.status != "merged" {
            bail!("先合并它依赖的 PR：{parent}");
        }
    }
    let issues = load_issues(root)?;
    let issue = find_issue(&issues, pr.issue_id)?;
    if issue.status == "closed" || issue.status == "cancelled" {
        bail!("issue 已结束");
    }
    let target = branch_head(root, &issue.branch).context("feat 分支不存在")?;
    if git(
        root,
        &["merge-base", "--is-ancestor", &pr.base_commit, &target],
    )
    .is_err()
    {
        bail!("PR 的历史 base 已被改写，请 rebase 后重新登记");
    }
    let head = merge_branch(
        root,
        &issue.branch,
        &target,
        &pr.head,
        &format!("合并小 PR {}：{}", pr.id, pr.title),
    )?;
    pr.status = "merged".into();
    pr.merged_sha = Some(head);
    save_pr(root, &pr)
}

fn act_submit_uat(root: &Path, action: &Value) -> Result<()> {
    let issue_id = req_u32(action, "issueId")?;
    let issues = load_issues(root)?;
    let issue = find_issue(&issues, issue_id)?;
    let verdict = req_str(action, "verdict")?;
    if verdict != "pass" && verdict != "fail" {
        bail!("UAT 结论只能是 pass 或 fail");
    }
    let feat_head = branch_head(root, &issue.branch)
        .ok_or_else(|| anyhow::anyhow!("feat 分支不存在：{}", issue.branch))?;
    if issue.status == "closed" || issue.status == "cancelled" {
        bail!("issue 已结束");
    }
    let prs = load_prs(root)?;
    let mine: Vec<_> = prs.iter().filter(|p| p.issue_id == issue_id).collect();
    if mine.is_empty() || mine.iter().any(|p| p.status != "merged") {
        bail!("请先合并全部小 PR");
    }
    if git(
        root,
        &["merge-base", "--is-ancestor", &issue.base, &feat_head],
    )
    .is_err()
    {
        bail!("请先同步主干");
    }
    if req_str(action, "commit")? != feat_head {
        bail!("所测提交与当前 feat HEAD 不一致，请刷新后复测");
    }
    let steps: Vec<UatStepResult> =
        serde_json::from_value(action.get("steps").cloned().context("缺少验收步骤")?)?;
    let tutorial = load_uat(root, issue_id)?.tutorial;
    if req_str(action, "tutorialHash")? != tutorial_hash(&tutorial) {
        bail!("教程已改变，请按当前教程重新验收");
    }
    if tutorial.is_empty() || steps.len() != tutorial.len() || steps.iter().any(|s| s.ok.is_none())
    {
        bail!("请逐步填写完整 UAT 教程的结果");
    }
    if verdict == "pass" && steps.iter().any(|s| s.ok != Some(true)) {
        bail!("有失败步骤，不能提交 pass");
    }
    for step in &steps {
        for image in &step.images {
            if !image_path(root, issue_id, image)?.is_file() {
                bail!("图片不存在：{image}");
            }
        }
    }
    let mut data = load_uat(root, issue_id)?;
    data.report = Some(UatReport {
        commit: feat_head,
        verdict,
        submitted_at: now(),
        tutorial_hash: tutorial_hash(&data.tutorial),
        steps,
    });
    save_uat(root, issue_id, &data)
}

fn act_merge_final(root: &Path, action: &Value) -> Result<Vec<String>> {
    let issue_id = req_u32(action, "issueId")?;
    let mut issues = load_issues(root)?;
    let issue = find_issue(&issues, issue_id)?;
    if issue.status == "closed" || issue.status == "cancelled" {
        bail!("issue #{issue_id} 已经关闭");
    }
    let prs = load_prs(root)?;
    let mine: Vec<_> = prs.iter().filter(|p| p.issue_id == issue_id).collect();
    if mine.is_empty() || mine.iter().any(|p| p.status != "merged") {
        bail!("全部小 PR 合并后才能最终合并");
    }
    let target = branch_head(root, &issue.base).context("主干分支不存在")?;
    // 门票检查：UAT 报告必须存在、未失效（绑定当前 feat HEAD）、且结论是通过
    let data = load_uat(root, issue_id)?;
    let feat_head = branch_head(root, &issue.branch)
        .ok_or_else(|| anyhow::anyhow!("feat 分支不存在：{}", issue.branch))?;
    if git(root, &["merge-base", "--is-ancestor", &target, &feat_head]).is_err() {
        bail!("请先同步主干最新提交");
    }
    match &data.report {
        None => bail!("还没有提交 UAT 报告，不能合并最终 PR"),
        Some(r) if r.commit != feat_head => {
            bail!("UAT 报告已失效（feat 分支又有新提交），需要复测后重新提交报告")
        }
        Some(r) if r.tutorial_hash != tutorial_hash(&data.tutorial) => {
            bail!("教程已改变，需要按新教程复测")
        }
        Some(r) if r.verdict != "pass" => bail!("UAT 结论是不过，不能合并最终 PR"),
        _ => {}
    }
    let merged_sha = merge_branch(
        root,
        &issue.base,
        &target,
        &feat_head,
        &format!("合并 issue #{}：{}", issue.id, issue.title),
    )?;
    for i in &mut issues {
        if i.id == issue_id {
            i.status = "closed".into();
            i.merged_sha = Some(merged_sha.clone());
            i.accepted_commit = Some(feat_head.clone());
        }
    }
    save_issues(root, &issues)?;
    let mut archived = issue;
    archived.accepted_commit = Some(feat_head);
    cleanup_branches(root, &archived)
}

// 界面与 CLI 共用纯函数模板。
pub fn build_prompt(
    root: &Path,
    issues: Vec<u32>,
    comments: Vec<String>,
    extra: String,
) -> Result<String> {
    // 提示词指向的 SKILL.md 必须真实存在：工程可能是先打开、后初始化 git 的（当时写在 .vibec/）
    crate::store::ensure_skill(root)?;
    Ok(render_prompt(
        &state(root)?,
        &issues,
        &comments,
        &extra,
        &crate::dunce(root.canonicalize()?).display().to_string(),
        &data_dir(root)?.display().to_string(),
    ))
}
pub fn render_prompt(
    st: &FlowState,
    issues: &[u32],
    comments: &[String],
    extra: &str,
    project_root: &str,
    storage_dir: &str,
) -> String {
    let skill_path = Path::new(storage_dir).join("SKILL.md");
    let mut out = format!(
        "请先阅读工作规则 `{}`，再根据以下 issue、评论和 UAT 证据完成本轮协作，提交可供用户审阅的小 PR。\n\n## 固定规矩\n1. 先逐条回应评论，再做新需求。一个 PR 只装一个意图；每个 issue 一轮最多 3 个待审 PR。\n2. 真分支与独立 worktree：`git worktree add <工程目录>/../<工程名>-wt/<分支名> -b pr/<issue>-<短述> feat/<issue>-<短述>`，叠栈基于被依赖 PR 分支。正常修改、编译、测试、git commit。\n3. 用 `vibec -C \"{project_root}\" pr submit --issue <id> --branch <pr分支> --title <标题> --file desc.json` 登记。五段 sections{{what,why,principle,impact,verify}}：改什么、真实取舍、原理锚定代码行并给数值例子、线程/中断/共享数据影响、自动证据与手动验证方法。\n4. 打回后在同一分支继续提交并重新 submit，用 replies:[{{commentId,text}}] 逐条回应未处理评论。\n5. AI 不得执行合并、打回、UAT 提交、最终合并；这些由用户操作。不得直接改 main/master。\n6. issue 第一轮就写 UAT 教程草稿和 Markdown 功能汇总草稿；之后每交一个小 PR 都判断教程是否需要调整，在 desc.json 声明 uat:{{impact: none 或 updated, note: 一句话说明}}。推荐同一 desc.json 携带 tutorial:[{{do,expect,fail?,source?}}] 与 summary 字符串一并保存；impact=updated 时必须同步更新教程（也可先用 uat tutorial <issueId> --file steps.json）。系统会在合并后自动尝试同步主干；遇到冲突或 worktree 占用则在 feat 上处理并编译。needs_tutorial 为 true 时补写教程。UAT 教程写成 2–4 条轻量行为清单（上限 6 条，超出将报错要求精简），每条必填 do/expect（fail 可选，一般留空），用一句「操作 → 应看到」只写用户可直接观察的现象（上板现象、串口输出、界面表现），禁止让用户核对 git 历史、提交号、代码行号或源码内容。示例：{{\"do\":\"串口发送 T?\",\"expect\":\"回复 temp=xx.x,alarm=0/1\"}}。可参考 PR verify 与用户积累步骤。\n7. 表达格式：PR 五段说明（sections 的 what/why/principle/impact/verify）、功能汇总、评论回复、UAT 条目均使用 Markdown（标题、列表、表格、`行内代码`、代码块均可，可少量 HTML），段落要分行分点，不要写成一整段。\n8. 所有 vibec 命令带 `-C \"{project_root}\"`。完成后汇报 PR、issue、评论回应和剩余工作。\n\n## 本轮 issue\n",
        skill_path.display()
    );
    out.push_str("所有 AI 提交必须填写 agent 为 harness 自己的小写短名：claude-code、codex、gemini-cli、opencode、cline、openclaw、qwen-code、cursor、antigravity（未知短名原样保留）。desc.json 顶层 agent 覆盖 PR、教程和汇总；replies 与 tutorial 条目可分别填写 agent。单独写教程与汇总也填写 agent；annotate 顶层或每个 functions 条目填写 agent。不要冒用其他代理。\n");
    for i in st.issues.iter().filter(|i| issues.contains(&i.id)) {
        if !i.needs.is_empty() {
            out.push_str(&canvas::free_cards_prompt(&i.needs));
            out.push_str("\n### 本 issue 的需求清单（来自用户画布）\n");
            for n in &i.needs { out.push_str(&format!("- [{}] {}（函数 {}；步骤 {}；原文 {:?} → 新文 {:?}）\n", n.id, n.text, n.fn_id.as_deref().unwrap_or("新建"), n.step_key.as_deref().unwrap_or("无"), n.before, n.after)); }
            out.push_str("在 pr submit 的 desc.json 中声明 fulfills: [\"needId\", ...]，只列本 PR 已实现的需求 ID；vibec 将核实函数 diff。\n");
        }
        out.push_str(&format!(
            "- issue #{}：{}\n  feat：{}；base：{}\n  {}\n",
            i.id, i.title, i.branch, i.base, i.body
        ));
        if i.needs_tutorial {
            out.push_str(
                "  缺少 UAT 教程，请补写并保存 2–4 条「操作 → 应看到」及 Markdown 功能汇总。\n",
            );
        }
        if i.needs_sync || i.sync_conflict {
            out.push_str(&format!(
                "  先同步 {} 最新提交进 {}，解冲突并编译。\n",
                i.base, i.branch
            ));
        }
        if let Some(u) = st.uats.iter().find(|u| u.issue_id == i.id) {
            if let Some(r) = u.report.as_ref().filter(|r| r.verdict == "fail") {
                out.push_str(&format!("### UAT 不过（所测提交 {}）\n", r.commit));
                for (n, s) in r.steps.iter().enumerate() {
                    out.push_str(&format!("第 {} 步：ok={:?}，{}\n", n + 1, s.ok, s.note));
                    for image in &s.images {
                        out.push_str(&format!(
                            "图片绝对路径：{}\n",
                            Path::new(storage_dir)
                                .join("uat")
                                .join(i.id.to_string())
                                .join(image)
                                .display()
                        ));
                    }
                }
            }
        }
    }
    out.push_str("\n## 先回应的未处理评论\n");
    for p in st.prs.iter().filter(|p| comments.contains(&p.id)) {
        out.push_str(&format!("### PR {}：{}（{}）\n", p.id, p.title, p.branch));
        for c in p.comments.iter().filter(|c| !c.resolved) {
            out.push_str(&format!(
                "- commentId={} {}:{} {}：{}\n",
                c.id,
                c.file.as_deref().unwrap_or("整体"),
                c.line.unwrap_or(0),
                c.fn_name.as_deref().unwrap_or(""),
                c.text
            ));
        }
    }
    if !st.user_steps.is_empty() {
        out.push_str("\n## 用户积累的验收步骤（写教程时参考）\n");
    }
    for s in &st.user_steps {
        if s.fail.trim().is_empty() {
            out.push_str(&format!("- 操作：{} → 应看到：{}\n", s.do_text, s.expect));
        } else {
            out.push_str(&format!(
                "- 操作：{} → 应看到：{}（算失败：{}）\n",
                s.do_text, s.expect, s.fail
            ));
        }
    }
    if !extra.trim().is_empty() {
        out.push_str(&format!("\n## 附加要求\n{}\n", extra.trim()));
    }
    out
}

/// 改动函数包含完整新旧函数源码和行范围，使用登记快照而非可变分支。
pub fn pr_changes(root: &Path, id: &str) -> Result<crate::git::Changes> {
    let _lock = StoreLock::acquire(root)?;
    let pr = load_pr(root, id)?;
    crate::git::changes(
        root,
        &crate::store::load_config(root)?,
        &format!("range:{}...{}", pr.base_commit, pr.head),
    )
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrFile {
    pub file: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub base_commit: String,
    pub head: String,
}
pub fn pr_file(root: &Path, id: &str, rel: &str) -> Result<PrFile> {
    validate_rel_path(rel)?;
    let _lock = StoreLock::acquire(root)?;
    let pr = load_pr(root, id)?;
    let prefix = git_s(root, &["rev-parse", "--show-prefix"])?;
    let show = |sha: &str| {
        git(root, &["show", &format!("{sha}:{prefix}{rel}")])
            .ok()
            .map(|b| crate::text::decode(&b).0)
    };
    Ok(PrFile {
        file: rel.into(),
        old: show(&pr.base_commit),
        new: show(&pr.head),
        base_commit: pr.base_commit,
        head: pr.head,
    })
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    #[test]
    fn merge_uses_approved_source_and_rejects_moved_target() {
        let root = std::env::temp_dir().join(format!("vibec-merge-snapshot-{}", unique()));
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-b", "main"]).unwrap();
        git(&root, &["config", "user.name", "测试"]).unwrap();
        git(&root, &["config", "user.email", "test@example.com"]).unwrap();
        std::fs::write(root.join("a.txt"), "初始").unwrap();
        git(&root, &["add", "."]).unwrap();
        git(&root, &["commit", "-m", "初始"]).unwrap();
        let base = git_s(&root, &["rev-parse", "HEAD"]).unwrap();
        let tree = git_s(&root, &["rev-parse", "HEAD^{tree}"]).unwrap();
        let approved = git_s(&root, &["commit-tree", &tree, "-p", &base, "-m", "已审阅"]).unwrap();
        let unreviewed = git_s(
            &root,
            &[
                "commit-tree",
                &tree,
                "-p",
                &approved,
                "-m",
                "审阅之后的新提交",
            ],
        )
        .unwrap();
        git(&root, &["branch", "feat/test", &base]).unwrap();
        git(&root, &["branch", "pr/test", &unreviewed]).unwrap();
        let merged = merge_branch(&root, "feat/test", &base, &approved, "合并已审阅快照").unwrap();
        assert_eq!(
            git_s(&root, &["rev-parse", &format!("{merged}^2")]).unwrap(),
            approved
        );
        assert!(
            git(
                &root,
                &["merge-base", "--is-ancestor", &unreviewed, &merged]
            )
            .is_err()
        );
        assert!(merge_branch(&root, "feat/test", &base, &unreviewed, "拒绝旧目标").is_err());
        assert_eq!(branch_head(&root, "feat/test").unwrap(), merged);
        assert!(git_s(&root, &["log", "-1", "--format=%B", &merged]).unwrap().contains("Vibec-Actor: vibec"));
        assert_eq!(crate::git::info(&root, Some("feat/test"), None).commits[0].actor, "vibec");
        std::fs::remove_dir_all(root).unwrap();
    }
}

fn issues_reconcile(root: &Path, pr: &SmallPr, issues: &[Issue]) -> Result<Option<Reconcile>> { canvas::cached_reconcile(root, pr, issues) }
