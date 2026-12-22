mod agent;
mod cli;
mod git;
mod sample;
mod store;
mod uat;

pub use cli::cli;
pub use sample::sample;
pub use store::ensure_gitignore;
pub use uat::{uat_head, uat_pic, uat_save, uat_submit, Uat, UatItem, UatStep};
pub use vibec_canvas::{Outside, OutsideNote, Problem};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use vibec_canvas::Tree;
use vibec_lang::tr;

const GUIDE_MD_ZH: &str = include_str!("../guide.md");
const GUIDE_MD_EN: &str = include_str!("../guide.en.md");
const PROMPT_ISSUE_ZH: &str = include_str!("../prompts/issue.md");
const PROMPT_ISSUE_EN: &str = include_str!("../prompts/issue.en.md");
const PROMPT_FIX_ZH: &str = include_str!("../prompts/fix.md");
const PROMPT_FIX_EN: &str = include_str!("../prompts/fix.en.md");
const PROMPT_DRAW_ZH: &str = include_str!("../prompts/draw.md");
const PROMPT_DRAW_EN: &str = include_str!("../prompts/draw.en.md");
const PROMPT_UAT_ZH: &str = include_str!("../prompts/uat.md");
const PROMPT_UAT_EN: &str = include_str!("../prompts/uat.en.md");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub created: i64,
    pub status: String,
    pub target: String,
    pub start: String,
    #[serde(default)]
    pub closed_at: i64,
    #[serde(default)]
    pub done_at: i64,
    pub prs: Vec<Pr>,
    #[serde(default)]
    pub uat: Uat,
    /// title 只是临时拿用户的话顶着，等 AI 用 vbc name 起名
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unnamed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pr {
    pub n: u32,
    pub branch: String,
    pub base: String,
    pub head: String,
    pub status: String,
    pub round: u32,
    pub desc: Desc,
    pub size: Size,
    pub seen: Vec<String>,
    pub comments: Vec<Comment>,
    pub submitted: i64,
    pub merged_at: i64,
    #[serde(default)]
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Event {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub head: String,
    #[serde(default)]
    pub text: String,
    /// submit 才有：这一版是哪个工具写的
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Desc {
    #[serde(default)]
    pub title: String,
    /// 哪个工具写的，见 agent.rs
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub how: String,
    #[serde(default)]
    pub impact: String,
    #[serde(default)]
    pub verify: String,
    #[serde(default)]
    pub asks: Vec<Ask>,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub replies: BTreeMap<String, String>,
    #[serde(default)]
    pub uat: Vec<UatStep>,
    #[serde(default)]
    pub no_uat: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outside: Vec<OutsideNote>,
}

fn default_waiting() -> u32 {
    3
}

fn default_steps() -> u32 {
    8
}

fn default_lines() -> u32 {
    250
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rules {
    #[serde(default = "default_waiting")]
    pub waiting: u32,
    #[serde(default = "default_steps")]
    pub steps: u32,
    #[serde(default = "default_lines")]
    pub lines: u32,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            waiting: default_waiting(),
            steps: default_steps(),
            lines: default_lines(),
        }
    }
}

pub fn rules(root: &Path) -> Result<Rules, String> {
    let main = git::main_root(root)?;
    Ok(store::load_rules_or_default(&main))
}

pub fn set_rules(root: &Path, r: &Rules) -> Result<Rules, String> {
    if !(1..=10).contains(&r.waiting) {
        let v = r.waiting;
        return Err(tr!(
            "未合入 PR 上限 waiting 必须在 1～10 之间，收到：{v}",
            "waiting (max unmerged PRs) must be between 1 and 10 (got: {v})"
        ));
    }
    if !(3..=50).contains(&r.steps) {
        let v = r.steps;
        return Err(tr!(
            "画布步骤提醒阈值 steps 必须在 3～50 之间，收到：{v}",
            "steps threshold must be between 3 and 50 (got: {v})"
        ));
    }
    if !(50..=2000).contains(&r.lines) {
        let v = r.lines;
        return Err(tr!(
            "代码行提醒阈值 lines 必须在 50～2000 之间，收到：{v}",
            "lines threshold must be between 50 and 2000 (got: {v})"
        ));
    }
    let main = git::main_root(root)?;
    store::ensure_gitignore(&main)?;
    let _lock = store::acquire_lock(&main, ".rules")?;
    let json = serde_json::to_string_pretty(r)
        .map_err(|e| tr!("无法序列化审查尺度：{e}", "Could not serialize rules: {e}"))?;
    store::write_atomic(&store::rules_path(&main), json.as_bytes())?;
    Ok(*r)
}

fn find_pr_idx(issue: &Issue, n: u32) -> Result<usize, String> {
    let id = issue.id;
    issue.prs.iter().position(|p| p.n == n).ok_or_else(|| {
        tr!(
            "需求 #{id} 里找不到 PR {n}",
            "PR {n} not found in issue #{id}"
        )
    })
}

fn find_pr(issue: &Issue, n: u32) -> Result<&Pr, String> {
    Ok(&issue.prs[find_pr_idx(issue, n)?])
}

fn find_pr_mut(issue: &mut Issue, n: u32) -> Result<&mut Pr, String> {
    let idx = find_pr_idx(issue, n)?;
    Ok(&mut issue.prs[idx])
}

pub fn outside(root: &Path, id: u64, n: u32) -> Result<vibec_canvas::Outside, String> {
    let main = git::main_root(root)?;
    let issue = store::load_issue(&main, id)?;
    let pr = find_pr(&issue, n)?;
    if pr.head.is_empty() {
        return Err(tr!(
            "PR {n} 还没有提交，无法分析画布外改动",
            "PR {n} has no commits yet; off-canvas changes cannot be analyzed"
        ));
    }
    vibec_canvas::outside(&main, &pr.base, &pr.head, &pr.desc.outside)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Ask {
    #[serde(default)]
    pub ask: String,
    #[serde(default)]
    pub say: String,
    #[serde(default)]
    pub step: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Size {
    #[serde(default)]
    pub steps: u64,
    #[serde(default)]
    pub fns: u64,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub add: u64,
    #[serde(default)]
    pub cut: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    #[serde(rename = "fn")]
    pub func: String,
    pub step: String,
    pub label: String,
    pub text: String,
    pub at: i64,
    pub round: u32,
    #[serde(default)]
    pub reply: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Started {
    pub n: u32,
    pub branch: String,
    pub dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Submitted {
    pub issue: Issue,
    pub problems: Vec<Problem>,
    pub warnings: Vec<String>,
}

pub(crate) fn guide_text() -> &'static str {
    if vibec_lang::en() {
        GUIDE_MD_EN
    } else {
        GUIDE_MD_ZH
    }
}

pub fn issues(root: &Path) -> Result<Vec<Issue>, String> {
    let main = git::main_root(root)?;
    store::list_issues(&main)
}

pub fn create(
    root: &Path,
    title: &str,
    body: &str,
    drawing: Option<&Value>,
) -> Result<Issue, String> {
    create_with(root, title, body, drawing, false)
}

/// 需求和 PR 的名字：一行、不空、不太长。
fn clean_name(name: &str, is_issue: bool) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(if is_issue {
            tr!("需求的名字不能为空", "Issue name cannot be empty")
        } else {
            tr!("PR 的名字不能为空", "PR name cannot be empty")
        });
    }
    let len = name.chars().count();
    if len > 60 {
        return Err(if is_issue {
            tr!(
                "需求的名字有 {len} 个字，太长了，压到 60 字以内，一句话说清就行",
                "Issue name is too long ({len} characters). Keep it under 60 characters in one short sentence."
            )
        } else {
            tr!(
                "PR 的名字有 {len} 个字，太长了，压到 60 字以内，一句话说清就行",
                "PR name is too long ({len} characters). Keep it under 60 characters in one short sentence."
            )
        });
    }
    Ok(name)
}

/// AI 看懂需求、和用户对齐之后给它起名。
pub fn name(root: &Path, id: u64, title: &str) -> Result<Issue, String> {
    let title = clean_name(title, true)?;
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    if issue.status == "done" {
        return Err(tr!(
            "需求 #{id} 已经完成，不能再改名",
            "Issue #{id} is already done and cannot be renamed"
        ));
    }
    issue.title = title;
    issue.unnamed = false;
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

/// unnamed：title 只是临时的，等 AI 起名。
pub fn create_with(
    root: &Path,
    title: &str,
    body: &str,
    drawing: Option<&Value>,
    unnamed: bool,
) -> Result<Issue, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err(tr!("需求标题不能为空", "Issue title cannot be empty"));
    }
    let main = git::main_root(root)?;
    let target = git::current_branch(&main)?.ok_or_else(|| {
        tr!(
            "当前不在任何分支上（游离 HEAD），请先切换到一个分支再建需求",
            "You are on a detached HEAD. Switch to a branch before creating an issue."
        )
    })?;
    let start = git::rev_parse(&main, "HEAD").map_err(|e| {
        tr!(
            "仓库还没有任何提交，请先提交一次再建需求：{e}",
            "This repository has no commits yet. Make an initial commit before creating an issue: {e}"
        )
    })?;

    store::ensure_gitignore(&main)?;
    let _lock = store::acquire_lock(&main, ".create")?;
    let id = store::next_id(&main)?;
    let branch = git::issue_branch(id);
    let ref_name = format!("refs/heads/{branch}");
    git::ok(&main, &["update-ref", &ref_name, &start]).map_err(|e| {
        tr!(
            "无法创建需求分支 {branch}：{e}",
            "Could not create issue branch {branch}: {e}"
        )
    })?;

    if let Some(d) = drawing {
        let json = serde_json::to_string_pretty(d).map_err(|e| {
            tr!(
                "无法序列化需求 #{id} 的草图：{e}",
                "Could not serialize sketch for issue #{id}: {e}"
            )
        })?;
        store::write_atomic(&store::drawing_path(&main, id), json.as_bytes())?;
    }

    let issue = Issue {
        id,
        title: title.to_string(),
        body: body.to_string(),
        created: store::now_ms(),
        status: "open".to_string(),
        target,
        start,
        closed_at: 0,
        done_at: 0,
        prs: Vec::new(),
        uat: Uat::default(),
        unnamed,
    };
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn drawing(root: &Path, id: u64) -> Result<Option<Value>, String> {
    let main = git::main_root(root)?;
    let path = store::drawing_path(&main, id);
    let text = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(tr!(
                "无法读取需求 #{id} 的草图：{e}",
                "Could not read sketch for issue #{id}: {e}"
            ));
        }
    };
    let val: Value = serde_json::from_str(&text).map_err(|e| {
        tr!(
            "需求 #{id} 的草图文件损坏：{e}",
            "Sketch file for issue #{id} is corrupted: {e}"
        )
    })?;
    Ok(Some(val))
}

