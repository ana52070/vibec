//! vibec CLI —— 给任意 harness（Claude Code / Codex / …）用的接口。
//! 典型循环：`vibec stale` 列出待写说明的函数 → `vibec show <id>` 读代码 → `vibec annotate` 写回白话。

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::io::Read;
use std::path::PathBuf;
use vibec_core::{AnnotateInput, Project, Status};

#[derive(Parser)]
#[command(name = "vibec", version, about = "vibec：代码 ⇄ 画布 映射工具的命令行接口")]
struct Cli {
    /// 工程根目录（默认当前目录）
    #[arg(short = 'C', long = "dir", global = true, default_value = ".")]
    dir: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 查看画布变更单；默认列出待发送和已发送条目
    #[command(help_template = "{about-with-newline}\n用法：{usage}\n\n选项：\n{options}", disable_help_flag = true)]
    Requests {
        /// 显示帮助
        #[arg(short = 'h', long, action = clap::ArgAction::Help)]
        help: Option<bool>,
        /// 输出 JSON
        #[arg(long)]
        json: bool,
        /// 包含已完成和已删除条目
        #[arg(long)]
        all: bool,
        /// 将指定 ID 标为完成
        #[arg(long)]
        done: Option<String>,
        /// 完成说明（与 --done 一起使用）
        #[arg(long, requires = "done")]
        note: Option<String>,
        /// 从标准输入读取按 ID 合并的字段补丁（供画布使用）
        #[arg(long, hide = true, conflicts_with = "done")]
        merge: bool,
    },
    /// 列出全部工程符号（包括库头文件），可按前缀过滤
    Symbols {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        prefix: Option<String>,
        #[arg(long, default_value_t = 200000)]
        limit: usize,
    },
    /// 文件暂存状态
    GitStatus {
        #[arg(long)]
        json: bool,
    },
    /// 暂存工程内相对路径
    Stage { #[arg(required = true, num_args = 1..)] paths: Vec<String> },
    /// 取消暂存工程内相对路径
    Unstage { #[arg(required = true, num_args = 1..)] paths: Vec<String> },
    /// 手动提交暂存区
    Commit { #[arg(short = 'm', long)] message: String },
    /// 查询分析范围，或手动标记库代码
    Scope {
        #[arg(long)]
        json: bool,
        #[arg(long, conflicts_with = "unset_library")]
        set_library: Option<String>,
        #[arg(long)]
        unset_library: Option<String>,
    },
    /// 读取源码，可指定编码重新打开
    ReadFile {
        rel: String,
        #[arg(long)]
        encoding: Option<vibec_core::text::Enc>,
        #[arg(long)]
        json: bool,
    },
    /// 从 UTF-8 标准输入读取内容，按指定编码保存源码
    WriteFile {
        rel: String,
        #[arg(long, default_value = "utf-8")]
        encoding: vibec_core::text::Enc,
        #[arg(long)]
        expected_mtime: Option<u64>,
    },
    /// 列出用户已回答、等待 AI 处理的问题
    Answers {
        #[arg(long)]
        json: bool,
    },
    /// 全工程文本搜索，输出 JSON
    Grep {
        query: String,
        #[arg(long = "case")]
        case_sensitive: bool,
        #[arg(long = "word")]
        whole_word: bool,
        #[arg(long)]
        regex: bool,
        #[arg(long)]
        include: Option<String>,
        #[arg(long)]
        all: bool,
        /// 最多返回多少个命中
        #[arg(long, default_value_t = 2000)]
        max_results: usize,
    },
    /// 文件工作区行标记（JSON 输出）
    FileChanges { rel: String },
    /// 工程概览：模块、线程、说明覆盖率
    Map {
        #[arg(long)]
        json: bool,
    },
    /// 列出缺说明或说明已过期的函数（按重要程度排序）
    Stale {
        /// 最多列出几个
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
        /// 少于这么多行的函数不要求写说明（过期的仍会列出）
        #[arg(long, default_value_t = 4)]
        min_lines: u32,
        #[arg(long)]
        json: bool,
    },
    /// 查看一个函数：代码、调用关系、当前说明
    Show {
        /// 函数 ID（如 src/main.cpp#main），或唯一的限定名/短名
        id: String,
        /// 不打印源码
        #[arg(long)]
        no_code: bool,
    },
    /// 写入白话说明。从 stdin 或 --file 读 JSON：{"functions":[{"id","summary","steps":[],"note","review":[]}],"flows":[{"from","to","label"}]}
    Annotate {
        #[arg(short, long)]
        file: Option<PathBuf>,
    },
    /// 函数体积木（判断/循环/调用块），给块写白话标签时用
    Blocks {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// 删除已不存在函数的说明
    Prune,
    /// 审阅上次完成以来的函数改动及 AI 审阅要点
    Review {
        /// 将当前工作区设为新审阅基准（由用户确认完成时使用）
        #[arg(long)]
        mark: bool,
        /// 读取审阅基准信息
        #[arg(long, conflicts_with = "mark")]
        info: bool,
        #[arg(long)]
        json: bool,
    },
    /// Git 改动涉及的函数（review / worktree / branch / 提交 SHA）
    Changes {
        #[arg(default_value = "worktree")]
        target: String,
        #[arg(long)]
        json: bool,
    },
    /// git 概况（分支、主线、未提交文件数、提交列表），JSON 输出
    #[command(name = "git-info")]
    GitInfo {
        /// 查看哪个分支的提交（默认 HEAD）
        #[arg(long = "ref")]
        log_ref: Option<String>,
        #[arg(long)]
        author: Option<String>,
    },
    /// 运行确定性代码检查（FreeRTOS / 并发等事实级规则）
    Check {
        #[arg(long)]
        json: bool,
    },
    /// 生成 .vibec/config.json（include/exclude）
    Init {
        /// 只扫描这些目录，可多次指定
        #[arg(long)]
        include: Vec<String>,
    },
    /// 查看或设置函数负责清单（读懂 / 审过 / 实机验证）
    Owner {
        /// 输出 JSON
        #[arg(long, global = true)]
        json: bool,
        /// 仅读取原始 ownership.json 存储
        #[arg(long, hide = true)]
        store: bool,
        #[command(subcommand)]
        action: Option<OwnerCmd>,
    },
    /// V2 协作 loop：issue / 小 PR / UAT（状态在 .vibec/ 里，代码在 git 分支上）
    Flow {
        #[command(subcommand)]
        action: FlowCmd,
    },
}

#[derive(Subcommand)]
enum FlowCmd {
    /// 打印当前 loop 状态（issue / 小 PR / UAT / Git 树）
    State {
        #[arg(long)]
        json: bool,
    },
    /// 执行一个动作：动作 JSON 从 stdin 读（{"type":"create_issue",...}），打印动作后的新状态
    Act {
        #[arg(long)]
        json: bool,
    },
    /// 生成一轮提示词：stdin 读 {"issueIds":[],"commentPrIds":[],"extra":""}，打印 {"prompt":"..."}
    Prompt {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum OwnerCmd {
    /// 设置函数负责等级（0 未确认 / 1 读懂 / 2 审过 / 3 实机验证；仅用户/脚本使用，AI 不得调用）
    Set {
        /// 函数 ID（如 src/main.cpp#main），或唯一的限定名/短名
        id: String,
        /// 等级：0/1/2/3 或 未确认/读懂/审过/实机验证
        level: String,
        /// 验证记录或说明（等级 3 实机验证时必填）
        #[arg(long)]
        note: Option<String>,
        /// 可选关联命令（如测试命令）
        #[arg(long)]
        command: Option<String>,
        /// 直接指定函数哈希（供预览中间件使用）
        #[arg(long, hide = true)]
        hash: Option<String>,
    },
}

fn main() {
    if let Err(e) = run() {
        eprintln!("错误：{e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod request_cli_tests {
    use super::*;
    #[test]
    fn requests_without_help_supports_listing_json_done_and_merge() {
        for args in [vec!["vibec", "requests"], vec!["vibec", "requests", "--all", "--json"], vec!["vibec", "requests", "--done", "a", "--note", "完成"], vec!["vibec", "requests", "--merge", "--all", "--json"]] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
        assert!(Cli::try_parse_from(["vibec", "requests", "--note", "说明"]).is_err());
        let help = Cli::try_parse_from(["vibec", "requests", "--help"]).err().unwrap().to_string();
        assert!(help.contains("用法："));
        assert!(help.contains("显示帮助"));
    }
}

#[cfg(test)]
mod owner_cli_tests {
    use super::*;
    #[test]
    fn owner_cli_parses_report_and_set() {
        for args in [
            vec!["vibec", "owner"],
            vec!["vibec", "owner", "--json"],
            vec!["vibec", "owner", "--store", "--json"],
            vec!["vibec", "owner", "set", "src/main.c#main", "3", "--note", "实机测试通过", "--command", "ctest"],
            vec!["vibec", "owner", "--json", "set", "src/main.c#main", "2"],
            vec!["vibec", "owner", "set", "src/main.c#main", "审过", "--json"],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
    }
}

fn format_utc_ts(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let sod = secs % 86400;
    let h = sod / 3600;
    let m = (sod % 3600) / 60;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if mo <= 2 { 1 } else { 0 };
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02} UTC")
}

fn tag(s: Status) -> &'static str {
    match s {
        Status::Fresh => "最新",
        Status::Stale => "过期",
        Status::Missing => "缺失",
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Flow { action } => match action {
            FlowCmd::State { json: _ } => {
                println!("{}", serde_json::to_string_pretty(&vibec_core::flow::state(&cli.dir)?)?);
            }
            FlowCmd::Act { json: _ } => {
                let mut input = String::new();
                std::io::stdin().read_to_string(&mut input)?;
                let action: serde_json::Value = serde_json::from_str(input.trim_start_matches('\u{feff}')).context("动作 JSON 格式不对")?;
                println!("{}", serde_json::to_string_pretty(&vibec_core::flow::act(&cli.dir, action)?)?);
            }
            FlowCmd::Prompt { json: _ } => {
                let mut input = String::new();
                std::io::stdin().read_to_string(&mut input)?;
                let v: serde_json::Value = serde_json::from_str(input.trim_start_matches('\u{feff}')).context("提示词参数 JSON 格式不对")?;
                let ids = |key: &str| v.get(key).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect()).unwrap_or_default();
                let pr_ids = v.get("commentPrIds").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
                let extra = v.get("extra").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let prompt = vibec_core::flow::build_prompt(&cli.dir, ids("issueIds"), pr_ids, extra)?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "prompt": prompt }))?);
            }
        },
        Cmd::Requests { json, all, done, note, merge, help: _ } => {
            let data = if merge {
                let mut input = String::new();
                std::io::stdin().read_to_string(&mut input)?;
                vibec_core::requests::merge(&cli.dir, serde_json::from_str(&input)?)?
            } else if let Some(id) = done {
                vibec_core::requests::done(&cli.dir, &id, note)?
            } else { vibec_core::requests::load(&cli.dir)? };
            let items: Vec<_> = data.requests.into_iter().filter(|r| all || r.status == "draft" || r.status == "sent").collect();
            if json { println!("{}", serde_json::to_string_pretty(&items)?); }
            else {
                let p = Project::open(&cli.dir)?;
                if items.is_empty() { println!("没有待处理的变更单"); }
                for r in items {
                    let target = r.target.as_deref().unwrap_or("");
                    let location = p.func(target).map(|f| format!("{}:{}", f.file, f.line)).unwrap_or_default();
                    let state = match r.status.as_str() { "draft" => "待发送", "sent" => "已发送", "done" => "已完成", _ => "已删除" };
                    let kind = match r.kind.as_str() { "modify" => "修改", "new_fn" => "新增函数", "new_thread" => "新增线程", "spec" => "改规格", "question" => "提问", _ => "新增关系" };
                    println!("[{state}] {} · {kind} · {} {} {}\n  {}", r.id, target, location, r.name.as_deref().unwrap_or(""), r.text);
                    if let Some(parent) = r.parent { println!("  上级/启动者：{parent}"); }
                    if let Some(lane) = r.lane { println!("  所在线程：{lane}"); }
                    if let Some(to) = r.to { println!("  关系：{} → {to}", r.link_kind.as_deref().unwrap_or("")); }
                    if let Some(old) = r.old { println!("  原说明：{}\n  {}", old.summary, old.steps.join("\n  ")); }
                    if let Some(new) = r.new { println!("  新规格：{}\n  {}", new.summary, new.steps.join("\n  ")); }
                    if let Some(note) = r.done_note { println!("  完成说明：{note}"); }
                    if let Some(file) = r.file { println!("  选区：{file}{}", r.line.map(|[start, end]| format!(":{start}-{end}")).unwrap_or_default()); }
                    if let Some(quote) = r.quote { println!("  选中源码：\n{quote}"); }
                }
            }
        }
        Cmd::Symbols { json, prefix, limit } => {
            let items = vibec_core::symbols::scan_disk(&cli.dir)?;
            let items = if let Some(prefix) = prefix { vibec_core::symbols::matching(items, &prefix, limit) } else { items.into_iter().take(limit).collect() };
            if json { println!("{}", serde_json::to_string(&items)?); }
            else { for s in items { println!("{}\t{}\t{}\t{}:{}", s.name, s.kind, s.detail, s.file, s.line); } }
        }
        Cmd::Scope { json, set_library, unset_library } => {
            if let Some(path) = set_library { vibec_core::scope::set_library(&cli.dir, &path, true)?; }
            if let Some(path) = unset_library { vibec_core::scope::set_library(&cli.dir, &path, false)?; }
            let cfg = vibec_core::store::load_config(&cli.dir)?;
            let report = vibec_core::scope::report(&cli.dir, &cfg);
            if json { println!("{}", serde_json::to_string_pretty(&report)?); }
            else {
                for d in report.directories {
                    println!("{} · {} · {} 个文件 · {}", d.path, if d.library { "库代码" } else { "工程代码" }, d.files, d.reason);
                    if let Some(candidate) = d.candidate { println!("  候选：{candidate}"); }
                }
                for warning in report.warnings { println!("提示：{warning}"); }
            }
        }
        Cmd::ReadFile { rel, encoding, json } => {
            let meta = vibec_core::text::read_file(&cli.dir, &rel, encoding)?;
            if json { println!("{}", serde_json::to_string(&meta)?); }
            else { print!("{}", meta.text); }
        }
        Cmd::WriteFile { rel, encoding, expected_mtime } => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            println!("{}", vibec_core::text::write_file(&cli.dir, &rel, &text, encoding, expected_mtime)?);
        }
        Cmd::Answers { json } => {
            let p = Project::open(&cli.dir)?;
            let layout = vibec_core::store::load_layout(&p.root)?;
            let items: Vec<_> = p.graph.functions.iter().filter_map(|f| {
                let a = layout.answers.get(&f.id)?;
                let question = p.ann.functions.get(&f.id).map(|a| a.note.as_str()).unwrap_or("");
                (a.status(&f.hash, question) == "待 AI 处理").then(|| serde_json::json!({
                    "id": f.id, "qual": f.qual, "file": f.file, "line": f.line,
                    "question": a.question, "choice": a.choice, "custom": a.custom, "at": a.at
                }))
            }).collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if items.is_empty() {
                println!("没有待处理的回答");
            } else {
                for item in items {
                    println!("{}（{}:{}）\n  问题：{}\n  回答：{}", item["qual"].as_str().unwrap(), item["file"].as_str().unwrap(), item["line"], item["question"].as_str().unwrap(), item["choice"].as_str().unwrap());
                }
            }
        }
        Cmd::Grep { query, case_sensitive, whole_word, regex, include, all, max_results } => {
            anyhow::ensure!(cli.dir.is_dir(), "不是目录：{}", cli.dir.display());
            let q = vibec_core::search::SearchQuery { query, case_sensitive, whole_word, regex, include, include_excluded: all, max_results };
            vibec_core::search::compile_query(&q).context("搜索表达式无效")?;
            println!("{}", serde_json::to_string(&vibec_core::search::search(&cli.dir, &q))?);
        }
        Cmd::FileChanges { rel } => println!("{}", serde_json::to_string(&vibec_core::git::file_line_changes(&cli.dir, &rel)?)?),
        Cmd::Check { json } => {
            let p = Project::open(&cli.dir)?;
            let findings = p.check();
            if json {
                println!("{}", serde_json::to_string_pretty(&findings)?);
            } else if findings.is_empty() {
                println!("确定性检查通过，未发现问题 ✓");
            } else {
                let err_n = findings.iter().filter(|f| f.severity == vibec_core::checks::Severity::Error).count();
                let warn_n = findings.iter().filter(|f| f.severity == vibec_core::checks::Severity::Warn).count();
                let info_n = findings.iter().filter(|f| f.severity == vibec_core::checks::Severity::Info).count();
                println!("共发现 {} 个问题（错误 {err_n} / 警告 {warn_n} / 提示 {info_n}）：", findings.len());
                for (sev, title) in [
                    (vibec_core::checks::Severity::Error, "错误"),
                    (vibec_core::checks::Severity::Warn, "警告"),
                    (vibec_core::checks::Severity::Info, "提示"),
                ] {
                    let group: Vec<_> = findings.iter().filter(|f| f.severity == sev).collect();
                    if group.is_empty() {
                        continue;
                    }
                    println!("\n【{title}】({} 项)", group.len());
                    for f in group {
                        let target = f.function.as_deref().unwrap_or("全局变量");
                        println!("  [{}] {}  ({}:{})", f.rule, target, f.file, f.line);
                        println!("    {}", f.message);
                        if !f.related.is_empty() {
                            println!("    相关：{}", f.related.join(", "));
                        }
                    }
                }
            }
        }
        Cmd::Init { include } => {
            let p = Project::open(&cli.dir)?;
            let mut c = p.config.clone();
            if !include.is_empty() {
                c.include = include;
            }
            vibec_core::store::save_config(&p.root, &c)?;
            vibec_core::store::ensure_skill(&p.root)?;
            println!("已写入 {} 和 .vibec/SKILL.md", p.root.join(".vibec/config.json").display());
        }
        Cmd::Map { json } => {
            let p = Project::open(&cli.dir)?;
            let v = p.view();
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
                return Ok(());
            }
            println!("工程：{}", v.root);
            println!("文件 {} · 函数 {} · 说明 最新 {} / 过期 {} / 缺失 {}", v.stats.files, v.stats.total, v.stats.fresh, v.stats.stale, v.stats.missing);
            let mut mods: std::collections::BTreeMap<&str, usize> = Default::default();
            for f in v.functions.iter().filter(|f| !f.library) {
                *mods.entry(f.func.module.as_str()).or_default() += 1;
            }
            println!("\n模块：");
            for (m, n) in mods {
                println!("  {m:<40} {n} 个函数");
            }
            println!("\n线程：");
            for r in &v.thread_map.roots {
                let f = p.func(r).unwrap();
                let n = v.thread_map.groups.get(r).map(|g| g.len()).unwrap_or(0);
                let sync = v.thread_map.sync.get(r).map(|s| s.join(", ")).unwrap_or_default();
                println!("  {} [{}:{}] 涉及 {} 个函数{}", f.qual, f.file, f.line, n, if sync.is_empty() { String::new() } else { format!(" · 同步对象: {sync}") });
            }
        }
        Cmd::Stale { limit, min_lines, json } => {
            let p = Project::open(&cli.dir)?;
            let todo = p.todo(min_lines);
            let suspects = p.suspect_list();
            if json {
                let items: Vec<_> = todo
                    .iter()
                    .take(limit)
                    .map(|(f, s)| serde_json::json!({"id": f.id, "status": s, "file": f.file, "line": f.line, "endLine": f.end_line, "threadEntry": f.thread_entry, "loop": f.is_loop}))
                    .collect();
                let suspect_items: Vec<_> = suspects
                    .iter()
                    .take(limit)
                    .map(|(f, reasons)| serde_json::json!({"id": f.id, "file": f.file, "line": f.line, "endLine": f.end_line, "reasons": reasons}))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({"total": todo.len(), "items": items, "suspectTotal": suspects.len(), "suspect": suspect_items}))?);
                return Ok(());
            }
            if todo.is_empty() && suspects.is_empty() {
                println!("全部说明都是最新的 ✓");
                return Ok(());
            }
            if !todo.is_empty() {
                println!("待处理 {} 个（显示前 {}）：", todo.len(), limit.min(todo.len()));
                for (f, s) in todo.iter().take(limit) {
                    let mut flags = vec![];
                    if f.thread_entry {
                        flags.push("线程入口");
                    }
                    if f.is_loop {
                        flags.push("常驻循环");
                    }
                    println!("  [{}] {}  ({}:{}-{}){}", tag(*s), f.id, f.file, f.line, f.end_line, if flags.is_empty() { String::new() } else { format!(" {}", flags.join("/")) });
                }
            } else {
                println!("待处理 0 个（说明本体均为最新）");
            }
            if !suspects.is_empty() {
                if !todo.is_empty() {
                    println!();
                }
                println!("可能过期 {} 个（显示前 {}，依赖已变，核对无误后重新 annotate 刷新指纹）：", suspects.len(), limit.min(suspects.len()));
                for (f, reasons) in suspects.iter().take(limit) {
                    println!("  [可能过期] {}  ({}:{}-{})", f.id, f.file, f.line, f.end_line);
                    println!("    原因：{}", reasons.join("；"));
                }
            }
        }
        Cmd::Review { mark, info, json } => {
            if mark || info {
                let result = if mark { vibec_core::git::review_mark(&cli.dir)? } else { vibec_core::git::review_info(&cli.dir)? };
                if json { println!("{}", serde_json::to_string(&result)?); }
                else if mark { println!("已将当前工作区设为审阅基准：{}", result.sha.unwrap_or_default()); }
                else { println!("审阅基准：{}", result.sha.unwrap_or_else(|| "尚未设置，使用 HEAD 或空树".into())); }
            } else {
                let p = Project::open(&cli.dir)?;
                let changes = vibec_core::git::changes(&p.root, &p.config, "review")?;
                if json { println!("{}", serde_json::to_string(&changes)?); }
                else {
                    println!("{}：{} 个函数", changes.label, changes.functions.len());
                    for f in &changes.functions {
                        let kind = match f.kind { vibec_core::git::ChangeKind::Added => "新增", vibec_core::git::ChangeKind::Modified => "修改", vibec_core::git::ChangeKind::Deleted => "删除" };
                        println!("[{kind}] {}", f.id);
                        if let Some(a) = p.ann.functions.get(&f.id) {
                            println!("  {}", a.summary);
                            if a.hash != f.hash { println!("  说明已过期，请核对本轮改动"); }
                            if a.review.is_empty() { println!("  AI 未写审阅要点"); }
                            for point in &a.review { println!("  - {point}"); }
                            if !a.note.is_empty() { println!("  注意：{}", a.note); }
                        } else { println!("  AI 未写审阅要点"); }
                    }
                }
            }
        }
        Cmd::Changes { target, json } => {
            let p = Project::open(&cli.dir)?;
            let c = vibec_core::git::changes(&p.root, &p.config, &target)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&c)?);
            } else {
                println!("{}：{} 个文件，{} 个函数", c.label, c.files.len(), c.functions.len());
                for f in &c.functions {
                    let k = match f.kind {
                        vibec_core::git::ChangeKind::Added => "新增",
                        vibec_core::git::ChangeKind::Modified => "修改",
                        vibec_core::git::ChangeKind::Deleted => "删除",
                    };
                    println!("  [{k}] {}", f.id);
                }
            }
        }
        Cmd::GitStatus { json } => {
            let s = vibec_core::git::status(&cli.dir)?;
            if json { println!("{}", serde_json::to_string(&s)?); }
            else {
                for (label, files) in [("暂存", s.staged), ("更改", s.unstaged)] {
                    for f in files { println!("{label} {} {}", f.status, f.path); }
                }
            }
        }
        Cmd::Stage { paths } => vibec_core::git::stage(&cli.dir, &paths)?,
        Cmd::Unstage { paths } => vibec_core::git::unstage(&cli.dir, &paths)?,
        Cmd::Commit { message } => println!("{}", vibec_core::git::commit(&cli.dir, &message)?),
        Cmd::GitInfo { log_ref, author } => {
            println!("{}", serde_json::to_string_pretty(&vibec_core::git::info(&cli.dir, log_ref.as_deref(), author.as_deref()))?);
        }
        Cmd::Show { id, no_code } => {
            let p = Project::open(&cli.dir)?;
            let f = p.find(&id)?;
            println!("ID      {}", f.id);
            println!("位置    {}:{}-{}", f.file, f.line, f.end_line);
            println!("签名    {}", f.signature);
            println!("状态    {}{}{}", tag(p.status(f)), if f.thread_entry { " · 线程入口" } else { "" }, if f.is_loop { " · 常驻循环" } else { "" });
            let suspect = p.suspect(f);
            if !suspect.is_empty() {
                println!("可能过期 {}", suspect.join("；"));
            }
            if !f.indirect.is_empty() {
                println!("间接调用 {}", f.indirect.iter().map(|c| format!("{} (L{})", c.text, c.line)).collect::<Vec<_>>().join("  "));
            }
            if !f.fields.is_empty() {
                println!("成员    {}", f.fields.join(", "));
            }
            if !f.globals.is_empty() {
                println!("全局    {}", f.globals.join(", "));
            }
            let callers = p.callers(&f.id);
            if !callers.is_empty() {
                println!("被调用  {}", callers.iter().map(|e| e.from.as_str()).collect::<Vec<_>>().join("  "));
            }
            let callees = p.callees(&f.id);
            if !callees.is_empty() {
                println!(
                    "调用    {}",
                    callees.iter().map(|e| format!("{}{}", if e.kind == vibec_core::model::EdgeKind::Spawn { "⇒线程 " } else { "" }, e.to)).collect::<Vec<_>>().join("  ")
                );
            }
            if let Some(a) = p.ann.functions.get(&f.id) {
                println!("\n当前说明：{}", a.summary);
                for (i, s) in a.steps.iter().enumerate() {
                    println!("  {}. {}", i + 1, s);
                }
                if !a.note.is_empty() {
                    println!("  注意：{}", a.note);
                }
            }
            let layout = vibec_core::store::load_layout(&p.root)?;
            if let Some(a) = layout.answers.get(&f.id) {
                let question = p.ann.functions.get(&f.id).map(|a| a.note.as_str()).unwrap_or("");
                println!("\n用户回答：{} · {}\n  问题：{}", a.choice, a.status(&f.hash, question), a.question);
            }
            if let Some(n) = layout.notes.get(&f.id) {
                println!("\n用户备注（用户在 vibec 里写的，只读，不要改）：{}", n);
            }
            if !no_code {
                println!("\n---- 源码 ----");
                for (i, l) in p.source_of(f)?.lines().enumerate() {
                    println!("{:>5} | {}", f.line as usize + i, l);
                }
            }
        }
        Cmd::Annotate { file } => {
            let s = match file {
                Some(f) => std::fs::read_to_string(&f).with_context(|| format!("读取 {}", f.display()))?,
                None => {
                    let mut s = String::new();
                    std::io::stdin().read_to_string(&mut s)?;
                    s
                }
            };
            let s = s.trim_start_matches('\u{feff}');
            let input: AnnotateInput = match serde_json::from_str::<AnnotateInput>(s) {
                Ok(i) => i,
                Err(_) => {
                    // 也接受单个对象或数组
                    if let Ok(item) = serde_json::from_str::<vibec_core::AnnotateItem>(s) {
                        AnnotateInput { functions: vec![item], flows: vec![] }
                    } else {
                        AnnotateInput { functions: serde_json::from_str(s).context("JSON 格式不对")?, flows: vec![] }
                    }
                }
            };
            let mut p = Project::open(&cli.dir)?;
            let (n, errs) = p.annotate(input)?;
            println!("已写入 {n} 条");
            for e in &errs {
                eprintln!("  ✗ {e}");
            }
            if !errs.is_empty() {
                std::process::exit(2);
            }
        }
        Cmd::Blocks { id, json } => {
            let p = Project::open(&cli.dir)?;
            let f = p.find(&id)?;
            let bs = p.blocks(f)?;
            if json {
                println!("{}", serde_json::to_string(&bs)?);
                return Ok(());
            }
            println!("{}  ({}:{}-{})", f.id, f.file, f.line, f.end_line);
            fn pr(bs: &[vibec_core::blocks::Block], depth: usize) {
                for b in bs {
                    let pad = "  ".repeat(depth);
                    let kind = format!("{:?}", b.kind).to_lowercase();
                    let calls = if b.calls.is_empty() { String::new() } else { format!("  → {}", b.calls.join(", ")) };
                    let merged = if b.merged > 1 { format!(" (+{} 行)", b.merged - 1) } else { String::new() };
                    println!("{:>5} {pad}[{kind}] {}{merged}{calls}", b.line, b.code);
                    for br in &b.branches {
                        println!("      {pad}  ── {}", br.label);
                        pr(&br.blocks, depth + 2);
                    }
                    pr(&b.body, depth + 1);
                }
            }
            pr(&bs, 0);
        }
        Cmd::Prune => {
            let mut p = Project::open(&cli.dir)?;
            println!("清理了 {} 条", p.prune()?);
        }
        Cmd::Owner { json, store, action } => match action {
            Some(OwnerCmd::Set { id, level, note, command, hash }) => {
                let lv = vibec_core::ownership::parse_level(&level)?;
                if let Some(h) = hash {
                    let s = vibec_core::ownership::set_entry(
                        &cli.dir,
                        vibec_core::ownership::SetOwnershipInput { fn_id: id, level: lv, hash: h, note: note.unwrap_or_default(), command },
                    )?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&s)?);
                    } else {
                        println!("已写入负责状态");
                    }
                } else {
                    let p = Project::open(&cli.dir)?;
                    let (entry, s) = vibec_core::ownership::set_for_project(&p, &id, lv, note.unwrap_or_default(), command)?;
                    if json {
                        println!("{}", serde_json::to_string_pretty(&s)?);
                    } else {
                        println!("已设置 {} → {}（hash {}）", entry.fn_id, vibec_core::ownership::level_label(entry.level), entry.hash);
                        if !entry.note.is_empty() {
                            println!("  记录：{}", entry.note);
                        }
                        if let Some(cmd) = entry.command {
                            println!("  命令：{cmd}");
                        }
                    }
                }
            }
            None if store => {
                let s = vibec_core::ownership::load(&cli.dir)?;
                println!("{}", serde_json::to_string_pretty(&s)?);
            }
            None => {
                let p = Project::open(&cli.dir)?;
                let s = vibec_core::ownership::load(&p.root)?;
                let rpt = vibec_core::ownership::report(&p, &s);
                if json {
                    println!("{}", serde_json::to_string_pretty(&rpt)?);
                    return Ok(());
                }
                println!("负责度 {}% · 共 {} 个函数", rpt.score, rpt.total);
                println!(
                    "等级分布：实机验证 {} · 审过 {} · 读懂 {} · 已失效 {} · 未确认 {}",
                    rpt.counts.verified, rpt.counts.reviewed, rpt.counts.understood, rpt.counts.stale, rpt.counts.unconfirmed
                );
                let mut cov = format!("线程入口 {}/{} 已实机验证", rpt.thread_entries.verified, rpt.thread_entries.total);
                if rpt.interrupt_entries.total > 0 {
                    cov.push_str(&format!(" · 中断入口 {}/{} 已实机验证", rpt.interrupt_entries.verified, rpt.interrupt_entries.total));
                }
                println!("入口覆盖：{cov}");
                if !rpt.stale.is_empty() {
                    println!("\n已失效（{}）：", rpt.stale.len());
                    for item in &rpt.stale {
                        println!(
                            "  [已失效] {}（原：{}，代码在 {} 之后改过）  ({}:{})",
                            item.fn_id,
                            vibec_core::ownership::level_label(item.level),
                            format_utc_ts(item.at),
                            item.file,
                            item.line
                        );
                    }
                }
                if !rpt.high_risk_unconfirmed.is_empty() {
                    let show = rpt.high_risk_unconfirmed.len().min(10);
                    println!("\n未确认高风险函数（显示前 {}，共 {}）：", show, rpt.high_risk_unconfirmed.len());
                    for item in rpt.high_risk_unconfirmed.iter().take(show) {
                        let tags = if item.reasons.is_empty() { String::new() } else { format!(" [{}]", item.reasons.join(" / ")) };
                        println!("  {}  ({}:{}){tags}", item.fn_id, item.file, item.line);
                    }
                }
            }
        },
    }
    Ok(())
}
