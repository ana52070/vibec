use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use vibec_flow::{
    close, comment, create, create_with, drawing, finish, fix, issues, merge, outside, prompt,
    reject, reopen, rules, seen, set_rules, start, submit, uat_head, uat_pic, uat_save, uat_submit,
    uncomment, Ask, Desc, OutsideNote, Rules, UatItem, UatStep,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRepo {
    base: PathBuf,
    root: PathBuf,
}

impl TempRepo {
    fn new(name: &str) -> Self {
        vibec_lang::set("zh");
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let base = std::env::temp_dir().join(format!("vibec_flow_test_{pid}_{id}_{name}"));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("repo");
        fs::create_dir_all(&root).unwrap();
        let repo = Self { base, root };
        repo.git(&["init", "-b", "main"]);
        repo.write("src/app.rs", &base_code());
        repo.write(".vibec/canvas.json", &base_canvas());
        repo.git(&["add", "."]);
        repo.git(&["commit", "-m", "init"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.root, args)
    }

    fn write(&self, rel: &str, content: &str) {
        let p = self.root.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, content).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-c")
        .arg("core.quotepath=false")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed in {:?}:\nstdout: {}\nstderr: {}",
        args,
        dir,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

fn write_in(dir: &Path, rel: &str, content: &str) {
    let p = dir.join(rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(p, content).unwrap();
}

fn base_code() -> String {
    "fn alpha() {\n    let x = 1;\n}\n\nfn beta() {\n    let y = 2;\n}\n".to_string()
}

fn base_canvas() -> String {
    r#"{
  "project": "demo",
  "root": "alpha",
  "functions": [
    {
      "id": "alpha",
      "title": "alpha()",
      "file": "src/app.rs",
      "sig": "fn alpha()",
      "steps": [
        {"id": "a1", "t": "初始化 x", "m": "let x = 1;"}
      ]
    },
    {
      "id": "beta",
      "title": "beta()",
      "file": "src/app.rs",
      "sig": "fn beta()",
      "steps": [
        {"id": "b1", "t": "初始化 y", "m": "let y = 2;"}
      ]
    }
  ]
}"#
    .to_string()
}

fn valid_desc(title: &str) -> Desc {
    Desc {
        title: title.to_string(),
        by: "claude".to_string(),
        what: "改了代码".to_string(),
        why: "满足需求".to_string(),
        how: "直接调整逻辑".to_string(),
        impact: "影响 demo".to_string(),
        verify: "运行测试通过".to_string(),
        asks: vec![Ask {
            ask: "实现功能".to_string(),
            say: "已实现".to_string(),
            step: "a1".to_string(),
        }],
        notes: vec![],
        replies: BTreeMap::new(),
        uat: vec![UatStep {
            action: "运行主流程并观察输出".to_string(),
            see: "输出预期结果且无报错".to_string(),
            fail: "报错或结果不对".to_string(),
        }],
        no_uat: String::new(),
        outside: vec![],
    }
}

fn pass_all_uat(root: &Path, id: u64) {
    let issue = issues(root)
        .unwrap()
        .into_iter()
        .find(|i| i.id == id)
        .unwrap();
    let mut steps = issue.uat.steps;
    for s in &mut steps {
        s.result = "ok".to_string();
    }
    let head = uat_head(root, id).unwrap();
    uat_submit(root, id, steps, "", "pass", &head).unwrap();
}

#[test]
fn full_lifecycle_and_main_worktree_isolation() {
    let repo = TempRepo::new("full");

    // 主工作区提前准备未提交改动、暂存改动和未跟踪文件
    repo.write("src/app.rs", "fn dirty() { let z = 99; }\n");
    let staged_content = "staged content\n";
    repo.write("staged.txt", staged_content);
    repo.git(&["add", "staged.txt"]);
    let untracked_content = "untracked 中文\n";
    repo.write("notes.txt", untracked_content);

    let orig_branch = repo.git(&["symbolic-ref", "--short", "HEAD"]);
    let orig_app_bytes = fs::read(repo.root.join("src/app.rs")).unwrap();
    let orig_staged_bytes = fs::read(repo.root.join("staged.txt")).unwrap();
    let orig_notes_bytes = fs::read(repo.root.join("notes.txt")).unwrap();

    let issue = create(&repo.root, "演示需求", "需求正文", None).unwrap();
    assert_eq!(issue.target, "main");
    let orig_status = repo.git(&["status", "--porcelain"]);

    assert!(
        !repo
            .git(&["status", "--porcelain", "-uall"])
            .contains(".vibec"),
        "建需求不该让用户多出没提交的文件"
    );
    // 确认 .vibec/.gitignore 包含 issues/ 和 work/
    let gi = repo.read(".vibec/.gitignore");
    assert!(gi.contains("issues/"));
    assert!(gi.contains("work/"));

    // PR 1
    let s1 = start(&repo.root, issue.id).unwrap();
    assert_eq!(s1.n, 1);
    let wt = PathBuf::from(&s1.dir);
    write_in(
        &wt,
        "src/app.rs",
        "fn alpha() {\n    let x = 10;\n}\n\nfn beta() {\n    let y = 2;\n}\n",
    );
    write_in(
        &wt,
        ".vibec/canvas.json",
        &base_canvas().replace("let x = 1;", "let x = 10;"),
    );
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("第一个 PR")).unwrap();
    let pr1_head = sub1.issue.prs[0].head.clone();

    // PR 2（叠在 PR1 上）
    let s2 = start(&repo.root, issue.id).unwrap();
    assert_eq!(s2.n, 2);
    write_in(
        &wt,
        "src/app.rs",
        "fn alpha() {\n    let x = 10;\n}\n\nfn beta() {\n    let y = 20;\n}\n",
    );
    write_in(
        &wt,
        ".vibec/canvas.json",
        &base_canvas()
            .replace("let x = 1;", "let x = 10;")
            .replace("let y = 2;", "let y = 20;"),
    );
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    let sub2 = submit(&repo.root, issue.id, 2, valid_desc("第二个 PR")).unwrap();
    let pr2_head = sub2.issue.prs[1].head.clone();
    let expected_pr2_content = fs::read_to_string(wt.join("src/app.rs")).unwrap();

    // 逐个合入需求分支
    merge(&repo.root, issue.id, 1, &pr1_head).unwrap();
    merge(&repo.root, issue.id, 2, &pr2_head).unwrap();

    // finish 之前主工作区必须完全未动
    assert_eq!(repo.git(&["symbolic-ref", "--short", "HEAD"]), orig_branch);
    assert_eq!(repo.git(&["status", "--porcelain"]), orig_status);
    assert_eq!(
        fs::read(repo.root.join("src/app.rs")).unwrap(),
        orig_app_bytes
    );
    assert_eq!(
        fs::read(repo.root.join("staged.txt")).unwrap(),
        orig_staged_bytes
    );
    assert_eq!(
        fs::read(repo.root.join("notes.txt")).unwrap(),
        orig_notes_bytes
    );

    // 清理主工作区上的冲突修改，准备执行 finish
    repo.git(&["checkout", "--", "src/app.rs"]);
    repo.git(&["reset", "HEAD", "staged.txt"]);
    let _ = fs::remove_file(repo.root.join("staged.txt"));
    let _ = fs::remove_file(repo.root.join("notes.txt"));

    pass_all_uat(&repo.root, issue.id);
    let done = finish(&repo.root, issue.id).unwrap();
    assert_eq!(done.status, "done");
    assert_eq!(repo.read("src/app.rs"), expected_pr2_content);

    let log = repo.git(&["log", "--format=%B", "-n", "10"]);
    assert!(log.contains("第一个 PR"));
    assert!(log.contains("第二个 PR"));
    assert!(log.contains(&format!("Vibec: 需求 #{} / PR 1", issue.id)));
    assert!(log.contains(&format!("Vibec: 需求 #{} / PR 2", issue.id)));
}

#[test]
fn reject_fix_auto_rebase_and_seen_retention() {
    let repo = TempRepo::new("rebase_ok");
    // beta 放在独立文件里，兼容 canvas_stub 按整文件比较函数 code
    repo.write("src/beta.rs", "fn beta() {\n    let y = 2;\n}\n");
    let two_file_canvas = r#"{
  "project": "demo",
  "root": "alpha",
  "functions": [
    {
      "id": "alpha",
      "title": "alpha()",
      "file": "src/app.rs",
      "sig": "fn alpha()",
      "steps": [
        {"id": "a1", "t": "初始化 x", "m": "let x = 1;"}
      ]
    },
    {
      "id": "beta",
      "title": "beta()",
      "file": "src/beta.rs",
      "sig": "fn beta()",
      "steps": [
        {"id": "b1", "t": "初始化 y", "m": "let y = 2;"}
      ]
    }
  ]
}"#;
    repo.write(".vibec/canvas.json", two_file_canvas);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "split beta"]);
    let issue = create(&repo.root, "返修自动接上", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "alpha.txt", "a1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head1 = sub1.issue.prs[0].head.clone();

    // 标记 alpha 和 beta 都看过
    seen(&repo.root, issue.id, 1, "alpha", true).unwrap();
    seen(&repo.root, issue.id, 1, "beta", true).unwrap();

    // PR2 改另一个文件（无冲突）
    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "beta.txt", "b1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    let sub2 = submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();
    let pr2_old_head = sub2.issue.prs[1].head.clone();

    // 无意见不能打回
    assert!(reject(&repo.root, issue.id, 1, &pr1_head1).is_err());

    // 提一条意见并测试 uncomment
    let after_c = comment(&repo.root, issue.id, 1, "alpha", "a1", "初始化", "改大点").unwrap();
    let cid = after_c.prs[0].comments[0].id.clone();
    uncomment(&repo.root, issue.id, 1, &cid).unwrap();
    let after_c2 = comment(
        &repo.root,
        issue.id,
        1,
        "alpha",
        "a1",
        "初始化",
        "把 x 改成 42",
    )
    .unwrap();
    let cid2 = after_c2.prs[0].comments[0].id.clone();

    reject(&repo.root, issue.id, 1, &pr1_head1).unwrap();
    // 打回后不能删除旧意见
    assert!(uncomment(&repo.root, issue.id, 1, &cid2).is_err());

    // 返修 PR1：改 alpha 函数，beta 不变
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(
        &wt,
        "src/app.rs",
        "fn alpha() {\n    let x = 42;\n}\n\nfn beta() {\n    let y = 2;\n}\n",
    );
    write_in(
        &wt,
        ".vibec/canvas.json",
        &two_file_canvas.replace("let x = 1;", "let x = 42;"),
    );
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 fix"]);
    let mut d = valid_desc("PR1 返修");
    d.replies.insert(cid2.clone(), "已改为 42".to_string());
    let sub1_fix = submit(&repo.root, issue.id, 1, d).unwrap();
    let pr1_new = &sub1_fix.issue.prs[0];
    let pr2_new = &sub1_fix.issue.prs[1];

    assert_eq!(pr1_new.round, 2);
    assert_eq!(pr1_new.comments[0].reply, "已改为 42");
    // PR2 自动接到了 PR1 新 head 上
    assert_eq!(pr2_new.base, pr1_new.head);
    assert_ne!(pr2_new.head, pr2_old_head);
    assert_eq!(pr2_new.status, "review");
    // seen：alpha 变了，应该被丢弃；beta 没变，应该保留
    assert!(!pr1_new.seen.contains(&"alpha".to_string()));
    assert!(pr1_new.seen.contains(&"beta".to_string()));
}

