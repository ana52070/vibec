use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use vibec_core::flow;

struct Repo(PathBuf);
impl Repo {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "vibec-output-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-b", "main"]);
        git(&root, &["config", "user.name", "测试"]);
        git(&root, &["config", "user.email", "test@example.com"]);
        std::fs::write(root.join("main.c"), "int main(void) { return 0; }\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "初始代码"]);
        Self(root)
    }
    fn run(&self, args: &[&str]) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_vibec"))
            .arg("-C")
            .arg(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn state_and_actions_default_to_summary_and_json_is_explicit() {
    let r = Repo::new();
    let created = r.run(&["issue", "new", "报警回差", "--slug", "alarm"]);
    assert!(created.contains("已新建 issue #1"), "{created}");
    assert!(!created.contains("\"graph\""));
    let created: Value =
        serde_json::from_str(&r.run(&["issue", "new", "日志", "--slug", "log", "--json"])).unwrap();
    assert_eq!(created["issues"].as_array().unwrap().len(), 2);
    let text = r.run(&["loop", "state"]);
    assert!(text.contains("#1 报警回差 · 等 AI 交活"), "{text}");
    assert!(text.contains("未处理评论 0"));
    assert!(text.contains("下一步"));
    assert!(!text.contains("\"graph\""));
    let full: Value = serde_json::from_str(&r.run(&["loop", "state", "--json"])).unwrap();
    assert!(!full["graph"]["commits"].as_array().unwrap().is_empty());
    let small: Value =
        serde_json::from_str(&r.run(&["loop", "state", "--json", "--no-graph"])).unwrap();
    assert!(small.get("graph").is_none());
    assert!(r.run(&["issue", "list"]).contains("#2 日志"));
    assert!(
        serde_json::from_str::<Value>(&r.run(&["issue", "list", "--json"]))
            .unwrap()
            .is_array()
    );
    assert!(r.run(&["issue", "cancel", "2"]).contains("已取消 issue #2"));
}

#[test]
fn ai_records_accept_agent_json_and_cli_override() {
    let r = Repo::new();
    r.run(&["issue", "new", "身份", "--slug", "agent"]);
    git(&r.0, &["checkout", "-b", "pr/1-agent", "feat/1-agent"]);
    std::fs::write(r.0.join("main.c"), "int main(void) { return 1; }\n").unwrap();
    git(&r.0, &["commit", "-am", "身份测试"]);
    git(&r.0, &["checkout", "main"]);
    let desc = r.0.join("desc.json");
    std::fs::write(&desc, json!({"agent":"codex","sections":{"what":"测试","why":"测试","principle":"测试","impact":"测试","verify":"测试"}}).to_string()).unwrap();
    r.run(&["pr","submit","--issue","1","--branch","pr/1-agent","--title","身份","--file",desc.to_str().unwrap(),"--agent","claude-code"]);
    let state: Value = serde_json::from_str(&r.run(&["loop","state","--json"])).unwrap();
    assert_eq!(state["prs"][0]["agent"], "claude-code");
    let tutorial = r.0.join("tutorial.json");
    std::fs::write(&tutorial, json!({"agent":"gemini-cli","steps":[{"do":"打开","expect":"看到"}]}).to_string()).unwrap();
    r.run(&["uat","tutorial","1","--file",tutorial.to_str().unwrap()]);
    let state: Value = serde_json::from_str(&r.run(&["loop","state","--json"])).unwrap();
    assert_eq!(state["uats"][0]["tutorial"][0]["agent"], "gemini-cli");
    let summary = r.0.join("summary.json");
    std::fs::write(&summary, json!({"agent":"codex","summary":"功能汇总"}).to_string()).unwrap();
    r.run(&["loop","summary","1","--file",summary.to_str().unwrap(),"--agent","opencode"]);
    let state: Value = serde_json::from_str(&r.run(&["loop","state","--json"])).unwrap();
    assert_eq!(state["issues"][0]["finalSummaryAgent"], "opencode");
    let ann = r.0.join("annotate.json");
    std::fs::write(&ann, json!({"agent":"codex","functions":[{"id":"main","summary":"程序入口"}]}).to_string()).unwrap();
    r.run(&["annotate","--file",ann.to_str().unwrap()]);
    let project = vibec_core::Project::open(&r.0).unwrap();
    assert_eq!(project.ann.functions.values().next().unwrap().agent.as_deref(), Some("codex"));
    std::fs::write(&ann, json!({"agent":"codex","functions":[{"id":"main","summary":"更新程序入口","agent":"future-harness"}]}).to_string()).unwrap();
    r.run(&["annotate","--file",ann.to_str().unwrap()]);
    let project = vibec_core::Project::open(&r.0).unwrap();
    assert_eq!(project.ann.functions.values().next().unwrap().agent.as_deref(), Some("future-harness"));
}

#[test]
fn pr_summary_includes_sections_anchors_checks_and_registered_version() {
    let r = Repo::new();
    flow::act(
        &r.0,
        json!({"type":"create_issue","title":"报警","slug":"alarm"}),
    )
    .unwrap();
    git(&r.0, &["checkout", "-b", "pr/1-a", "feat/1-alarm"]);
    std::fs::write(r.0.join("main.c"), "int sample(void) { return 5; }\nint main(void) { return sample(); }\n").unwrap();
    git(&r.0, &["commit", "-am", "更新回差"]);
    git(&r.0, &["checkout", "main"]);
    let desc = r.0.join("desc.json");
    std::fs::write(&desc, json!({"sections":{"what":"回差改成 5℃","why":"避免抖动","principle":"main.c:1 比较阈值 5","impact":"报警任务","verify":"测试通过"}}).to_string()).unwrap();
    let args = [
        "pr",
        "submit",
        "--issue",
        "1",
        "--branch",
        "pr/1-a",
        "--title",
        "回差",
        "--file",
        desc.to_str().unwrap(),
    ];
    let text = r.run(&args);
    assert!(text.contains("已登记 PR 1-1"), "{text}");
    let mut json_args = args.to_vec();
    json_args.push("--json");
    let st: Value = serde_json::from_str(&r.run(&json_args)).unwrap();
    let head = st["prs"][0]["head"].as_str().unwrap();
    std::fs::write(r.0.join("main.c"), "int main(void) { return 99; }\n").unwrap();
    let after: Value = serde_json::from_str(&r.run(&["loop", "canvas", "1-1", "after"])).unwrap();
    assert_eq!(after["commit"], head);
    let graph = &after["project"];
    assert!(graph["functions"].as_array().unwrap().iter().any(|f| f["id"] == "main.c#sample"));
    assert!(graph["edges"].as_array().unwrap().iter().any(|e| e["from"] == "main.c#main" && e["to"] == "main.c#sample"));
    let before: Value = serde_json::from_str(&r.run(&["loop", "canvas", "1-1", "before"])).unwrap();
    assert_eq!(before["project"]["functions"].as_array().unwrap().len(), 1);
    let blocks = r.run(&["loop", "canvas-blocks", "1-1", "after", "main.c#sample", head]);
    assert!(blocks.contains("return 5"), "{blocks}");
    assert_eq!(std::fs::read_to_string(r.0.join("main.c")).unwrap(), "int main(void) { return 99; }\n");
    let comment = r.run(&[
        "pr",
        "comment",
        "1-1",
        "请说明边界条件",
        "--file",
        "main.c",
        "--line",
        "1",
    ]);
    assert!(comment.contains("已为 PR 1-1 添加评论"));
    let before_return = r.run(&["loop", "state"]);
    assert!(
        before_return.contains("先回应"),
        "普通评论也会阻止合并：{before_return}"
    );
    flow::act(&r.0, json!({"type":"request_changes","prId":"1-1","text":"补边界验证","file":"main.c","line":1,"fnName":"main"})).unwrap();
    let text = r.run(&["pr", "show", "1-1"]);
    for expected in [
        "已打回",
        "① 改了什么",
        "② 为什么这么改",
        "③ 用到的原理",
        "④ 影响哪儿",
        "⑤ 怎么验证的",
        "回差改成 5℃",
        "main.c:1",
        "main",
        "补边界验证",
        "检查",
        "pr/1-a",
        head,
    ] {
        assert!(text.contains(expected), "缺少 {expected}: {text}");
    }
    assert!(!text.contains("\"diff\""));
    let pr: Value = serde_json::from_str(&r.run(&["pr", "show", "1-1", "--json"])).unwrap();
    assert_eq!(pr["comments"][0]["text"], "请说明边界条件");
    assert_eq!(pr["comments"][1]["text"], "补边界验证");
    assert!(pr["diff"].is_array());
    let text = r.run(&["loop", "state"]);
    assert!(text.contains("PR 1-1 · 已打回"));
    assert!(text.contains("未处理评论 2"));
    assert!(text.contains("先回应"));
    assert!(r.run(&["pr", "list"]).contains("PR 1-1"));
    for c in pr["comments"].as_array().unwrap() {
        flow::act(
            &r.0,
            json!({"type":"resolve_comment","prId":"1-1","commentId":c["id"]}),
        )
        .unwrap();
    }
    r.run(&args);
    flow::act(
        &r.0,
        json!({"type":"merge_pr","prId":"1-1","expectedHead":head}),
    )
    .unwrap();
    flow::act(&r.0, json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"启动","expect":"运行","fail":"崩溃","source":"ai"}]})).unwrap();
    let state = flow::state(&r.0).unwrap();
    flow::act(&r.0, json!({"type":"submit_uat","issueId":1,"commit":state.issues[0].feat_head,"tutorialHash":state.uats[0].tutorial_hash,"verdict":"pass","steps":[{"ok":true,"note":"正常","images":[]}]})).unwrap();
    let accepted = r.run(&["loop", "state"]);
    assert!(
        accepted.contains("由用户合并最终 PR"),
        "有效通过报告应引导合并：{accepted}"
    );
}

