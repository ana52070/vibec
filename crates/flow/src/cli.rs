use crate::{format_problem, guide_text, load_issue_for_cli, replace_once, Desc, Rules};
use std::path::{Path, PathBuf};
use vibec_canvas::Tree;
use vibec_lang::tr;

pub fn cli(args: Vec<String>) -> i32 {
    vibec_lang::init();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match run_cli(&cwd, &args) {
        Ok(()) => 0,
        Err(msg) => {
            eprintln!("{}", tr!("错误：{msg}", "Error: {msg}"));
            1
        }
    }
}

fn run_cli(cwd: &Path, args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        return Err(usage());
    };
    match cmd {
        "help" | "-h" | "--help" => {
            println!("{}", usage());
            Ok(())
        }
        "-V" | "--version" => {
            println!("vbc {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "guide" => {
            let r = crate::rules(cwd).unwrap_or_default();
            println!("{}", render_guide(guide_text(), &r).trim_end());
            println!(
                "\n{}",
                tr!(
                    "下一步：运行 vbc issue <id> 查看需求，或 vbc check 检查画布。",
                    "Next: run vbc issue <id> to view an issue, or vbc check to validate the canvas."
                )
            );
            Ok(())
        }
        "check" => {
            let dir = if let Some(p) = args.get(1) {
                PathBuf::from(p)
            } else {
                cwd.to_path_buf()
            };
            let loaded = vibec_canvas::load(&Tree::Dir(dir))?;
            if loaded.problems.is_empty() {
                println!(
                    "{}",
                    tr!("画布检查通过：零问题。", "Canvas check passed: 0 problems.")
                );
                println!(
                    "\n{}",
                    tr!(
                        "下一步：如果代码和画布已提交，可运行 vbc submit <id> <n> <说明.json> 提交审核。",
                        "Next: once code and canvas are committed, run vbc submit <id> <n> <desc.json> for review."
                    )
                );
                Ok(())
            } else {
                let count = loaded.problems.len();
                eprintln!(
                    "{}",
                    tr!(
                        "画布存在 {count} 个问题：",
                        "Canvas has {count} problem(s):"
                    )
                );
                for p in &loaded.problems {
                    eprintln!("- {}", format_problem(p));
                }
                eprintln!(
                    "\n{}",
                    tr!(
                        "下一步：修复 .vibec/canvas.json 里上述问题后，重新运行 vbc check 确认零问题。",
                        "Next: fix the problems above in .vibec/canvas.json, then run vbc check again."
                    )
                );
                Err(tr!("画布检查未通过", "Canvas check failed"))
            }
        }
        "issue" => {
            let id = parse_id(args.get(1), "vbc issue <id>")?;
            let issue = load_issue_for_cli(cwd, id)?;
            let title = &issue.title;
            let issue_id = issue.id;
            println!(
                "{}",
                tr!("需求 #{issue_id}：{title}", "Issue #{issue_id}: {title}")
            );
            if issue.unnamed {
                println!(
                    "{}",
                    tr!(
                        "（这只是拿用户的第一句话顶着，还没有名字。和用户对齐后用 vbc name {id} \"名字\" 起一个）",
                        "(Temporary title from the user's first line. Once aligned, run vbc name {id} \"<name>\".)"
                    )
                );
            }
            let target = &issue.target;
            let status = &issue.status;
            if issue.status == "closed" {
                println!(
                    "{}",
                    tr!(
                        "状态：closed（已关闭，可以在 Vibec 里重新打开） | 目标分支：{target}",
                        "Status: closed (can be reopened in Vibec) | Target branch: {target}"
                    )
                );
            } else {
                println!(
                    "{}",
                    tr!(
                        "状态：{status} | 目标分支：{target}",
                        "Status: {status} | Target branch: {target}"
                    )
                );
            }
            if !issue.body.trim().is_empty() {
                println!("\n{}\n", issue.body.trim());
            }
            if issue.prs.is_empty() {
                println!("{}", tr!("PR：暂无", "PRs: none yet"));
                if issue.status == "closed" {
                    println!(
                        "\n{}",
                        tr!(
                            "提示：该需求已关闭，如需继续请在 Vibec 里重新打开。",
                            "Note: this issue is closed. Reopen it in Vibec to continue."
                        )
                    );
                } else {
                    println!(
                        "\n{}",
                        tr!(
                            "下一步：先向用户复述理解并确认拆分方案，同意后运行 vbc start {id} \"这个 PR 做什么\" 开始第一个 PR。",
                            "Next: summarize your understanding and PR plan for the user, then run vbc start {id} \"<what this PR does>\"."
                        )
                    );
                }
            } else {
                println!("{}", tr!("PR 列表：", "PRs:"));
                for pr in &issue.prs {
                    let pr_title = pr.desc.title.as_str();
                    println!("- PR {} [{}] {} {}", pr.n, pr.status, pr.branch, pr_title);
                    for c in &pr.comments {
                        if c.reply.is_empty() {
                            let cid = &c.id;
                            let text = &c.text;
                            println!(
                                "{}",
                                tr!(
                                    "  未处理意见 [{cid}]：{text}",
                                    "  Open note [{cid}]: {text}"
                                )
                            );
                        }
                    }
                }
                if !issue.uat.steps.is_empty() || !issue.uat.status.is_empty() {
                    let status_text = match issue.uat.status.as_str() {
                        "" => tr!("待验收", "pending"),
                        "pass" => tr!("pass（通过）", "pass"),
                        "fail" => tr!("fail（未通过）", "fail"),
                        "skip" => tr!("skip（已跳过）", "skip"),
                        "stale" => tr!(
                            "stale（已过期，合入了新改动，需重测）",
                            "stale (new changes merged; retest needed)"
                        ),
                        other => other.to_string(),
                    };
                    let total = issue.uat.steps.len();
                    let ok_n = issue.uat.steps.iter().filter(|s| s.result == "ok").count();
                    let bad_n = issue.uat.steps.iter().filter(|s| s.result == "bad").count();
                    println!(
                        "\n{}",
                        tr!(
                            "人工验收：{status_text}（共 {total} 步，对 {ok_n}，不对 {bad_n}）",
                            "Acceptance check (UAT): {status_text} ({total} steps, {ok_n} passed, {bad_n} failed)"
                        )
                    );
                    if !issue.uat.say.trim().is_empty() {
                        let say = issue.uat.say.trim();
                        println!("{}", tr!("验收说明：{say}", "Check note: {say}"));
                    }
                    if issue.uat.status == "fail" {
                        for (idx, step) in issue.uat.steps.iter().enumerate() {
                            if step.result == "bad" {
                                let step_no = idx + 1;
                                let action = &step.action;
                                println!(
                                    "{}",
                                    tr!(
                                        "- 未通过第 {step_no} 步：{action}",
                                        "- Failed step {step_no}: {action}"
                                    )
                                );
                                if !step.note.trim().is_empty() {
                                    let note = step.note.trim();
                                    println!(
                                        "{}",
                                        tr!("  现象：{note}", "  What happened: {note}")
                                    );
                                }
                            }
                        }
                    }
                }
                if issue.status == "closed" {
                    println!(
                        "\n{}",
                        tr!(
                            "提示：该需求已关闭，如需继续请在 Vibec 里重新打开。",
                            "Note: this issue is closed. Reopen it in Vibec to continue."
                        )
                    );
                } else {
                    println!(
                        "\n{}",
                        tr!(
                            "下一步：继续开发下一个 PR 运行 vbc start {id} \"做什么\"；返修被打回或冲突的 PR 运行 vbc fix {id} <n>。",
                            "Next: run vbc start {id} \"<what this PR does>\" for the next PR, or vbc fix {id} <n> for a sent-back or conflicting PR."
                        )
                    );
                }
            }
            Ok(())
        }
        "name" => {
            let u = tr!("vbc name <id> \"名字\"", "vbc name <id> \"<name>\"");
            let id = parse_id(args.get(1), &u)?;
            let issue = crate::name(cwd, id, &args[2.min(args.len())..].join(" "))
                .map_err(|e| tr!("{e}\n用法：{u}", "{e}\nUsage: {u}"))?;
            let title = &issue.title;
            println!(
                "{}",
                tr!(
                    "需求 #{id} 现在叫：{title}",
                    "Issue #{id} is now named: {title}"
                )
            );
            println!(
                "\n{}",
                tr!(
                    "下一步：运行 vbc start {id} \"这个 PR 做什么\" 开工。",
                    "Next: run vbc start {id} \"<what this PR does>\" to start."
                )
            );
            Ok(())
        }
        "start" => {
            let u = tr!(
                "vbc start <id> \"这个 PR 做什么\"",
                "vbc start <id> \"<what this PR does>\""
            );
            let id = parse_id(args.get(1), &u)?;
            let started = crate::start_named(cwd, id, &args[2..].join(" "))?;
            let n = started.n;
            let branch = &started.branch;
            let dir = &started.dir;
            println!("{}", tr!("已准备好 PR {n}：", "PR {n} is ready:"));
            println!("{}", tr!("分支：{branch}", "Branch: {branch}"));
            println!("{}", tr!("工作目录：{dir}", "Worktree: {dir}"));
            println!(
                "\n{}",
                tr!(
                    "下一步：只在工作目录里改代码和 .vibec/canvas.json，运行 vbc check 确认零问题，提交后运行 vbc submit {id} {n} <说明.json>。",
                    "Next: edit code and .vibec/canvas.json only inside that worktree, run vbc check (0 problems), commit, then run vbc submit {id} {n} <desc.json>."
                )
            );
            Ok(())
        }
        "fix" => {
            let u = "vbc fix <id> <n>";
            let id = parse_id(args.get(1), u)?;
            let n = parse_pr(args.get(2), u)?;
            let started = crate::fix(cwd, id, n)?;
            let issue = load_issue_for_cli(cwd, id)?;
            let branch = &started.branch;
            let dir = &started.dir;
            println!("{}", tr!("已切回 PR {n}：", "Switched to PR {n}:"));
            println!("{}", tr!("分支：{branch}", "Branch: {branch}"));
            println!("{}", tr!("工作目录：{dir}", "Worktree: {dir}"));
            if let Some(pr) = issue.prs.iter().find(|p| p.n == n) {
                if !pr.comments.is_empty() {
                    println!("\n{}", tr!("意见列表：", "Notes:"));
                    for c in &pr.comments {
                        let status = if c.reply.is_empty() {
                            tr!("待处理", "open")
                        } else {
                            tr!("已回复", "replied")
                        };
                        let cid = &c.id;
                        let round = c.round;
                        let text = &c.text;
                        println!(
                            "{}",
                            tr!(
                                "- [{cid}]（{status}，第 {round} 轮）{text}",
                                "- [{cid}] ({status}, round {round}) {text}"
                            )
                        );
                    }
                }
                if pr.status == "conflict" {
                    let prev_head = if n > 1 {
                        issue
                            .prs
                            .iter()
                            .find(|p| p.n == n - 1)
                            .map(|p| p.head.as_str())
                            .unwrap_or("")
                    } else {
                        issue.start.as_str()
                    };
                    let pr_base = &pr.base;
                    let pr_branch = &pr.branch;
                    println!(
                        "\n{}",
                        tr!(
                            "提示：这个 PR 处于 conflict 状态。请先基于最新起点 rebase（参考：git rebase --onto {prev_head} {pr_base} {pr_branch}），解决冲突并提交。",
                            "Note: this PR has conflicts. Rebase onto the latest base (git rebase --onto {prev_head} {pr_base} {pr_branch}), resolve conflicts, and commit."
                        )
                    );
                }
            }
            println!(
                "\n{}",
                tr!(
                    "下一步：在工作目录里按意见修改并更新 .vibec/canvas.json，运行 vbc check 通过并提交后，用 replies 回应每条意见并运行 vbc submit {id} {n} <说明.json>。",
                    "Next: address the notes and update .vibec/canvas.json in the worktree, run vbc check, commit, then answer each note in replies and run vbc submit {id} {n} <desc.json>."
                )
            );
            Ok(())
        }
        "submit" => {
            let u = tr!(
                "vbc submit <id> <n> <说明.json>",
                "vbc submit <id> <n> <desc.json>"
            );
            let id = parse_id(args.get(1), &u)?;
            let n = parse_pr(args.get(2), &u)?;
            let desc_path = args.get(3).ok_or_else(|| {
                tr!(
                    "缺少说明文件路径，用法：{u}",
                    "Missing description file path. Usage: {u}"
                )
            })?;
            let raw = std::fs::read_to_string(desc_path).map_err(|e| {
                tr!(
                    "无法读取说明文件 {desc_path}：{e}",
                    "Could not read description file {desc_path}: {e}"
                )
            })?;
            let desc: Desc = serde_json::from_str(&raw).map_err(|e| {
                tr!(
                    "说明文件 JSON 格式错误：{e}",
                    "Invalid JSON in description file: {e}"
                )
            })?;
            let res = crate::submit(cwd, id, n, desc)?;
            println!(
                "{}",
                tr!("PR {n} 已提交给用户审核。", "PR {n} submitted for review.")
            );
            for w in &res.warnings {
                println!("{}", tr!("提示：{w}", "Warning: {w}"));
            }
            let waiting = crate::rules(cwd).unwrap_or_default().waiting;
            println!(
                "\n{}",
                tr!(
                    "下一步：还有下一块可以运行 vbc start {id} \"做什么\" 继续做（最多同时 {waiting} 个未合入）；否则等用户在 Vibec 里审核。",
                    "Next: run vbc start {id} \"<what this PR does>\" for the next PR (up to {waiting} unmerged at a time), or wait for review in Vibec."
                )
            );
            Ok(())
        }
        "sample" => {
            let u = tr!("vbc sample <目录>", "vbc sample <dir>");
            let parent = args.get(1).ok_or_else(|| {
                tr!(
                    "缺少目标目录，用法：{u}",
                    "Missing target folder. Usage: {u}"
                )
            })?;
            let lang = args
                .get(2)
                .map(String::as_str)
                .unwrap_or(vibec_lang::code());
            let out = crate::sample(Path::new(parent), lang)?;
            let out_str = crate::git::norm_slash(&out);
            println!(
                "{}",
                tr!(
                    "示例工程已生成：{out_str}",
                    "Sample project created at: {out_str}"
                )
            );
            println!(
                "\n{}",
                tr!(
                    "下一步：在 Vibec 里打开这个目录即可体验审 PR。",
                    "Next: open that folder in Vibec to explore and review the sample PR."
                )
            );
            Ok(())
        }
        other => {
            let help = usage();
            Err(tr!(
                "未知命令：{other}\n{help}",
                "Unknown command: {other}\n{help}"
            ))
        }
    }
}