#[test]
fn conflict_marks_pr_and_recovers_after_manual_rebase() {
    let repo = TempRepo::new("conflict");
    let issue = create(&repo.root, "冲突恢复", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "shared.txt", "line1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head1 = sub1.issue.prs[0].head.clone();

    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "shared.txt", "line1-from-pr2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    let sub2 = submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();
    let pr2_old_base = sub2.issue.prs[1].base.clone();

    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "改 shared.txt").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_head1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "shared.txt", "line1-from-pr1-fix\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 fix"]);
    let sub1_fix = submit(&repo.root, issue.id, 1, valid_desc("PR1 返修")).unwrap();
    let pr1_new_head = sub1_fix.issue.prs[0].head.clone();

    assert_eq!(sub1_fix.issue.prs[1].status, "conflict");
    assert!(!sub1_fix.warnings.is_empty());
    // worktree 不能停在 rebase 中间
    let gd = git_in(&wt, &["rev-parse", "--path-format=absolute", "--git-dir"]);
    assert!(!Path::new(&gd).join("rebase-merge").exists());
    assert!(!Path::new(&gd).join("rebase-apply").exists());

    // 按提示手工 rebase 并解决冲突
    fix(&repo.root, issue.id, 2).unwrap();
    let res = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args([
            "rebase",
            "--onto",
            &pr1_new_head,
            &pr2_old_base,
            &sub1_fix.issue.prs[1].branch,
        ])
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(!res.status.success());
    write_in(&wt, "shared.txt", "line1-merged\n");
    git_in(&wt, &["add", "shared.txt"]);
    git_in(&wt, &["rebase", "--continue"]);

    let sub2_ok = submit(&repo.root, issue.id, 2, valid_desc("PR2 解决冲突")).unwrap();
    assert_eq!(sub2_ok.issue.prs[1].status, "review");
    assert_eq!(sub2_ok.issue.prs[1].base, pr1_new_head);
}

#[test]
fn merge_and_reject_guards() {
    let repo = TempRepo::new("guards");
    let issue = create(&repo.root, "守卫检查", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "f1.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head = sub1.issue.prs[0].head.clone();

    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "f2.txt", "2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    let sub2 = submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();
    let pr2_head = sub2.issue.prs[1].head.clone();

    // PR1 没合不能合 PR2
    assert!(merge(&repo.root, issue.id, 2, &pr2_head).is_err());
    // 用旧 head 调 merge/reject 被拒
    assert!(merge(
        &repo.root,
        issue.id,
        1,
        "0000000000000000000000000000000000000000"
    )
    .is_err());
    assert!(reject(
        &repo.root,
        issue.id,
        1,
        "0000000000000000000000000000000000000000"
    )
    .is_err());

    // 偷偷往 PR1 分支加一个提交，merge 必须拒绝
    git_in(&wt, &["checkout", &sub1.issue.prs[0].branch]);
    write_in(&wt, "sneaky.txt", "oops\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "sneaky"]);
    assert!(merge(&repo.root, issue.id, 1, &pr1_head).is_err());
}

#[test]
fn finish_edge_cases() {
    // 1. target 前进但不冲突 -> 成功
    let repo = TempRepo::new("finish_ff");
    let issue = create(&repo.root, "前进不冲突", "", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "feature.txt", "feat\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "feat"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    merge(&repo.root, issue.id, 1, &sub1.issue.prs[0].head).unwrap();
    pass_all_uat(&repo.root, issue.id);

    // 主分支前进但不冲突
    repo.write("other.txt", "other\n");
    repo.git(&["add", "other.txt"]);
    repo.git(&["commit", "-m", "advance main"]);

    // 不在 target 分支时 Err
    repo.git(&["checkout", "-b", "temp"]);
    assert!(finish(&repo.root, issue.id).is_err());
    repo.git(&["checkout", "main"]);

    // 未提交改动挡住合入时 Err 且改动保留
    repo.write("feature.txt", "local edit\n");
    let err = finish(&repo.root, issue.id).unwrap_err();
    assert!(err.contains("feature.txt"));
    assert_eq!(repo.read("feature.txt"), "local edit\n");
    let _ = fs::remove_file(repo.root.join("feature.txt"));

    // 正常 finish 成功
    let done = finish(&repo.root, issue.id).unwrap();
    assert_eq!(done.status, "done");
    assert_eq!(repo.read("feature.txt"), "feat\n");
    assert_eq!(repo.read("other.txt"), "other\n");

    // 2. target 冲突 -> Err 且工作区没动
    let repo2 = TempRepo::new("finish_conflict");
    let issue2 = create(&repo2.root, "冲突测试", "", None).unwrap();
    let s2 = start(&repo2.root, issue2.id).unwrap();
    let wt2 = PathBuf::from(&s2.dir);
    write_in(&wt2, "src/app.rs", "fn from_pr() {}\n");
    write_in(
        &wt2,
        ".vibec/canvas.json",
        r#"{"project":"d","root":"f","functions":[{"id":"f","title":"f","file":"src/app.rs","sig":"fn from_pr()","steps":[{"id":"s1","t":"t","m":"fn from_pr()"}]}]}"#,
    );
    git_in(&wt2, &["add", "."]);
    git_in(&wt2, &["commit", "-m", "pr change"]);
    let mut d2 = valid_desc("冲突 PR");
    d2.asks[0].step = "s1".to_string();
    let sub2 = submit(&repo2.root, issue2.id, 1, d2).unwrap();
    merge(&repo2.root, issue2.id, 1, &sub2.issue.prs[0].head).unwrap();
    pass_all_uat(&repo2.root, issue2.id);

    repo2.write("src/app.rs", "fn from_main() {}\n");
    repo2.git(&["add", "src/app.rs"]);
    repo2.git(&["commit", "-m", "main conflict"]);
    let before = repo2.read("src/app.rs");
    let err = finish(&repo2.root, issue2.id).unwrap_err();
    assert!(err.contains("src/app.rs"));
    assert_eq!(repo2.read("src/app.rs"), before);
}

#[test]
fn submit_validation_and_start_limit() {
    let repo = TempRepo::new("submit_val");
    let issue = create(&repo.root, "提交校验", "", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);

    // 再次 start 返回 doing 中的同一个 PR
    let s1_again = start(&repo.root, issue.id).unwrap();
    assert_eq!(s1_again.n, 1);

    // 工作目录未提交干净 -> 拒绝
    write_in(&wt, "a.txt", "1\n");
    assert!(submit(&repo.root, issue.id, 1, valid_desc("t")).is_err());

    // 没有实际改动（只改 .vibec/） -> 拒绝
    let _ = fs::remove_file(wt.join("a.txt"));
    write_in(&wt, ".vibec/extra.txt", "x\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "only vibec"]);
    assert!(submit(&repo.root, issue.id, 1, valid_desc("t")).is_err());

    // 画布对不上 -> 拒绝
    write_in(&wt, "src/app.rs", "fn broken() {}\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "break canvas"]);
    let err = submit(&repo.root, issue.id, 1, valid_desc("t")).unwrap_err();
    assert!(err.contains("画布"));

    // 恢复画布，测试说明缺字段和不存在的 step
    write_in(
        &wt,
        "src/app.rs",
        &base_code().replace("let x = 1;", "let x = 2;"),
    );
    write_in(
        &wt,
        ".vibec/canvas.json",
        &base_canvas().replace("let x = 1;", "let x = 2;"),
    );
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "fix canvas"]);
    let mut bad_desc = valid_desc("");
    bad_desc.what = "".to_string();
    assert!(submit(&repo.root, issue.id, 1, bad_desc).is_err());
    let mut bad_step = valid_desc("ok");
    bad_step.asks[0].step = "no_such_step".to_string();
    assert!(submit(&repo.root, issue.id, 1, bad_step).is_err());

    // 正常提交 3 个 PR，第 4 个 start 被拒
    submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "f2.txt", "2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();

    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "f3.txt", "3\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr3"]);
    submit(&repo.root, issue.id, 3, valid_desc("PR3")).unwrap();

    let err = start(&repo.root, issue.id).unwrap_err();
    assert!(err.contains("3"));
}

#[test]
fn chinese_path_with_spaces_and_sub_worktree_discovery() {
    let repo = TempRepo::new("中文 路径");
    let issue = create(&repo.root, "中文需求", "内容含 {{title}}", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);

    // 在 .vibec/work/<id> 目录里也能找到主工作区
    let list = issues(&wt).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, issue.id);

    // prompt 单趟替换：替换进去的 {{title}} 原样保留，路径正斜杠
    let p = prompt(&wt, "issue", issue.id, 1, r"C:\tools\vbc.exe").unwrap();
    assert!(p.contains("内容含 {{title}}"));
    assert!(p.contains("C:/tools/vbc.exe"));
    assert!(!p.contains('\\'));
}

#[test]
fn concurrent_writes_and_stale_lock_recovery() {
    let repo = TempRepo::new("concurrent");
    let issue = create(&repo.root, "并发测试", "", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "c.txt", "c\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "c"]);
    submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();

    // 过期锁自动恢复
    let lock_path = repo
        .root
        .join(".vibec/issues")
        .join(format!("{}.lock", issue.id));
    fs::write(&lock_path, "stale").unwrap();
    let old_time = SystemTime::now() - Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&lock_path)
        .unwrap()
        .set_modified(old_time)
        .unwrap();

    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "恢复后的意见").unwrap();

    // 多线程并发写同一个需求，不丢数据
    let root1 = repo.root.clone();
    let root2 = repo.root.clone();
    let id = issue.id;
    let h1 = std::thread::spawn(move || {
        for i in 0..8 {
            comment(&root1, id, 1, "alpha", "a1", "", &format!("t1-{i}")).unwrap();
        }
    });
    let h2 = std::thread::spawn(move || {
        for i in 0..8 {
            comment(&root2, id, 1, "beta", "b1", "", &format!("t2-{i}")).unwrap();
        }
    });
    h1.join().unwrap();
    h2.join().unwrap();

    let final_issue = &issues(&repo.root).unwrap()[0];
    assert_eq!(final_issue.prs[0].comments.len(), 17);
}