pub fn close(root: &Path, id: u64) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    if issue.status != "open" {
        let status = &issue.status;
        return Err(tr!(
            "需求 #{id} 当前状态是 {status}，只有 open 状态才能关闭",
            "Issue #{id} is {status}; only open issues can be closed"
        ));
    }
    issue.status = "closed".to_string();
    issue.closed_at = store::now_ms();
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn reopen(root: &Path, id: u64) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    if issue.status != "closed" {
        let status = &issue.status;
        return Err(tr!(
            "需求 #{id} 当前状态是 {status}，只有 closed 状态才能重新打开",
            "Issue #{id} is {status}; only closed issues can be reopened"
        ));
    }
    issue.status = "open".to_string();
    issue.closed_at = 0;
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub(crate) fn ensure_not_closed(issue: &Issue) -> Result<(), String> {
    if issue.status == "closed" {
        let id = issue.id;
        return Err(tr!(
            "需求 #{id} 已关闭，不能继续操作（可以在 Vibec 里重新打开）",
            "Issue #{id} is closed and cannot be modified (reopen it in Vibec to continue)"
        ));
    }
    Ok(())
}

fn push_event(pr: &mut Pr, kind: &str, at: i64, head: &str, text: &str) {
    pr.events.push(Event {
        kind: kind.to_string(),
        at,
        round: pr.round,
        head: head.to_string(),
        text: text.to_string(),
        by: if kind == "submit" {
            pr.desc.by.clone()
        } else {
            String::new()
        },
    });
}

pub fn start(root: &Path, id: u64) -> Result<Started, String> {
    start_with(root, id, None)
}

/// 开一个新 PR，或者回到正在做的那个。title 先说这个 PR 打算做什么，交上来时以说明文件为准。
pub fn start_named(root: &Path, id: u64, title: &str) -> Result<Started, String> {
    start_with(root, id, Some(title))
}

