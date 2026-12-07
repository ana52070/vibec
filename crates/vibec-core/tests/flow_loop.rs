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
