//! 协作循环命令，所有写入经 flow 的锁与原子存储。
use anyhow::{Context, Result};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
};
use vibec_core::flow;
#[derive(Subcommand)]
pub enum LoopCmd {
    /// 只读预览初始化，stdin JSON 为 {gitignoreText?:string}
    InitPreview { #[arg(long)] json: bool },
    /// 确认初始提交，stdin JSON 为 {gitignoreText,message,previewFingerprint}
    InitRepo { #[arg(long)] json: bool },
    /// 读取 issue、PR、UAT 与 Git 树总览
    State {
        #[arg(long)]
        json: bool,
        /// JSON 输出省略 Git 树
        #[arg(long, requires = "json")]
        no_graph: bool,
    },
    /// 从标准输入读取动作 JSON：save_drafts {drafts}、create_issue {title,needs}、append_needs {issueId,needs} 等（界面共用协议）
    Act {
        #[arg(long)]
        json: bool,
    },
    /// 生成本轮 AI 提示词
    Prompt {
        #[arg(long)]
        /// 补写说明范围 JSON：{fnIds?:[],allMissing?:bool,stale?:bool}，按 skill 写 annotations.json，不走 PR
        annotate: Option<String>,
        #[arg(long, value_delimiter = ',')]
        issues: Vec<u32>,
        #[arg(long, value_delimiter = ',')]
        comments: Vec<String>,
        #[arg(long, default_value = "")]
        extra: String,
        #[arg(long)]
        include_drafts: bool,
        #[arg(long)]
        json: bool,
    },
    /// 写入最终 PR 功能汇总，输入 JSON 字符串或 {summary}（支持 Markdown 分点排版）
    Summary {
        #[arg(long)]
        agent: Option<String>,
        issue_id: u32,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// 用户动作：合并最终 PR
    MergeFinal {
        issue_id: u32,
        #[arg(long)]
        json: bool,
    },
    /// 将主干同步进 feat
    Sync {
        issue_id: u32,
        #[arg(long)]
        json: bool,
    },
    /// 按登记时的提交返回 PR 函数改动
    Changes {
        pr_id: String,
        #[arg(long)]
        json: bool,
    },
    /// 读取登记提交的只读画布
    Canvas { pr_id: String, side: String },
    /// 读取画布所选提交的函数步骤
    CanvasBlocks { pr_id: String, side: String, fn_id: String, commit: String },
    /// 读取登记时的文件新旧源码
    File {
        pr_id: String,
        rel: String,
        #[arg(long)]
        json: bool,
    },
    /// 保存验收图片，stdin JSON 为 {name,dataBase64}
    SaveImage {
        issue_id: u32,
        #[arg(long)]
        json: bool,
    },
    /// 读取验收图片，返回 data URL
    Image {
        issue_id: u32,
        name: String,
        #[arg(long)]
        json: bool,
    },
}
#[derive(Subcommand)]
pub enum IssueCmd {
    /// 新建需求并自动开 feat 分支
    New {
        title: String,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        slug: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// 列出全部需求
    List {
        #[arg(long)]
        json: bool,
    },
    /// 用户动作：取消需求并清理分支
    Cancel {
        id: u32,
        #[arg(long)]
        json: bool,
    },
}
#[derive(Subcommand)]
pub enum PrCmd {
    /// 登记真实 PR 分支；同一分支更新原 PR，stdin 或 --file 读取五段 Markdown 说明、replies 与 fulfills:[needId,...]
    Submit {
        #[arg(long)]
        issue: u32,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        branch: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        stack_on: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// 列出小 PR
    List {
        #[arg(long)]
        issue: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// 显示小 PR、评论与自动检查证据
    Show {
        pr_id: String,
        #[arg(long)]
        json: bool,
    },
    /// 用户动作：合并小 PR（--stack 合并到该 PR 的整摞）
    Merge {
        pr_id: String,
        #[arg(long)]
        stack: bool,
        #[arg(long)]
        expected_head: Option<String>,
        #[arg(long)]
        expected_heads: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// 用户动作：评论打回
    RequestChanges {
        pr_id: String,
        #[arg(long)]
        text: String,
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        line: Option<u32>,
        #[arg(long)]
        fn_name: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// 添加评论
    Comment {
        pr_id: String,
        text: String,
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        line: Option<u32>,
        #[arg(long)]
        fn_name: Option<String>,
        #[arg(long)]
        json: bool,
    },
}
#[derive(Subcommand)]
pub enum UatCmd {
    /// 写入轻量验收行为清单（建议 2–4 条、上限 6 条）：stdin 或 --file JSON 数组或 {steps:[{do,expect,fail?,source?}]}，支持 Markdown
    Tutorial {
        #[arg(long)]
        agent: Option<String>,
        issue_id: u32,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// 用户动作：提交报告，stdin 或 --file JSON 为 {verdict,steps,commit}
    Submit {
        issue_id: u32,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
}
fn input(file: Option<PathBuf>) -> Result<Value> {
    let text = if let Some(file) = file {
        std::fs::read_to_string(file)?
    } else {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        s
    };
    Ok(serde_json::from_str(text.trim_start_matches('\u{feff}')).context("输入应为 UTF-8 JSON")?)
}
fn print(v: impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&v)?);
    Ok(())
}
fn act(root: &Path, v: Value, json: bool) -> Result<()> {
    let st = flow::act(root, v.clone())?;
    if json {
        return print(st);
    }
    let issue_id = v["issueId"].as_u64();
    let pr_id = v["prId"].as_str().unwrap_or("");
    let message = match v["type"].as_str().unwrap_or("") {
        "create_issue" => st
            .issues
            .iter()
            .max_by_key(|i| i.id)
            .map(|i| {
                format!(
                    "已新建 issue #{}：{}\n分支：{}",
                    i.id,
                    one_line(&i.title),
                    i.branch
                )
            })
            .unwrap_or_default(),
        "submit_pr" => st
            .prs
            .iter()
            .find(|p| Some(p.branch.as_str()) == v["branch"].as_str())
            .map(|p| {
                format!(
                    "已登记 PR {}：{}\n分支：{} · head {}",
                    p.id,
                    one_line(&p.title),
                    p.branch,
                    p.head
                )
            })
            .unwrap_or_default(),
        "cancel_issue" => format!("已取消 issue #{}", issue_id.unwrap_or_default()),
        "merge_pr" | "merge_stack" => format!("已合并 PR {pr_id} 到 feat"),
        "request_changes" => format!("已打回 PR {pr_id}，评论已保存"),
        "add_comment" => format!("已为 PR {pr_id} 添加评论"),
        "resolve_comment" => format!("已处理 PR {pr_id} 的评论"),
        "set_tutorial" | "add_tutorial_step" => {
            format!("已保存 issue #{} 的验收教程", issue_id.unwrap_or_default())
        }
        "submit_uat" => format!("已提交 issue #{} 的验收报告", issue_id.unwrap_or_default()),
        "set_final_summary" => format!("已保存 issue #{} 的功能汇总", issue_id.unwrap_or_default()),
        "sync_main" => format!(
            "已将主干同步到 issue #{} 的 feat 分支",
            issue_id.unwrap_or_default()
        ),
        "merge_final" => format!(
            "已合并 issue #{} 到主干并关闭",
            issue_id.unwrap_or_default()
        ),
        _ => "循环操作已完成".into(),
    };
    println!("{message}");
    warnings(&st);
    Ok(())
}
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn warnings(st: &flow::FlowState) {
    for w in &st.warnings {
        println!("警告：{w}");
    }
}
fn pr_status(p: &flow::SmallPr) -> &str {
    if p.blocked {
        "被阻塞"
    } else {
        match p.status.as_str() {
            "merged" => "已合并",
            "changes_requested" => "已打回",
            _ => "待审",
        }
    }
}
fn issue_status(i: &flow::Issue, st: &flow::FlowState) -> &'static str {
    match i.status.as_str() {
        "closed" => return "已完成",
        "cancelled" => return "已取消",
        _ => {}
    }
    if st
        .prs
        .iter()
        .any(|p| p.issue_id == i.id && p.status == "changes_requested")
    {
        return "有打回";
    }
    if st
        .prs
        .iter()
        .any(|p| p.issue_id == i.id && p.status != "merged")
    {
        return "待审";
    }
    if !st.prs.iter().any(|p| p.issue_id == i.id) {
        return "等 AI 交活";
    }
    if i.needs_sync {
        return "待同步主干";
    }
    if i.needs_tutorial {
        return "待写教程";
    }
    if st.uats.iter().any(|u| {
        u.issue_id == i.id && u.valid && u.report.as_ref().is_some_and(|r| r.verdict == "fail")
    }) {
        return "验收不过";
    }
    "待验收"
}
fn next_step(i: &flow::Issue, st: &flow::FlowState) -> &'static str {
    if i.status != "closed"
        && i.status != "cancelled"
        && st
            .prs
            .iter()
            .any(|p| p.issue_id == i.id && p.comments.iter().any(|c| !c.resolved))
    {
        return "先回应未处理评论，修复后重新登记 PR";
    }
    if issue_status(i, st) == "待验收"
        && st.uats.iter().any(|u| {
            u.issue_id == i.id && u.valid && u.report.as_ref().is_some_and(|r| r.verdict == "pass")
        })
    {
        return "验收已通过，由用户合并最终 PR";
    }
    match issue_status(i, st) {
        "已完成" | "已取消" => "无需操作",
        "有打回" => "先回应未处理评论，修复后重新登记 PR",
        "待审" => "由用户审阅并合并小 PR",
        "待同步主干" => "先同步主干到 feat，再验证并补齐汇总与教程",
        "待写教程" => "编写功能汇总与验收教程",
        "待验收" => "由用户按当前 feat 版本验收，通过后合并到主干",
        "验收不过" => "阅读验收报告，在同一 feat 下提交修复 PR",
        _ => "在独立 worktree 创建 PR 分支，完成后运行 pr submit",
    }
}
fn pr_line(p: &flow::SmallPr) -> String {
    let pending = p.comments.iter().filter(|c| !c.resolved).count();
    format!(
        "PR {} · {} · {} · 未处理评论 {}",
        p.id,
        pr_status(p),
        one_line(&p.title),
        pending
    )
}
fn state_summary(st: &flow::FlowState) {
    if !st.is_repo {
        println!("当前工程尚未初始化 Git，先创建仓库并提交代码。");
        return;
    }
    if st.issues.is_empty() {
        println!("暂无 issue，下一步：运行 vibec issue new <标题> 创建需求。");
    }
    for i in &st.issues {
        println!(
            "#{} {} · {} · {}",
            i.id,
            one_line(&i.title),
            issue_status(i, st),
            i.branch
        );
        for p in st.prs.iter().filter(|p| p.issue_id == i.id) {
            println!("  {}", pr_line(p));
        }
        println!("  下一步：{}", next_step(i, st));
    }
    let pending = st
        .prs
        .iter()
        .flat_map(|p| &p.comments)
        .filter(|c| !c.resolved)
        .count();
    println!("未处理评论 {pending}");
    warnings(st);
}
fn show_pr(p: &flow::SmallPr, st: &flow::FlowState) {
    println!("{}", pr_line(p));
    let target = st
        .issues
        .iter()
        .find(|i| i.id == p.issue_id)
        .map(|i| i.branch.as_str())
        .unwrap_or("feat");
    println!(
        "分支：{} → {}\nhead：{}\n基点：{}",
        p.branch, target, p.head, p.base_commit
    );
    if let Some(base) = &p.stack_on {
        println!("叠栈基于 PR {base}");
    }
    for (label, text) in [
        ("① 改了什么", &p.sections.what),
        ("② 为什么这么改", &p.sections.why),
        ("③ 用到的原理", &p.sections.principle),
        ("④ 影响哪儿", &p.sections.impact),
        ("⑤ 怎么验证的", &p.sections.verify),
    ] {
        println!("\n{label}\n{text}");
    }
    println!("\n未处理评论：");
    if p.comments.iter().all(|c| c.resolved) {
        println!("无");
    }
    for c in p.comments.iter().filter(|c| !c.resolved) {
        let mut anchor = c.file.clone().unwrap_or_default();
        if let Some(line) = c.line {
            anchor.push_str(&format!(":{line}"));
        }
        if let Some(name) = &c.fn_name {
            anchor.push_str(&format!(" · {name}"));
        }
        println!("[{}] {} · {}：{}", c.id, anchor, c.author, c.text);
        for r in &c.replies {
            println!("  回复：{}", r.text);
        }
    }
    match p.check_findings {
        Some(n) => println!("\n检查 {n} 个问题"),
        None => println!("\n检查未完成"),
    }
    for detail in &p.check_details {
        println!("  {detail}");
    }
}
pub fn run_loop(root: &Path, cmd: LoopCmd) -> Result<()> {
    match cmd {
        LoopCmd::InitPreview { json: _ } => {
            let v = input(None)?;
            let text = v.get("gitignoreText").filter(|s| !s.is_null()).map(|s| s.as_str().context("gitignoreText 必须是字符串")).transpose()?;
            print(flow::init_preview(root, text)?)
        }
        LoopCmd::InitRepo { json: _ } => {
            let v = input(None)?;
            print(flow::init_repo_checked(root, v["gitignoreText"].as_str().context("需要 gitignoreText")?, v["message"].as_str().context("需要 message")?, v["previewFingerprint"].as_str().context("需要先预览并传入 previewFingerprint")?)?)
        }
        LoopCmd::State { json, no_graph } => {
            let st = flow::state(root)?;
            if json {
                let mut value = serde_json::to_value(st)?;
                if no_graph {
                    value.as_object_mut().unwrap().remove("graph");
                }
                print(value)
            } else {
                state_summary(&st);
                Ok(())
            }
        }
        LoopCmd::Act { json } => act(root, input(None)?, json),
        LoopCmd::Prompt {
            annotate,
            issues,
            comments,
            extra,
            include_drafts,
            json,
        } => {
            let text = flow::build_prompt_full(
                root,
                issues,
                comments,
                extra,
                annotate.map(|s| serde_json::from_str(&s)).transpose()?,
                include_drafts,
            )?;
            if json {
                print(text)
            } else {
                println!("{text}");
                Ok(())
            }
        }
        LoopCmd::Summary {
            agent,
            issue_id,
            file,
            json,
        } => {
            let v = input(file)?;
            let summary = v
                .as_str()
                .or_else(|| v.get("summary").and_then(Value::as_str))
                .context("需要 summary 字符串")?;
            act(
                root,
                json!({"type":"set_final_summary","issueId":issue_id,"summary":summary,"agent":agent.or_else(|| v.get("agent").and_then(Value::as_str).map(String::from))}),
                json,
            )
        }
        LoopCmd::MergeFinal { issue_id, json } => {
            act(root, json!({"type":"merge_final","issueId":issue_id}), json)
        }
        LoopCmd::Sync { issue_id, json } => {
            act(root, json!({"type":"sync_main","issueId":issue_id}), json)
        }
        LoopCmd::Changes { pr_id, json } => {
            let changes = flow::pr_changes(root, &pr_id)?;
            if json {
                print(changes)
            } else {
                println!(
                    "PR {pr_id} · {} 个文件 · {} 个函数改动",
                    changes.files.len(),
                    changes.functions.len()
                );
                for f in changes.functions {
                    println!(
                        "{} · {}:{} · {:?}",
                        f.name,
                        f.file,
                        f.line.or(f.old_line).unwrap_or(1),
                        f.kind
                    );
                }
                Ok(())
            }
        }
        LoopCmd::Canvas { pr_id, side } => {
            println!("{}", serde_json::to_string(&flow::pr_canvas(root, &pr_id, &side)?)?);
            Ok(())
        }
        LoopCmd::CanvasBlocks { pr_id, side, fn_id, commit } => {
            println!("{}", serde_json::to_string(&flow::pr_canvas_blocks(root, &pr_id, &side, &fn_id, &commit)?)?);
            Ok(())
        }
        LoopCmd::File { pr_id, rel, json } => {
            let file = flow::pr_file(root, &pr_id, &rel)?;
            if json {
                print(file)
            } else {
                println!(
                    "PR {pr_id} · {rel}\n基点：{}\nhead：{}\n完整新旧源码：追加 --json 查看",
                    file.base_commit, file.head
                );
                Ok(())
            }
        }
        LoopCmd::SaveImage { issue_id, json } => {
            let v = input(None)?;
            let name = flow::save_image(
                root,
                issue_id,
                v["name"].as_str().context("需要 name")?,
                v["dataBase64"].as_str().context("需要 dataBase64")?,
            )?;
            if json {
                print(name)
            } else {
                println!("已保存验收图片：{name}");
                Ok(())
            }
        }
        LoopCmd::Image {
            issue_id,
            name,
            json,
        } => {
            let data = flow::read_image(root, issue_id, &name)?;
            if json {
                print(data)
            } else {
                println!("{data}");
                Ok(())
            }
        }
    }
}
pub fn run_issue(root: &Path, cmd: IssueCmd) -> Result<()> {
    match cmd {
        IssueCmd::New {
            title,
            body,
            slug,
            json,
        } => act(
            root,
            json!({"type":"create_issue","title":title,"body":body.unwrap_or_default(),"slug":slug.unwrap_or_default()}),
            json,
        ),
        IssueCmd::List { json } => {
            let st = flow::state(root)?;
            if json {
                print(st.issues)
            } else {
                state_summary(&st);
                Ok(())
            }
        }
        IssueCmd::Cancel { id, json } => {
            act(root, json!({"type":"cancel_issue","issueId":id}), json)
        }
    }
}
pub fn run_pr(root: &Path, cmd: PrCmd) -> Result<()> {
    match cmd {
        PrCmd::Submit {
            agent,
            issue,
            branch,
            title,
            stack_on,
            file,
            json,
        } => {
            let mut v = input(file)?;
            if !v.is_object() {
                anyhow::bail!("PR 说明应为 JSON 对象");
            }
            if let Some(agent) = agent { v["agent"] = json!(agent); }
            v["type"] = json!("submit_pr");
            v["issueId"] = json!(issue);
            v["branch"] = json!(branch);
            v["title"] = json!(title);
            if stack_on.is_some() {
                v["stackOn"] = json!(stack_on);
            }
            act(root, v, json)
        }
        PrCmd::List { issue, json } => {
            let prs = flow::state(root)?
                .prs
                .into_iter()
                .filter(|p| issue.is_none_or(|id| id == p.issue_id))
                .collect::<Vec<_>>();
            if json {
                print(prs)
            } else {
                if prs.is_empty() {
                    println!("暂无小 PR");
                }
                for p in prs {
                    println!("#{} · {} · {}", p.issue_id, pr_line(&p), p.branch);
                }
                Ok(())
            }
        }
        PrCmd::Show { pr_id, json } => {
            let st = flow::state(root)?;
            let pr = st.prs.iter().find(|p| p.id == pr_id).context("找不到 PR")?;
            if json {
                print(pr)
            } else {
                show_pr(pr, &st);
                Ok(())
            }
        }
        PrCmd::Merge {
            pr_id,
            stack,
            expected_head,
            expected_heads,
            json,
        } => {
            let st = flow::state(root)?;
            let pr = st.prs.iter().find(|p| p.id == pr_id).context("找不到 PR")?;
            let action = if stack {
                let heads = if let Some(text) = expected_heads {
                    serde_json::from_str::<Value>(&text)?
                } else {
                    json!(
                        st.prs
                            .iter()
                            .map(|p| (p.id.clone(), p.head.clone()))
                            .collect::<std::collections::BTreeMap<_, _>>()
                    )
                };
                json!({"type":"merge_stack","prId":pr_id,"expectedHeads":heads})
            } else {
                json!({"type":"merge_pr","prId":pr_id,"expectedHead":expected_head.unwrap_or_else(||pr.head.clone())})
            };
            act(root, action, json)
        }
        PrCmd::RequestChanges {
            pr_id,
            text,
            file,
            line,
            fn_name,
            json,
        } => act(
            root,
            json!({"type":"request_changes","prId":pr_id,"text":text,"file":file,"line":line,"fnName":fn_name}),
            json,
        ),
        PrCmd::Comment {
            pr_id,
            text,
            file,
            line,
            fn_name,
            json,
        } => act(
            root,
            json!({"type":"add_comment","prId":pr_id,"text":text,"file":file,"line":line,"fnName":fn_name}),
            json,
        ),
    }
}
pub fn run_uat(root: &Path, cmd: UatCmd) -> Result<()> {
    match cmd {
        UatCmd::Tutorial {
            agent,
            issue_id,
            file,
            json,
        } => {
            let v = input(file)?;
            let agent = agent.or_else(|| v.get("agent").and_then(Value::as_str).map(String::from));
            let steps = if v.is_array() { v } else { v["steps"].clone() };
            act(
                root,
                json!({"type":"set_tutorial","issueId":issue_id,"steps":steps,"agent":agent}),
                json,
            )
        }
        UatCmd::Submit {
            issue_id,
            file,
            json,
        } => {
            let mut v = input(file)?;
            v["type"] = json!("submit_uat");
            v["issueId"] = json!(issue_id);
            act(root, v, json)
        }
    }
}
