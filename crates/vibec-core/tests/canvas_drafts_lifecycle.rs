use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use vibec_core::flow;

fn git(p: &Path, a: &[&str]) -> String {
    let o = Command::new("git").arg("-C").arg(p).args(a).output().unwrap();
    assert!(
        o.status.success(),
        "git {:?}: {}",
        a,
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

fn repo() -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "vibec-canvas-seq-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&p).unwrap();
    git(&p, &["init", "-b", "main"]);
    git(&p, &["config", "user.name", "测试"]);
    git(&p, &["config", "user.email", "test@example.com"]);
    std::fs::write(p.join("a.cpp"), "int f(){ return 1; }\nint g(){ return 2; }\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-m", "init"]);
    p
}

fn act(p: &Path, v: Value) -> flow::FlowState {
    flow::act(p, v).unwrap()
}

#[test]
fn sequential_two_issues_preserve_four_side_ports_unsubmitted_drafts_and_pr_state() {
    let p = repo();
    // 1. 先保存三项未提交草稿：两张卡片、两条带显式四向端口的连线、一条不属于本次提交的草稿
    let drafts = json!([
        {"id":"c1","kind":"free_card","text":"需求一卡片","x":40.0,"y":60.0,"w":280.0,"h":160.0},
        {"id":"l1","kind":"free_link","from":"c1","to":"a.cpp#f","fromSide":"top","toSide":"bottom"},
        {"id":"c-keep","kind":"free_card","text":"留待下次提交","x":400.0,"y":120.0,"w":280.0,"h":160.0}
    ]);
    flow::save_drafts(&p, serde_json::from_value(drafts.clone()).unwrap()).unwrap();

    // 2. 提交第一批草稿创建 #1，未提交的 c-keep 必须保留在 drafts.json
    let needs1 = json!([
        {"id":"c1","kind":"free_card","text":"需求一卡片","canvas":drafts[0]},
        {"id":"l1","kind":"free_link","text":"c1 -> f","canvas":drafts[1]}
    ]);
    let st1 = act(&p, json!({"type":"create_issue","title":"第一批","slug":"batch-one","needs":needs1}));
    assert_eq!(st1.drafts.len(), 1);
    assert_eq!(st1.drafts[0].id, "c-keep");
    assert_eq!(st1.issues.len(), 1);

    // 3. 继续基于保留的草稿提交创建 #2（含函数步骤草稿）
    let m2 = json!({"id":"m2","kind":"modify","fnId":"a.cpp#g","stepKey":"a.cpp#g:0","before":"返回2","after":"返回20"});
    let l2 = json!({"id":"l2","kind":"free_link","from":"c-keep","to":"a.cpp#g","fromSide":"left","toSide":"right"});
    let needs2 = json!([
        {"id":"c-keep","kind":"free_card","text":"留待下次提交","canvas":drafts[2]},
        {"id":"l2","kind":"free_link","text":"c-keep -> g","canvas":l2},
        {"id":"m2","kind":"modify","fnId":"a.cpp#g","stepKey":"a.cpp#g:0","before":"返回2","after":"返回20","text":"修改 g"}
    ]);
    flow::save_drafts(&p, vec![serde_json::from_value(drafts[2].clone()).unwrap(), serde_json::from_value(m2).unwrap()]).unwrap();
    let st2 = act(&p, json!({"type":"create_issue","title":"第二批","slug":"batch-two","needs":needs2}));
    assert!(st2.drafts.is_empty());
    assert_eq!(st2.issues.len(), 2);

    // 4. 给 #1 登记真实 PR（pending 审阅状态）；#2 仍无 PR
    let wt = p.with_extension("pr1-wt");
    git(&p, &["worktree", "add", "-b", "pr/1-batch", wt.to_str().unwrap(), &st2.issues[0].branch]);
    std::fs::write(wt.join("b.cpp"), "int h(){ return 3; }\n").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "impl batch one"]);
    act(
        &p,
        json!({
            "type":"submit_pr",
            "issueId":1,
            "branch":"pr/1-batch",
            "title":"第一批 PR",
            "sections":{"what":"a","why":"b","principle":"c","impact":"d","verify":"e"}
        }),
    );

    // 5. 读回 flow::state 验证两个 issue 的 needs、四向端口和 PR 归属完整持久化
    let reloaded = flow::state(&p).unwrap();
    assert_eq!(reloaded.prs.len(), 1);
    assert_eq!(reloaded.prs[0].issue_id, 1);
    let i1 = serde_json::to_value(&reloaded.issues[0]).unwrap();
    let i2 = serde_json::to_value(&reloaded.issues[1]).unwrap();
    assert_eq!(i1["needs"][1]["canvas"]["fromSide"], "top");
    assert_eq!(i1["needs"][1]["canvas"]["toSide"], "bottom");
    assert_eq!(i2["needs"][1]["canvas"]["fromSide"], "left");
    assert_eq!(i2["needs"][1]["canvas"]["toSide"], "right");
    assert_eq!(i2["needs"][2]["fnId"], "a.cpp#g");

    git(&p, &["worktree", "remove", "--force", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
