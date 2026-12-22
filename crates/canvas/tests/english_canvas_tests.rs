use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use vibec_canvas::{load, outside, review, OutsideNote, Tree};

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

fn temp_repo(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "vibec_canvas_en_{tag}_{}_{}_{}",
        std::process::id(),
        nanos,
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    git_ok(&dir, &["init", "-b", "main"]);
    dir
}

fn git_ok(dir: &std::path::Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn english_canvas_errors_problems_and_review_have_no_cjk() {
    vibec_lang::set("en");
    let repo = temp_repo("full");

    // Bad JSON syntax
    fs::create_dir_all(repo.join(".vibec")).unwrap();
    fs::write(repo.join(".vibec/canvas.json"), "{bad").unwrap();
    let err = load(&Tree::Dir(repo.clone())).unwrap_err();
    assert_no_cjk("bad json", &err);

    // Path traversal
    let err = Tree::Dir(repo.clone()).read("../secret.txt").unwrap_err();
    assert_no_cjk("path traversal", &err);

    // Canvas problems (missing root, missing source, bad anchor, bad kind, unexpected field)
    let src = "int run() {\n    int a = 1;\n    int b = 2;\n    return a + b;\n}\n";
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/app.cpp"), src).unwrap();
    let bad_canvas = json!({
        "project": "demo",
        "root": "missingFn",
        "functions": [
            {
                "id": "run",
                "title": "run()",
                "file": "src/app.cpp",
                "sig": "int run(",
                "steps": [
                    {"id": "s1", "t": "Set a", "m": "MISSING_ANCHOR", "yes": []},
                    {"id": "s2", "kind": "unknown", "t": "Set b", "m": "int b = 2;"},
                    {"id": "s3", "kind": "guard", "t": "Check", "m": "int a = 1;"},
                    {"id": "s4", "kind": "if", "t": "Branch", "m": "int a = 1;"},
                    {"id": "s5", "kind": "loop", "t": "Loop", "m": "int a = 1;"}
                ]
            },
            {
                "id": "missingFile",
                "title": "missingFile()",
                "file": "src/none.cpp",
                "sig": "void missing(",
                "steps": []
            }
        ]
    });
    fs::write(
        repo.join(".vibec/canvas.json"),
        serde_json::to_string_pretty(&bad_canvas).unwrap(),
    )
    .unwrap();
    let loaded = load(&Tree::Dir(repo.clone())).unwrap();
    assert!(!loaded.problems.is_empty());
    for p in &loaded.problems {
        assert_no_cjk("load problem", &p.text);
    }

    // Valid before/after review with a removed step
    let before = json!({
        "project": "demo",
        "root": "run",
        "functions": [{
            "id": "run",
            "title": "run()",
            "file": "src/app.cpp",
            "sig": "int run(",
            "steps": [
                {"id": "s1", "t": "Set a", "m": "int a = 1;"},
                {"id": "s2", "t": "Old step", "m": "int b = 2;"}
            ]
        }]
    });
    fs::write(
        repo.join(".vibec/canvas.json"),
        serde_json::to_string_pretty(&before).unwrap(),
    )
    .unwrap();
    git_ok(&repo, &["add", "."]);
    git_ok(&repo, &["commit", "-m", "base"]);
    let base = git_ok(&repo, &["rev-parse", "HEAD"]);

    let after = json!({
        "project": "demo",
        "root": "run",
        "functions": [{
            "id": "run",
            "title": "run()",
            "file": "src/app.cpp",
            "sig": "int run(",
            "steps": [{"id": "s1", "t": "Set a", "m": "int a = 1;"}]
        }]
    });
    fs::write(
        repo.join(".vibec/canvas.json"),
        serde_json::to_string_pretty(&after).unwrap(),
    )
    .unwrap();
    git_ok(&repo, &["add", "."]);
    git_ok(&repo, &["commit", "-m", "head"]);
    let head = git_ok(&repo, &["rev-parse", "HEAD"]);

    let rev = review(&repo, &base, &head).unwrap();
    let gone = rev["review"]["gone"][0].as_str().unwrap();
    assert_eq!(gone, "Old step (run())");
    assert_no_cjk("review gone", gone);

    let err_rev = review(&repo, "nonexistent_rev", &head).unwrap_err();
    assert_no_cjk("review invalid rev", &err_rev);

    let err_out = outside(
        &repo,
        "nonexistent_rev",
        &head,
        &[OutsideNote {
            file: "src/app.cpp".into(),
            m: "int a".into(),
            say: "note".into(),
        }],
    )
    .unwrap_err();
    assert_no_cjk("outside invalid rev", &err_out);

    let _ = fs::remove_dir_all(&repo);
}
