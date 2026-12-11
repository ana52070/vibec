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

#[test]
fn chinese_issue_with_empty_or_missing_slug_uses_backend_fallback() {
    let p = repo();
    let first = act(&p, json!({"type":"create_issue","title":"报警回差调整","slug":""}));
    assert_eq!(first.issues[0].branch, "feat/1-feature");
    let second = act(&p, json!({"type":"create_issue","title":"传感器校准"}));
    assert_eq!(second.issues[1].branch, "feat/2-feature");
    assert_eq!(git(&p, &["branch", "--show-current"]), "main");
    std::fs::remove_dir_all(p).unwrap();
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
fn agent_identity_roundtrip_and_legacy_records() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-agent", &feat, 21);
    let sections = json!({"what":"测试","why":"测试","principle":"测试","impact":"测试","verify":"测试"});
    let st = act(&p, json!({"type":"submit_pr","issueId":1,"branch":"pr/1-agent","title":"身份","sections":sections,"agent":"codex","tutorial":[{"do":"打开","expect":"可见"}],"summary":"汇总"}));
    let value = serde_json::to_value(&st).unwrap();
    assert_eq!(value["prs"][0]["agent"], "codex");
    assert_eq!(value["issues"][0]["finalSummaryAgent"], "codex");
    assert_eq!(value["uats"][0]["tutorial"][0]["agent"], "codex");
    assert_eq!(value["userName"], "测试");
    let id = &st.prs[0].id;
    let st = act(&p, json!({"type":"request_changes","prId":id,"text":"修改"}));
    let cid = &st.prs[0].comments[0].id;
    let st = act(&p, json!({"type":"submit_pr","issueId":1,"branch":"pr/1-agent","title":"身份","sections":sections,"agent":"future-harness","replies":[{"commentId":cid,"text":"已改","agent":"claude-code"}]}));
    let value = serde_json::to_value(&st).unwrap();
    assert_eq!(value["prs"][0]["agent"], "future-harness");
    assert_eq!(value["prs"][0]["comments"][0]["replies"][0]["agent"], "claude-code");
    act(&p, json!({"type":"set_tutorial","issueId":1,"agent":"gemini-cli","steps":[{"do":"打开","expect":"看到","agent":"opencode"}]}));
    let st = act(&p, json!({"type":"set_final_summary","issueId":1,"summary":"新汇总","agent":"openclaw"}));
    let value = serde_json::to_value(&st).unwrap();
    assert_eq!(value["issues"][0]["finalSummaryAgent"], "openclaw");
    assert_eq!(value["uats"][0]["tutorial"][0]["agent"], "opencode");
    let mut legacy = value["prs"][0].clone();
    legacy.as_object_mut().unwrap().remove("agent");
    assert!(serde_json::from_value::<flow::SmallPr>(legacy).is_ok());
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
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

#[test]
fn ensure_skill_uses_git_common_dir_preserves_legacy_and_falls_back_non_git() {
    let p = repo();
    std::fs::create_dir_all(p.join(".vibec")).unwrap();
    std::fs::write(p.join(".vibec/SKILL.md"), "旧版工作区 SKILL").unwrap();
    git(&p, &["add", ".vibec/SKILL.md"]);
    git(&p, &["commit", "-m", "提交旧版工程内 SKILL"]);

    let common_skill = flow::data_dir(&p).unwrap().join("SKILL.md");
    assert_eq!(
        vibec_core::store::skill_path(&p).canonicalize().ok(),
        None // 尚未写入磁盘
    );
    assert_eq!(vibec_core::store::ensure_skill(&p).unwrap(), "created");
    assert!(common_skill.is_file());
    assert_eq!(
        vibec_core::store::skill_path(&p).canonicalize().unwrap(),
        common_skill.canonicalize().unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(&common_skill)
            .unwrap()
            .replace("\r\n", "\n"),
        vibec_core::store::SKILL_MD.replace("\r\n", "\n")
    );
    // 已跟踪的旧 .vibec/SKILL.md 不被覆盖或删除，工作区保持干净
    assert_eq!(
        std::fs::read_to_string(p.join(".vibec/SKILL.md")).unwrap(),
        "旧版工作区 SKILL"
    );
    assert!(git(&p, &["status", "--porcelain"]).is_empty());

    assert_eq!(vibec_core::store::ensure_skill(&p).unwrap(), "same");
    std::fs::write(&common_skill, "过期规则").unwrap();
    assert_eq!(vibec_core::store::ensure_skill(&p).unwrap(), "updated");
    assert_eq!(
        std::fs::read_to_string(&common_skill)
            .unwrap()
            .replace("\r\n", "\n"),
        vibec_core::store::SKILL_MD.replace("\r\n", "\n")
    );

    let wt = p.with_file_name(format!("{}-wt", p.file_name().unwrap().to_string_lossy()));
    git(
        &p,
        &["worktree", "add", "-b", "feat/skill-wt", wt.to_str().unwrap()],
    );
    assert_eq!(vibec_core::store::ensure_skill(&wt).unwrap(), "same");
    assert_eq!(
        vibec_core::store::skill_path(&wt).canonicalize().unwrap(),
        common_skill.canonicalize().unwrap()
    );
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(&p).unwrap();

    // 非 git 仓库回退到 .vibec/SKILL.md
    let non_git = std::env::temp_dir().join(format!(
        "vibec-non-git-skill-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&non_git).unwrap();
    assert_eq!(vibec_core::store::ensure_skill(&non_git).unwrap(), "created");
    let local_skill = non_git.join(".vibec/SKILL.md");
    assert!(local_skill.is_file());
    assert_eq!(vibec_core::store::skill_path(&non_git), local_skill);
    assert_eq!(vibec_core::store::ensure_skill(&non_git).unwrap(), "same");
    std::fs::remove_dir_all(non_git).unwrap();
}

#[test]
fn merge_ignores_untracked_vibec_files_but_blocks_tracked_and_other_dirty() {
    let p = repo();
    std::fs::create_dir_all(p.join(".vibec")).unwrap();
    std::fs::write(p.join(".vibec/SKILL.md"), "旧规则").unwrap();
    git(&p, &["add", ".vibec/SKILL.md"]);
    git(&p, &["commit", "-m", "提交工程级 SKILL"]);

    assert_eq!(vibec_core::store::ensure_skill(&p).unwrap(), "created");
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    act(&p, json!({"type":"merge_pr","prId":st.prs[0].id}));
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"上电观察指示灯","expect":"LED 常亮"}]}),
    );
    act(
        &p,
        json!({"type":"submit_uat","issueId":1,"commit":git(&p,&["rev-parse",&feat]),"verdict":"pass","steps":[{"ok":true,"note":"亮","images":[]}]}),
    );

    // 写入 .vibec 未跟踪文件（如 layout.json、symbols-cache）
    std::fs::write(p.join(".vibec/layout.json"), "{}").unwrap();
    std::fs::write(p.join(".vibec/symbols-cache-v1.json"), "{}").unwrap();

    // 脏了已跟踪的 .vibec/SKILL.md 与其他未跟踪文件，必须拦截并列出路径
    std::fs::write(p.join(".vibec/SKILL.md"), "人为修改").unwrap();
    std::fs::write(p.join("scratch.txt"), "临时文件").unwrap();
    let err = flow::act(&p, json!({"type":"merge_final","issueId":1}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("工作区有未提交的改动"), "{err}");
    assert!(err.contains(".vibec/SKILL.md"), "{err}");
    assert!(err.contains("scratch.txt"), "{err}");

    // 恢复已跟踪文件并移除非 .vibec 未跟踪文件后，只剩 .vibec 下未跟踪文件，应能合并到 main
    git(&p, &["checkout", "--", ".vibec/SKILL.md"]);
    std::fs::remove_file(p.join("scratch.txt")).unwrap();
    let st = act(&p, json!({"type":"merge_final","issueId":1}));
    assert_eq!(st.issues[0].status, "closed");
    assert!(p.join(".vibec/layout.json").is_file());
    assert!(p.join(".vibec/symbols-cache-v1.json").is_file());
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn uat_tutorial_optional_fail_limit_and_prompt_rules() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-a", &feat, 2);
    let st = submit(&p, "pr/1-a", None);
    act(&p, json!({"type":"merge_pr","prId":st.prs[0].id}));
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);

    // 省略 fail 应成功，且默认空串、source="ai"
    let st = act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"串口发送 T?","expect":"回复 temp=xx.x,alarm=0/1"}]}),
    );
    assert_eq!(st.uats[0].tutorial[0].fail, "");
    assert_eq!(st.uats[0].tutorial[0].source, "ai");
    let hash_omitted = st.uats[0].tutorial_hash.clone();

    // fail 为 null 与显式 "" 计算出的 tutorialHash 保持一致
    let st = act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"串口发送 T?","expect":"回复 temp=xx.x,alarm=0/1","fail":null}]}),
    );
    assert_eq!(st.uats[0].tutorial_hash, hash_omitted);

    // 兼容旧数据含非空 fail
    let _ = act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"串口发送 T?","expect":"回复 temp=xx.x,alarm=0/1","fail":"超时无回复"}]}),
    );

    // 必填 do/expect 与空数组、上限 6 条校验
    assert!(
        flow::act(
            &p,
            json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"  ","expect":"ok"}]})
        )
        .is_err()
    );
    assert!(
        flow::act(
            &p,
            json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"ok","expect":" "}]})
        )
        .is_err()
    );
    assert!(flow::act(&p, json!({"type":"set_tutorial","issueId":1,"steps":[]})).is_err());
    let seven: Vec<_> = (1..=7)
        .map(|i| json!({"do": format!("步骤{i}"), "expect": "正常"}))
        .collect();
    let err = flow::act(&p, json!({"type":"set_tutorial","issueId":1,"steps": seven}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("最多 6"), "{err}");

    let six: Vec<_> = (1..=6)
        .map(|i| json!({"do": format!("步骤{i}"), "expect": "正常"}))
        .collect();
    act(&p, json!({"type":"set_tutorial","issueId":1,"steps": six}));
    assert!(
        flow::act(
            &p,
            json!({"type":"add_tutorial_step","issueId":1,"step":{"do":"第7步","expect":"正常"}})
        )
        .is_err()
    );

    // 保存一个无 fail 的用户步骤并提交 UAT 通过，再验证提示词规则
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"串口发送 T?","expect":"回复 temp=xx.x,alarm=0/1","source":"user"}]}),
    );
    act(
        &p,
        json!({"type":"submit_uat","issueId":1,"commit":git(&p,&["rev-parse",&feat]),"verdict":"pass","steps":[{"ok":true,"note":"ok","images":[]}]}),
    );
    let prompt = flow::build_prompt(&p, vec![1], vec![], String::new()).unwrap();
    assert!(prompt.contains(&vibec_core::store::skill_path(&p).display().to_string()));
    assert!(prompt.contains("2–4 条"));
    assert!(prompt.contains("禁止让用户核对 git 历史"));
    assert!(prompt.contains("Markdown"));
    assert!(prompt.contains("串口发送 T?"));
    assert!(prompt.contains("- 操作：串口发送 T? → 应看到：回复 temp=xx.x,alarm=0/1\n"));
    std::fs::remove_dir_all(p).unwrap();
}