#[test]
fn vbc_cli_utf8_and_hints() {
    let bin = env!("CARGO_BIN_EXE_vbc");
    let repo = TempRepo::new("cli");
    let issue = create(&repo.root, "命令行测试", "正文", None).unwrap();

    let out = vbc_cmd(bin, &repo.base)
        .current_dir(&repo.root)
        .arg("guide")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("Vibec"));
    assert!(text.contains("下一步"));

    let out2 = vbc_cmd(bin, &repo.base)
        .current_dir(&repo.root)
        .args(["issue", &issue.id.to_string()])
        .output()
        .unwrap();
    assert!(out2.status.success());
    let text2 = String::from_utf8(out2.stdout).unwrap();
    assert!(text2.contains("命令行测试"));
    assert!(text2.contains("下一步"));

    let out3 = vbc_cmd(bin, &repo.base)
        .current_dir(&repo.root)
        .arg("check")
        .output()
        .unwrap();
    assert!(out3.status.success());
    let text3 = String::from_utf8(out3.stdout).unwrap();
    assert!(text3.contains("零问题"));
}

#[test]
fn doing_pr_with_local_commits_rebase_and_conflict_keeps_round_one() {
    // 场景 A：doing 中的 PR 有未 submit 的本地提交，无冲突 -> rebase 后保留提交，保持 doing
    let repo = TempRepo::new("doing_rebase_ok");
    let issue = create(&repo.root, "doing 分支保留提交", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "pr1.txt", "v1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head1 = sub1.issue.prs[0].head.clone();

    let s2 = start(&repo.root, issue.id).unwrap();
    write_in(&wt, "pr2_local.txt", "important work\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2 wip"]);

    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "改 pr1").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_head1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "pr1.txt", "v2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 fix"]);
    let sub1_fix = submit(&repo.root, issue.id, 1, valid_desc("PR1 返修")).unwrap();
    let pr1_new_head = sub1_fix.issue.prs[0].head.clone();
    let pr2 = &sub1_fix.issue.prs[1];

    assert_eq!(pr2.status, "doing");
    assert_eq!(pr2.head, "");
    assert_eq!(pr2.base, pr1_new_head);
    git_in(&wt, &["checkout", &s2.branch]);
    assert_eq!(
        fs::read_to_string(wt.join("pr2_local.txt")).unwrap(),
        "important work\n"
    );
    assert_eq!(fs::read_to_string(wt.join("pr1.txt")).unwrap(), "v2\n");

    // 场景 B：doing 中的 PR 有未 submit 的本地提交，冲突 -> 标 conflict，fix + 手工 rebase + submit 后 round 仍是 1，后续 start 正常
    let repo2 = TempRepo::new("doing_rebase_conflict");
    let issue2 = create(&repo2.root, "doing 分支冲突恢复", "", None).unwrap();

    let s1 = start(&repo2.root, issue2.id).unwrap();
    let wt2 = PathBuf::from(&s1.dir);
    write_in(&wt2, "shared.txt", "from-pr1\n");
    git_in(&wt2, &["add", "."]);
    git_in(&wt2, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo2.root, issue2.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head1 = sub1.issue.prs[0].head.clone();

    let s2 = start(&repo2.root, issue2.id).unwrap();
    write_in(&wt2, "shared.txt", "from-pr2-wip\n");
    git_in(&wt2, &["add", "."]);
    git_in(&wt2, &["commit", "-m", "pr2 wip conflict"]);

    comment(&repo2.root, issue2.id, 1, "alpha", "a1", "", "改 shared").unwrap();
    reject(&repo2.root, issue2.id, 1, &pr1_head1).unwrap();
    fix(&repo2.root, issue2.id, 1).unwrap();
    write_in(&wt2, "shared.txt", "from-pr1-fix\n");
    git_in(&wt2, &["add", "."]);
    git_in(&wt2, &["commit", "-m", "pr1 fix"]);
    let sub1_fix = submit(&repo2.root, issue2.id, 1, valid_desc("PR1 返修")).unwrap();
    let pr1_new_head = sub1_fix.issue.prs[0].head.clone();
    let pr2_old_base = sub1_fix.issue.prs[1].base.clone();

    assert_eq!(sub1_fix.issue.prs[1].status, "conflict");
    assert_eq!(sub1_fix.issue.prs[1].head, "");
    assert!(!sub1_fix.warnings.is_empty());

    let fixed = fix(&repo2.root, issue2.id, 2).unwrap();
    assert_eq!(fixed.branch, s2.branch);
    let res = Command::new("git")
        .arg("-C")
        .arg(&wt2)
        .args(["rebase", "--onto", &pr1_new_head, &pr2_old_base, &s2.branch])
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(!res.status.success());
    write_in(&wt2, "shared.txt", "merged\n");
    git_in(&wt2, &["add", "shared.txt"]);
    git_in(&wt2, &["rebase", "--continue"]);

    let sub2 = submit(&repo2.root, issue2.id, 2, valid_desc("PR2 首次提交")).unwrap();
    assert_eq!(sub2.issue.prs[1].status, "review");
    assert_eq!(sub2.issue.prs[1].round, 1);

    let s3 = start(&repo2.root, issue2.id).unwrap();
    assert_eq!(s3.n, 3);
}

#[test]
fn auto_rebase_recovers_conflict_status_and_preserves_changes() {
    let repo = TempRepo::new("recover_conflict");
    repo.write("shared.txt", "base\n");
    repo.git(&["add", "shared.txt"]);
    repo.git(&["commit", "-m", "add shared"]);
    let issue = create(&repo.root, "conflict 恢复与 changes 保留", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "p1.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head1 = sub1.issue.prs[0].head.clone();

    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "shared.txt", "pr2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();

    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "p3.txt", "3\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr3"]);
    let sub3 = submit(&repo.root, issue.id, 3, valid_desc("PR3")).unwrap();
    let pr3_head = sub3.issue.prs[2].head.clone();

    // 把 PR3 打回为 changes
    comment(&repo.root, issue.id, 3, "alpha", "a1", "", "改 p3").unwrap();
    reject(&repo.root, issue.id, 3, &pr3_head).unwrap();

    // 第一次返修 PR1：制造与 PR2 的冲突，PR2 变成 conflict，PR3 仍为 changes
    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "改 shared").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_head1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "shared.txt", "pr1-conflict\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 conflict"]);
    let sub1_v2 = submit(&repo.root, issue.id, 1, valid_desc("PR1 v2")).unwrap();
    assert_eq!(sub1_v2.issue.prs[1].status, "conflict");
    assert_eq!(sub1_v2.issue.prs[2].status, "changes");
    let pr1_head2 = sub1_v2.issue.prs[0].head.clone();

    // 第二次返修 PR1：恢复 shared.txt，此时 PR2 自动 rebase 成功 -> 回到 review，PR3 自动 rebase 成功 -> 保持 changes
    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "回退 shared").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_head2).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "shared.txt", "base\n");
    write_in(&wt, "p1.txt", "1-fixed\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 resolve"]);
    let sub1_v3 = submit(&repo.root, issue.id, 1, valid_desc("PR1 v3")).unwrap();

    assert_eq!(sub1_v3.issue.prs[1].status, "review");
    assert_eq!(sub1_v3.issue.prs[2].status, "changes");
}

#[test]
fn auto_rebase_canvas_problem_marks_conflict_and_continues_chain() {
    let repo = TempRepo::new("canvas_problem");
    repo.write("src/beta.rs", "fn beta() {\n    let y = 2;\n}\n");
    repo.git(&["add", "src/beta.rs"]);
    repo.git(&["commit", "-m", "add beta file"]);
    let issue = create(&repo.root, "画布问题标 conflict", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "p1.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head1 = sub1.issue.prs[0].head.clone();

    // PR2 改 src/beta.rs（此时 beta 还不在画布上，submit 正常通过）
    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "src/beta.rs", "fn beta() {\n    let y = 200;\n}\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();

    // PR3 改独立文件
    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "p3.txt", "3\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr3"]);
    let sub3 = submit(&repo.root, issue.id, 3, valid_desc("PR3")).unwrap();
    let pr3_old_base = sub3.issue.prs[2].base.clone();

    // 返修 PR1：在画布里新增 gamma 指向 src/beta.rs 的 "let y = 2;"（PR1 上通过）
    comment(
        &repo.root,
        issue.id,
        1,
        "alpha",
        "a1",
        "",
        "把 beta 加进画布",
    )
    .unwrap();
    reject(&repo.root, issue.id, 1, &pr1_head1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    let updated_canvas = r#"{
  "project": "demo",
  "root": "alpha",
  "functions": [
    {
      "id": "alpha",
      "title": "alpha()",
      "file": "src/app.rs",
      "sig": "fn alpha()",
      "steps": [
        {"id": "a1", "t": "初始化 x", "m": "let x = 1;"}
      ]
    },
    {
      "id": "gamma",
      "title": "gamma()",
      "file": "src/beta.rs",
      "sig": "fn beta()",
      "steps": [
        {"id": "g1", "t": "初始化 y", "m": "let y = 2;"}
      ]
    }
  ]
}"#;
    write_in(&wt, ".vibec/canvas.json", updated_canvas);
    write_in(&wt, "p1.txt", "1-v2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 add gamma"]);
    let sub1_fix = submit(&repo.root, issue.id, 1, valid_desc("PR1 返修")).unwrap();

    let pr2_after = &sub1_fix.issue.prs[1];
    let pr3_after = &sub1_fix.issue.prs[2];
    // PR2 rebase 无 git 冲突，但画布锚点对不上 -> 必须标成 conflict
    assert_eq!(pr2_after.status, "conflict");
    assert!(sub1_fix
        .warnings
        .iter()
        .any(|w| w.contains("PR 2") && w.contains("vbc fix")));
    assert!(merge(&repo.root, issue.id, 2, &pr2_after.head).is_err());
    // PR3 照常继续接上了（因为继承了 PR2 改过的 src/beta.rs 和 PR1 新增的 gamma，画布检查同样标为 conflict）
    assert_eq!(pr3_after.base, pr2_after.head);
    assert_ne!(pr3_after.base, pr3_old_base);
    assert_eq!(pr3_after.status, "conflict");
    assert!(sub1_fix
        .warnings
        .iter()
        .any(|w| w.contains("PR 3") && w.contains("vbc fix")));
}

#[test]
fn seen_outside_pruned_only_when_file_changed() {
    let repo = TempRepo::new("seen_outside");
    let issue = create(&repo.root, "outside seen 清理", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "keep.txt", "keep\n");
    write_in(&wt, "drop1.txt", "old1\n");
    write_in(&wt, "drop2.txt", "old2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head1 = sub1.issue.prs[0].head.clone();

    seen(&repo.root, issue.id, 1, "outside:keep.txt", true).unwrap();
    seen(&repo.root, issue.id, 1, "outside:drop1.txt", true).unwrap();

    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "pr2.txt", "2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();

    seen(&repo.root, issue.id, 2, "outside:keep.txt", true).unwrap();
    seen(&repo.root, issue.id, 2, "outside:drop2.txt", true).unwrap();

    // 返修 PR1：只改 drop1.txt 和 drop2.txt，keep.txt 不动
    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "改 drop").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_head1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "drop1.txt", "new1\n");
    write_in(&wt, "drop2.txt", "new2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 fix"]);
    let sub1_fix = submit(&repo.root, issue.id, 1, valid_desc("PR1 返修")).unwrap();

    let pr1_seen = &sub1_fix.issue.prs[0].seen;
    let pr2_seen = &sub1_fix.issue.prs[1].seen;
    assert!(pr1_seen.contains(&"outside:keep.txt".to_string()));
    assert!(!pr1_seen.contains(&"outside:drop1.txt".to_string()));
    assert!(pr2_seen.contains(&"outside:keep.txt".to_string()));
    assert!(!pr2_seen.contains(&"outside:drop2.txt".to_string()));
}