fn start_with(root: &Path, id: u64, title: Option<&str>) -> Result<Started, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    if issue.status == "done" {
        return Err(tr!(
            "需求 #{id} 已经完成，不能再开新的 PR",
            "Issue #{id} is already done; no new PRs can be started"
        ));
    }
    if issue.unnamed {
        return Err(tr!(
            "需求 #{id} 还没有名字。先用 vbc name {id} \"名字\" 起一个，一句话说清要办成什么，再运行 start",
            "Issue #{id} has no name yet. Run vbc name {id} \"<name>\" first to state the goal, then run start."
        ));
    }

    let wt = git::worktree_dir(&main, id);
    if wt.exists() && !git::is_clean(&wt)? {
        let wt_str = git::norm_slash(&wt);
        return Err(tr!(
            "工作目录 {wt_str} 有未提交的改动，请先提交或清理后再执行 start",
            "Worktree {wt_str} has uncommitted changes. Commit or discard them before running start."
        ));
    }

    if let Some(k) = issue.prs.iter().position(|p| p.status == "doing") {
        let dir = git::ensure_worktree(&main, id, &issue.prs[k].branch)?;
        if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
            issue.prs[k].desc.title = clean_name(t, false)?;
            store::save_issue(&main, &issue)?;
        }
        return Ok(Started {
            n: issue.prs[k].n,
            branch: issue.prs[k].branch.clone(),
            dir: git::norm_slash(&dir),
        });
    }
    let title = match title {
        Some(t) if t.trim().is_empty() => {
            return Err(tr!(
                "先说这个 PR 打算做什么，用户在列表里看得到：vbc start {id} \"一句话\"",
                "Say what this PR will do first: vbc start {id} \"<one short sentence>\""
            ));
        }
        Some(t) => clean_name(t, false)?,
        None => String::new(),
    };

    let rules = store::load_rules_or_default(&main);
    let unmerged = issue.prs.iter().filter(|p| p.status != "merged").count();
    if unmerged >= rules.waiting as usize {
        let waiting = rules.waiting;
        return Err(tr!(
            "还没合入的 PR 已经有 {unmerged} 个了（上限 {waiting} 个），一次别堆太多，请等用户合入一部分再开新的 PR",
            "There are already {unmerged} unmerged PRs (limit: {waiting}). Wait for some to be merged before starting another."
        ));
    }

    let (n, base) = match issue.prs.last() {
        Some(prev) => {
            if prev.head.is_empty() {
                let prev_n = prev.n;
                return Err(tr!(
                    "上一个 PR {prev_n} 还没有提交，不能在它上面开新的 PR",
                    "Previous PR {prev_n} has no commits yet, so a new PR cannot be stacked on top of it"
                ));
            }
            (prev.n + 1, prev.head.clone())
        }
        None => (1, issue.start.clone()),
    };

    let branch = git::pr_branch(id, n);
    let ref_name = format!("refs/heads/{branch}");
    git::ok(&main, &["update-ref", &ref_name, &base]).map_err(|e| {
        tr!(
            "无法创建分支 {branch}：{e}",
            "Could not create branch {branch}: {e}"
        )
    })?;

    let dir = git::ensure_worktree(&main, id, &branch)?;
    let mut pr = Pr {
        n,
        branch: branch.clone(),
        base,
        head: String::new(),
        status: "doing".to_string(),
        round: 1,
        desc: Desc {
            title,
            ..Desc::default()
        },
        size: Size::default(),
        seen: Vec::new(),
        comments: Vec::new(),
        submitted: 0,
        merged_at: 0,
        events: Vec::new(),
    };
    push_event(&mut pr, "start", store::now_ms(), "", "");
    issue.prs.push(pr);
    store::save_issue(&main, &issue)?;
    Ok(Started {
        n,
        branch,
        dir: git::norm_slash(&dir),
    })
}

pub fn fix(root: &Path, id: u64, n: u32) -> Result<Started, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    let pr = find_pr(&issue, n)?;
    if pr.status != "changes" && pr.status != "conflict" {
        let status = &pr.status;
        return Err(tr!(
            "PR {n} 当前状态是 {status}，只有被打回（changes）或冲突（conflict）的 PR 才能执行 fix",
            "PR {n} is {status}. Only sent-back (changes) or conflicting (conflict) PRs can run fix."
        ));
    }
    let dir = git::ensure_worktree(&main, id, &pr.branch)?;
    Ok(Started {
        n: pr.n,
        branch: pr.branch.clone(),
        dir: git::norm_slash(&dir),
    })
}

