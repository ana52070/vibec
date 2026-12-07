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
    /// 读取 issue、PR、UAT 与 Git 树总览
    State {
        #[arg(long)]
        json: bool,
    },
    /// 从标准输入读取动作 JSON（界面共用协议）
    Act {
        #[arg(long)]
        json: bool,
    },
    /// 生成本轮 AI 提示词
    Prompt {
        #[arg(long, value_delimiter = ',')]
        issues: Vec<u32>,
        #[arg(long, value_delimiter = ',')]
        comments: Vec<String>,
        #[arg(long, default_value = "")]
        extra: String,
        #[arg(long)]
        json: bool,
    },
    /// 写入最终 PR 功能汇总，输入 JSON 字符串或 {summary}
    Summary {
        issue_id: u32,
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// 用户动作：合并最终 PR
    MergeFinal { issue_id: u32 },
    /// 将主干同步进 feat
    Sync { issue_id: u32 },
    /// 按登记时的提交返回 PR 函数改动
    Changes { pr_id: String },
    /// 读取登记时的文件新旧源码
    File { pr_id: String, rel: String },
    /// 保存验收图片，stdin JSON 为 {name,dataBase64}
    SaveImage { issue_id: u32 },
    /// 读取验收图片，返回 data URL
    Image { issue_id: u32, name: String },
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
    },
    /// 列出全部需求
    List {
        #[arg(long)]
        json: bool,
    },
    /// 用户动作：取消需求并清理分支
    Cancel { id: u32 },
}
#[derive(Subcommand)]
pub enum PrCmd {
    /// 登记真实 PR 分支；同一分支更新原 PR，stdin 或 --file 读取五段说明和 replies
    Submit {
        #[arg(long)]
        issue: u32,
        #[arg(long)]
        branch: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        stack_on: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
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
    },
}
#[derive(Subcommand)]
pub enum UatCmd {
    /// 写入教程：stdin 或 --file JSON 数组，或 {steps:[...]}
    Tutorial {
        issue_id: u32,
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// 用户动作：提交报告，stdin 或 --file JSON 为 {verdict,steps,commit}
    Submit {
        issue_id: u32,
        #[arg(long)]
        file: Option<PathBuf>,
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
fn act(root: &Path, v: Value) -> Result<()> {
    let st = flow::act(root, v)?;
    for w in &st.warnings {
        eprintln!("警告：{w}");
    }
    print(st)
}
pub fn run_loop(root: &Path, cmd: LoopCmd) -> Result<()> {
    match cmd {
        LoopCmd::State { json: _ } => print(flow::state(root)?),
        LoopCmd::Act { json: _ } => act(root, input(None)?),
        LoopCmd::Prompt {
            issues,
            comments,
            extra,
            json,
        } => {
            let text = flow::build_prompt(root, issues, comments, extra)?;
            if json {
                print(text)
            } else {
                println!("{text}");
                Ok(())
            }
        }
        LoopCmd::Summary { issue_id, file } => {
            let v = input(file)?;
            let summary = v
                .as_str()
                .or_else(|| v.get("summary").and_then(Value::as_str))
                .context("需要 summary 字符串")?;
            act(
                root,
                json!({"type":"set_final_summary","issueId":issue_id,"summary":summary}),
            )
        }
        LoopCmd::MergeFinal { issue_id } => {
            act(root, json!({"type":"merge_final","issueId":issue_id}))
        }
        LoopCmd::Sync { issue_id } => act(root, json!({"type":"sync_main","issueId":issue_id})),
        LoopCmd::Changes { pr_id } => print(flow::pr_changes(root, &pr_id)?),
        LoopCmd::File { pr_id, rel } => print(flow::pr_file(root, &pr_id, &rel)?),
        LoopCmd::SaveImage { issue_id } => {
            let v = input(None)?;
            print(flow::save_image(
                root,
                issue_id,
                v["name"].as_str().context("需要 name")?,
                v["dataBase64"].as_str().context("需要 dataBase64")?,
            )?)
        }
        LoopCmd::Image { issue_id, name } => print(flow::read_image(root, issue_id, &name)?),
    }
}
pub fn run_issue(root: &Path, cmd: IssueCmd) -> Result<()> {
    match cmd {
        IssueCmd::New { title, body, slug } => act(
            root,
            json!({"type":"create_issue","title":title,"body":body.unwrap_or_default(),"slug":slug.unwrap_or_default()}),
        ),
        IssueCmd::List { json: _ } => print(flow::state(root)?.issues),
        IssueCmd::Cancel { id } => act(root, json!({"type":"cancel_issue","issueId":id})),
    }
}
pub fn run_pr(root: &Path, cmd: PrCmd) -> Result<()> {
    match cmd {
        PrCmd::Submit {
            issue,
            branch,
            title,
            stack_on,
            file,
        } => {
            let mut v = input(file)?;
            if !v.is_object() {
                anyhow::bail!("PR 说明应为 JSON 对象");
            }
            v["type"] = json!("submit_pr");
            v["issueId"] = json!(issue);
            v["branch"] = json!(branch);
            v["title"] = json!(title);
            if stack_on.is_some() {
                v["stackOn"] = json!(stack_on);
            }
            act(root, v)
        }
        PrCmd::List { issue, json: _ } => print(
            flow::state(root)?
                .prs
                .into_iter()
                .filter(|p| issue.is_none_or(|id| id == p.issue_id))
                .collect::<Vec<_>>(),
        ),
        PrCmd::Show { pr_id, json: _ } => print(
            flow::state(root)?
                .prs
                .into_iter()
                .find(|p| p.id == pr_id)
                .context("找不到 PR")?,
        ),
        PrCmd::Merge {
            pr_id,
            stack,
            expected_head,
            expected_heads,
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
            act(root, action)
        }
        PrCmd::RequestChanges {
            pr_id,
            text,
            file,
            line,
            fn_name,
        } => act(
            root,
            json!({"type":"request_changes","prId":pr_id,"text":text,"file":file,"line":line,"fnName":fn_name}),
        ),
        PrCmd::Comment {
            pr_id,
            text,
            file,
            line,
            fn_name,
        } => act(
            root,
            json!({"type":"add_comment","prId":pr_id,"text":text,"file":file,"line":line,"fnName":fn_name}),
        ),
    }
}
pub fn run_uat(root: &Path, cmd: UatCmd) -> Result<()> {
    match cmd {
        UatCmd::Tutorial { issue_id, file } => {
            let v = input(file)?;
            let steps = if v.is_array() { v } else { v["steps"].clone() };
            act(
                root,
                json!({"type":"set_tutorial","issueId":issue_id,"steps":steps}),
            )
        }
        UatCmd::Submit { issue_id, file } => {
            let mut v = input(file)?;
            v["type"] = json!("submit_uat");
            v["issueId"] = json!(issue_id);
            act(root, v)
        }
    }
}