fn usage() -> String {
    tr!(
        "用法：\n  vbc guide                       打印协作规矩\n  vbc check [目录]                核对该目录（默认当前目录）的画布\n  vbc issue <id>                  查看需求详情与 PR 状态\n  vbc name <id> \"名字\"            给需求起名，开工前必须有\n  vbc start <id> \"做什么\"         开始下一个小 PR\n  vbc fix <id> <n>                回到被打回或冲突的 PR\n  vbc submit <id> <n> <说明.json>  提交 PR 给用户审核\n  vbc sample <目录>               生成可体验的示例工程",
        "Usage:\n  vbc guide                       Show the workflow guide\n  vbc check [dir]                 Validate the canvas in dir (default: current folder)\n  vbc issue <id>                  Show issue details and PR status\n  vbc name <id> \"<name>\"          Name the issue (required before start)\n  vbc start <id> \"<what>\"         Start the next small PR\n  vbc fix <id> <n>                Reopen a sent-back or conflicting PR\n  vbc submit <id> <n> <desc.json> Submit a PR for review\n  vbc sample <dir>                Create a sample project you can review"
    )
}

fn parse_id(arg: Option<&String>, usage: &str) -> Result<u64, String> {
    let s = arg.ok_or_else(|| {
        tr!(
            "缺少需求 id，用法：{usage}",
            "Missing issue id. Usage: {usage}"
        )
    })?;
    s.parse::<u64>().map_err(|_| {
        tr!(
            "需求 id 必须是正整数，收到：{s}",
            "Issue id must be a positive integer (got: {s})"
        )
    })
}