pub fn submit(root: &Path, id: u64, n: u32, mut desc: Desc) -> Result<Submitted, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    let idx = find_pr_idx(&issue, n)?;

    if issue.prs[idx].status == "merged" {
        return Err(tr!(
            "PR {n} 已经合入，不能重新提交",
            "PR {n} is already merged and cannot be resubmitted"
        ));
    }

    let wt = git::worktree_dir(&main, id);
    if !wt.exists() {
        let wt_str = git::norm_slash(&wt);
        return Err(tr!(
            "找不到工作目录 {wt_str}，请先运行 vbc start {id} 或 vbc fix {id} {n}",
            "Worktree {wt_str} not found. Run vbc start {id} or vbc fix {id} {n} first."
        ));
    }
    if git::in_rebase(&wt)? {
        let wt_str = git::norm_slash(&wt);
        return Err(tr!(
            "工作目录 {wt_str} 正停在 rebase 中间，请先解决冲突完成 rebase（或 git rebase --abort）后再提交",
            "Worktree {wt_str} is in the middle of a rebase. Finish it (or run git rebase --abort) before submitting."
        ));
    }
    let cur_branch = git::current_branch(&wt)?;
    let expected_branch = issue.prs[idx].branch.clone();
    if cur_branch.as_deref() != Some(expected_branch.as_str()) {
        let detached = tr!("游离 HEAD", "detached HEAD");
        let cur = cur_branch.as_deref().unwrap_or(&detached);
        return Err(tr!(
            "工作目录当前在 {cur}，不在 PR {n} 的分支 {expected_branch} 上",
            "Worktree is on {cur}, not PR {n}'s branch {expected_branch}"
        ));
    }
    if !git::is_clean(&wt)? {
        return Err(tr!(
            "工作目录还有没提交的改动，请先把代码和 .vibec/canvas.json 全部提交后再 submit",
            "Worktree has uncommitted changes. Commit all code and .vibec/canvas.json changes before running submit."
        ));
    }

    let head = git::rev_parse(&wt, "HEAD")?;
    let expected_base = if idx == 0 {
        issue.start.clone()
    } else {
        issue.prs[idx - 1].head.clone()
    };
    let effective_base = if issue.prs[idx].status == "conflict" {
        expected_base
    } else {
        issue.prs[idx].base.clone()
    };

    if head == effective_base || !git::is_ancestor(&wt, &effective_base, &head)? {
        let head_short = short_hash(&head);
        let base_short = short_hash(&effective_base);
        return Err(tr!(
            "当前提交（{head_short}）不在 base（{base_short}）之后，请先确保已基于最新 base 并至少提交一次改动",
            "Current commit ({head_short}) is not ahead of base ({base_short}). Rebase onto the latest base and commit at least one change."
        ));
    }
    if !git::has_non_vibec_changes(&wt, &effective_base, &head)? {
        return Err(tr!(
            "相比 base 没有任何实际代码改动（忽略 .vibec/ 后为空），不能提交",
            "No code changes compared to base (empty outside .vibec/). Nothing to submit."
        ));
    }

    // 检查 head 上的画布
    let loaded = vibec_canvas::load(&Tree::Rev {
        repo: main.clone(),
        rev: head.clone(),
    })?;
    if !loaded.problems.is_empty() {
        let count = loaded.problems.len();
        let mut msg = tr!(
            "画布有 {count} 个问题，修复并提交后再 submit：",
            "Canvas has {count} problem(s). Fix and commit them before submitting:"
        );
        for p in &loaded.problems {
            msg.push_str(&format!("\n- {}", format_problem(p)));
        }
        return Err(msg);
    }

    // 校验说明文件必填字段与 asks.step
    validate_desc(&desc, &loaded.graph)?;
    desc.by = agent::name(&desc.by)?;

    // 校验画布外批注锚点并生成未批注提醒
    let out_analysis = validate_desc_outside(&main, &effective_base, &head, &desc.outside)?;

    // 计算 PR 规模
    let rules = store::load_rules_or_default(&main);
    let rev_val = vibec_canvas::review(&main, &effective_base, &head)?;
    let size = extract_size(&rev_val);
    let mut warnings = Vec::new();
    if size.steps > rules.steps as u64 || size.add + size.cut > rules.lines as u64 {
        let steps = size.steps;
        let add = size.add;
        let cut = size.cut;
        let max_steps = rules.steps;
        let max_lines = rules.lines;
        warnings.push(tr!(
            "这个 PR 改动偏大（画布步骤 {steps} 步，代码 +{add} / -{cut} 行，当前提醒阈值 {max_steps} 步 / {max_lines} 行），建议拆小一点方便审核",
            "This PR is getting large ({steps} canvas steps, +{add} / -{cut} lines; thresholds are {max_steps} steps / {max_lines} lines). Consider splitting it into smaller PRs."
        ));
    }
    if let Some(w) = unannotated_outside_warning(&out_analysis) {
        warnings.push(w);
    }

    let old_head = issue.prs[idx].head.clone();
    let is_resubmit = !old_head.is_empty();

    // 更新 seen：去掉代码变了的函数，以及新旧 head 之间变了的 outside 文件
    prune_seen(&main, &mut issue.prs[idx].seen, &old_head, &head)?;

    // 写入 replies 到对应意见
    for (cid, reply) in &desc.replies {
        if let Some(c) = issue.prs[idx].comments.iter_mut().find(|c| &c.id == cid) {
            c.reply = reply.clone();
        }
    }

    issue.prs[idx].base = effective_base;
    issue.prs[idx].head = head.clone();
    issue.prs[idx].status = "review".to_string();
    if is_resubmit {
        issue.prs[idx].round += 1;
    }
    issue.prs[idx].desc = desc;
    issue.prs[idx].size = size;
    let now = store::now_ms();
    issue.prs[idx].submitted = now;
    push_event(&mut issue.prs[idx], "submit", now, &head, "");

    // 如果是返修导致 head 变了，自动把后面未合入的 PR 逐个 rebase 接上
    if !old_head.is_empty() && old_head != head {
        let mut prev_new_head = head.clone();
        let mut touched_wt = false;
        for k in (idx + 1)..issue.prs.len() {
            if issue.prs[k].status == "merged" {
                continue;
            }
            let k_n = issue.prs[k].n;
            let k_branch = issue.prs[k].branch.clone();
            let k_old_base = issue.prs[k].base.clone();
            let k_old_head = issue.prs[k].head.clone();

            if k_old_head.is_empty() {
                let ref_name = format!("refs/heads/{k_branch}");
                let k_branch_head = git::rev_parse(&main, &ref_name)?;
                if k_branch_head == k_old_base {
                    git::ok(&main, &["update-ref", &ref_name, &prev_new_head]).map_err(|e| {
                        tr!(
                            "无法更新 PR {k_n} 的起点：{e}",
                            "Could not update base for PR {k_n}: {e}"
                        )
                    })?;
                    issue.prs[k].base = prev_new_head.clone();
                    issue.prs[k].status = "doing".to_string();
                    push_event(
                        &mut issue.prs[k],
                        "rebase",
                        store::now_ms(),
                        &prev_new_head,
                        "",
                    );
                    continue;
                }
            }

            touched_wt = true;
            let rebase_out = git::run(
                &wt,
                &["rebase", "--onto", &prev_new_head, &k_old_base, &k_branch],
            )?;
            if !rebase_out.status.success() {
                let _ = git::run(&wt, &["rebase", "--abort"]);
                issue.prs[k].status = "conflict".to_string();
                let prev_short = short_hash(&prev_new_head);
                let old_base_short = short_hash(&k_old_base);
                let reason = tr!(
                    "自动接上 {prev_short} 时发生冲突",
                    "Conflict while rebasing onto {prev_short}"
                );
                push_event(&mut issue.prs[k], "conflict", store::now_ms(), "", &reason);
                warnings.push(tr!(
                    "PR {k_n}（{k_branch}）自动接上新提交时发生冲突，已放弃 rebase 并标为 conflict。请运行：vbc fix {id} {k_n}，然后在工作目录执行 git rebase --onto {prev_short} {old_base_short} {k_branch}，解决冲突并提交后重新执行 vbc submit {id} {k_n} <说明.json>",
                    "PR {k_n} ({k_branch}) conflicted while rebasing onto the new commit. Rebase was aborted and it is marked conflict. Run vbc fix {id} {k_n}, run git rebase --onto {prev_short} {old_base_short} {k_branch} in the worktree, resolve conflicts, commit, then run vbc submit {id} {k_n} <desc.json>."
                ));
                break;
            }

            if k_old_head.is_empty() {
                let new_k_head = git::rev_parse(&wt, &format!("refs/heads/{k_branch}"))?;
                issue.prs[k].base = prev_new_head.clone();
                issue.prs[k].status = "doing".to_string();
                push_event(
                    &mut issue.prs[k],
                    "rebase",
                    store::now_ms(),
                    &new_k_head,
                    "",
                );
                continue;
            }

            let new_k_head = git::rev_parse(&wt, &format!("refs/heads/{k_branch}"))?;
            prune_seen(&main, &mut issue.prs[k].seen, &k_old_head, &new_k_head)?;
            issue.prs[k].base = prev_new_head.clone();
            issue.prs[k].head = new_k_head.clone();

            let k_loaded = vibec_canvas::load(&Tree::Rev {
                repo: main.clone(),
                rev: new_k_head.clone(),
            })?;
            if !k_loaded.problems.is_empty() {
                let sep = tr!("；", "; ");
                let detail = k_loaded
                    .problems
                    .iter()
                    .map(format_problem)
                    .collect::<Vec<_>>()
                    .join(&sep);
                let count = k_loaded.problems.len();
                issue.prs[k].status = "conflict".to_string();
                let reason = tr!(
                    "自动接上后画布有 {count} 个问题：{detail}",
                    "Canvas has {count} problem(s) after rebase: {detail}"
                );
                push_event(
                    &mut issue.prs[k],
                    "conflict",
                    store::now_ms(),
                    &new_k_head,
                    &reason,
                );
                warnings.push(tr!(
                    "PR {k_n}（{k_branch}）自动接上后画布有 {count} 个问题，已标为 conflict：{detail}。请运行：vbc fix {id} {k_n}，修复并提交 .vibec/canvas.json 后重新执行 vbc submit {id} {k_n} <说明.json>",
                    "PR {k_n} ({k_branch}) has {count} canvas problem(s) after rebase and is marked conflict: {detail}. Run vbc fix {id} {k_n}, fix and commit .vibec/canvas.json, then run vbc submit {id} {k_n} <desc.json>."
                ));
            } else {
                if issue.prs[k].status == "conflict" {
                    issue.prs[k].status = "review".to_string();
                }
                push_event(
                    &mut issue.prs[k],
                    "rebase",
                    store::now_ms(),
                    &new_k_head,
                    "",
                );
            }
            let k_rev = vibec_canvas::review(&main, &issue.prs[k].base, &new_k_head)?;
            issue.prs[k].size = extract_size(&k_rev);
            prev_new_head = new_k_head;
        }
        if touched_wt {
            let _ = git::ok(&wt, &["checkout", &expected_branch]);
        }
    }

    store::save_issue(&main, &issue)?;
    Ok(Submitted {
        issue,
        problems: Vec::new(),
        warnings,
    })
}