#[test]
fn drawing_save_load_chinese_and_does_not_affect_issues_or_ids() {
    let repo = TempRepo::new("drawing");
    let draw = serde_json::json!({
        "nodes": [{"id": "n1", "label": "登录流程", "note": "包含 中文 和 空格"}],
        "edges": [{"from": "n1", "to": "n2"}]
    });

    // 预先放一个孤立的 9.drawing 文件，不能被当成需求，也不能让下一个 id 变成 10
    write_in(&repo.root, ".vibec/issues/9.drawing", r#"{"orphan": true}"#);

    let i1 = create(&repo.root, "带草图", "正文", Some(&draw)).unwrap();
    assert_eq!(i1.id, 1);
    let i2 = create(&repo.root, "无草图", "正文", None).unwrap();
    assert_eq!(i2.id, 2);

    // drawing 文件不进需求 json
    let raw_i1 = repo.read(".vibec/issues/1.json");
    assert!(!raw_i1.contains("登录流程"));

    // issues() 只返回 2 个真实需求
    let list = issues(&repo.root).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, 2);
    assert_eq!(list[1].id, 1);

    // 读回草图（含中文）与无草图
    assert_eq!(drawing(&repo.root, i1.id).unwrap(), Some(draw));
    assert_eq!(drawing(&repo.root, i2.id).unwrap(), None);
}

#[test]
fn events_full_lifecycle_rebase_conflict_and_doing_pr() {
    let repo = TempRepo::new("events_flow");
    let issue = create(&repo.root, "事件时间线", "", None).unwrap();

    // PR 1 start -> submit -> reject -> submit -> merge
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "pr1.txt", "v1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_h1 = sub1.issue.prs[0].head.clone();

    // PR 2（从未 submit 的 doing PR，本地无提交）
    start(&repo.root, issue.id).unwrap();

    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "改 pr1").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_h1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "pr1.txt", "v2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 v2"]);
    let sub1_v2 = submit(&repo.root, issue.id, 1, valid_desc("PR1 v2")).unwrap();
    let pr1_h2 = sub1_v2.issue.prs[0].head.clone();

    // doing PR 2 被 fast-forward 更新起点，也应记录 rebase 事件
    let pr2_events: Vec<&str> = sub1_v2.issue.prs[1]
        .events
        .iter()
        .map(|e| e.kind.as_str())
        .collect();
    assert_eq!(pr2_events, vec!["start", "rebase"]);
    assert_eq!(sub1_v2.issue.prs[1].events[1].head, pr1_h2);

    // PR 2 提交，随后制造冲突验证 conflict 事件
    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "pr1.txt", "pr2-change\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    submit(&repo.root, issue.id, 2, valid_desc("PR2")).unwrap();

    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "再改 pr1").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_h2).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "pr1.txt", "v3-conflict\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 v3"]);
    let sub1_v3 = submit(&repo.root, issue.id, 1, valid_desc("PR1 v3")).unwrap();
    let pr1_h3 = sub1_v3.issue.prs[0].head.clone();

    // PR 1 的事件顺序和轮次
    let pr1_ev: Vec<(&str, u32)> = sub1_v3.issue.prs[0]
        .events
        .iter()
        .map(|e| (e.kind.as_str(), e.round))
        .collect();
    assert_eq!(
        pr1_ev,
        vec![
            ("start", 1),
            ("submit", 1),
            ("reject", 1),
            ("submit", 2),
            ("reject", 2),
            ("submit", 3),
        ]
    );

    // PR 2 记录了 conflict 事件且有原因文本
    let last_pr2 = sub1_v3.issue.prs[1].events.last().unwrap();
    assert_eq!(last_pr2.kind, "conflict");
    assert!(!last_pr2.text.is_empty());

    // 合入 PR 1，追加 merge 事件
    let merged = merge(&repo.root, issue.id, 1, &pr1_h3).unwrap();
    let last_pr1 = merged.prs[0].events.last().unwrap();
    assert_eq!(last_pr1.kind, "merge");
    assert_eq!(last_pr1.head, pr1_h3);
    assert!(last_pr1.at > 0);
}

#[test]
fn events_recorded_for_doing_pr_with_local_commits_rebase() {
    let repo = TempRepo::new("events_doing_local");
    let issue = create(&repo.root, "doing 本地提交事件", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "p1.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_h1 = sub1.issue.prs[0].head.clone();

    let s2 = start(&repo.root, issue.id).unwrap();
    write_in(&wt, "p2_wip.txt", "wip\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2 wip"]);

    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "改 p1").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_h1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "p1.txt", "2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 v2"]);
    let sub1_v2 = submit(&repo.root, issue.id, 1, valid_desc("PR1 v2")).unwrap();

    let pr2_new_branch_head = git_in(&wt, &["rev-parse", &format!("refs/heads/{}", s2.branch)]);
    let pr2_ev = &sub1_v2.issue.prs[1].events;
    assert_eq!(pr2_ev.len(), 2);
    assert_eq!(pr2_ev[0].kind, "start");
    assert_eq!(pr2_ev[1].kind, "rebase");
    assert_eq!(pr2_ev[1].head, pr2_new_branch_head);
    assert_eq!(sub1_v2.issue.prs[1].head, "");
}

#[test]
fn old_v1_json_backfills_events_without_rewriting_and_continues() {
    let repo = TempRepo::new("old_v1_json");
    let start_rev = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["update-ref", "refs/heads/vibec/issue-1", &start_rev]);
    repo.git(&["update-ref", "refs/heads/vibec/issue-1-pr-1", &start_rev]);

    let wt = repo.root.join(".vibec/work/1");
    fs::create_dir_all(wt.parent().unwrap()).unwrap();
    repo.git(&[
        "worktree",
        "add",
        "--",
        wt.to_str().unwrap(),
        "vibec/issue-1-pr-1",
    ]);
    write_in(&wt, "legacy.txt", "old\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "legacy pr1"]);
    let pr1_head = git_in(&wt, &["rev-parse", "HEAD"]);

    // 手写第一版格式 JSON（没有 closed_at / done_at / events）
    let v1_json = format!(
        r#"{{
  "id": 1,
  "title": "旧版需求",
  "body": "第一版格式",
  "created": 1700000000000,
  "status": "open",
  "target": "main",
  "start": "{start_rev}",
  "prs": [
    {{
      "n": 1,
      "branch": "vibec/issue-1-pr-1",
      "base": "{start_rev}",
      "head": "{pr1_head}",
      "status": "review",
      "round": 1,
      "desc": {{
        "title": "旧版 PR",
        "what": "做了改动",
        "why": "兼容测试",
        "how": "",
        "impact": "无",
        "verify": "测试",
        "asks": [],
        "notes": []
      }},
      "size": {{"steps": 0, "fns": 0, "files": 1, "add": 1, "cut": 0}},
      "seen": [],
      "comments": [],
      "submitted": 1700000001000,
      "merged_at": 0
    }}
  ]
}}"#
    );
    write_in(&repo.root, ".vibec/issues/1.json", &v1_json);

    // 读取后应补出 submit 事件，且磁盘原文件不被改写
    let list = issues(&repo.root).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].closed_at, 0);
    assert_eq!(list[0].done_at, 0);
    assert!(list[0].uat.steps.is_empty());
    assert_eq!(list[0].uat.status, "");
    assert_eq!(list[0].prs[0].events.len(), 1);
    assert_eq!(list[0].prs[0].events[0].kind, "submit");
    assert_eq!(list[0].prs[0].events[0].at, 1700000001000);
    assert_eq!(list[0].prs[0].events[0].head, pr1_head);
    assert_eq!(repo.read(".vibec/issues/1.json"), v1_json);

    // 继续走完 merge、验收（旧 PR 无 uat 可空步骤通过）和 finish
    let merged = merge(&repo.root, 1, 1, &pr1_head).unwrap();
    assert_eq!(merged.prs[0].status, "merged");
    let kinds: Vec<&str> = merged.prs[0]
        .events
        .iter()
        .map(|e| e.kind.as_str())
        .collect();
    assert_eq!(kinds, vec!["submit", "merge"]);

    pass_all_uat(&repo.root, 1);
    let done = finish(&repo.root, 1).unwrap();
    assert_eq!(done.status, "done");
    assert!(done.done_at > 0);
    let log = repo.git(&["log", "-1", "--format=%B"]);
    assert!(log.contains("验收：没有可实测的内容"), "{log}");
}