fn parse_pr(arg: Option<&String>, usage: &str) -> Result<u32, String> {
    let s = arg.ok_or_else(|| {
        tr!(
            "缺少 PR 编号，用法：{usage}",
            "Missing PR number. Usage: {usage}"
        )
    })?;
    s.parse::<u32>().map_err(|_| {
        tr!(
            "PR 编号必须是正整数，收到：{s}",
            "PR number must be a positive integer (got: {s})"
        )
    })
}

pub(crate) fn render_guide(template: &str, r: &Rules) -> String {
    let waiting = r.waiting.to_string();
    let steps = r.steps.to_string();
    let lines = r.lines.to_string();
    replace_once(
        template,
        &[
            ("waiting", waiting.as_str()),
            ("steps", steps.as_str()),
            ("lines", lines.as_str()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::render_guide;
    use crate::Rules;

    #[test]
    fn render_guide_replaces_placeholders_and_keeps_plain_text() {
        let r = Rules {
            waiting: 5,
            steps: 12,
            lines: 400,
        };
        assert_eq!(
            render_guide("最多 {{waiting}} 个，超过 {{steps}} 步或 {{lines}} 行", &r),
            "最多 5 个，超过 12 步或 400 行"
        );
        let plain = "没有占位符的普通文档 {{other}}";
        assert_eq!(render_guide(plain, &r), plain);
    }
}