pub fn comment(
    root: &Path,
    id: u64,
    n: u32,
    func: &str,
    step: &str,
    label: &str,
    text: &str,
) -> Result<Issue, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(tr!("意见内容不能为空", "Note text cannot be empty"));
    }
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    let pr = find_pr_mut(&mut issue, n)?;

    let next_num = pr
        .comments
        .iter()
        .filter_map(|c| c.id.strip_prefix('c')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    pr.comments.push(Comment {
        id: format!("c{next_num}"),
        func: func.to_string(),
        step: step.to_string(),
        label: label.to_string(),
        text: text.to_string(),
        at: store::now_ms(),
        round: pr.round,
        reply: String::new(),
    });
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn uncomment(root: &Path, id: u64, n: u32, comment_id: &str) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    let pr = find_pr_mut(&mut issue, n)?;
    if pr.status == "changes" || pr.status == "merged" {
        return Err(tr!(
            "只能删除本轮还没打回的意见",
            "Only notes from the current round can be deleted before sending back"
        ));
    }
    let pos = pr
        .comments
        .iter()
        .position(|c| c.id == comment_id)
        .ok_or_else(|| tr!("找不到意见 {comment_id}", "Note {comment_id} not found"))?;
    if pr.comments[pos].round != pr.round {
        return Err(tr!(
            "只能删除本轮还没打回的意见",
            "Only notes from the current round can be deleted before sending back"
        ));
    }
    pr.comments.remove(pos);
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn seen(root: &Path, id: u64, n: u32, func: &str, on: bool) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    let pr = find_pr_mut(&mut issue, n)?;
    if on {
        if !pr.seen.iter().any(|f| f == func) {
            pr.seen.push(func.to_string());
        }
    } else {
        pr.seen.retain(|f| f != func);
    }
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn reject(root: &Path, id: u64, n: u32, head: &str) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    let pr = find_pr_mut(&mut issue, n)?;
    if pr.status != "review" {
        let status = &pr.status;
        return Err(tr!(
            "PR {n} 当前状态是 {status}，只有 review 状态才能打回",
            "PR {n} is {status}; only PRs in review can be sent back"
        ));
    }
    let branch_head = git::rev_parse(&main, &format!("refs/heads/{}", pr.branch))?;
    if head != pr.head || head != branch_head {
        return Err(tr!(
            "这个 PR 又变了，刷新后再看",
            "This PR changed. Refresh and review again."
        ));
    }
    let has_round_comment = pr.comments.iter().any(|c| c.round == pr.round);
    if !has_round_comment {
        return Err(tr!(
            "至少要有一条本轮意见才能打回",
            "Add at least one note in this round before sending the PR back"
        ));
    }
    pr.status = "changes".to_string();
    let pr_head = pr.head.clone();
    push_event(pr, "reject", store::now_ms(), &pr_head, "");
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn merge(root: &Path, id: u64, n: u32, head: &str) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    if issue.status == "done" {
        return Err(tr!(
            "需求 #{id} 已经完成，不能再合入 PR",
            "Issue #{id} is already done; no more PRs can be merged"
        ));
    }
    let idx = find_pr_idx(&issue, n)?;

    if issue.prs[idx].status != "review" {
        let status = &issue.prs[idx].status;
        return Err(tr!(
            "PR {n} 当前状态是 {status}，只有 review 状态才能合入",
            "PR {n} is {status}; only PRs in review can be merged"
        ));
    }
    if issue.prs[..idx].iter().any(|p| p.status != "merged") {
        return Err(tr!(
            "前面的 PR 还没合入，请按顺序合入",
            "An earlier PR is not merged yet. Merge PRs in order."
        ));
    }

    let pr_branch = issue.prs[idx].branch.clone();
    let pr_base = issue.prs[idx].base.clone();
    let pr_head = issue.prs[idx].head.clone();
    let branch_head = git::rev_parse(&main, &format!("refs/heads/{pr_branch}"))?;
    if head != pr_head || head != branch_head {
        return Err(tr!(
            "这个 PR 又变了，刷新后再看",
            "This PR changed. Refresh and review again."
        ));
    }

    let issue_ref = format!("refs/heads/{}", git::issue_branch(id));
    let old_issue_commit = git::rev_parse(&main, &issue_ref)?;
    let issue_tree = git::tree_of(&main, &old_issue_commit)?;
    let base_tree = git::tree_of(&main, &pr_base)?;
    if issue_tree != base_tree {
        return Err(tr!(
            "需求分支的内容和这个 PR 的 base 对不上，无法合入",
            "The issue branch does not match this PR's base, so it cannot be merged"
        ));
    }

    let pr_tree = git::tree_of(&main, head)?;
    let msg = build_merge_message(id, &issue.prs[idx]);
    let merge_commit = git::ok(
        &main,
        &[
            "commit-tree",
            &pr_tree,
            "-p",
            &old_issue_commit,
            "-p",
            head,
            "-m",
            &msg,
        ],
    )
    .map_err(|e| {
        tr!(
            "创建合并提交失败：{e}",
            "Could not create merge commit: {e}"
        )
    })?;

    git::ok(
        &main,
        &["update-ref", &issue_ref, &merge_commit, &old_issue_commit],
    )
    .map_err(|e| {
        tr!(
            "更新需求分支失败：{e}",
            "Could not update issue branch: {e}"
        )
    })?;

    issue.prs[idx].status = "merged".to_string();
    let now = store::now_ms();
    issue.prs[idx].merged_at = now;
    push_event(&mut issue.prs[idx], "merge", now, head, "");
    let pr_uat = issue.prs[idx].desc.uat.clone();
    uat::append_pr_steps(&mut issue.uat, n, &pr_uat);
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn finish(root: &Path, id: u64) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    if issue.status == "done" {
        return Err(tr!("需求 #{id} 已经完成", "Issue #{id} is already done"));
    }
    if issue.prs.is_empty() {
        return Err(tr!(
            "这个需求还没有任何 PR，不能完成",
            "This issue has no PRs yet and cannot be finished"
        ));
    }
    if issue.prs.iter().any(|p| p.status != "merged") {
        return Err(tr!(
            "还有未合入的 PR，请先逐个合入后再 finish",
            "Some PRs are still unmerged. Merge every PR before merging into the main branch."
        ));
    }

    let issue_br = git::issue_branch(id);
    let branch_head = git::rev_parse(&main, &format!("refs/heads/{issue_br}"))?;
    let uat_line = uat::check_finish_uat(&issue.uat, &branch_head)?;

    let cur_branch = git::current_branch(&main)?;
    if cur_branch.as_deref() != Some(issue.target.as_str()) {
        let target = &issue.target;
        let detached = tr!("游离 HEAD", "detached HEAD");
        let cur = cur_branch.as_deref().unwrap_or(&detached);
        return Err(tr!(
            "主工作区当前不在目标分支 {target} 上（当前是 {cur}），请先切回目标分支",
            "The main working tree is on {cur}, not target branch {target}. Switch back to {target} first."
        ));
    }

    git::check_merge_conflict(&main, &issue.target, &issue_br)?;

    let title = &issue.title;
    let merge_msg = tr!(
        "合并需求 #{id}：{title}\n\n{uat_line}",
        "Merge issue #{id}: {title}\n\n{uat_line}"
    );
    let out = git::run(&main, &["merge", "--no-ff", "-m", &merge_msg, &issue_br])?;
    if !out.status.success() {
        let raw_err = git::format_err(&out);
        let err_detail = git::classify_git_err(&main, &raw_err).unwrap_or(raw_err);
        if git::in_merge(&main).unwrap_or(false) {
            let _ = git::run(&main, &["merge", "--abort"]);
        }
        let target = &issue.target;
        return Err(tr!(
            "合入目标分支 {target} 失败，已保持现场不变：\n{err_detail}",
            "Could not merge into {target}; your working tree was left unchanged:\n{err_detail}"
        ));
    }

    issue.status = "done".to_string();
    issue.done_at = store::now_ms();
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

pub fn prompt(root: &Path, kind: &str, id: u64, n: u32, vbc: &str) -> Result<String, String> {
    let en = vibec_lang::en();
    let template = match kind {
        "issue" => {
            if en {
                PROMPT_ISSUE_EN
            } else {
                PROMPT_ISSUE_ZH
            }
        }
        "fix" => {
            if en {
                PROMPT_FIX_EN
            } else {
                PROMPT_FIX_ZH
            }
        }
        "draw" => {
            if en {
                PROMPT_DRAW_EN
            } else {
                PROMPT_DRAW_ZH
            }
        }
        "uat" => {
            if en {
                PROMPT_UAT_EN
            } else {
                PROMPT_UAT_ZH
            }
        }
        _ => {
            return Err(tr!(
                "未知的提示词类型：{kind}（只支持 issue / fix / draw / uat）",
                "Unknown prompt kind \"{kind}\" (expected issue, fix, draw, or uat)"
            ));
        }
    };
    let main = git::main_root(root)?;
    let root_str = git::norm_slash(&main);
    let vbc_str = vbc.replace('\\', "/");

    let (title, body, comments, report) = if kind == "draw" {
        (String::new(), String::new(), String::new(), String::new())
    } else {
        let issue = store::load_issue(&main, id)?;
        let comments = if kind == "fix" {
            let pr = find_pr(&issue, n)?;
            format_comments_for_prompt(pr)
        } else {
            String::new()
        };
        let report = if kind == "uat" {
            uat::format_uat_report(&main, &issue.uat)?
        } else {
            String::new()
        };
        (issue.title, issue.body, comments, report)
    };

    let id_str = id.to_string();
    let n_str = n.to_string();
    let vars = [
        ("vbc", vbc_str.as_str()),
        ("root", root_str.as_str()),
        ("id", id_str.as_str()),
        ("n", n_str.as_str()),
        ("title", title.as_str()),
        ("body", body.as_str()),
        ("comments", comments.as_str()),
        ("report", report.as_str()),
    ];
    Ok(replace_once(template, &vars))
}

/// 把提示词写成文件，返回完整路径。终端里的 AI 工具只收一句话，让它自己去读这个文件。
pub fn prompt_file(
    root: &Path,
    kind: &str,
    id: u64,
    n: u32,
    extra: &str,
    vbc: &str,
) -> Result<String, String> {
    let mut text = prompt(root, kind, id, n, vbc)?;
    if !extra.trim().is_empty() {
        let (body, more) = (text.trim_end(), extra.trim());
        text = tr!(
            "{body}\n\n我另外的要求：\n{more}\n",
            "{body}\n\nMy other requirements:\n{more}\n"
        );
    }
    let main = git::main_root(root)?;
    store::ensure_gitignore(&main)?;
    let dir = store::issues_dir(&main).join("prompts");
    let path = dir.join(format!("{kind}-{id}-{n}.md"));
    std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(&path, text))
        .map_err(|e| {
            tr!(
                "写提示词文件失败：{e}",
                "Could not write the prompt file: {e}"
            )
        })?;
    Ok(git::norm_slash(&path))
}

