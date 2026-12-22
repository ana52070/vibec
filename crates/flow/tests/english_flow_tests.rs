use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use vibec_flow::{
    comment, create_with, finish, merge, parse_vibec_trailer, prompt, reject, sample, uat_head,
    uat_submit, Ask, Desc, OutsideNote, UatStep,
};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn assert_no_cjk(label: &str, text: &str) {
    for ch in text.chars() {
        let is_cjk = matches!(
            ch as u32,
            0x3000..=0x303F
                | 0x3040..=0x30FF
                | 0x4E00..=0x9FFF
                | 0xAC00..=0xD7AF
                | 0xFF00..=0xFFEF
        );
        assert!(
            !is_cjk,
            "Found unexpected CJK character {ch:?} in {label}:\n{text}"
        );
    }
}

fn temp_base(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "vibec_flow_en_{tag}_{}_{}_{}",
        std::process::id(),
        nanos,
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "core.quotepath=false", "-C"])
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn vbc_en(data_dir: &Path, cwd: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_vbc"))
        .env("VIBEC_LANG", "en")
        .env("VIBEC_DATA_DIR", data_dir)
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap();
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_no_cjk(&format!("vbc {:?}", args), &combined);
    (out.status.success(), combined)
}

#[test]
fn full_english_lifecycle_has_zero_cjk() {
    vibec_lang::set("en");
    let base = temp_base("lifecycle");
    let repo = base.join("repo");
    let data = base.join("data");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&data).unwrap();

    git_in(&repo, &["init", "-b", "main"]);
    fs::write(
        repo.join("src/app.cpp"),
        "int helper() {\n    return 1;\n}\n\nint main() {\n    return helper();\n}\n",
    )
    .unwrap();
    fs::create_dir_all(repo.join(".vibec")).unwrap();
    fs::write(
        repo.join(".vibec/canvas.json"),
        serde_json::json!({
            "project": "demo",
            "root": "main",
            "functions": [{
                "id": "main",
                "title": "main()",
                "file": "src/app.cpp",
                "sig": "int main(",
                "steps": [{"id": "m1", "t": "Call helper", "m": "return helper();"}]
            }]
        })
        .to_string(),
    )
    .unwrap();
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "initial"]);

    // 1. Guide & create unnamed issue
    let (ok, guide_out) = vbc_en(&data, &repo, &["guide"]);
    assert!(ok, "{guide_out}");
    assert!(guide_out.contains("How to Work with Vibec"));

    let issue = create_with(
        &repo,
        "Keep readings accurate",
        "Adjust return value",
        None,
        true,
    )
    .unwrap();
    let issue_prompt = prompt(&repo, "issue", issue.id, 0, "C:/tools/vbc.exe").unwrap();
    assert_no_cjk("prompt issue", &issue_prompt);

    let (ok, issue_out) = vbc_en(&data, &repo, &["issue", "1"]);
    assert!(ok, "{issue_out}");

    // Start before naming should fail in English
    let (ok, start_fail) = vbc_en(&data, &repo, &["start", "1", "Update return code"]);
    assert!(!ok && start_fail.contains("no name yet"), "{start_fail}");

    // 2. Name & start
    let (ok, name_out) = vbc_en(&data, &repo, &["name", "1", "Update helper value"]);
    assert!(ok, "{name_out}");
    let (ok, start_out) = vbc_en(&data, &repo, &["start", "1", "Return 2 from helper"]);
    assert!(ok, "{start_out}");
    let wt = repo.join(".vibec/work/1");

    // 3. Broken canvas blocked by vbc check & submit
    fs::write(
        wt.join("src/app.cpp"),
        "int helper() {\n    return 2;\n}\n\nint main() {\n    return helper();\n}\n",
    )
    .unwrap();
    fs::write(
        wt.join(".vibec/canvas.json"),
        serde_json::json!({
            "project": "demo",
            "root": "main",
            "functions": [{
                "id": "main",
                "title": "main()",
                "file": "src/app.cpp",
                "sig": "int main(",
                "steps": [{"id": "m1", "t": "Call helper", "m": "NO_SUCH_LINE"}]
            }]
        })
        .to_string(),
    )
    .unwrap();
    let (ok, chk_fail) = vbc_en(&data, &wt, &["check"]);
    assert!(!ok && chk_fail.contains("problem"), "{chk_fail}");

    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "bad canvas"]);
    let desc_path = base.join("desc.json");
    let desc = Desc {
        title: "Return 2 from helper".into(),
        by: "Codex".into(),
        what: "Changed helper return value from 1 to 2".into(),
        why: "Match the new expected value".into(),
        how: "Updated return statement".into(),
        impact: "main() now exits with 2".into(),
        verify: "Checked canvas and diff".into(),
        asks: vec![Ask {
            ask: "Return 2".into(),
            say: "Updated helper".into(),
            step: "m1".into(),
        }],
        outside: vec![],
        uat: vec![UatStep {
            action: "Run the app".into(),
            see: "Exit code is 2".into(),
            fail: "Exit code is still 1".into(),
        }],
        no_uat: String::new(),
        notes: vec![],
        replies: BTreeMap::new(),
    };
    fs::write(&desc_path, serde_json::to_string_pretty(&desc).unwrap()).unwrap();
    let (ok, sub_fail) = vbc_en(
        &data,
        &wt,
        &["submit", "1", "1", desc_path.to_str().unwrap()],
    );
    assert!(!ok && sub_fail.contains("Canvas has"), "{sub_fail}");

    // 4. Fix canvas and submit with unannotated off-canvas warning
    fs::write(
        wt.join(".vibec/canvas.json"),
        serde_json::json!({
            "project": "demo",
            "root": "main",
            "functions": [{
                "id": "main",
                "title": "main()",
                "file": "src/app.cpp",
                "sig": "int main(",
                "steps": [{"id": "m1", "t": "Call helper", "m": "return helper();"}]
            }]
        })
        .to_string(),
    )
    .unwrap();
    git_in(&wt, &["add", "."]);
    git_in(&wt, &["commit", "-m", "fix canvas"]);
    let (ok, sub_ok) = vbc_en(
        &data,
        &wt,
        &["submit", "1", "1", desc_path.to_str().unwrap()],
    );
    assert!(ok && sub_ok.contains("off-canvas"), "{sub_ok}");

    // 5. Comment & send back
    let after_sub = vibec_flow::issues(&repo).unwrap();
    let pr1_head = after_sub[0].prs[0].head.clone();
    comment(
        &repo,
        1,
        1,
        "main",
        "m1",
        "Call helper",
        "Please explain helper change",
    )
    .unwrap();
    reject(&repo, 1, 1, &pr1_head).unwrap();

    let fix_prompt = prompt(&repo, "fix", 1, 1, "C:/tools/vbc.exe").unwrap();
    assert_no_cjk("prompt fix", &fix_prompt);

    // 6. Fix, resubmit with note reply & outside note
    let (ok, fix_out) = vbc_en(&data, &repo, &["fix", "1", "1"]);
    assert!(ok, "{fix_out}");
    let mut desc2 = desc.clone();
    desc2.outside = vec![OutsideNote {
        file: "src/app.cpp".into(),
        m: "return 2;".into(),
        say: "Return 2 so callers receive the updated code.".into(),
    }];
    desc2
        .replies
        .insert("c1".into(), "Added an off-canvas note for helper().".into());
    fs::write(&desc_path, serde_json::to_string_pretty(&desc2).unwrap()).unwrap();
    let (ok, resub_ok) = vbc_en(
        &data,
        &wt,
        &["submit", "1", "1", desc_path.to_str().unwrap()],
    );
    assert!(ok, "{resub_ok}");

    // 7. Merge PR and verify English Vibec trailer
    let head2 = vibec_flow::issues(&repo).unwrap()[0].prs[0].head.clone();
    merge(&repo, 1, 1, &head2).unwrap();
    let pr_merge_log = git_in(&repo, &["log", "-1", "vibec/issue-1", "--format=%B"]);
    assert_no_cjk("merge commit log", &pr_merge_log);
    assert!(
        pr_merge_log.contains("Vibec: Issue #1 / PR 1"),
        "{pr_merge_log}"
    );
    assert_eq!(parse_vibec_trailer(&pr_merge_log), Some((1, 1)));

    // 8. Acceptance check fail -> prompt("uat") -> pass -> finish
    let issue_head = uat_head(&repo, 1).unwrap();
    let mut steps = vibec_flow::issues(&repo).unwrap()[0].uat.steps.clone();
    steps[0].result = "bad".into();
    steps[0].note = "Got exit code 1".into();
    uat_submit(&repo, 1, steps.clone(), "Needs check", "fail", &issue_head).unwrap();
    let uat_prompt = prompt(&repo, "uat", 1, 0, "C:/tools/vbc.exe").unwrap();
    assert_no_cjk("prompt uat", &uat_prompt);

    steps[0].result = "ok".into();
    steps[0].note.clear();
    uat_submit(&repo, 1, steps, "", "pass", &issue_head).unwrap();
    finish(&repo, 1).unwrap();
    let main_merge_log = git_in(&repo, &["log", "-1", "--format=%B"]);
    assert_no_cjk("main merge log", &main_merge_log);
    assert!(
        main_merge_log.contains("Merge issue #1:"),
        "{main_merge_log}"
    );

    // 9. Sample generator (API & CLI) in English
    let demo_parent = base.join("demos");
    let demo_dir = sample(&demo_parent, "en").unwrap();
    assert!(demo_dir.is_dir());
    let (ok, sample_out) = vbc_en(&data, &base, &["sample", demo_parent.to_str().unwrap()]);
    assert!(ok, "{sample_out}");

    let _ = fs::remove_dir_all(&base);
}