#[test]
fn loop_prompt_include_drafts_renders_unsubmitted_drafts_only_when_enabled() {
    let r = Repo::new();
    let drafts = json!([
        {"id": "card-cli", "kind": "free_card", "text": "CLI 草稿自由卡片", "x": 10.0, "y": 20.0, "w": 200.0, "h": 120.0},
        {"id": "link-cli", "kind": "free_link", "from": "card-cli", "to": "main.c#main:0"},
        {"id": "mod-cli", "kind": "modify", "fnId": "main.c#main", "stepKey": "main.c#main:0", "before": "返回0", "after": "返回错误码"},
        {"id": "call-cli", "kind": "add_call", "fnId": "main.c#main", "after": "main.c#init", "name": "init"}
    ]);
    flow::save_drafts(&r.0, serde_json::from_value(drafts).unwrap()).unwrap();

    let without_drafts = r.run(&["loop", "prompt", "--extra", "CLI 附加要求"]);
    assert!(!without_drafts.contains("未提交的画布草稿与自由卡片"));
    assert!(!without_drafts.contains("CLI 草稿自由卡片"));
    assert!(without_drafts.contains("CLI 附加要求"));

    let with_drafts = r.run(&["loop", "prompt", "--include-drafts", "--extra", "CLI 附加要求"]);
    assert!(with_drafts.contains("未提交的画布草稿与自由卡片"), "{with_drafts}");
    assert!(
        with_drafts.contains("- [自由卡片 card-cli] CLI 草稿自由卡片（连接：main.c#main:0）"),
        "{with_drafts}"
    );
    assert!(
        with_drafts.contains("- [自由连线 link-cli] card-cli → main.c#main:0"),
        "{with_drafts}"
    );
    assert!(
        with_drafts.contains("mod-cli") && with_drafts.contains("返回错误码"),
        "{with_drafts}"
    );
    assert!(
        with_drafts.contains("call-cli") && with_drafts.contains("main.c#init"),
        "{with_drafts}"
    );
    let drafts_pos = with_drafts.find("## 未提交的画布草稿与自由卡片").unwrap();
    let extra_pos = with_drafts.find("## 附加要求").unwrap();
    assert!(drafts_pos < extra_pos, "草稿段应位于附加要求之前");
    assert_eq!(with_drafts.matches("## 附加要求").count(), 1);

    let json_text: String =
        serde_json::from_str(&r.run(&["loop", "prompt", "--include-drafts", "--json"])).unwrap();
    assert!(json_text.contains("CLI 草稿自由卡片"));
}
