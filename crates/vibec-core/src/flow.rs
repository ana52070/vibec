//! V2 协作 loop 的状态管理：issue / 小 PR / UAT 全部落在工程的 `.vibec/` 目录里，
//! 代码部分只靠 git 分支承载（feat/<issue>-…、pr/<issue>-…），diff 随时从 git 算。
//!
//! 硬规矩：任何操作都不许动用户的工作区和当前 HEAD。
//! - 建小 PR 的提交走 plumbing（临时 GIT_INDEX_FILE + hash-object + commit-tree）；
//! - 合并走临时 worktree（detached 在目标分支上合并，再 update-ref 推回目标分支），
//! 目标分支正被主工作区检出时才在本工作区合并，且要求工作区干净。

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
fn git_env(root: &Path, args: &[&str], envs: &[(&str, &Path)]) -> Result<Vec<u8>> {
    let mut c = git_command(root, args);
    for (k, v) in envs {
        c.env(k, v);
    }
    let out = c.output()?;
    if !out.status.success() {
        bail!(
            "git {}：{}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

/// 仓库没配 user.name/user.email 时，给 vibec 自己的提交兜底身份（不改用户配置）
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
    current_branch(root)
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
    pub line: Option<u32>,
    pub text: String,
    pub at: i64,
    pub resolved: bool,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UatStep {
    #[serde(rename = "do")]
    pub do_text: String,
    #[serde(default)]
    pub expect: String,
    #[serde(default)]
    pub fail: String,
    /// ai | user
    #[serde(default = "ai_source")]
    pub source: String,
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
    ///.vibec/uat/<issueId>/ 下的图片文件名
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
    pub steps: Vec<UatStepResult>,
}

///.vibec/uat/<issueId>.json 的落盘结构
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
    pub issue_id: u32,
    pub tutorial: Vec<UatStep>,
    pub report: Option<UatReport>,
    pub valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphCommit {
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
    pub is_repo: bool,
    pub current_branch: Option<String>,
    pub main_head: Option<String>,
    pub issues: Vec<Issue>,
    pub prs: Vec<SmallPr>,
    /// 契约外附加字段：每个 issue 的 UAT 教程/报告/有效性，前端 UAT 区要用
    #[serde(default)]
    pub uats: Vec<UatEntry>,
    pub graph: GraphData,
}

// ----------.vibec/ 落盘 ----------

fn vibec_dir(root: &Path) -> PathBuf {
    crate::store::dir(root)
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
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let s = serde_json::to_string_pretty(v)?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, s + "\n")?;
    std::fs::rename(&tmp, p)?;
    Ok(())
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
    vibec_dir(root)
        .join("reviews")
        .join(format!("{pr_id}.json"))
}

fn load_pr(root: &Path, pr_id: &str) -> Result<SmallPr> {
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
    let dir = vibec_dir(root).join("reviews");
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
    files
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

/// 把 source 分支以 --no-ff 合进 target 分支，返回 target 的新 HEAD。
/// 全程不碰用户工作区：目标分支正被主工作区检出时除外（要求工作区干净，直接在本工作区合）。
fn merge_branch(root: &Path, target: &str, source: &str, message: &str) -> Result<String> {
    let target_sha =
        branch_head(root, target).ok_or_else(|| anyhow::anyhow!("分支不存在：{target}"))?;
    let source_sha =
        branch_head(root, source).ok_or_else(|| anyhow::anyhow!("分支不存在：{source}"))?;
    // source 已经全在 target 里了，无事可做
    if git(
        root,
        &["merge-base", "--is-ancestor", &source_sha, &target_sha],
    )
    .is_ok()
    {
        return Ok(target_sha);
    }
    let ident = ident_env(root);
    let run_merge = |cwd: &Path| -> Result<()> {
        let mut c = git_command(cwd, &["merge", "--no-ff", "-m", message, &source_sha]);
        for (k, v) in &ident {
            c.env(k, v);
        }
        let out = c.output()?;
        if !out.status.success() {
            let detail = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let _ = git_command(cwd, &["merge", "--abort"]).output();
            bail!(
                "合并 {source} → {target} 失败（可能有冲突），已中止合并：{}",
                detail.trim()
            );
        }
        Ok(())
    };
    if current_branch(root).as_deref() == Some(target) {
        // 目标分支就在用户眼前：工作区有未提交改动时绝不能动
        let dirty =
            git_s(root, &["status", "--porcelain", "--untracked-files=no"]).unwrap_or_default();
        if !dirty.is_empty() {
            bail!(
                "工作区有未提交的改动，无法合并到当前分支 {target}，请先提交改动或切换到其他分支"
            );
        }
        run_merge(root)?;
        return branch_head(root, target)
            .ok_or_else(|| anyhow::anyhow!("合并后找不到分支：{target}"));
    }
    let wt = std::env::temp_dir().join(format!("vibec-flow-wt-{}", unique()));
    let wt_str = wt.to_string_lossy().to_string();
    git(root, &["worktree", "add", "--detach", &wt_str, &target_sha])
        .map_err(|e| anyhow::anyhow!("创建临时 worktree 失败：{e}"))?;
    let result = (|| -> Result<String> {
        run_merge(&wt)?;
        git_s(&wt, &["rev-parse", "HEAD"])
    })();
    remove_worktree(root, &wt);
    let new_sha = result?;
    // 把目标分支推到合并提交（带旧值校验，防止期间被人动过）
    git(
        root,
        &[
            "update-ref",
            &format!("refs/heads/{target}"),
            &new_sha,
            &target_sha,
        ],
    )
    .map_err(|e| {
        anyhow::anyhow!("合并已完成但更新分支 {target} 失败（分支可能正被其他 worktree 检出）：{e}")
    })?;
    Ok(new_sha)
}

/// 在新分支的临时 worktree 上跑一遍确定性检查，数问题个数；任何一步失败都返回 None（尽力而为）
fn compute_check_findings(root: &Path, branch: &str) -> Option<i64> {
    let wt = std::env::temp_dir().join(format!("vibec-flow-check-{}", unique()));
    let wt_str = wt.to_string_lossy().to_string();
    if git(root, &["worktree", "add", &wt_str, branch]).is_err() {
        return None;
    }
    let n = crate::Project::open(&wt)
        .map(|p| p.check().len() as i64)
        .ok();
    remove_worktree(root, &wt);
    n
}

// ---------- state 构建 ----------

fn build_graph(root: &Path, prs: &[SmallPr]) -> GraphData {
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
    let raw = git_s(
        root,
        &[
            "log",
            "--all",
            "--topo-order",
            "--format=%H%x1f%h%x1f%s%x1f%P%x1f%ct",
            "-n",
            "300",
        ],
    )
    .unwrap_or_default();
    let commits = raw
        .lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split('\x1f').collect();
            (p.len() == 5).then(|| GraphCommit {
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
            is_repo: false,
            current_branch: None,
            main_head: None,
            issues: vec![],
            prs: vec![],
            uats: vec![],
            graph: GraphData::default(),
        });
    }
    let issues = load_issues(root)?;
    let mut prs = load_prs(root)?;
    // PR 的 diff 按当前分支现算（栈基分支前进了也能跟上）
    let pr_branch_by_id: HashMap<String, String> = prs
        .iter()
        .map(|p| (p.id.clone(), p.branch.clone()))
        .collect();
    let issue_branch_by_id: HashMap<u32, String> =
        issues.iter().map(|i| (i.id, i.branch.clone())).collect();
    for pr in &mut prs {
        // 已合并的 PR 保留创建时落盘的 diff：那正是当时被审的那份对照；
        // 合并后再用三点 diff 现算，merge-base 已前进到 PR 顶端，只会算出空 diff。
        if pr.status == "merged" && !pr.diff.is_empty() {
            continue;
        }
        let base_branch = match &pr.stack_on {
            Some(parent) => pr_branch_by_id.get(parent).cloned(),
            None => issue_branch_by_id.get(&pr.issue_id).cloned(),
        };
        if let Some(base) = base_branch {
            if branch_exists(root, &base) && branch_exists(root, &pr.branch) {
                let now = compute_diff(root, &base, &pr.branch);
                if !now.is_empty() || pr.status != "merged" {
                    pr.diff = now;
                }
            }
        }
    }
    let mut out_issues = vec![];
    let mut uats = vec![];
    for mut issue in issues {
        issue.feat_head = branch_head(root, &issue.branch);
        // 状态推导：存储的 closed/cancelled 是终局，其余按 PR/分支实况推
        if issue.status != "closed" && issue.status != "cancelled" {
            let mine: Vec<&SmallPr> = prs.iter().filter(|p| p.issue_id == issue.id).collect();
            issue.status = if !mine.is_empty() && mine.iter().all(|p| p.status == "merged") {
                "awaiting_uat".into()
            } else if !mine.is_empty() || issue.feat_head.is_some() {
                "in_progress".into()
            } else {
                "open".into()
            };
        }
        if uat_path(root, issue.id).exists() {
            let data = load_uat(root, issue.id)?;
            let valid = match (&data.report, &issue.feat_head) {
                (Some(r), Some(head)) => r.commit == *head,
                _ => false,
            };
            uats.push(UatEntry {
                issue_id: issue.id,
                tutorial: data.tutorial,
                report: data.report,
                valid,
            });
        }
        out_issues.push(issue);
    }
    let graph = build_graph(root, &prs);
    let main_head = main_branch(root).and_then(|b| branch_head(root, &b));
    Ok(FlowState {
        is_repo: true,
        current_branch: current_branch(root),
        main_head,
        issues: out_issues,
        prs,
        uats,
        graph,
    })
}

/// 读取当前 loop 状态（issue / 小 PR / UAT / Git 树）
pub fn state(root: &Path) -> Result<FlowState> {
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

// ---------- base64 解码（手写，避免为一张图片引新依赖） ----------

fn b64_decode(s: &str) -> Result<Vec<u8>> {
    let s = s
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(",").map(|(_, d)| d))
        .unwrap_or(s);
    let mut table = [255u8; 256];
    for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        .iter()
        .enumerate()
    {
        table[*c as usize] = i as u8;
    }
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut vals = [0u8; 4];
        let mut pad = 0;
        for (i, &b) in chunk.iter().enumerate() {
            if b == b'=' {
                pad += 1;
            } else if table[b as usize] != 255 {
                vals[i] = table[b as usize];
            } else {
                bail!("图片数据不是合法的 base64");
            }
        }
        let n = ((vals[0] as u32) << 18)
            | ((vals[1] as u32) << 12)
            | ((vals[2] as u32) << 6)
            | vals[3] as u32;
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

// ---------- 动作 ----------

/// 执行一个动作（JSON，字段 type），返回动作后的新状态
pub fn act(root: &Path, action: Value) -> Result<FlowState> {
    if !is_repo(root) {
        bail!("这个工程不是 git 仓库，无法使用 V2 协作 loop");
    }
    let ty = req_str(&action, "type")?;
    match ty.as_str() {
        "create_issue" => act_create_issue(root, &action)?,
        "create_pr" => act_create_pr(root, &action)?,
        "add_comment" => {
            let mut pr = load_pr(root, &req_str(&action, "prId")?)?;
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
        "merge_pr" => act_merge_pr(root, &action)?,
        "set_tutorial" => {
            let issue_id = req_u32(&action, "issueId")?;
            find_issue(&load_issues(root)?, issue_id)?;
            let mut steps: Vec<UatStep> =
                serde_json::from_value(action.get("steps").cloned().unwrap_or(Value::Null))
                    .context("教程步骤格式不对")?;
            for s in &mut steps {
                s.source = "ai".into();
            }
            let mut data = load_uat(root, issue_id)?;
            data.tutorial = steps;
            save_uat(root, issue_id, &data)?;
        }
        "add_tutorial_step" => {
            let issue_id = req_u32(&action, "issueId")?;
            find_issue(&load_issues(root)?, issue_id)?;
            let mut step: UatStep =
                serde_json::from_value(action.get("step").cloned().unwrap_or(Value::Null))
                    .context("教程步骤格式不对")?;
            step.source = "user".into();
            let mut data = load_uat(root, issue_id)?;
            data.tutorial.push(step);
            save_uat(root, issue_id, &data)?;
        }
        "submit_uat" => act_submit_uat(root, &action)?,
        "merge_final" => act_merge_final(root, &action)?,
        "sync_main" => {
            let issues = load_issues(root)?;
            let issue = find_issue(&issues, req_u32(&action, "issueId")?)?;
            merge_branch(
                root,
                &issue.branch,
                &issue.base,
                &format!("同步 {} 最新变化进 {}", issue.base, issue.branch),
            )?;
        }
        "set_final_summary" => {
            let id = req_u32(&action, "issueId")?;
            let summary = action
                .get("summary")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let mut issues = load_issues(root)?;
            for i in &mut issues {
                if i.id == id {
                    i.final_summary = summary.clone();
                }
            }
            save_issues(root, &issues)?;
        }
        "cancel_issue" => {
            let id = req_u32(&action, "issueId")?;
            let mut issues = load_issues(root)?;
            let issue = find_issue(&issues, id)?;
            if action
                .get("deleteBranch")
                .and_then(|x| x.as_bool())
                .unwrap_or(false)
                && branch_exists(root, &issue.branch)
            {
                if current_branch(root).as_deref() != Some(issue.branch.as_str()) {
                    git(root, &["branch", "-D", &issue.branch])
                        .map_err(|e| anyhow::anyhow!("删除分支 {} 失败：{e}", issue.branch))?;
                }
                // 正被检出的分支不删（删了会把用户脚下的分支抽掉），只取消 issue
            }
            for i in &mut issues {
                if i.id == id {
                    i.status = "cancelled".into();
                }
            }
            save_issues(root, &issues)?;
        }
        other => bail!("未知动作类型：{other}"),
    }
    build_state(root)
}

fn act_create_issue(root: &Path, action: &Value) -> Result<()> {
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
    let branch = format!("feat/{id}-{}", slugify(&title));
    if branch_exists(root, &branch) {
        bail!("分支已存在：{branch}");
    }
    // 只建分支引用，不切换用户当前分支
    git(root, &["branch", &branch, &base_sha])?;
    issues.push(Issue {
        id,
        title,
        body: opt_str(action, "body"),
        status: "open".into(),
        branch,
        base,
        created: now(),
        final_summary: String::new(),
        feat_head: None,
    });
    save_issues(root, &issues)
}

fn act_create_pr(root: &Path, action: &Value) -> Result<()> {
    let issue_id = req_u32(action, "issueId")?;
    let issues = load_issues(root)?;
    let issue = find_issue(&issues, issue_id)?;
    if issue.status == "closed" || issue.status == "cancelled" {
        bail!("issue #{issue_id} 已关闭，不能再交小 PR");
    }
    let existing = load_prs(root)?;
    // 小 PR 编号：issue 内按 a、b、c… 顺延
    let n = existing.iter().filter(|p| p.issue_id == issue_id).count();
    let letter = if n < 26 {
        ((b'a' + n as u8) as char).to_string()
    } else {
        format!("{}", n + 1)
    };
    let pr_id = format!("{issue_id}-{letter}");
    let slug_in = opt_str(action, "slug");
    let slug = if slug_in.is_empty() {
        letter.clone()
    } else {
        slugify(&slug_in)
    };
    let branch = format!("pr/{issue_id}-{slug}");
    if branch_exists(root, &branch) {
        bail!("分支已存在：{branch}");
    }
    // 基础分支：叠栈时是被依赖 PR 的分支，否则是 issue 的 feat 分支
    let stack_on = action
        .get("stackOn")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let base_branch = match &stack_on {
        Some(parent) => {
            let p = existing
                .iter()
                .find(|p| &p.id == parent)
                .ok_or_else(|| anyhow::anyhow!("找不到被依赖的小 PR：{parent}"))?;
            p.branch.clone()
        }
        None => issue.branch.clone(),
    };
    let base_sha = branch_head(root, &base_branch)
        .ok_or_else(|| anyhow::anyhow!("基础分支不存在：{base_branch}"))?;
    let files = action
        .get("files")
        .and_then(|x| x.as_array())
        .ok_or_else(|| anyhow::anyhow!("create_pr 缺少 files（文件全文列表）"))?;
    if files.is_empty() {
        bail!("小 PR 至少要包含一个文件");
    }
    let title = opt_str(action, "title");

    // 用 plumbing 造提交：临时索引读入基础分支 → 逐个写入文件全文 → write-tree → commit-tree。
    // 全程不碰用户的工作区、真实索引和当前 HEAD。
    let index = std::env::temp_dir().join(format!("vibec-flow-index-{}", unique()));
    let envs: &[(&str, &Path)] = &[("GIT_INDEX_FILE", &index)];
    let ident = ident_env(root);
    let commit_result = (|| -> Result<String> {
        git_env(root, &["read-tree", &base_sha], envs)?;
        for f in files {
            let path = req_str(f, "path")?;
            validate_rel_path(&path)?;
            let content = req_str(f, "content")?;
            let mut child = git_command(root, &["hash-object", "-w", "--stdin"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            child.stdin.take().unwrap().write_all(content.as_bytes())?;
            let out = child.wait_with_output()?;
            if !out.status.success() {
                bail!(
                    "写入文件 {path} 失败：{}",
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
            git_env(
                root,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("100644,{sha},{path}"),
                ],
                envs,
            )?;
        }
        let tree = String::from_utf8_lossy(&git_env(root, &["write-tree"], envs)?)
            .trim()
            .to_string();
        let msg = if title.is_empty() {
            format!("小 PR {pr_id}")
        } else {
            format!("{title}（小 PR {pr_id}）")
        };
        let mut c = git_command(root, &["commit-tree", &tree, "-p", &base_sha, "-m", &msg]);
        for (k, v) in &ident {
            c.env(k, v);
        }
        let out = c.output()?;
        if !out.status.success() {
            bail!(
                "创建小 PR 提交失败：{}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    })();
    let _ = std::fs::remove_file(&index);
    let commit = commit_result?;
    git(
        root,
        &["update-ref", &format!("refs/heads/{branch}"), &commit],
    )?;

    let sections: PrSections = action
        .get("sections")
        .map(|s| serde_json::from_value(s.clone()).unwrap_or_default())
        .unwrap_or_default();
    let check_findings = compute_check_findings(root, &branch);
    let pr = SmallPr {
        id: pr_id,
        issue_id,
        branch: branch.clone(),
        title,
        sections,
        status: "open".into(),
        stack_on,
        created: now(),
        merged_sha: None,
        comments: vec![],
        diff: compute_diff(root, &base_branch, &branch),
        check_findings,
    };
    save_pr(root, &pr)
}

fn act_merge_pr(root: &Path, action: &Value) -> Result<()> {
    let pr_id = req_str(action, "prId")?;
    let mut pr = load_pr(root, &pr_id)?;
    if pr.status == "merged" {
        bail!("小 PR {pr_id} 已经合并过了");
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
    let head = merge_branch(
        root,
        &issue.branch,
        &pr.branch,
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
    let img_dir = vibec_dir(root).join("uat").join(issue_id.to_string());
    let mut steps = vec![];
    for s in action
        .get("steps")
        .and_then(|x| x.as_array())
        .map(|v| v.as_slice())
        .unwrap_or(&[])
    {
        let mut images = vec![];
        for img in s
            .get("images")
            .and_then(|x| x.as_array())
            .map(|v| v.as_slice())
            .unwrap_or(&[])
        {
            let name = req_str(img, "name")?;
            // 只取文件名部分，防止写出 uat 目录外
            let safe = Path::new(&name)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|n| !n.is_empty() && n != "..")
                .ok_or_else(|| anyhow::anyhow!("图片文件名不合法：{name}"))?;
            let data = b64_decode(&req_str(img, "dataBase64")?)?;
            std::fs::create_dir_all(&img_dir)?;
            std::fs::write(img_dir.join(&safe), data)?;
            images.push(safe);
        }
        steps.push(UatStepResult {
            ok: s.get("ok").and_then(|x| x.as_bool()),
            note: opt_str(s, "note"),
            images,
        });
    }
    let mut data = load_uat(root, issue_id)?;
    data.report = Some(UatReport {
        commit: feat_head,
        verdict,
        submitted_at: now(),
        steps,
    });
    save_uat(root, issue_id, &data)
}

fn act_merge_final(root: &Path, action: &Value) -> Result<()> {
    let issue_id = req_u32(action, "issueId")?;
    let mut issues = load_issues(root)?;
    let issue = find_issue(&issues, issue_id)?;
    if issue.status == "closed" {
        bail!("issue #{issue_id} 已经关闭");
    }
    // 门票检查：UAT 报告必须存在、未失效（绑定当前 feat HEAD）、且结论是通过
    let data = load_uat(root, issue_id)?;
    let feat_head = branch_head(root, &issue.branch)
        .ok_or_else(|| anyhow::anyhow!("feat 分支不存在：{}", issue.branch))?;
    match &data.report {
        None => bail!("还没有提交 UAT 报告，不能合并最终 PR"),
        Some(r) if r.commit != feat_head => {
            bail!("UAT 报告已失效（feat 分支又有新提交），需要复测后重新提交报告")
        }
        Some(r) if r.verdict != "pass" => bail!("UAT 结论是不过，不能合并最终 PR"),
        _ => {}
    }
    merge_branch(
        root,
        &issue.base,
        &issue.branch,
        &format!("合并 issue #{}：{}", issue.id, issue.title),
    )?;
    for i in &mut issues {
        if i.id == issue_id {
            i.status = "closed".into();
        }
    }
    save_issues(root, &issues)
}

// ---------- 提示词生成 ----------

/// 拼一轮给 harness 的提示词：固定规矩段 + 勾选的 issue + 未处理评论 + UAT 不过报告 + 附加话
pub fn build_prompt(
    root: &Path,
    selected_issue_ids: Vec<u32>,
    include_comment_pr_ids: Vec<String>,
    extra: String,
) -> Result<String> {
    let st = build_state(root)?;
    let mut out = String::new();
    out.push_str("\n\n");
    out.push_str(
"## 固定规矩（每一轮都必须遵守）\n\
1. 只在每个 issue 对应的 feat 分支上干活，永远不要直接改 main，也不要自己把 feat 合进 main。\n\
2. 按小 PR 交活：一个小 PR 只装一个意图（一句话能说清、能单独合进 feat、合完能编译）。一轮最多交 3 个小 PR，超了就排队等下一轮。\n\
3. 交小 PR 用 vibec CLI（在工程根目录运行）：把动作 JSON 从 stdin 喂给 `vibec flow act --json`，type 为 create_pr，字段：issueId、slug（英文短述，如 a-hysteresis-value）、title、sections{what,why,principle,impact,verify}、files[{path,content}]（文件全文）。不要自己 git checkout / commit 到别的分支。\n\
4. 每个小 PR 的说明必须按五段写：①改了什么（一句话）②为什么这么改（真实取舍，不许写「根据需求修改」）③用到的原理（只讲本 PR 用到的那一点，必须锚在具体代码行上，并给一个带具体数值的例子）④影响哪儿（哪些任务/中断/共享变量/数据流受影响）⑤怎么验证的（能自动验的给结果：编译、vibec check、测试；不能自动验的说清手动看什么现象、量什么值）。\n\
5. 先回应下面带上的未处理评论，再做新 issue。评论锚在哪个函数/哪一行，就先看那里的代码；处理完在汇报里逐条说明怎么处理的。\n\
6. 某个 issue 的小 PR 全部合完后：先把 main 的最新变化同步进这条 feat 分支（可用 `vibec flow act --json` 的 sync_main 动作，或自己合并并解完冲突），确认能编译，再写 UAT 测试教程（用 set_tutorial 动作提交）：每步写清「做什么 / 应该看到什么 / 什么样算失败」，素材来自各小 PR 的第⑤段。\n\
7. 干完自报：交了哪几个小 PR、分别挂在哪个 issue 下、每条评论怎么处理的、有没有没做完的和卡住的地方。\n\n",
);
    if !selected_issue_ids.is_empty() {
        out.push_str("## 本轮要做的 issue\n");
        for id in &selected_issue_ids {
            match st.issues.iter().find(|i| &i.id == id) {
                Some(i) => {
                    out.push_str(&format!(
                        "- issue #{}：{}\n feat 分支：{}\n",
                        i.id, i.title, i.branch
                    ));
                    if !i.body.is_empty() {
                        out.push_str(&format!(" 说明：{}\n", i.body));
                    }
                }
                None => out.push_str(&format!(
                    "- issue #{id}：（在 vibec 里找不到这个 issue，请在汇报里指出）\n"
                )),
            }
        }
        out.push('\n');
    }
    if !include_comment_pr_ids.is_empty() {
        out.push_str("## 必须先回应的未处理评论\n");
        for pr_id in &include_comment_pr_ids {
            match st.prs.iter().find(|p| &p.id == pr_id) {
                Some(pr) => {
                    let unresolved: Vec<&Comment> =
                        pr.comments.iter().filter(|c| !c.resolved).collect();
                    out.push_str(&format!(
                        "### 小 PR {}（{}，分支 {}）\n",
                        pr.id, pr.title, pr.branch
                    ));
                    if unresolved.is_empty() {
                        out.push_str("（没有未处理评论）\n");
                    }
                    for c in unresolved {
                        let anchor = match (&c.fn_name, c.line) {
                            (Some(f), Some(l)) => format!("{f} 第 {l} 行"),
                            (Some(f), None) => f.clone(),
                            (None, Some(l)) => format!("第 {l} 行"),
                            (None, None) => "整体".to_string(),
                        };
                        out.push_str(&format!("- [{}] {}\n", anchor, c.text));
                    }
                }
                None => out.push_str(&format!(
                    "### 小 PR {pr_id}：（找不到这个 PR，请在汇报里指出）\n"
                )),
            }
        }
        out.push('\n');
    }
    // 选中 issue 里 UAT 不过的报告：带失败步骤和用户备注，让 AI 照着定位
    let failed: Vec<&UatEntry> = st
        .uats
        .iter()
        .filter(|u| selected_issue_ids.contains(&u.issue_id))
        .filter(|u| {
            u.report
                .as_ref()
                .map(|r| r.verdict == "fail")
                .unwrap_or(false)
        })
        .collect();
    if !failed.is_empty() {
        out.push_str("## UAT 没过的报告（照着失败步骤定位修复，修完交修复小 PR）\n");
        for u in failed {
            let r = u.report.as_ref().unwrap();
            out.push_str(&format!(
                "### issue #{} 的 UAT 报告（所测提交 {}）\n",
                u.issue_id, r.commit
            ));
            for (idx, s) in r.steps.iter().enumerate() {
                if s.ok == Some(true) && s.note.is_empty() {
                    continue;
                }
                let mark = match s.ok {
                    Some(true) => "对",
                    Some(false) => "不对",
                    None => "未勾",
                };
                out.push_str(&format!("- 第 {} 步：[{mark}] {}\n", idx + 1, s.note));
                if !s.images.is_empty() {
                    out.push_str(&format!(
                        " 证据图片在.vibec/uat/{}/ 下：{}\n",
                        u.issue_id,
                        s.images.join("、")
                    ));
                }
            }
        }
        out.push('\n');
    }
    if !extra.trim().is_empty() {
        out.push_str("## 附加要求\n");
        out.push_str(extra.trim());
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 在临时目录建一个带一次提交的 git 仓库
    fn temp_repo(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("vibec-flow-{tag}-{}", unique()));
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-b", "main"]).unwrap();
        git(&root, &["config", "user.name", "测试"]).unwrap();
        git(&root, &["config", "user.email", "test@example.com"]).unwrap();
        std::fs::write(root.join("a.txt"), "初始内容\n").unwrap();
        git(&root, &["add", "."]).unwrap();
        git(&root, &["commit", "-m", "初始提交"]).unwrap();
        root
    }

    fn act_json(root: &Path, v: Value) -> Result<FlowState> {
        act(root, v)
    }

    #[test]
    fn create_issue_建分支且不切换当前分支() {
        let root = temp_repo("issue");
        let st = act_json(&root, serde_json::json!({"type":"create_issue","title":"Sensor Hysteresis","body":"回差改 5 度"})).unwrap();
        assert_eq!(st.issues.len(), 1);
        let issue = &st.issues[0];
        assert_eq!(issue.id, 1);
        assert_eq!(issue.branch, "feat/1-sensor-hysteresis");
        // 按推导规矩：feat 分支已存在（建 issue 时就开）且还没有 PR → in_progress
        assert_eq!(issue.status, "in_progress");
        assert!(branch_exists(&root, "feat/1-sensor-hysteresis"));
        assert_eq!(current_branch(&root).as_deref(), Some("main"));
        assert!(issue.feat_head.is_some());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn create_pr_不碰工作区和head() {
        let root = temp_repo("pr");
        act_json(
            &root,
            serde_json::json!({"type":"create_issue","title":"改文件"}),
        )
        .unwrap();
        // 工作区留一处未提交改动，HEAD 记下来，create_pr 前后都不许变
        std::fs::write(root.join("a.txt"), "用户未提交的改动\n").unwrap();
        let head_before = git_s(&root, &["rev-parse", "HEAD"]).unwrap();
        let st = act_json(
&root,
serde_json::json!({
"type":"create_pr","issueId":1,"slug":"a-add-b","title":"新增 b.txt",
"sections":{"what":"加 b","why":"测试","principle":"无","impact":"无","verify":"看文件"},
"files":[{"path":"b.txt","content":"新文件内容\n"}]
}),
)
.unwrap();
        assert_eq!(git_s(&root, &["rev-parse", "HEAD"]).unwrap(), head_before);
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "用户未提交的改动\n"
        );
        assert!(!root.join("b.txt").exists(), "小 PR 的文件不许出现在工作区");
        assert_eq!(current_branch(&root).as_deref(), Some("main"));
        assert_eq!(st.prs.len(), 1);
        let pr = &st.prs[0];
        assert_eq!(pr.id, "1-a");
        assert_eq!(pr.status, "open");
        // PR 分支上确实有新文件，且 diff 算得出来
        let shown = git_s(&root, &["show", "pr/1-a-add-b:b.txt"]).unwrap();
        assert_eq!(shown, "新文件内容");
        assert!(pr.diff.iter().any(|f| f.path == "b.txt"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn merge_pr_把改动合进feat() {
        let root = temp_repo("merge");
        act_json(
            &root,
            serde_json::json!({"type":"create_issue","title":"改文件"}),
        )
        .unwrap();
        act_json(
&root,
serde_json::json!({
"type":"create_pr","issueId":1,"slug":"a-add-b","title":"新增 b.txt",
"sections":{"what":"加 b","why":"测试","principle":"无","impact":"无","verify":"看文件"},
"files":[{"path":"b.txt","content":"新文件内容\n"}]
}),
)
.unwrap();
        let st = act_json(&root, serde_json::json!({"type":"merge_pr","prId":"1-a"})).unwrap();
        let pr = &st.prs[0];
        assert_eq!(pr.status, "merged");
        assert!(pr.merged_sha.is_some());
        // feat 分支上能看到 b.txt，main 上还没有
        let feat = st.issues[0].branch.clone();
        assert_eq!(
            git_s(&root, &["show", &format!("{feat}:b.txt")]).unwrap(),
            "新文件内容"
        );
        assert!(git(&root, &["show", "main:b.txt"]).is_err());
        // issue 只有一个 PR 且已合 → awaiting_uat
        assert_eq!(st.issues[0].status, "awaiting_uat");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn uat_门票与merge_final() {
        let root = temp_repo("uat");
        act_json(
            &root,
            serde_json::json!({"type":"create_issue","title":"改文件"}),
        )
        .unwrap();
        act_json(
&root,
serde_json::json!({
"type":"create_pr","issueId":1,"slug":"a-add-b","title":"新增 b.txt",
"sections":{"what":"加 b","why":"测试","principle":"无","impact":"无","verify":"看文件"},
"files":[{"path":"b.txt","content":"新文件内容\n"}]
}),
)
.unwrap();
        act_json(&root, serde_json::json!({"type":"merge_pr","prId":"1-a"})).unwrap();
        // 没交 UAT 报告时不许合最终 PR
        assert!(act_json(&root, serde_json::json!({"type":"merge_final","issueId":1})).is_err());
        act_json(
&root,
serde_json::json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"打开 b.txt","expect":"看到新文件内容","fail":"文件不存在"}]}),
)
.unwrap();
        let st = act_json(
&root,
serde_json::json!({"type":"submit_uat","issueId":1,"verdict":"pass","steps":[{"ok":true,"note":"看到了","images":[]}]}),
)
.unwrap();
        let uat = st.uats.iter().find(|u| u.issue_id == 1).unwrap();
        assert!(uat.valid);
        assert_eq!(uat.tutorial.len(), 1);
        assert_eq!(uat.tutorial[0].do_text, "打开 b.txt");
        // 通过后可合：改动上 main、issue 关闭、feat 分支保留
        let st = act_json(&root, serde_json::json!({"type":"merge_final","issueId":1})).unwrap();
        assert_eq!(st.issues[0].status, "closed");
        assert_eq!(git_s(&root, &["show", "main:b.txt"]).unwrap(), "新文件内容");
        assert!(branch_exists(&root, &st.issues[0].branch));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn uat_报告在feat前进后失效() {
        let root = temp_repo("stale");
        act_json(
            &root,
            serde_json::json!({"type":"create_issue","title":"改文件"}),
        )
        .unwrap();
        let mk_pr = |slug: &str, path: &str| {
            act_json(
&root,
serde_json::json!({
"type":"create_pr","issueId":1,"slug":slug,"title":"加文件",
"sections":{"what":"加","why":"测试","principle":"无","impact":"无","verify":"看文件"},
"files":[{"path":path,"content":"内容\n"}]
}),
)
.unwrap()
        };
        mk_pr("a-add-b", "b.txt");
        act_json(&root, serde_json::json!({"type":"merge_pr","prId":"1-a"})).unwrap();
        act_json(&root, serde_json::json!({"type":"submit_uat","issueId":1,"verdict":"pass","steps":[{"ok":true,"note":"","images":[]}]})).unwrap();
        assert!(state(&root).unwrap().uats[0].valid);
        // feat 上再合一个新 PR → 报告绑定的提交对不上 → 失效，最终合并被拦
        mk_pr("b-add-c", "c.txt");
        act_json(&root, serde_json::json!({"type":"merge_pr","prId":"1-b"})).unwrap();
        let st = state(&root).unwrap();
        assert!(!st.uats[0].valid, "feat 前进后 UAT 报告必须失效");
        assert!(act_json(&root, serde_json::json!({"type":"merge_final","issueId":1})).is_err());
        std::fs::remove_dir_all(&root).ok();
    }
}
