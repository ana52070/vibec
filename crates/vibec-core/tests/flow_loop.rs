use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use vibec_core::flow;
fn git(p: &Path, a: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(p)
        .args(a)
        .output()
        .unwrap();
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
        "vibec-loop-test-{}-{}",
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
    std::fs::write(p.join("a.cpp"), "int f(){ return 1; }\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-m", "测试"]);
    p
}
fn act(p: &Path, mut v: Value) -> flow::FlowState {
    if v["type"] == "merge_pr" && v.get("expectedHead").is_none() {
        let state = flow::state(p).unwrap();
        let pr = state
            .prs
            .iter()
            .find(|pr| pr.id == v["prId"].as_str().unwrap())
            .unwrap();
        v["expectedHead"] = json!(pr.head);
    }
    if v["type"] == "merge_stack" && v.get("expectedHeads").is_none() {
        let state = flow::state(p).unwrap();
        v["expectedHeads"] = json!(
            state
                .prs
                .iter()
                .map(|pr| (pr.id.clone(), pr.head.clone()))
                .collect::<std::collections::BTreeMap<_, _>>()
        );
    }
    if v["type"] == "submit_uat" && v.get("tutorialHash").is_none() {
        let state = flow::state(p).unwrap();
        let u = state
            .uats
            .iter()
            .find(|u| u.issue_id == v["issueId"].as_u64().unwrap() as u32)
            .unwrap();
        v["tutorialHash"] = json!(u.tutorial_hash);
    }
    flow::act(p, v).unwrap()
}
fn issue(p: &Path) -> String {
    act(
        p,
        json!({"type":"create_issue","title":"测试","slug":"test"}),
    )
    .issues[0]
        .branch
        .clone()
}
fn commit(p: &Path, branch: &str, base: &str, n: u32) -> PathBuf {
    let wt = p.with_file_name(format!(
        "{}-{}",
        p.file_name().unwrap().to_string_lossy(),
        branch.replace('/', "-")
    ));
    git(
        p,
        &["worktree", "add", "-b", branch, wt.to_str().unwrap(), base],
    );
    std::fs::write(
        wt.join(format!("b{n}.cpp")),
        format!("int f{n}(){{return {n};}}\n"),
    )
    .unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "测试"]);
    wt
}
fn submit(p: &Path, b: &str, stack: Option<&str>) -> flow::FlowState {
    act(
        p,
        json!({"type":"submit_pr","issueId":1,"branch":b,"title":"测试","stackOn":stack,"sections":{"what":"测试","why":"测试","principle":"b.cpp:1，1 到 2","impact":"测试","verify":"测试"}}),
    )
}
#[test]
fn real_branch_roundtrip_uat_and_shared_store() {
    let p = repo();
    let head = git(&p, &["rev-parse", "HEAD"]);
    let feat = issue(&p);
    assert_eq!(git(&p, &["rev-parse", "HEAD"]), head);
    assert!(p.join(".git/vibec/issues.json").exists());
    assert!(!p.join(".vibec/issues.json").exists());
    let wt = commit(&p, "pr/1-test", &feat, 2);
    let st = submit(&p, "pr/1-test", None);
    let id = st.prs[0].id.clone();
    assert_eq!(flow::state(&wt).unwrap().issues.len(), 1);
    let st = act(
        &p,
        json!({"type":"request_changes","prId":id,"text":"测试","file":"b2.cpp","line":1}),
    );
    let cid = st.prs[0].comments[0].id.clone();
    std::fs::write(wt.join("b2.cpp"), "int f2(){return 3;}\n").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "测试"]);
    let st = act(
        &p,
        json!({"type":"submit_pr","issueId":1,"branch":"pr/1-test","title":"测试","sections":{"what":"测试","why":"测试","principle":"b2.cpp:1，2 到 3","impact":"测试","verify":"测试"},"replies":[{"commentId":cid,"text":"测试"}]}),
    );
    assert_eq!(st.prs.len(), 1);
    assert!(st.prs[0].comments[0].resolved);
    act(&p, json!({"type":"merge_pr","prId":id}));
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"测试","expect":"3","fail":"2"}]}),
    );
    act(
        &p,
        json!({"type":"submit_uat","issueId":1,"commit":git(&p,&["rev-parse",&feat]),"verdict":"pass","steps":[{"ok":true,"note":"3","images":[]}]}),
    );
    assert!(flow::state(&p).unwrap().uats[0].valid);
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    let st = act(&p, json!({"type":"merge_final","issueId":1}));
    assert_eq!(st.issues[0].status, "closed");
    assert!(git(&p, &["branch", "--list", &feat]).is_empty());
    assert!(git(&p, &["branch", "--list", "pr/1-test"]).is_empty());
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn stack_order_blocking_and_cancel() {
    let p = repo();
    let feat = issue(&p);
    let a = commit(&p, "pr/1-a", &feat, 2);
    let s = submit(&p, "pr/1-a", None);
    let aid = s.prs[0].id.clone();
    let b = commit(&p, "pr/1-b", "pr/1-a", 3);
    let s = submit(&p, "pr/1-b", Some(&aid));
    let bid = s.prs[1].id.clone();
    assert!(flow::act(&p, json!({"type":"merge_pr","prId":bid})).is_err());
    act(
        &p,
        json!({"type":"request_changes","prId":aid,"text":"测试"}),
    );
    assert!(flow::state(&p).unwrap().prs[1].blocked);
    git(&p, &["worktree", "remove", a.to_str().unwrap()]);
    git(&p, &["worktree", "remove", b.to_str().unwrap()]);
    act(&p, json!({"type":"cancel_issue","issueId":1}));
    assert!(git(&p, &["branch", "--list", "feat/*", "pr/*"]).is_empty());
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn uat_stale_submission_and_report_invalidation() {
    let p = repo();
    let feat = issue(&p);
    let a = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    let id = st.prs[0].id.clone();
    act(&p, json!({"type":"merge_pr","prId":id}));
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"运行","expect":"2","fail":"1"}]}),
    );
    let head = git(&p, &["rev-parse", &feat]);
    assert!(flow::act(&p,json!({"type":"submit_uat","issueId":1,"commit":"旧版本","verdict":"pass","steps":[{"ok":true,"note":"","images":[]}]})).is_err(),"界面旧提交不能绑定到新 HEAD");
    act(
        &p,
        json!({"type":"submit_uat","issueId":1,"commit":head,"verdict":"pass","steps":[{"ok":true,"note":"","images":[]}]}),
    );
    let b = commit(&p, "pr/1-b", &feat, 3);
    let st = submit(&p, "pr/1-b", None);
    act(&p, json!({"type":"merge_pr","prId":st.prs[1].id}));
    assert!(!flow::state(&p).unwrap().uats[0].valid);
    assert!(flow::act(&p, json!({"type":"merge_final","issueId":1})).is_err());
    git(&p, &["worktree", "remove", a.to_str().unwrap()]);
    git(&p, &["worktree", "remove", b.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn stack_merges_bottom_up_and_other_worktree_is_protected() {
    let p = repo();
    let feat = issue(&p);
    let a = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    let aid = st.prs[0].id.clone();
    let b = commit(&p, "pr/1-b", "pr/1-a", 3);
    let st = submit(&p, "pr/1-b", Some(&aid));
    let bid = st.prs[1].id.clone();
    let target = p.with_file_name(format!(
        "{}-target",
        p.file_name().unwrap().to_string_lossy()
    ));
    git(&p, &["worktree", "add", target.to_str().unwrap(), &feat]);
    let head = git(&target, &["rev-parse", "HEAD"]);
    let e = flow::act(&p, json!({"type":"merge_pr","prId":aid,"expectedHead":st.prs[0].head}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("worktree"));
    assert_eq!(head, git(&target, &["rev-parse", "HEAD"]));
    git(&p, &["worktree", "remove", target.to_str().unwrap()]);
    let st = act(&p, json!({"type":"merge_stack","prId":bid}));
    assert!(st.prs.iter().all(|p| p.status == "merged"));
    let parent = git(&p, &["rev-parse", &format!("{feat}^1")]);
    assert_eq!(parent, st.prs[0].merged_sha.as_ref().unwrap().as_str());
    git(&p, &["worktree", "remove", a.to_str().unwrap()]);
    git(&p, &["worktree", "remove", b.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn subdirectory_changes_prompt_images_and_shared_concurrency() {
    let p = repo();
    std::fs::create_dir(p.join("sub")).unwrap();
    std::fs::write(p.join("sub/a.cpp"), "int sub(){return 1;}\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-m", "sub"]);
    let sub = p.join("sub");
    let feat = issue(&sub);
    let wt = commit(&p, "pr/1-a", &feat, 2);
    std::fs::write(wt.join("sub/a.cpp"), "int sub(){return 2;}\n").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "改函数"]);
    let st = submit(&sub, "pr/1-a", None);
    let id = st.prs[0].id.clone();
    let changes = flow::pr_changes(&sub, &id).unwrap();
    assert_eq!(changes.functions.len(), 1);
    assert_eq!(changes.functions[0].file, "a.cpp");
    assert!(
        changes.functions[0]
            .new
            .as_ref()
            .unwrap()
            .contains("return 2")
    );
    assert!(!changes.functions[0].ranges.is_empty());
    let file = flow::pr_file(&sub, &id, "a.cpp").unwrap();
    assert!(file.old.unwrap().contains("return 1"));
    act(&sub, json!({"type":"merge_pr","prId":id}));
    act(
        &sub,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"运行","expect":"2","fail":"1","source":"user"}]}),
    );
    let image = flow::save_image(&sub, 1, "证据.png", "aGVsbG8=").unwrap();
    assert_eq!(
        flow::read_image(&sub, 1, &image).unwrap(),
        "data:image/png;base64,aGVsbG8="
    );
    act(
        &sub,
        json!({"type":"submit_uat","issueId":1,"commit":git(&p,&["rev-parse",&feat]),"verdict":"fail","steps":[{"ok":false,"note":"仍为 1","images":[image]}]}),
    );
    let prompt = flow::build_prompt(&sub, vec![1], vec![], "额外要求".into()).unwrap();
    assert!(prompt.contains("pr submit"));
    assert!(prompt.contains("worktree add"));
    assert!(prompt.contains("最多 3"));
    assert!(prompt.contains("UAT 不过"));
    assert!(prompt.contains(&flow::data_dir(&sub).unwrap().display().to_string()));
    assert!(prompt.contains("用户积累"));
    assert!(prompt.contains("额外要求"));
    let paths = vec![p.clone(), wt.clone(), sub.clone()];
    let handles: Vec<_> = paths
        .into_iter()
        .map(|r| std::thread::spawn(move || act(&r, json!({"type":"create_issue","title":"并发"}))))
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(flow::state(&p).unwrap().issues.len(), 4);
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn pr_changes_cannot_merge_unregistered_head() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    let id = &st.prs[0].id;
    std::fs::write(wt.join("unreviewed.txt"), "新内容").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "未经登记"]);
    assert!(flow::act(&p, json!({"type":"merge_pr","prId":id})).is_err());
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn historical_base_after_main_sync_can_still_submit() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-a", &feat, 2);
    std::fs::write(p.join("new-main.txt"), "新主干").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-m", "主干推进"]);
    act(&p, json!({"type":"sync_main","issueId":1}));
    let st = submit(&p, "pr/1-a", None);
    assert_eq!(st.prs.len(), 1);
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn stale_tutorial_window_and_stale_review_window_are_rejected() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    let old = st.prs[0].head.clone();
    let id = st.prs[0].id.clone();
    std::fs::write(wt.join("more.txt"), "变更").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "更新"]);
    submit(&p, "pr/1-a", None);
    assert!(
        flow::act(&p, json!({"type":"merge_pr","prId":id,"expectedHead":old})).is_err(),
        "旧审阅页面不能合并新登记版本"
    );
    act(&p, json!({"type":"merge_pr","prId":id}));
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"旧操作","expect":"2","fail":"1"}]}),
    );
    let snapshot = serde_json::to_value(flow::state(&p).unwrap().uats[0].clone()).unwrap();
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"新操作","expect":"3","fail":"2"}]}),
    );
    assert!(flow::act(&p,json!({"type":"submit_uat","issueId":1,"commit":git(&p,&["rev-parse",&feat]),"tutorialHash":snapshot["tutorialHash"],"verdict":"pass","steps":[{"ok":true,"note":"","images":[]}]})).is_err(),"旧教程报告不能绑定到新教程");
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn stack_parent_rewrite_requires_child_resubmission() {
    let p = repo();
    let feat = issue(&p);
    let a = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    let aid = st.prs[0].id.clone();
    let b = commit(&p, "pr/1-b", "pr/1-a", 3);
    let st = submit(&p, "pr/1-b", Some(&aid));
    let bid = st.prs[1].id.clone();
    std::fs::write(a.join("b2.cpp"), "int f2(){return 20;}\n").unwrap();
    git(&a, &["add", "."]);
    git(&a, &["commit", "--amend", "-m", "改父提交"]);
    submit(&p, "pr/1-a", None);
    act(&p, json!({"type":"merge_pr","prId":aid}));
    let st = flow::state(&p).unwrap();
    let expected = st.prs.iter().find(|p| p.id == bid).unwrap().head.clone();
    assert!(
        flow::act(
            &p,
            json!({"type":"merge_pr","prId":bid,"expectedHead":expected})
        )
        .unwrap_err()
        .to_string()
        .contains("base")
    );
    git(&p, &["worktree", "remove", a.to_str().unwrap()]);
    git(&p, &["worktree", "remove", b.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn subdirectory_diff_paths_open_directly() {
    let p = repo();
    std::fs::create_dir(p.join("sub")).unwrap();
    std::fs::write(p.join("sub/a.cpp"), "int sub(){return 1;}\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-m", "子工程"]);
    let feat = issue(&p.join("sub"));
    let wt = commit(&p, "pr/1-a", &feat, 2);
    std::fs::write(wt.join("sub/a.cpp"), "int sub(){return 2;}\n").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "修改"]);
    let st = submit(&p.join("sub"), "pr/1-a", None);
    assert_eq!(st.prs[0].diff.len(), 1);
    let rel = &st.prs[0].diff[0].path;
    assert_eq!(rel, "a.cpp");
    assert!(
        flow::pr_file(&p.join("sub"), &st.prs[0].id, rel)
            .unwrap()
            .new
            .is_some()
    );
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn final_cleanup_preserves_new_commits_and_archived_uat_is_frozen() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    let id = st.prs[0].id.clone();
    act(&p, json!({"type":"merge_pr","prId":id}));
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"运行","expect":"2","fail":"1"}]}),
    );
    act(
        &p,
        json!({"type":"submit_uat","issueId":1,"commit":git(&p,&["rev-parse",&feat]),"verdict":"pass","steps":[{"ok":true,"note":"","images":[]}]}),
    );
    std::fs::write(wt.join("new.txt"), "未合并的新工作").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "后续"]);
    let new_head = git(&wt, &["rev-parse", "HEAD"]);
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    let fw = p.with_file_name(format!("{}-feat", p.file_name().unwrap().to_string_lossy()));
    git(&p, &["worktree", "add", fw.to_str().unwrap(), &feat]);
    let st = act(&p, json!({"type":"merge_final","issueId":1}));
    assert_eq!(st.warnings.len(), 2);
    assert_eq!(git(&p, &["rev-parse", "pr/1-a"]), new_head);
    std::fs::write(fw.join("later.txt"), "归档后分支继续工作").unwrap();
    git(&fw, &["add", "."]);
    git(&fw, &["commit", "-m", "后续"]);
    assert!(flow::state(&p).unwrap().uats[0].valid);
    assert!(flow::act(&p, json!({"type":"set_tutorial","issueId":1,"steps":[]})).is_err());
    assert!(
        flow::act(
            &p,
            json!({"type":"set_final_summary","issueId":1,"summary":"更改归档"})
        )
        .is_err()
    );
    git(&p, &["worktree", "remove", fw.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