#[test]
fn close_reopen_blocks_operations_keeps_id_and_cli_shows_closed() {
    let repo = TempRepo::new("close_reopen");
    let issue = create(&repo.root, "可关闭需求", "正文", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "f.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head = sub1.issue.prs[0].head.clone();
    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "意见").unwrap();

    // 关闭
    let closed = close(&repo.root, issue.id).unwrap();
    assert_eq!(closed.status, "closed");
    assert!(closed.closed_at > 0);
    // 分支和工作目录未被删除
    assert!(wt.exists());
    assert!(!repo.git(&["branch", "--list", &s1.branch]).is_empty());

    // 新建需求不复用已关闭的编号
    let i2 = create(&repo.root, "新需求", "", None).unwrap();
    assert_eq!(i2.id, issue.id + 1);

    // 关闭后 start / fix / submit / merge / reject / finish / uat_* 全部被拒，并提示可重新打开
    for res in [
        start(&repo.root, issue.id).map(|_| ()),
        fix(&repo.root, issue.id, 1).map(|_| ()),
        submit(&repo.root, issue.id, 1, valid_desc("PR1")).map(|_| ()),
        merge(&repo.root, issue.id, 1, &pr1_head).map(|_| ()),
        reject(&repo.root, issue.id, 1, &pr1_head).map(|_| ()),
        finish(&repo.root, issue.id).map(|_| ()),
        uat_save(&repo.root, issue.id, vec![], "").map(|_| ()),
        uat_submit(&repo.root, issue.id, vec![], "跳过", "skip", &pr1_head).map(|_| ()),
        uat_pic(&repo.root, issue.id, "png", b"img").map(|_| ()),
    ] {
        let err = res.unwrap_err();
        assert!(err.contains("重新打开"), "错误信息应提示重新打开：{err}");
    }

    // vbc issue 显示关闭状态
    let bin = env!("CARGO_BIN_EXE_vbc");
    let out = vbc_cmd(bin, &repo.base)
        .current_dir(&repo.root)
        .args(["issue", &issue.id.to_string()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("closed") && text.contains("已关闭"),
        "输出：{text}"
    );

    // 重新打开后可以继续 merge 和 finish
    let reopened = reopen(&repo.root, issue.id).unwrap();
    assert_eq!(reopened.status, "open");
    assert_eq!(reopened.closed_at, 0);

    merge(&repo.root, issue.id, 1, &pr1_head).unwrap();
    pass_all_uat(&repo.root, issue.id);
    let done = finish(&repo.root, issue.id).unwrap();
    assert_eq!(done.status, "done");
    assert!(done.done_at > 0);
}

#[test]
fn seen_new_key_prefixes_step_fn_file_and_legacy() {
    let repo = TempRepo::new("seen_keys");
    repo.write("src/beta.rs", "fn beta() {\n    let y = 2;\n}\n");
    let two_file_canvas = r#"{
  "project": "demo",
  "root": "alpha",
  "functions": [
    {
      "id": "alpha",
      "title": "alpha()",
      "file": "src/app.rs",
      "sig": "fn alpha()",
      "steps": [
        {"id": "a1", "t": "初始化 x", "m": "let x = 1;"}
      ]
    },
    {
      "id": "beta",
      "title": "beta()",
      "file": "src/beta.rs",
      "sig": "fn beta()",
      "steps": [
        {"id": "b1", "t": "初始化 y", "m": "let y = 2;"}
      ]
    }
  ]
}"#;
    repo.write(".vibec/canvas.json", two_file_canvas);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "split beta"]);

    let issue = create(&repo.root, "新 seen key 规则", "", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "keep.txt", "keep\n");
    write_in(&wt, "drop.txt", "old\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_h1 = sub1.issue.prs[0].head.clone();

    // 标记新旧三种 key
    for k in [
        "file:keep.txt",
        "file:drop.txt",
        "fn:alpha",
        "fn:beta",
        "step:a1",
        "step:b1",
        "alpha",
        "beta",
        "outside:keep.txt",
        "outside:drop.txt",
    ] {
        seen(&repo.root, issue.id, 1, k, true).unwrap();
    }

    // 返修：改 alpha 函数代码（a1 锚点同步更新）和 drop.txt；beta 和 keep.txt 不动
    comment(&repo.root, issue.id, 1, "alpha", "a1", "", "改 alpha").unwrap();
    reject(&repo.root, issue.id, 1, &pr1_h1).unwrap();
    fix(&repo.root, issue.id, 1).unwrap();
    write_in(&wt, "drop.txt", "new\n");
    write_in(
        &wt,
        "src/app.rs",
        "fn alpha() {\n    let x = 99;\n}\n\nfn beta() {\n    let y = 2;\n}\n",
    );
    write_in(
        &wt,
        ".vibec/canvas.json",
        &two_file_canvas.replace("let x = 1;", "let x = 99;"),
    );
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1 fix"]);
    let sub1_fix = submit(&repo.root, issue.id, 1, valid_desc("PR1 fix")).unwrap();
    let s = &sub1_fix.issue.prs[0].seen;

    // 应该保留的
    assert!(s.contains(&"file:keep.txt".to_string()));
    assert!(s.contains(&"fn:beta".to_string()));
    assert!(s.contains(&"step:b1".to_string()));
    assert!(s.contains(&"beta".to_string()));
    assert!(s.contains(&"outside:keep.txt".to_string()));

    // 应该去掉的
    assert!(!s.contains(&"file:drop.txt".to_string()));
    assert!(!s.contains(&"fn:alpha".to_string()));
    assert!(!s.contains(&"step:a1".to_string()));
    assert!(!s.contains(&"alpha".to_string()));
    assert!(!s.contains(&"outside:drop.txt".to_string()));
}

#[test]
fn submit_records_which_tool_wrote_each_round() {
    let repo = TempRepo::new("by");
    let issue = create(&repo.root, "谁写的", "", None).unwrap();
    let wt = PathBuf::from(&start(&repo.root, issue.id).unwrap().dir);
    let commit = |t: &str| {
        write_in(&wt, "a.txt", t);
        git_in(&wt, &["add", "."]);
        git_in(&wt, &["commit", "-m", t]);
    };
    let desc = |by: &str| Desc {
        by: by.to_string(),
        ..valid_desc("一")
    };
    commit("v1");

    // 没报名字、或者只说自己是 AI：拦下来，说清怎么写，状态不变
    for bad in ["", "  ", "AI"] {
        let err = submit(&repo.root, issue.id, 1, desc(bad)).unwrap_err();
        assert!(err.contains("by") && err.contains("工具名"), "{err}");
    }
    assert_eq!(issues(&repo.root).unwrap()[0].prs[0].status, "doing");

    // 常见写法统一成一个名字
    let one = submit(&repo.root, issue.id, 1, desc("claude-code"))
        .unwrap()
        .issue;
    assert_eq!(one.prs[0].desc.by, "Claude Code");
    comment(&repo.root, issue.id, 1, "", "", "整个 PR", "改一下").unwrap();
    reject(&repo.root, issue.id, 1, &one.prs[0].head).unwrap();
    commit("v2");

    // 返修换了工具：两轮各记各的；不认识的原样留下
    let two = submit(&repo.root, issue.id, 1, desc(" 我的  小工具 "))
        .unwrap()
        .issue;
    let by: Vec<_> = two.prs[0]
        .events
        .iter()
        .filter(|e| e.kind == "submit")
        .map(|e| e.by.as_str())
        .collect();
    assert_eq!(by, ["Claude Code", "我的 小工具"]);
    assert!(two.prs[0]
        .events
        .iter()
        .filter(|e| e.kind != "submit")
        .all(|e| e.by.is_empty()));
    merge(&repo.root, issue.id, 1, &two.prs[0].head).unwrap();
    let log = repo.git(&[
        "log",
        "-1",
        "--format=%B",
        &format!("vibec/issue-{}", issue.id),
    ]);
    assert!(log.contains("谁写的：我的 小工具"), "{log}");
}

#[test]
fn uat_submit_desc_validation() {
    let repo = TempRepo::new("uat_desc_val");
    let issue = create(&repo.root, "验收字段校验", "", None).unwrap();
    let wt = PathBuf::from(&start(&repo.root, issue.id).unwrap().dir);
    write_in(&wt, "a.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);

    // 既没有 uat 也没有 no_uat -> 拒绝并提示字段名，状态保持 doing
    let mut empty = valid_desc("缺验收");
    empty.uat.clear();
    empty.no_uat = "   ".to_string();
    let err = submit(&repo.root, issue.id, 1, empty).unwrap_err();
    for key in ["do", "see", "fail", "no_uat"] {
        assert!(err.contains(key), "报错应提示 {key}：{err}");
    }
    assert_eq!(issues(&repo.root).unwrap()[0].prs[0].status, "doing");

    // 步骤里 do / see / fail 任一项为空白 -> 拒绝，状态保持 doing
    for missing in ["do", "see", "fail"] {
        let mut d = valid_desc("步骤缺项");
        d.uat = vec![UatStep {
            action: if missing == "do" {
                "  ".to_string()
            } else {
                "点按钮".to_string()
            },
            see: if missing == "see" {
                "".to_string()
            } else {
                "弹出提示".to_string()
            },
            fail: if missing == "fail" {
                "\t".to_string()
            } else {
                "没反应".to_string()
            },
        }];
        let err = submit(&repo.root, issue.id, 1, d).unwrap_err();
        assert!(err.contains(missing), "报错应指明缺少 {missing}：{err}");
        assert_eq!(issues(&repo.root).unwrap()[0].prs[0].status, "doing");
    }

    // 写明 no_uat 且 uat 为空 -> 允许提交
    let mut no_uat_desc = valid_desc("纯重构");
    no_uat_desc.uat.clear();
    no_uat_desc.no_uat = "只搬动了函数位置，没有可实测的变化".to_string();
    let sub = submit(&repo.root, issue.id, 1, no_uat_desc).unwrap();
    assert_eq!(sub.issue.prs[0].status, "review");
}

#[test]
fn uat_merge_save_pass_and_finish() {
    let repo = TempRepo::new("uat_pass_flow");
    let issue = create(&repo.root, "正常验收合入", "", None).unwrap();

    // PR1 带 1 条步骤
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "f1.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let pr1_head = sub1.issue.prs[0].head.clone();

    // PR2 带 2 条步骤
    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "f2.txt", "2\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr2"]);
    let mut d2 = valid_desc("PR2");
    d2.uat = vec![
        UatStep {
            action: "打开列表".to_string(),
            see: "看到两条数据".to_string(),
            fail: "数据缺失".to_string(),
        },
        UatStep {
            action: "点击刷新".to_string(),
            see: "列表更新".to_string(),
            fail: "卡死或报错".to_string(),
        },
    ];
    let sub2 = submit(&repo.root, issue.id, 2, d2).unwrap();
    let pr2_head = sub2.issue.prs[1].head.clone();

    let m1 = merge(&repo.root, issue.id, 1, &pr1_head).unwrap();
    assert_eq!(m1.uat.status, "");
    assert_eq!(m1.uat.steps.len(), 1);
    assert_eq!(m1.uat.steps[0].id, "u1");
    assert_eq!(m1.uat.steps[0].pr, 1);
    assert!(!m1.uat.steps[0].mine);

    let m2 = merge(&repo.root, issue.id, 2, &pr2_head).unwrap();
    assert_eq!(m2.uat.status, "");
    let ids: Vec<&str> = m2.uat.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["u1", "u2", "u3"]);
    assert_eq!(m2.uat.steps[1].pr, 2);
    assert_eq!(m2.uat.steps[2].pr, 2);

    // 确认序列化总是输出 uat 与 do/see/fail 字段
    let raw_json: serde_json::Value =
        serde_json::from_str(&repo.read(&format!(".vibec/issues/{}.json", issue.id))).unwrap();
    assert!(raw_json.get("uat").is_some());
    assert!(raw_json["uat"]["steps"][0].get("do").is_some());
    assert!(raw_json["uat"]["steps"][0].get("see").is_some());
    assert!(raw_json["uat"]["steps"][0].get("fail").is_some());

    // 没验收时 finish 被拒且主分支未动
    let main_before = repo.git(&["rev-parse", "main"]);
    let err = finish(&repo.root, issue.id).unwrap_err();
    assert!(err.contains("还没验收"), "{err}");
    assert_eq!(repo.git(&["rev-parse", "main"]), main_before);

    // uat_save 校验：重复 id、非法 result、空白 do
    let mut dup = m2.uat.steps.clone();
    dup[1].id = "u1".to_string();
    assert!(uat_save(&repo.root, issue.id, dup, "").is_err());

    let mut bad_res = m2.uat.steps.clone();
    bad_res[0].result = "yes".to_string();
    assert!(uat_save(&repo.root, issue.id, bad_res, "").is_err());

    let mut blank_do = m2.uat.steps.clone();
    blank_do[0].action = "  ".to_string();
    assert!(uat_save(&repo.root, issue.id, blank_do, "").is_err());

    // 删掉最大编号 u3 后再新增空 id 步骤，编号应为 u4 不复用 u3，且 mine=true
    let mut edited = m2.uat.steps[..2].to_vec();
    edited.push(UatItem {
        id: String::new(),
        pr: 0,
        action: "我自己补测一步".to_string(),
        see: "正常".to_string(),
        fail: "异常".to_string(),
        mine: false,
        result: "ok".to_string(),
        note: String::new(),
        pics: vec![],
    });
    edited[0].result = "ok".to_string();
    let saved = uat_save(&repo.root, issue.id, edited, "草稿说明").unwrap();
    assert_eq!(saved.uat.status, "");
    assert_eq!(saved.uat.say, "草稿说明");
    assert_eq!(saved.uat.steps[2].id, "u4");
    assert!(saved.uat.steps[2].mine);
    assert_eq!(saved.uat.steps[2].pr, 0);

    // 还有一步未填结果时 pass 被拒
    let head = uat_head(&repo.root, issue.id).unwrap();
    assert!(uat_submit(
        &repo.root,
        issue.id,
        saved.uat.steps.clone(),
        "",
        "pass",
        &head
    )
    .is_err());

    // head 不一致时被拒
    let mut all_ok = saved.uat.steps;
    for s in &mut all_ok {
        s.result = "ok".to_string();
    }
    let err = uat_submit(
        &repo.root,
        issue.id,
        all_ok.clone(),
        "",
        "pass",
        "0000000000000000000000000000000000000000",
    )
    .unwrap_err();
    assert!(err.contains("需求分支又变了，刷新后再看"), "{err}");

    // 全部 ok 提交 pass -> finish 成功且提交说明含「验收：通过（3 步）」
    let passed = uat_submit(&repo.root, issue.id, all_ok, "", "pass", &head).unwrap();
    assert_eq!(passed.uat.status, "pass");
    assert_eq!(passed.uat.head, head);
    assert!(passed.uat.at > 0);

    let done = finish(&repo.root, issue.id).unwrap();
    assert_eq!(done.status, "done");
    let log = repo.git(&["log", "-1", "--format=%B"]);
    assert!(log.contains("验收：通过（3 步）"), "{log}");

    // done 后拒绝 uat_save / uat_submit / uat_pic
    assert!(uat_save(&repo.root, issue.id, vec![], "").is_err());
    assert!(uat_submit(&repo.root, issue.id, vec![], "原因", "skip", &head).is_err());
    assert!(uat_pic(&repo.root, issue.id, "png", b"img").is_err());
}