/// 电脑上有没有能用的 Git。
pub fn has_git() -> bool {
    git::ensure_git_version().is_ok()
}

/// 单趟替换 `{{key}}`，替换进去的内容即使含 `{{...}}` 也不再二次处理。
pub(crate) fn replace_once(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("}}") {
            let key = &after_open[..end];
            if let Some((_, val)) = vars.iter().find(|(k, _)| *k == key) {
                out.push_str(val);
            } else {
                out.push_str("{{");
                out.push_str(key);
                out.push_str("}}");
            }
            rest = &after_open[end + 2..];
        } else {
            out.push_str("{{");
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

fn format_comments_for_prompt(pr: &Pr) -> String {
    let list: Vec<&Comment> = pr.comments.iter().filter(|c| c.reply.is_empty()).collect();
    if list.is_empty() {
        return tr!("（暂无未处理意见）", "(No open notes)");
    }
    list.iter()
        .map(|c| {
            let target = if !c.label.is_empty() {
                let label = &c.label;
                tr!("（{label}）", " ({label})")
            } else if !c.step.is_empty() {
                let step = &c.step;
                tr!("（步骤 {step}）", " (step {step})")
            } else if !c.func.is_empty() {
                let func = &c.func;
                tr!("（函数 {func}）", " (function {func})")
            } else {
                String::new()
            };
            format!("- [{}]{} {}", c.id, target, c.text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn validate_desc(desc: &Desc, graph: &Value) -> Result<(), String> {
    let mut missing = Vec::new();
    for (name, val) in [
        ("title", &desc.title),
        ("what", &desc.what),
        ("why", &desc.why),
        ("impact", &desc.impact),
        ("verify", &desc.verify),
    ] {
        if val.trim().is_empty() {
            missing.push(name);
        }
    }
    if !missing.is_empty() {
        let fields = missing.join(&tr!("、", ", "));
        return Err(tr!(
            "说明文件缺少必填字段：{fields}",
            "Description is missing required fields: {fields}"
        ));
    }

    let step_ids = collect_step_ids(graph);
    for (i, ask) in desc.asks.iter().enumerate() {
        let step = ask.step.trim();
        if step.is_empty() {
            return Err(tr!(
                "说明文件 asks[{i}] 的 step 不能为空",
                "Description asks[{i}].step cannot be empty"
            ));
        }
        if !step_ids.contains(step) {
            return Err(tr!(
                "说明文件 asks[{i}] 的 step「{step}」不在画布上",
                "Description asks[{i}].step \"{step}\" is not on the canvas"
            ));
        }
    }
    uat::validate_desc_uat(desc)?;
    Ok(())
}

fn normalize_note_file(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(tr!("file 不能为空", "file cannot be empty"));
    }
    if trimmed.contains('\0') {
        return Err(tr!(
            "file 包含非法字符：{trimmed}",
            "file contains an invalid character: {trimmed}"
        ));
    }
    let bytes = trimmed.as_bytes();
    if bytes[0] == b'/' || bytes[0] == b'\\' || (bytes.len() >= 2 && bytes[1] == b':') {
        return Err(tr!(
            "file 必须是相对仓库根路径：{trimmed}",
            "file must be relative to the repository root: {trimmed}"
        ));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(tr!(
                "file 不允许包含 .. ：{trimmed}",
                "file cannot contain ..: {trimmed}"
            ));
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err(tr!(
            "file 不能为空：{trimmed}",
            "file cannot be empty: {trimmed}"
        ));
    }
    Ok(parts.join("/"))
}

fn validate_desc_outside(
    main: &Path,
    base: &str,
    head: &str,
    notes: &[OutsideNote],
) -> Result<vibec_canvas::Outside, String> {
    let mut normalized_files = Vec::with_capacity(notes.len());
    for (i, n) in notes.iter().enumerate() {
        let idx = i + 1;
        let file = normalize_note_file(&n.file).map_err(|e| {
            let nf = &n.file;
            let nm = &n.m;
            tr!(
                "说明文件 outside 第 {idx} 条无效（file=\"{nf}\"，m=\"{nm}\"）：{e}。请填本次改动文件的相对正斜杠路径，并写明源码锚点 m 和解释 say。",
                "Description outside[{idx}] is invalid (file=\"{nf}\", m=\"{nm}\"): {e}. Use a relative forward-slash path to a changed file with source anchor m and explanation say."
            )
        })?;
        if n.m.trim().is_empty() {
            return Err(tr!(
                "说明文件 outside 第 {idx} 条（文件 {file}）的 m 不能为空。请从该文件改动段里原样复制一小段源码作为锚点 m。",
                "Description outside[{idx}] ({file}) is missing anchor m. Copy a short verbatim snippet from that changed hunk."
            ));
        }
        if n.say.trim().is_empty() {
            let nm = n.m.trim();
            return Err(tr!(
                "说明文件 outside 第 {idx} 条（文件 {file}，m=\"{nm}\"）的 say 不能为空。请用大白话写清这一段改了什么、为什么。",
                "Description outside[{idx}] ({file}, m=\"{nm}\") is missing say. Explain in plain language what this hunk does and why."
            ));
        }
        normalized_files.push(file);
    }

    let analysis = vibec_canvas::outside(main, base, head, notes)?;
    let changed_set: BTreeSet<&str> = analysis.files.iter().map(|f| f.path.as_str()).collect();
    for (i, file) in normalized_files.iter().enumerate() {
        if !changed_set.contains(file.as_str()) {
            let idx = i + 1;
            let m = notes[i].m.trim();
            return Err(tr!(
                "说明文件 outside 第 {idx} 条的文件「{file}」（m=\"{m}\"）不是这次改动的文件。请确认路径与改动清单一致，或删掉这条批注。",
                "Description outside[{idx}] references \"{file}\" (m=\"{m}\"), which did not change in this PR. Fix the path or remove the note."
            ));
        }
    }

    // 把每个文件里未落点的批注映射回 desc.outside 的原始序号。
    let mut pending_indices: BTreeMap<(&str, &str, &str), Vec<usize>> = BTreeMap::new();
    for (i, n) in notes.iter().enumerate() {
        pending_indices
            .entry((normalized_files[i].as_str(), n.m.as_str(), n.say.as_str()))
            .or_default()
            .push(i);
    }
    for f in &analysis.files {
        if let Some(bad) = f.notes.first() {
            let key = (f.path.as_str(), bad.m.as_str(), bad.say.as_str());
            let idx_text = pending_indices
                .get_mut(&key)
                .and_then(|v| {
                    if v.is_empty() {
                        None
                    } else {
                        Some(v.remove(0) + 1)
                    }
                })
                .map(|k| tr!("第 {k} 条", "#{k}"))
                .unwrap_or_else(|| tr!("某一条", "an entry"));
            let path = &f.path;
            let bm = bad.m.trim();
            return Err(tr!(
                "说明文件 outside {idx_text}（文件 {path}，m=\"{bm}\"）的锚点对不上这次的任何改动段。请从该文件新增行或删除行里原样复制一小段源码（注意不要跨到未改动的上下文行之外），或删掉这条批注。",
                "Description outside {idx_text} ({path}, m=\"{bm}\") does not match any changed hunk. Copy a short snippet from an added or removed line (without crossing into unchanged context), or remove the note."
            ));
        }
    }

    Ok(analysis)
}

fn unannotated_outside_warning(analysis: &vibec_canvas::Outside) -> Option<String> {
    let mut missing = Vec::new();
    for f in &analysis.files {
        if f.kind != "code" && f.kind != "config" {
            continue;
        }
        for h in &f.hunks {
            if h.inside.is_empty() && h.skip.is_empty() && h.say.is_empty() {
                let line = if h.new[0] > 0 { h.new[0] } else { h.old[0] };
                missing.push(format!("{}:{line}", f.path));
            }
        }
    }
    if missing.is_empty() {
        return None;
    }
    let total = missing.len();
    let shown: Vec<&str> = missing.iter().take(8).map(String::as_str).collect();
    let sep = tr!("、", ", ");
    let list = shown.join(&sep);
    let suffix = if total > 8 {
        tr!(" 等", " ...")
    } else {
        String::new()
    };
    Some(tr!(
        "画布外还有 {total} 段没写批注，用户会看到“AI 没解释”：{list}{suffix}",
        "{total} off-canvas hunk(s) have no note yet and will show as unexplained: {list}{suffix}"
    ))
}

fn collect_step_ids(graph: &Value) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    if let Some(fns) = graph.get("functions").and_then(|v| v.as_array()) {
        for f in fns {
            if let Some(steps) = f.get("steps").and_then(|v| v.as_array()) {
                collect_steps_recursive(steps, &mut set);
            }
        }
    }
    set
}

fn collect_steps_recursive(steps: &[Value], out: &mut BTreeSet<String>) {
    for s in steps {
        if let Some(id) = s.get("id").and_then(|v| v.as_str()) {
            if !id.is_empty() {
                out.insert(id.to_string());
            }
        }
        for key in ["yes", "no", "body"] {
            if let Some(arr) = s.get(key).and_then(|v| v.as_array()) {
                collect_steps_recursive(arr, out);
            }
        }
    }
}

fn extract_size(review_val: &Value) -> Size {
    let s = &review_val["review"]["size"];
    Size {
        steps: s["steps"].as_u64().unwrap_or(0),
        fns: s["fns"].as_u64().unwrap_or(0),
        files: s["files"].as_u64().unwrap_or(0),
        add: s["add"].as_u64().unwrap_or(0),
        cut: s["cut"].as_u64().unwrap_or(0),
    }
}

fn collect_step_to_fn(graph: &Value, out: &mut BTreeMap<String, String>) {
    if let Some(fns) = graph.get("functions").and_then(|v| v.as_array()) {
        for f in fns {
            let Some(fn_id) = f.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            if let Some(steps) = f.get("steps").and_then(|v| v.as_array()) {
                let mut step_ids = BTreeSet::new();
                collect_steps_recursive(steps, &mut step_ids);
                for sid in step_ids {
                    out.entry(sid).or_insert_with(|| fn_id.to_string());
                }
            }
        }
    }
}

fn prune_seen(
    main: &Path,
    seen: &mut Vec<String>,
    old_rev: &str,
    new_rev: &str,
) -> Result<(), String> {
    if seen.is_empty() || old_rev.is_empty() || old_rev == new_rev {
        return Ok(());
    }
    let rev_val = vibec_canvas::review(main, old_rev, new_rev)?;
    let changed_fns: BTreeSet<&str> = rev_val["review"]["fns"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let changed_files: BTreeSet<&str> = rev_val["review"]["files"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|entry| entry.get(0).and_then(|v| v.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let changed_steps: BTreeSet<&str> = rev_val["review"]["steps"]
        .as_object()
        .map(|obj| obj.keys().map(|k| k.as_str()).collect())
        .unwrap_or_default();

    let mut step_to_fn = BTreeMap::new();
    collect_step_to_fn(&rev_val, &mut step_to_fn);
    if let Some(before) = rev_val["review"].get("before") {
        collect_step_to_fn(before, &mut step_to_fn);
    }

    seen.retain(|item| {
        if let Some(path) = item.strip_prefix("file:") {
            !changed_files.contains(path)
        } else if let Some(fn_id) = item.strip_prefix("fn:") {
            !changed_fns.contains(fn_id)
        } else if let Some(step_id) = item.strip_prefix("step:") {
            if changed_steps.contains(step_id) {
                return false;
            }
            if let Some(fn_id) = step_to_fn.get(step_id) {
                if changed_fns.contains(fn_id.as_str()) {
                    return false;
                }
            }
            true
        } else if let Some(path) = item.strip_prefix("outside:") {
            !changed_files.contains(path)
        } else {
            !changed_fns.contains(item.as_str())
        }
    });
    Ok(())
}

fn build_merge_message(id: u64, pr: &Pr) -> String {
    let mut msg = String::new();
    msg.push_str(pr.desc.title.trim());
    msg.push_str("\n\n");
    let what = pr.desc.what.trim();
    let why = pr.desc.why.trim();
    let how = pr.desc.how.trim();
    let impact = pr.desc.impact.trim();
    let verify = pr.desc.verify.trim();
    let by = &pr.desc.by;
    let pr_n = pr.n;
    msg.push_str(&tr!("做了什么：{what}\n", "What: {what}\n"));
    msg.push_str(&tr!("为什么：{why}\n", "Why: {why}\n"));
    if !how.is_empty() {
        msg.push_str(&tr!("原理：{how}\n", "How: {how}\n"));
    }
    msg.push_str(&tr!("影响：{impact}\n", "Impact: {impact}\n"));
    msg.push_str(&tr!("怎么验证：{verify}\n", "Verification: {verify}\n"));
    if !by.is_empty() {
        msg.push_str(&tr!("谁写的：{by}\n", "By: {by}\n"));
    }
    msg.push_str(&tr!(
        "\nVibec: 需求 #{id} / PR {pr_n}",
        "\nVibec: Issue #{id} / PR {pr_n}"
    ));
    msg
}

/// 解析 Git 提交说明里的 `Vibec:` 固定标记，同时兼容中文（`需求 #1 / PR 2`）与英文（`Issue #1 / PR 2`）。
pub fn parse_vibec_trailer(message: &str) -> Option<(u64, u32)> {
    message.lines().find_map(parse_vibec_trailer_line)
}

fn parse_vibec_trailer_line(line: &str) -> Option<(u64, u32)> {
    let trimmed = line.trim();
    let rest = trimmed
        .strip_prefix("Vibec:")
        .or_else(|| trimmed.strip_prefix("vibec:"))?;
    let (left, right) = rest.split_once('/')?;
    let left = left.trim();
    let right = right.trim();
    let id_str = left
        .strip_prefix("需求")
        .or_else(|| {
            if left.len() >= 5 && left[..5].eq_ignore_ascii_case("issue") {
                Some(&left[5..])
            } else {
                None
            }
        })?
        .trim()
        .strip_prefix('#')?
        .trim();
    let pr_str = if right.len() >= 2 && right[..2].eq_ignore_ascii_case("pr") {
        right[2..].trim()
    } else {
        return None;
    };
    let id = id_str.parse::<u64>().ok()?;
    let pr_n = pr_str.parse::<u32>().ok()?;
    Some((id, pr_n))
}

pub(crate) fn format_problem(p: &Problem) -> String {
    let func = &p.func;
    let step = &p.step;
    let text = &p.text;
    match (func.is_empty(), step.is_empty()) {
        (true, true) => text.clone(),
        (false, true) => format!("[{func}] {text}"),
        (true, false) => tr!("[步骤 {step}] {text}", "[step {step}] {text}"),
        (false, false) => format!("[{func}.{step}] {text}"),
    }
}

fn short_hash(h: &str) -> &str {
    if h.len() > 8 {
        &h[..8]
    } else {
        h
    }
}

pub(crate) fn load_issue_for_cli(root: &Path, id: u64) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    store::load_issue(&main, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract_placeholders(template: &str) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            let after = &rest[start + 2..];
            if let Some(end) = after.find("}}") {
                set.insert(after[..end].to_string());
                rest = &after[end + 2..];
            } else {
                break;
            }
        }
        set
    }

    fn extract_heading_levels(md: &str) -> Vec<usize> {
        let mut levels = Vec::new();
        let mut in_fence = false;
        for line in md.lines() {
            if line.trim_start().starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if !in_fence {
                let hashes = line.bytes().take_while(|&b| b == b'#').count();
                if hashes > 0 && line.as_bytes().get(hashes) == Some(&b' ') {
                    levels.push(hashes);
                }
            }
        }
        levels
    }

    fn has_cjk(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c as u32,
                0x3000..=0x303F
                    | 0x3040..=0x30FF
                    | 0x4E00..=0x9FFF
                    | 0xAC00..=0xD7AF
                    | 0xFF00..=0xFFEF
            )
        })
    }

    #[test]
    fn docs_and_prompts_match_placeholders_headings_and_language() {
        let pairs = [
            ("guide", GUIDE_MD_ZH, GUIDE_MD_EN),
            ("issue", PROMPT_ISSUE_ZH, PROMPT_ISSUE_EN),
            ("fix", PROMPT_FIX_ZH, PROMPT_FIX_EN),
            ("draw", PROMPT_DRAW_ZH, PROMPT_DRAW_EN),
            ("uat", PROMPT_UAT_ZH, PROMPT_UAT_EN),
        ];
        for (name, zh, en) in pairs {
            assert_eq!(
                extract_placeholders(zh),
                extract_placeholders(en),
                "placeholder mismatch in {name}"
            );
            assert_eq!(
                extract_heading_levels(zh),
                extract_heading_levels(en),
                "heading structure mismatch in {name}"
            );
            assert!(!has_cjk(en), "English doc {name} contains CJK characters");
        }
    }

    #[test]
    fn parses_bilingual_vibec_trailers_in_multiline_commit_messages() {
        let zh_msg = "标题\n\n做了什么：改了逻辑\n\nVibec: 需求 #12 / PR 3\n";
        assert_eq!(parse_vibec_trailer(zh_msg), Some((12, 3)));

        let en_msg = "Title\n\nWhat: Updated logic\n\nVibec: Issue #12 / PR 3\n";
        assert_eq!(parse_vibec_trailer(en_msg), Some((12, 3)));

        let case_msg = "Summary\n\nvibec:   issue #7 / pr 2  ";
        assert_eq!(parse_vibec_trailer(case_msg), Some((7, 2)));

        assert_eq!(parse_vibec_trailer("Regular commit\n\nNo trailer"), None);
    }
}