fn description(branch: &str) -> Value {
    json!({"type":"submit_pr","issueId":1,"branch":branch,"title":"测试",
        "sections":{"what":"测试","why":"测试","principle":"测试","impact":"测试","verify":"测试"},
        "uat":{"impact":"updated","note":"新增操作"},
        "tutorial":[{"do":"打开面板","expect":"显示结果","source":"user"}],
        "summary":"## 功能\n- 显示结果"})
}

#[test]
fn submission_maintains_uat_summary_and_cached_function_ids() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-draft", &feat, 2);
    let mut invalid = description("pr/1-draft");
    invalid["tutorial"][0]["expect"] = json!("");
    assert!(flow::act(&p, invalid).is_err());
    assert!(flow::state(&p).unwrap().prs.is_empty());
    let st = act(&p, description("pr/1-draft"));
    let v = serde_json::to_value(&st).unwrap();
    assert_eq!(v["prs"][0]["uatImpact"], "updated");
    assert_eq!(v["prs"][0]["uatNote"], "新增操作");
    assert_eq!(st.issues[0].final_summary, "## 功能\n- 显示结果");
    assert_eq!(st.uats[0].tutorial[0].source, "user");
    assert_eq!(st.user_steps.len(), 1);
    let changes = flow::pr_changes(&p, &st.prs[0].id).unwrap();
    let ids: Vec<_> = changes.functions.iter().map(|f| f.id.clone()).collect();
    assert!(!ids.is_empty());
    assert_eq!(v["prs"][0]["touchedFunctions"], json!(ids));
    let cache = p.join(".git/vibec/cache").join(format!(
        "touched-v1-{}-{}.json",
        st.prs[0].base_commit, st.prs[0].head
    ));
    assert!(cache.exists());
    let modified = std::fs::metadata(&cache).unwrap().modified().unwrap();
    let again = flow::state(&p).unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap()["prs"][0]["touchedFunctions"], json!(ids));
    assert_eq!(std::fs::metadata(&cache).unwrap().modified().unwrap(), modified);
    // 缓存命中必须直接使用已存快照，不再调用函数分析。
    std::fs::write(&cache, r#"["cached-function-id"]"#).unwrap();
    assert_eq!(serde_json::to_value(flow::state(&p).unwrap()).unwrap()["prs"][0]["touchedFunctions"], json!(["cached-function-id"]));
    let stored: Value = serde_json::from_slice(&std::fs::read(p.join(".git/vibec/prs").join(format!("{}.json", st.prs[0].id))).unwrap()).unwrap();
    assert_eq!(stored["uatImpact"], "updated");
    assert_eq!(stored["uatNote"], "新增操作");
    let st = act(&p, json!({"type":"merge_pr","prId":st.prs[0].id}));
    assert_eq!(st.issues[0].status, "awaiting_uat");
    assert!(!st.issues[0].needs_tutorial);
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn merge_pr_syncs_main_and_final_syncs_other_issues() {
    let p = repo();
    let feat = issue(&p);
    let other = act(&p, json!({"type":"create_issue","title":"新增操作"})).issues[1]
        .branch
        .clone();
    let wt = commit(&p, "pr/1-auto", &feat, 2);
    let st = act(&p, description("pr/1-auto"));
    std::fs::write(p.join("main.txt"), "显示结果").unwrap();
    git(&p, &["add", "main.txt"]);
    git(&p, &["commit", "-m", "显示结果"]);
    let main = git(&p, &["rev-parse", "main"]);
    let st = act(&p, json!({"type":"merge_pr","prId":st.prs[0].id}));
    git(&p, &["merge-base", "--is-ancestor", &main, &feat]);
    assert_eq!(st.issues[0].status, "awaiting_uat");
    act(
        &p,
        json!({"type":"submit_uat","issueId":1,"commit":git(&p,&["rev-parse",&feat]),"verdict":"pass","steps":[{"ok":true}]}),
    );
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    act(&p, json!({"type":"merge_final","issueId":1}));
    git(&p, &["merge-base", "--is-ancestor", "main", &other]);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn sync_conflict_preserves_branches_and_manual_action_can_retry() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-conflict", &feat, 2);
    std::fs::write(wt.join("a.cpp"), "int f(){ return 2; }\n").unwrap();
    git(&wt, &["add", "a.cpp"]);
    git(&wt, &["commit", "-m", "显示结果"]);
    let st = submit(&p, "pr/1-conflict", None);
    std::fs::write(p.join("a.cpp"), "int f(){ return 3; }\n").unwrap();
    git(&p, &["add", "a.cpp"]);
    git(&p, &["commit", "-m", "显示结果"]);
    let main = git(&p, &["rev-parse", "main"]);
    let st = act(&p, json!({"type":"merge_pr","prId":st.prs[0].id}));
    assert_eq!(st.issues[0].status, "awaiting_sync");
    assert_eq!(
        serde_json::to_value(&st).unwrap()["issues"][0]["syncConflict"],
        true
    );
    assert!(!st.warnings.is_empty());
    let before = git(&p, &["rev-parse", &feat]);
    let st = act(&p, json!({"type":"sync_main","issueId":1}));
    assert_eq!(git(&p, &["rev-parse", &feat]), before);
    assert_eq!(git(&p, &["rev-parse", "main"]), main);
    assert_eq!(
        serde_json::to_value(&st).unwrap()["issues"][0]["syncConflict"],
        true
    );
    // 测试 AI 显示结果显示结果显示结果
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    let resolved = commit(&p, "resolution", &feat, 9);
    git(
        &resolved,
        &["merge", "-s", "ours", "main", "-m", "显示结果"],
    );
    git(
        &p,
        &[
            "update-ref",
            &format!("refs/heads/{feat}"),
            &git(&resolved, &["rev-parse", "HEAD"]),
        ],
    );
    let st = act(&p, json!({"type":"sync_main","issueId":1}));
    assert_eq!(
        serde_json::to_value(&st).unwrap()["issues"][0]["syncConflict"],
        false
    );
    git(&p, &["worktree", "remove", resolved.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn manual_sync_merges_main_without_changing_tutorial() {
    let p = repo();
    let feat = issue(&p);
    act(
        &p,
        json!({"type":"set_tutorial","issueId":1,"steps":[{"do":"测试","expect":"测试"}]}),
    );
    git(&p, &["commit", "--allow-empty", "-m", "显示结果"]);
    let st = act(&p, json!({"type":"sync_main","issueId":1}));
    git(&p, &["merge-base", "--is-ancestor", "main", &feat]);
    assert_eq!(st.uats[0].tutorial[0].do_text, "测试");
    std::fs::remove_dir_all(p).unwrap();
}


#[test]
fn stack_sync_skips_other_worktree_then_invalidates_report_on_retry() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-stack-sync", &feat, 2);
    let st = act(&p, description("pr/1-stack-sync"));
    let feat_wt = p.with_file_name(format!("{}-feat", p.file_name().unwrap().to_string_lossy()));
    git(&p, &["worktree", "add", feat_wt.to_str().unwrap(), &feat]);
    // PR 合并目标被另一 worktree 占用时仍由原有保护阻止操作。
    let failed = flow::act(&p, json!({"type":"merge_stack","prId":st.prs[0].id,"expectedHeads":{&st.prs[0].id: &st.prs[0].head}}));
    assert!(failed.is_err());
    git(&p, &["worktree", "remove", feat_wt.to_str().unwrap()]);
    let st = act(&p, json!({"type":"merge_stack","prId":st.prs[0].id}));
    act(&p, json!({"type":"submit_uat","issueId":1,"commit":st.issues[0].feat_head,"verdict":"pass","steps":[{"ok":true}]}));
    let before = git(&p, &["rev-parse", &feat]);
    git(&p, &["commit", "--allow-empty", "-m", "主干推进"]);
    git(&p, &["worktree", "add", feat_wt.to_str().unwrap(), &feat]);
    let st = act(&p, json!({"type":"sync_main","issueId":1}));
    assert_eq!(git(&p, &["rev-parse", &feat]), before);
    assert!(st.issues[0].sync_conflict);
    assert!(!st.warnings.is_empty());
    assert!(st.uats[0].valid);
    git(&p, &["worktree", "remove", feat_wt.to_str().unwrap()]);
    let st = act(&p, json!({"type":"sync_main","issueId":1}));
    assert!(!st.issues[0].sync_conflict);
    assert!(!st.uats[0].valid);
    assert_eq!(st.uats[0].tutorial[0].do_text, "打开面板");
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn legacy_pr_defaults_and_invalid_optional_fields_are_safe() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-legacy", &feat, 2);
    let st = submit(&p, "pr/1-legacy", None);
    let mut legacy = serde_json::to_value(&st.prs[0]).unwrap();
    for name in ["uatImpact", "uatNote", "touchedFunctions"] { legacy.as_object_mut().unwrap().remove(name); }
    let legacy: flow::SmallPr = serde_json::from_value(legacy).unwrap();
    assert!(legacy.uat_impact.is_none());
    assert!(legacy.uat_note.is_none());
    assert!(legacy.touched_functions.is_empty());
    for bad in [json!({"impact":"invalid","note":"说明"}), json!({"impact":"none","note":" "})] {
        let mut v = description("pr/1-legacy");
        v["uat"] = bad;
        assert!(flow::act(&p, v).is_err());
    }
    let mut v = description("pr/1-legacy");
    v["tutorial"] = json!(vec![json!({"do":"打开","expect":"显示"});7]);
    assert!(flow::act(&p, v).is_err());
    assert!(flow::state(&p).unwrap().uats.is_empty());
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn canvas_needs_roundtrip_append_and_prompt() {
    let p = repo();
    let need = json!({"id":"need-1","kind":"modify","fnId":"a.cpp#f","stepKey":"a.cpp#f:0","before":"原","after":"新","text":"修改 f"});
    let st = act(&p, json!({"type":"create_issue","title":"画布","needs":[need]}));
    assert_eq!(serde_json::to_value(&st.issues[0]).unwrap()["needs"][0]["id"], "need-1");
    let st = act(&p, json!({"type":"append_needs","issueId":1,"needs":[{"id":"need-2","kind":"add","text":"加一步"}]}));
    assert_eq!(serde_json::to_value(&st.issues[0]).unwrap()["needs"].as_array().unwrap().len(), 2);
    let prompt = flow::build_prompt(&p, vec![1], vec![], String::new()).unwrap();
    assert!(prompt.contains("本 issue 的需求清单（来自用户画布）"));
    assert!(prompt.contains("fulfills") && prompt.contains("need-1"));
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn canvas_call_draft_and_need_roundtrip() {
    let p = repo();
    let draft = json!({"id":"call-1","kind":"add_call","fnId":"a.cpp#f","after":"a.cpp#g","meta":{"fromFnId":"a.cpp#f","toFnId":"a.cpp#g","fromSide":"bottom","toSide":"top"}});
    flow::save_drafts(&p, vec![serde_json::from_value(draft.clone()).unwrap()]).unwrap();
    assert_eq!(serde_json::to_value(&flow::read_drafts(&p).unwrap()[0]).unwrap()["meta"], draft["meta"]);
    let need = json!({"id":"call-1","kind":"add_call","fnId":"a.cpp#f","after":"a.cpp#g","text":"让 f 调用 g"});
    let st = act(&p, json!({"type":"create_issue","title":"增加调用","needs":[need]}));
    assert_eq!(st.issues[0].needs[0].after.as_deref(), Some("a.cpp#g"));
    assert!(flow::read_drafts(&p).unwrap().is_empty());
    assert!(flow::build_prompt(&p, vec![1], vec![], String::new()).unwrap().contains("让 f 调用 g"));
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn canvas_drafts_shared_lock_old_data_and_annot_prompt() {
    let p=repo();
    let draft:flow::Draft=serde_json::from_value(json!({"id":"d","kind":"modify","fnId":"a.cpp#f","stepKey":"a.cpp#f:0","before":"旧","after":"新"})).unwrap();
    flow::save_drafts(&p,vec![draft]).unwrap();
    assert_eq!(flow::read_drafts(&p).unwrap()[0].after.as_deref(),Some("新"));
    let roots:Vec<_>=(0..4).map(|_|p.clone()).collect();
    let jobs:Vec<_>=roots.into_iter().map(|root|std::thread::spawn(move||{let ds=flow::read_drafts(&root).unwrap();flow::save_drafts(&root,ds).unwrap();})).collect();
    for job in jobs {job.join().unwrap();}
    let st=act(&p,json!({"type":"create_issue","title":"旧数据"}));
    let mut old=serde_json::to_value(&st.issues[0]).unwrap();old.as_object_mut().unwrap().remove("needs");
    assert!(serde_json::from_value::<flow::Issue>(old).unwrap().needs.is_empty());
    let task=flow::AnnotateTask{fn_ids:vec!["a.cpp#f".into()],all_missing:true,stale:true};
    let prompt=flow::build_prompt_with_annotate(&p,vec![],vec![],String::new(),Some(task)).unwrap();
    assert!(prompt.contains("补写白话说明（annot）")&&prompt.contains("blocks")&&prompt.contains("相对函数首行的行偏移")&&prompt.contains("不走 PR"));
    std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn canvas_reconcile_claims_fact_missing_extra_and_empty() {
    let needs:Vec<flow::Need>=serde_json::from_value(json!([
        {"id":"a","kind":"modify","fnId":"a.c#f","text":"改 f"},
        {"id":"b","kind":"modify","fnId":"a.c#g","text":"改 g"},
        {"id":"c","kind":"modify","fnId":"a.c#h","text":"改 h"}
    ])).unwrap();
    let r=flow::reconcile_needs(&needs,&["a".into(),"b".into()],&["a.c#f".into(),"a.c#extra".into(),".vibec/data.json#f".into()]).unwrap();
    assert_eq!(r.items.iter().map(|x|x.status.as_str()).collect::<Vec<_>>(),["ok","claimed_unverified","missing"]);
    assert_eq!(r.extra,["a.c#extra"]);
    assert!(flow::reconcile_needs(&[],&[],&[]).is_none());
}

#[test]
fn canvas_drafts_wait_for_store_lock_and_share_worktree() {
    let p=repo();
    flow::save_drafts(&p,vec![]).unwrap();
    let file=std::fs::OpenOptions::new().read(true).write(true).open(flow::data_dir(&p).unwrap().join("store.lock")).unwrap();
    file.lock().unwrap();
    let root=p.clone();let (tx,rx)=std::sync::mpsc::channel();
    let job=std::thread::spawn(move||{flow::save_drafts(&root,serde_json::from_value(json!([{"id":"shared","kind":"add","after":"共享草稿"}])).unwrap()).unwrap();tx.send(()).unwrap();});
    assert!(rx.recv_timeout(std::time::Duration::from_millis(150)).is_err());
    file.unlock().unwrap();job.join().unwrap();rx.recv().unwrap();
    let wt=p.with_extension("wt");git(&p,&["worktree","add","-b","draft-test",wt.to_str().unwrap()]);
    assert_eq!(flow::read_drafts(&wt).unwrap()[0].id,"shared");
    git(&p,&["worktree","remove",wt.to_str().unwrap()]);std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn canvas_fulfills_survives_storage_and_reconcile_cache_tracks_appended_needs() {
    let p=repo();let feat=issue(&p);
    let wt=commit(&p,"pr/1-needs",&feat,2);
    act(&p,json!({"type":"append_needs","issueId":1,"needs":[{"id":"one","kind":"new_fn","fnId":"b2.cpp#f2","text":"增加 f2"}]}));
    let st=act(&p,json!({"type":"submit_pr","issueId":1,"branch":"pr/1-needs","title":"实现需求","fulfills":["one"],"sections":{"what":"增加 f2","why":"需求","principle":"b2.cpp:1","impact":"增加函数","verify":"测试"}}));
    assert_eq!(st.prs[0].fulfills,["one"]);assert_eq!(st.prs[0].reconcile.as_ref().unwrap().items[0].status,"ok");
    let mut old=serde_json::to_value(&st.prs[0]).unwrap();old.as_object_mut().unwrap().remove("fulfills");old.as_object_mut().unwrap().remove("reconcile");
    let legacy:flow::SmallPr=serde_json::from_value(old).unwrap();assert!(legacy.fulfills.is_empty()&&legacy.reconcile.is_none());
    let st=act(&p,json!({"type":"append_needs","issueId":1,"needs":[{"id":"two","kind":"modify","fnId":"a.cpp#f","text":"再改 f"}]}));
    assert_eq!(st.prs[0].reconcile.as_ref().unwrap().items.len(),2);assert_eq!(st.prs[0].reconcile.as_ref().unwrap().items[1].status,"missing");
    assert_eq!(flow::state(&p).unwrap().prs[0].fulfills,["one"]);
    git(&p,&["worktree","remove",wt.to_str().unwrap()]);std::fs::remove_dir_all(p).unwrap();
}
#[test]
fn free_cards_round_trip_issue_and_prompt() {
    let p=repo();
    let cards=json!([
        {"id":"card","kind":"free_card","text":"参数错误时显示帮助","x":12.5,"y":-20,"w":280,"h":160},
        {"id":"link","kind":"free_link","from":"card","to":"a.cpp#f:0"}
    ]);
    flow::save_drafts(&p,serde_json::from_value(cards.clone()).unwrap()).unwrap();
    let saved=serde_json::to_value(flow::read_drafts(&p).unwrap()).unwrap();
    assert_eq!(saved[0]["x"],12.5);assert_eq!(saved[1]["to"],"a.cpp#f:0");
    let needs=json!([
        {"id":"card","kind":"free_card","text":"参数错误时显示帮助\n连接：f（a.cpp:1）\n附近函数：f（a.cpp:1）","canvas":cards[0]},
        {"id":"link","kind":"free_link","text":"卡片关联到 f","canvas":cards[1]}
    ]);
    let st=act(&p,json!({"type":"create_issue","title":"帮助信息","needs":needs}));
    assert!(st.drafts.is_empty());
    assert_eq!(serde_json::to_value(&st.issues[0].needs).unwrap()[0]["canvas"]["w"].as_f64(),Some(280.0));
    let prompt=flow::build_prompt(&p,vec![1],vec![],String::new()).unwrap();
    assert!(prompt.contains("用户在画布上的自由卡片"));
    assert!(prompt.contains("参数错误时显示帮助")&&prompt.contains("a.cpp:1")&&prompt.contains("语义需求"));
    assert!(flow::save_drafts(&p,serde_json::from_value(json!([{"id":"bad","kind":"free_card","w":-1}])).unwrap()).is_err());
    std::fs::remove_dir_all(p).unwrap();
}


#[test]
fn build_prompt_full_handles_unsubmitted_drafts_and_annotate_without_duplicate_extra() {
    assert_eq!(flow::render_unsubmitted_drafts_prompt(&[]), "");

    let p = repo();
    let _feat = issue(&p);
    let drafts: Vec<flow::Draft> = serde_json::from_value(json!([
        {"id": "c1", "kind": "free_card", "text": "参数校验失败提示", "x": 10.0, "y": 20.0, "w": 240.0, "h": 140.0},
        {"id": "c2", "kind": "free_card", "text": "   ", "x": 300.0, "y": 20.0, "w": 200.0, "h": 120.0},
        {"id": "l1", "kind": "free_link", "from": "c1", "to": "a.cpp#f:0"},
        {"id": "m1", "kind": "modify", "fnId": "a.cpp#f", "stepKey": "a.cpp#f:0", "before": "返回1", "after": "返回校验码"},
        {"id": "call1", "kind": "add_call", "fnId": "a.cpp#f", "after": "a.cpp#helper", "name": "helper"},
        {"id": "fn1", "kind": "new_fn", "fnId": "a.cpp#helper", "name": "helper", "after": "辅助校验函数"}
    ])).unwrap();
    flow::save_drafts(&p, drafts).unwrap();

    // 1. include_drafts = false（含 build_prompt_with_annotate 向后兼容）不输出未提交草稿
    let without_drafts = flow::build_prompt_full(&p, vec![1], vec![], "附加约束".into(), None, false).unwrap();
    assert!(!without_drafts.contains("未提交的画布草稿与自由卡片"));
    assert!(!without_drafts.contains("参数校验失败提示"));
    assert!(!without_drafts.contains("返回校验码"));
    let compat = flow::build_prompt_with_annotate(&p, vec![1], vec![], "附加约束".into(), None).unwrap();
    assert_eq!(compat, without_drafts);

    // 2. 有选定 issue + include_drafts = true
    let with_issue = flow::build_prompt_full(&p, vec![1], vec![], "附加约束".into(), None, true).unwrap();
    assert!(with_issue.contains("## 未提交的画布草稿与自由卡片"));
    assert!(with_issue.contains("- [自由卡片 c1] 参数校验失败提示（连接：a.cpp#f:0）"), "{with_issue}");
    assert!(with_issue.contains("- [自由卡片 c2] 空白自由卡片"), "{with_issue}");
    assert!(with_issue.contains("- [自由连线 l1] c1 → a.cpp#f:0"), "{with_issue}");
    assert!(with_issue.contains("- [m1] 修改步骤（类型：modify；函数：a.cpp#f；步骤：a.cpp#f:0；原：返回1 → 新：返回校验码）"), "{with_issue}");
    assert!(with_issue.contains("- [call1] 新增调用（类型：add_call；名称：helper；函数：a.cpp#f；新：a.cpp#helper）"), "{with_issue}");
    assert!(with_issue.contains("- [fn1] 新建函数（类型：new_fn；名称：helper；函数：a.cpp#helper；新：辅助校验函数）"), "{with_issue}");
    let drafts_idx = with_issue.find("## 未提交的画布草稿与自由卡片").unwrap();
    let extra_idx = with_issue.find("## 附加要求").unwrap();
    assert!(drafts_idx < extra_idx);
    assert_eq!(with_issue.matches("## 附加要求").count(), 1);
    assert_eq!(with_issue.matches("附加约束").count(), 1);

    // 3. 无选定 issue / 仅草稿场景（annotate = None）仍包含 SKILL.md、固定规矩与草稿段
    let skill = vibec_core::store::skill_path(&p);
    let _ = std::fs::remove_file(&skill);
    let drafts_only = flow::build_prompt_full(&p, vec![], vec![], "仅草稿附加".into(), None, true).unwrap();
    assert!(skill.is_file());
    assert!(drafts_only.contains(&skill.display().to_string()));
    assert!(drafts_only.contains("## 固定规矩"));
    assert!(drafts_only.contains("## 未提交的画布草稿与自由卡片"));
    assert!(drafts_only.contains("参数校验失败提示"));
    assert!(drafts_only.find("## 未提交的画布草稿与自由卡片").unwrap() < drafts_only.find("## 附加要求").unwrap());
    assert_eq!(drafts_only.matches("## 附加要求").count(), 1);

    // 4. annotate + include_drafts 同时开启（有 issue 与无 issue 两种情况）不重复输出 extra
    let task = flow::AnnotateTask { fn_ids: vec!["a.cpp#f".into()], all_missing: true, stale: false };
    let annot_with_issue = flow::build_prompt_full(&p, vec![1], vec![], "不重复附加".into(), Some(task.clone()), true).unwrap();
    assert!(annot_with_issue.contains("## 未提交的画布草稿与自由卡片"));
    assert!(annot_with_issue.contains("## 补写白话说明（annot）"));
    assert!(annot_with_issue.find("## 未提交的画布草稿与自由卡片").unwrap() < annot_with_issue.find("## 附加要求").unwrap());
    assert_eq!(annot_with_issue.matches("## 附加要求").count(), 1, "{annot_with_issue}");
    assert_eq!(annot_with_issue.matches("不重复附加").count(), 1, "{annot_with_issue}");

    let annot_drafts_only = flow::build_prompt_full(&p, vec![], vec![], "仅草稿标注附加".into(), Some(task), true).unwrap();
    assert!(annot_drafts_only.contains(&skill.display().to_string()));
    assert!(annot_drafts_only.contains("## 未提交的画布草稿与自由卡片"));
    assert!(annot_drafts_only.contains("## 补写白话说明（annot）"));
    assert!(annot_drafts_only.find("## 未提交的画布草稿与自由卡片").unwrap() < annot_drafts_only.find("## 附加要求").unwrap());
    assert_eq!(annot_drafts_only.matches("## 附加要求").count(), 1, "{annot_drafts_only}");
    assert_eq!(annot_drafts_only.matches("仅草稿标注附加").count(), 1, "{annot_drafts_only}");

    // 5. drafts 为空时即使 include_drafts = true 也不输出草稿段
    flow::save_drafts(&p, vec![]).unwrap();
    let empty_drafts = flow::build_prompt_full(&p, vec![1], vec![], String::new(), None, true).unwrap();
    assert!(!empty_drafts.contains("未提交的画布草稿与自由卡片"));

    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn pr_merge_applies_only_review_layout_edits() {
    let p = repo();
    let feat = issue(&p);
    let wt = commit(&p, "pr/1-layout", &feat, 2);
    let state = act(&p, description("pr/1-layout"));
    let pr = &state.prs[0];
    let patch = json!({
        "pages": {"a.cpp#f": {"positions": {"moved": [42, 18]}, "expanded": {"open": true, "old": false}, "expandedTools": {"leaf": true}}},
        "hidden": {"a.cpp#f": true},
        "edgeSides": {"e1": [2, 0], "e2": null}
    });
    let mut layout = vibec_core::store::Layout::default();
    layout.views.insert("framework.v4".into(), json!({"a.cpp#f": {"positions": {"keep": [3, 4]}, "expanded": ["old", "keep"], "expandedTools": []}}));
    layout.views.insert("framework.v4.edgeSides".into(), json!({"e1": [0, 2], "e2": [1, 3], "keep": [3, 1]}));
    vibec_core::store::save_layout(&p, &layout).unwrap();
    assert!(flow::act(&p, json!({"type": "merge_pr", "prId": pr.id, "expectedHead": "stale", "reviewLayouts": {(&pr.id): patch}})).is_err());
    assert_eq!(vibec_core::store::load_layout(&p).unwrap().views, layout.views);
    let state = act(&p, json!({"type": "merge_pr", "prId": pr.id, "expectedHead": pr.head, "reviewLayouts": {(&pr.id): patch}}));
    assert_eq!(state.prs[0].status, "merged");
    let layout = vibec_core::store::load_layout(&p).unwrap();
    assert_eq!(layout.views["framework.v4"]["a.cpp#f"]["positions"], json!({"moved": [42.0, 18.0], "keep": [3, 4]}));
    assert_eq!(layout.views["framework.v4"]["a.cpp#f"]["expanded"], json!(["keep", "open"]));
    assert_eq!(layout.views["framework.v4"]["a.cpp#f"]["expandedTools"], json!(["leaf"]));
    assert_eq!(layout.views["framework.v4.hidden"]["a.cpp#f"], true);
    assert_eq!(layout.views["framework.v4.edgeSides"], json!({"e1": [2, 0], "keep": [3, 1]}));
    git(&p, &["worktree", "remove", wt.to_str().unwrap()]);
    std::fs::remove_dir_all(p).unwrap();
}