#[test]
fn uat_fail_prompt_fix_stale_and_retest() {
    let repo = TempRepo::new("uat_fail_stale");
    let issue = create(&repo.root, "验收失败与重测", "", None).unwrap();

    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "f1.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let mut d1 = valid_desc("PR1");
    d1.uat = vec![
        UatStep {
            action: "打开首页".to_string(),
            see: "看到标题".to_string(),
            fail: "白屏".to_string(),
        },
        UatStep {
            action: "点击保存".to_string(),
            see: "提示成功".to_string(),
            fail: "报错或没反应".to_string(),
        },
    ];
    let sub1 = submit(&repo.root, issue.id, 1, d1).unwrap();
    let pr1_head = sub1.issue.prs[0].head.clone();
    let m1 = merge(&repo.root, issue.id, 1, &pr1_head).unwrap();

    let head1 = uat_head(&repo.root, issue.id).unwrap();
    // 没有任何 bad 步骤也没有 say -> fail 和 prompt("uat") 都被拒
    assert!(uat_submit(
        &repo.root,
        issue.id,
        m1.uat.steps.clone(),
        "  ",
        "fail",
        &head1
    )
    .is_err());
    assert!(prompt(&repo.root, "uat", issue.id, 0, r"C:\tools\vbc.exe").is_err());

    // 上传截图，标第 1 步 ok、第 2 步 bad 并写现象与整体说明
    let pic = uat_pic(&repo.root, issue.id, "png", b"fake-png-bytes").unwrap();
    assert_eq!(pic, format!(".vibec/issues/{}.uat/1.png", issue.id));
    let mut steps = m1.uat.steps;
    steps[0].result = "ok".to_string();
    steps[1].result = "bad".to_string();
    steps[1].note = "点击保存没反应".to_string();
    steps[1].pics = vec![pic.clone()];

    let failed = uat_submit(&repo.root, issue.id, steps, "整体有点卡", "fail", &head1).unwrap();
    assert_eq!(failed.uat.status, "fail");

    let err = finish(&repo.root, issue.id).unwrap_err();
    assert!(err.contains("验收没过"), "{err}");

    // prompt("uat") 含步骤详情、现象、正斜杠绝对路径、整体说明和其余步数
    let p = prompt(&repo.root, "uat", issue.id, 0, r"C:\tools\vbc.exe").unwrap();
    assert!(p.contains("第 2 步"), "{p}");
    assert!(p.contains("点击保存"), "{p}");
    assert!(p.contains("提示成功"), "{p}");
    assert!(p.contains("报错或没反应"), "{p}");
    assert!(p.contains("点击保存没反应"), "{p}");
    assert!(p.contains("整体有点卡"), "{p}");
    assert!(p.contains("其余 1 步是对的"), "{p}");
    assert!(!p.contains('\\'), "{p}");
    let abs_pic = repo.root.join(&pic).to_string_lossy().replace('\\', "/");
    let norm_abs_pic = abs_pic.strip_prefix("//?/").unwrap_or(&abs_pic);
    assert!(
        p.contains(norm_abs_pic),
        "应含图片绝对路径 {norm_abs_pic}：\n{p}"
    );

    // vbc issue <id> 输出验收状态和没过的步骤与现象
    let bin = env!("CARGO_BIN_EXE_vbc");
    let out = vbc_cmd(bin, &repo.base)
        .current_dir(&repo.root)
        .args(["issue", &issue.id.to_string()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let cli_text = String::from_utf8(out.stdout).unwrap();
    assert!(
        cli_text.contains("fail") && cli_text.contains("未通过"),
        "{cli_text}"
    );
    assert!(
        cli_text.contains("点击保存") && cli_text.contains("点击保存没反应"),
        "{cli_text}"
    );

    // 开修复 PR2 并合入 -> status 变 stale，旧结果保留，新增步骤 u3，finish 被拒
    start(&repo.root, issue.id).unwrap();
    write_in(&wt, "f1.txt", "fixed\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "fix pr2"]);
    let sub2 = submit(&repo.root, issue.id, 2, valid_desc("修复保存")).unwrap();
    let pr2_head = sub2.issue.prs[1].head.clone();
    let m2 = merge(&repo.root, issue.id, 2, &pr2_head).unwrap();

    assert_eq!(m2.uat.status, "stale");
    assert_eq!(m2.uat.steps.len(), 3);
    assert_eq!(m2.uat.steps[0].result, "ok");
    assert_eq!(m2.uat.steps[1].result, "bad");
    assert_eq!(m2.uat.steps[1].note, "点击保存没反应");
    assert_eq!(m2.uat.steps[1].pics, vec![pic]);
    assert_eq!(m2.uat.steps[2].id, "u3");
    assert_eq!(m2.uat.steps[2].pr, 2);
    assert_eq!(m2.uat.steps[2].result, "");

    let err = finish(&repo.root, issue.id).unwrap_err();
    assert!(err.contains("验收后又合入了新东西，要重测"), "{err}");

    // 开始重测：uat_save 把 stale 清回未验收，但仍不能 finish
    let again = uat_save(&repo.root, issue.id, m2.uat.steps.clone(), "准备重测").unwrap();
    assert_eq!(again.uat.status, "");
    let err = finish(&repo.root, issue.id).unwrap_err();
    assert!(err.contains("还没验收"), "{err}");

    // 用旧 head 提交 pass 被拒；用新 head 全 ok 提交 pass 后可 finish
    let mut retest = m2.uat.steps;
    for s in &mut retest {
        s.result = "ok".to_string();
    }
    assert!(uat_submit(&repo.root, issue.id, retest.clone(), "", "pass", &head1).is_err());
    let head2 = uat_head(&repo.root, issue.id).unwrap();
    assert_ne!(head2, head1);
    uat_submit(&repo.root, issue.id, retest, "", "pass", &head2).unwrap();
    let done = finish(&repo.root, issue.id).unwrap();
    assert_eq!(done.status, "done");
    let log = repo.git(&["log", "-1", "--format=%B"]);
    assert!(log.contains("验收：通过（3 步）"), "{log}");
}

/// 需求和 PR 的名字由 AI 起：没名字开不了工，开工要说做什么。
fn vbc_cmd(bin: &str, data_dir: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env("VIBEC_LANG", "zh").env("VIBEC_DATA_DIR", data_dir);
    cmd
}

#[test]
fn ai_names_issue_and_pr() {
    let repo = TempRepo::new("ai_names");
    let bin = env!("CARGO_BIN_EXE_vbc");
    let vbc = |args: &[&str]| {
        let out = vbc_cmd(bin, &repo.base)
            .current_dir(&repo.root)
            .args(args)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8([out.stdout, out.stderr].concat()).unwrap(),
        )
    };
    let issue = create_with(
        &repo.root,
        "传感器读数跟不上",
        "传感器读数跟不上",
        None,
        true,
    )
    .unwrap();
    assert!(issue.unnamed);
    assert!(vbc(&["issue", "1"]).1.contains("还没有名字"));
    let (good, text) = vbc(&["start", "1", "清空旧任务"]);
    assert!(!good && text.contains("vbc name 1"), "{text}");
    assert!(
        !vbc(&["name", "1"]).0
            && !vbc(&["name", "1", "  "]).0
            && !vbc(&["name", "1", &"长".repeat(61)]).0
    );

    assert!(vbc(&["name", "1", "读数显示\n跟上变化"]).0);
    let named = load_issue_json(&repo.root, 1);
    assert_eq!(named["title"], "读数显示 跟上变化");
    assert!(named.get("unnamed").is_none());

    let (good, text) = vbc(&["start", "1"]);
    assert!(!good && text.contains("打算做什么"), "{text}");
    assert_eq!(
        load_issue_json(&repo.root, 1)["prs"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert!(vbc(&["start", "1", "清空旧任务"]).0);
    assert_eq!(
        load_issue_json(&repo.root, 1)["prs"][0]["desc"]["title"],
        "清空旧任务"
    );
    // 回到正在做的那个：不写名字就保留，写了就换
    assert!(vbc(&["start", "1"]).0);
    assert_eq!(
        load_issue_json(&repo.root, 1)["prs"][0]["desc"]["title"],
        "清空旧任务"
    );
    assert!(vbc(&["start", "1", "只留最新任务"]).0);
    let now = load_issue_json(&repo.root, 1);
    assert_eq!(now["prs"][0]["desc"]["title"], "只留最新任务");
    assert_eq!(now["prs"].as_array().unwrap().len(), 1);
}

fn load_issue_json(root: &Path, id: u64) -> serde_json::Value {
    let raw = fs::read_to_string(root.join(format!(".vibec/issues/{id}.json"))).unwrap();
    serde_json::from_str(&raw).unwrap()
}

/// 勾了一半没提交，又合入新 PR：旧的勾测的是旧代码，必须作废。
#[test]
fn uat_half_done_draft_goes_stale_on_merge() {
    let repo = TempRepo::new("uat_draft_stale");
    let issue = create(&repo.root, "勾了一半", "", None).unwrap();
    let wt = PathBuf::from(&start(&repo.root, issue.id).unwrap().dir);
    let mut last = None;
    for n in 1..=3u32 {
        start(&repo.root, issue.id).unwrap();
        write_in(&wt, "f.txt", &format!("{n}\n"));
        git_in(&wt, &["add", "."]);
        git_in(&wt, &["commit", "-m", "改"]);
        let sub = submit(&repo.root, issue.id, n, valid_desc("改")).unwrap();
        let head = sub.issue.prs[n as usize - 1].head.clone();
        let merged = merge(&repo.root, issue.id, n, &head).unwrap();
        // 第 1、2 个合入时还没勾过，状态保持未验收
        assert_eq!(merged.uat.status, if n == 3 { "stale" } else { "" });
        let mut steps = merged.uat.steps.clone();
        if n == 2 {
            steps[0].result = "ok".to_string();
            uat_save(&repo.root, issue.id, steps, "").unwrap();
        }
        last = Some(merged);
    }
    assert_eq!(last.unwrap().uat.steps[0].result, "ok");
    assert!(finish(&repo.root, issue.id).unwrap_err().contains("要重测"));
}

#[test]
fn uat_skip_requires_reason_and_finishes() {
    let repo = TempRepo::new("uat_skip");
    let issue = create(&repo.root, "跳过验收", "", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "s.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let m1 = merge(&repo.root, issue.id, 1, &sub1.issue.prs[0].head).unwrap();
    let head = uat_head(&repo.root, issue.id).unwrap();

    // 没理由或全是空白 -> 被拒
    assert!(uat_submit(
        &repo.root,
        issue.id,
        m1.uat.steps.clone(),
        "",
        "skip",
        &head
    )
    .is_err());
    assert!(uat_submit(
        &repo.root,
        issue.id,
        m1.uat.steps.clone(),
        "  \n\t ",
        "skip",
        &head
    )
    .is_err());

    // 有效理由可跳过；随后 uat_save 会把 skip/pass/fail 改回 ""
    let skipped = uat_submit(
        &repo.root,
        issue.id,
        m1.uat.steps.clone(),
        "紧急\n  先上线",
        "skip",
        &head,
    )
    .unwrap();
    assert_eq!(skipped.uat.status, "skip");

    let draft = uat_save(&repo.root, issue.id, m1.uat.steps.clone(), "继续改").unwrap();
    assert_eq!(draft.uat.status, "");

    uat_submit(
        &repo.root,
        issue.id,
        m1.uat.steps,
        "紧急\n  先上线",
        "skip",
        &head,
    )
    .unwrap();
    let done = finish(&repo.root, issue.id).unwrap();
    assert_eq!(done.status, "done");
    let log = repo.git(&["log", "-1", "--format=%B"]);
    assert!(log.contains("验收：跳过，理由：紧急 先上线"), "{log}");
}

#[test]
fn uat_all_no_uat_allows_empty_pass_and_rejects_deleted_steps() {
    let repo = TempRepo::new("uat_no_uat");
    let issue = create(&repo.root, "全部 no_uat", "", None).unwrap();
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "r.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "refactor"]);
    let mut d1 = valid_desc("重构 PR");
    d1.uat.clear();
    d1.no_uat = "仅重命名局部变量".to_string();
    let sub1 = submit(&repo.root, issue.id, 1, d1).unwrap();
    merge(&repo.root, issue.id, 1, &sub1.issue.prs[0].head).unwrap();
    let head = uat_head(&repo.root, issue.id).unwrap();

    uat_submit(&repo.root, issue.id, vec![], "", "pass", &head).unwrap();
    let done = finish(&repo.root, issue.id).unwrap();
    assert_eq!(done.status, "done");
    let log = repo.git(&["log", "-1", "--format=%B"]);
    assert!(log.contains("验收：没有可实测的内容"), "{log}");

    // 有 PR 带 uat 步骤时，把步骤删空后不能 pass
    let issue2 = create(&repo.root, "有步骤不可空过", "", None).unwrap();
    let s2 = start(&repo.root, issue2.id).unwrap();
    let wt2 = PathBuf::from(&s2.dir);
    write_in(&wt2, "r2.txt", "2\n");
    git_in(&wt2, &["add", "."]);
    git_in(&wt2, &["commit", "-m", "feat"]);
    let sub2 = submit(&repo.root, issue2.id, 1, valid_desc("功能 PR")).unwrap();
    merge(&repo.root, issue2.id, 1, &sub2.issue.prs[0].head).unwrap();
    let head2 = uat_head(&repo.root, issue2.id).unwrap();
    assert!(uat_submit(&repo.root, issue2.id, vec![], "", "pass", &head2).is_err());
}

#[test]
fn uat_pic_validation_traversal_and_issues_isolation() {
    let repo = TempRepo::new("uat_pic");
    let issue = create(&repo.root, "图片校验", "", None).unwrap();

    // 孤立的 99.uat 目录不影响 issues() 和下一个需求 id
    write_in(&repo.root, ".vibec/issues/99.uat/1.png", "orphan");
    assert_eq!(issues(&repo.root).unwrap().len(), 1);
    let i2 = create(&repo.root, "第二个需求", "", None).unwrap();
    assert_eq!(i2.id, issue.id + 1);

    // 扩展名、空内容、超 20MB、不存在需求均被拒
    for bad_ext in ["svg", "exe", "", "txt"] {
        assert!(uat_pic(&repo.root, issue.id, bad_ext, b"data").is_err());
    }
    assert!(uat_pic(&repo.root, issue.id, "png", b"").is_err());
    let too_big = vec![0u8; 20 * 1024 * 1024 + 1];
    assert!(uat_pic(&repo.root, issue.id, "png", &too_big).is_err());
    assert!(uat_pic(&repo.root, 9999, "png", b"data").is_err());

    // 合法扩展名大小写均可，序号取已有最大+1 不覆盖
    let mut paths = Vec::new();
    for (idx, ext) in ["PNG", "jpg", "jpeg", "webp", "gif", "bmp"]
        .iter()
        .enumerate()
    {
        let p = uat_pic(&repo.root, issue.id, ext, b"img").unwrap();
        let expected = format!(
            ".vibec/issues/{}.uat/{}.{}",
            issue.id,
            idx + 1,
            ext.to_ascii_lowercase()
        );
        assert_eq!(p, expected);
        paths.push(p);
    }
    fs::remove_file(repo.root.join(&paths[0])).unwrap();
    let p7 = uat_pic(&repo.root, issue.id, "png", b"new").unwrap();
    assert_eq!(p7, format!(".vibec/issues/{}.uat/7.png", issue.id));

    // 合入一个 PR 以便测试 uat_submit 的路径越界校验
    let s1 = start(&repo.root, issue.id).unwrap();
    let wt = PathBuf::from(&s1.dir);
    write_in(&wt, "p.txt", "1\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "pr1"]);
    let sub1 = submit(&repo.root, issue.id, 1, valid_desc("PR1")).unwrap();
    let m1 = merge(&repo.root, issue.id, 1, &sub1.issue.prs[0].head).unwrap();
    let head = uat_head(&repo.root, issue.id).unwrap();

    for bad_pic in [
        "../1.png".to_string(),
        format!(".vibec/issues/{}.uat/../2.png", issue.id),
        format!(".vibec/issues/{}.uat/1.png", i2.id),
        format!(r".vibec\issues\{}.uat\1.png", issue.id),
        "C:/tmp/1.png".to_string(),
        format!(".vibec/issues/{}.uat/", issue.id),
    ] {
        let mut steps = m1.uat.steps.clone();
        steps[0].result = "ok".to_string();
        steps[0].pics = vec![bad_pic.clone()];
        assert!(
            uat_save(&repo.root, issue.id, steps.clone(), "").is_err(),
            "uat_save 应拒 {bad_pic}"
        );
        assert!(
            uat_submit(&repo.root, issue.id, steps, "", "pass", &head).is_err(),
            "uat_submit 应拒 {bad_pic}"
        );
    }
}

#[test]
fn outside_notes_validation_warning_and_query() {
    let repo = TempRepo::new("outside_notes");
    repo.write("src/extra.rs", "fn e() {\n    let a = 1;\n}\n");
    repo.write("cfg/app.yaml", "host: old\n");
    repo.write("README.md", "# old\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-m", "add extra files"]);

    let issue = create(&repo.root, "画布外批注", "", None).unwrap();
    let wt = PathBuf::from(&start(&repo.root, issue.id).unwrap().dir);
    write_in(&wt, "src/extra.rs", "fn e() {\n    let a = 2;\n}\n");
    write_in(&wt, "cfg/app.yaml", "host: new\n");
    write_in(&wt, "README.md", "# new\n");
    // 只有空行/注释变化的改动应被跳过，不计入未批注提醒
    write_in(&wt, "src/comment_only.rs", "// 仅注释\n");
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "edit outside"]);

    // 1. file / m / say 缺项拒交
    let mut bad_empty_m = valid_desc("空 m");
    bad_empty_m.outside = vec![OutsideNote {
        file: "src/extra.rs".to_string(),
        m: "  ".to_string(),
        say: "解释".to_string(),
    }];
    let err = submit(&repo.root, issue.id, 1, bad_empty_m).unwrap_err();
    assert!(
        err.contains("第 1 条") && err.contains("src/extra.rs") && err.contains("m"),
        "{err}"
    );

    let mut bad_empty_say = valid_desc("空 say");
    bad_empty_say.outside = vec![OutsideNote {
        file: "src/extra.rs".to_string(),
        m: "let a = 2;".to_string(),
        say: " ".to_string(),
    }];
    let err = submit(&repo.root, issue.id, 1, bad_empty_say).unwrap_err();
    assert!(err.contains("第 1 条") && err.contains("say"), "{err}");

    // 2. 不是这次改动的文件拒交
    let mut bad_file = valid_desc("无关文件");
    bad_file.outside = vec![OutsideNote {
        file: "src/app.rs".to_string(),
        m: "let x = 1;".to_string(),
        say: "没改它".to_string(),
    }];
    let err = submit(&repo.root, issue.id, 1, bad_file).unwrap_err();
    assert!(
        err.contains("第 1 条") && err.contains("src/app.rs") && err.contains("let x = 1;"),
        "{err}"
    );

    // 3. 锚点对不上改动段拒交（状态保持 doing）
    let mut bad_anchor = valid_desc("错锚点");
    bad_anchor.outside = vec![OutsideNote {
        file: "src/extra.rs".to_string(),
        m: "let nope = 999;".to_string(),
        say: "对不上".to_string(),
    }];
    let err = submit(&repo.root, issue.id, 1, bad_anchor).unwrap_err();
    assert!(
        err.contains("第 1 条") && err.contains("src/extra.rs") && err.contains("let nope = 999;"),
        "{err}"
    );
    assert_eq!(issues(&repo.root).unwrap()[0].prs[0].status, "doing");

    // 4. 合法提交：仅批注 src/extra.rs，cfg/app.yaml 未批注 -> warning 只报 cfg/app.yaml
    let mut d = valid_desc("部分批注");
    d.outside = vec![OutsideNote {
        file: "src/extra.rs".to_string(),
        m: "let a = 2;".to_string(),
        say: "调整返回值".to_string(),
    }];
    let sub = submit(&repo.root, issue.id, 1, d).unwrap();
    assert!(
        sub.warnings
            .iter()
            .any(|w| w.contains("画布外还有 1 段没写批注")
                && w.contains("cfg/app.yaml:1")
                && !w.contains("README.md")),
        "warnings={:?}",
        sub.warnings
    );

    // 5. vibec_flow::outside 读取分析结果，包含批注 say
    let out = outside(&repo.root, issue.id, 1).unwrap();
    let ef = out.files.iter().find(|f| f.path == "src/extra.rs").unwrap();
    assert_eq!(ef.hunks[0].say, vec!["调整返回值"]);
    assert!(ef.notes.is_empty());

    // 6. 超过 8 段未批注时最多列 8 个
    let s2 = start(&repo.root, issue.id).unwrap();
    let wt2 = PathBuf::from(&s2.dir);
    for i in 0..10 {
        write_in(
            &wt2,
            &format!("extra_{i}.rs"),
            &format!("fn f{i}() {{ let v = {i}; }}\n"),
        );
    }
    git_in(&wt2, &["add", "."]);
    git_in(&wt2, &["commit", "-m", "many unannotated"]);
    let sub2 = submit(&repo.root, issue.id, 2, valid_desc("很多未批注")).unwrap();
    let w = sub2
        .warnings
        .iter()
        .find(|w| w.contains("画布外还有 10 段没写批注"))
        .expect("应提醒 10 段未批注");
    assert_eq!(w.matches("extra_").count(), 8, "最多列 8 个：{w}");
}

#[test]
fn project_rules_bounds_isolation_and_enforcement() {
    let repo = TempRepo::new("rules");
    // 1. 默认值 3 / 8 / 250
    assert_eq!(
        rules(&repo.root).unwrap(),
        Rules {
            waiting: 3,
            steps: 8,
            lines: 250
        }
    );

    // 2. 边界校验
    for bad in [
        Rules {
            waiting: 0,
            steps: 8,
            lines: 250,
        },
        Rules {
            waiting: 11,
            steps: 8,
            lines: 250,
        },
        Rules {
            waiting: 3,
            steps: 2,
            lines: 250,
        },
        Rules {
            waiting: 3,
            steps: 51,
            lines: 250,
        },
        Rules {
            waiting: 3,
            steps: 8,
            lines: 49,
        },
        Rules {
            waiting: 3,
            steps: 8,
            lines: 2001,
        },
    ] {
        assert!(set_rules(&repo.root, &bad).is_err(), "应拒绝 {bad:?}");
    }
    for ok in [
        Rules {
            waiting: 1,
            steps: 3,
            lines: 50,
        },
        Rules {
            waiting: 10,
            steps: 50,
            lines: 2000,
        },
    ] {
        assert_eq!(set_rules(&repo.root, &ok).unwrap(), ok);
    }

    // 3. 缺字段用默认、损坏文件用默认
    write_in(&repo.root, ".vibec/issues/rules.json", r#"{"waiting": 2}"#);
    assert_eq!(
        rules(&repo.root).unwrap(),
        Rules {
            waiting: 2,
            steps: 8,
            lines: 250
        }
    );
    write_in(&repo.root, ".vibec/issues/rules.json", "{broken json");
    assert_eq!(rules(&repo.root).unwrap(), Rules::default());

    // 4. rules.json 不干扰 issues() 和 next_id()
    let custom = Rules {
        waiting: 1,
        steps: 3,
        lines: 50,
    };
    set_rules(&repo.root, &custom).unwrap();
    let issue = create(&repo.root, "尺度测试", "", None).unwrap();
    assert_eq!(issue.id, 1);
    assert_eq!(issues(&repo.root).unwrap().len(), 1);

    // 5. waiting=1：交 1 个未合入 PR 后，开第 2 个被拒；lines=50：加 60 行触发偏大 warning
    let wt = PathBuf::from(&start(&repo.root, issue.id).unwrap().dir);
    let mut big = String::new();
    for i in 0..60 {
        big.push_str(&format!("line {i}\n"));
    }
    write_in(&wt, "big.txt", &big);
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "big pr"]);
    let mut d = valid_desc("大 PR");
    d.by = "codegapp".to_string();
    let sub = submit(&repo.root, issue.id, 1, d).unwrap();
    assert_eq!(sub.issue.prs[0].desc.by, "Codeg");
    assert!(
        sub.warnings
            .iter()
            .any(|w| w.contains("偏大") && w.contains("50 行")),
        "warnings={:?}",
        sub.warnings
    );
    let err = start(&repo.root, issue.id).unwrap_err();
    assert!(err.contains("上限 1 个"), "{err}");

    // 6. 非 git 目录运行 vbc guide 仍成功输出
    let non_git = repo.base.join("plain_dir");
    fs::create_dir_all(&non_git).unwrap();
    let bin = env!("CARGO_BIN_EXE_vbc");
    let out = vbc_cmd(bin, &repo.base)
        .current_dir(&non_git)
        .arg("guide")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("Vibec"));
}

#[test]
fn robustness_git_missing_old_version_unborn_worktree_subdir_and_chinese_paths() {
    let bin = env!("CARGO_BIN_EXE_vbc");
    let base = std::env::temp_dir().join(format!(
        "vibec_flow_robust_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    // 1. 没装 Git（空 PATH）
    let empty_path = base.join("empty_bin");
    fs::create_dir_all(&empty_path).unwrap();
    let out_missing = Command::new(bin)
        .env("VIBEC_LANG", "zh")
        .env("VIBEC_DATA_DIR", &base)
        .env("PATH", &empty_path)
        .current_dir(&base)
        .args(["sample", base.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!out_missing.status.success());
    let err_missing = String::from_utf8_lossy(&out_missing.stderr);
    assert!(err_missing.contains("找不到 Git"), "stderr={err_missing}");

    // 2. Git 版本过低（假 git 可执行文件输出 2.25.0；Windows 上 Rust Command::new("git") 只自动查找 .exe）
    let fake_bin = base.join("fake_git_bin");
    fs::create_dir_all(&fake_bin).unwrap();
    #[cfg(windows)]
    {
        let fake_src = base.join("fake_git.rs");
        fs::write(
            &fake_src,
            "fn main() { println!(\"git version 2.25.0\"); }\n",
        )
        .unwrap();
        let compiled = Command::new("rustc")
            .arg(&fake_src)
            .arg("-o")
            .arg(fake_bin.join("git.exe"))
            .status()
            .unwrap();
        assert!(compiled.success(), "failed to compile fake git.exe");
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = fake_bin.join("git");
        fs::write(&p, "#!/bin/sh\necho 'git version 2.25.0'\n").unwrap();
        let mut perms = fs::metadata(&p).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&p, perms).unwrap();
    }
    let out_old = Command::new(bin)
        .env("VIBEC_LANG", "zh")
        .env("VIBEC_DATA_DIR", &base)
        .env("PATH", &fake_bin)
        .current_dir(&base)
        .args(["sample", base.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!out_old.status.success());
    let err_old = String::from_utf8_lossy(&out_old.stderr);
    assert!(
        err_old.contains("版本过低") && err_old.contains("2.25"),
        "stderr={err_old}"
    );

    // 3. 无提交仓库建需求应给明确提示
    let unborn = base.join("unborn repo");
    fs::create_dir_all(&unborn).unwrap();
    git_in(&unborn, &["init", "-b", "main"]);
    let unborn_err = create(&unborn, "test", "body", None).unwrap_err();
    assert!(unborn_err.contains("还没有任何提交"), "{unborn_err}");

    // 4. 裸仓库报错
    let bare = base.join("bare.git");
    fs::create_dir_all(&bare).unwrap();
    git_in(&bare, &["init", "--bare", "-b", "main"]);
    let bare_err = issues(&bare).unwrap_err();
    assert!(bare_err.contains("裸仓库"), "{bare_err}");

    // 5. 含空格和中文路径 + 子目录 + linked worktree
    let zh_repo = base.join("中文 仓库 目录");
    let sub = zh_repo.join("src").join("子目录");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir_all(zh_repo.join(".vibec")).unwrap();
    git_in(&zh_repo, &["init", "-b", "main"]);
    fs::write(
        zh_repo.join("src/main.cpp"),
        "int main() {\n    return 0;\n}\n",
    )
    .unwrap();
    fs::write(
        zh_repo.join(".vibec/canvas.json"),
        serde_json::json!({
            "project": "zh-demo",
            "root": "main",
            "functions": [{
                "id": "main",
                "title": "main()",
                "file": "src/main.cpp",
                "sig": "int main(",
                "steps": [{"id": "a1", "t": "返回", "m": "return 0;"}]
            }]
        })
        .to_string(),
    )
    .unwrap();
    git_in(&zh_repo, &["add", "."]);
    git_in(&zh_repo, &["commit", "-m", "init"]);

    let issue = create_with(&sub, "临时标题", "说明", None, true).unwrap();

    // 提示词写成文件：不出现在需求列表和 Git 状态里
    let file = vibec_flow::prompt_file(
        &zh_repo,
        "issue",
        issue.id,
        0,
        "用中文写注释",
        "C:/x/vbc.exe",
    )
    .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("说明") && text.trim_end().ends_with("用中文写注释"),
        "{text}"
    );
    assert_eq!(issues(&zh_repo).unwrap().len(), 1);
    assert_eq!(git_in(&zh_repo, &["status", "--porcelain"]).trim(), "");
    vibec_flow::name(&sub, issue.id, "更新返回值").unwrap();
    let started = vibec_flow::start_named(&sub, issue.id, "改为返回 1").unwrap();
    let wt = PathBuf::from(&started.dir);
    write_in(&wt, "src/main.cpp", "int main() {\n    return 1;\n}\n");
    write_in(
        &wt,
        ".vibec/canvas.json",
        &serde_json::json!({
            "project": "zh-demo",
            "root": "main",
            "functions": [{
                "id": "main",
                "title": "main()",
                "file": "src/main.cpp",
                "sig": "int main(",
                "steps": [{"id": "a1", "t": "返回 1", "m": "return 1;"}]
            }]
        })
        .to_string(),
    );
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "return 1"]);
    let sub_res = submit(&wt, issue.id, started.n, valid_desc("改为返回 1")).unwrap();
    let pr_head = sub_res.issue.prs[0].head.clone();
    merge(&sub, issue.id, started.n, &pr_head).unwrap();

    // 外部 linked worktree 读取同一需求
    let ext_wt = base.join("外部 worktree");
    git_in(&zh_repo, &["branch", "extra"]);
    git_in(
        &zh_repo,
        &["worktree", "add", ext_wt.to_str().unwrap(), "extra"],
    );
    let found = issues(&ext_wt).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, issue.id);

    let _ = fs::remove_dir_all(&base);
}
