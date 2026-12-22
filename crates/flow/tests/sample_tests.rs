use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use vibec_flow::{issues, outside, sample};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "vibec_sample_test_{tag}_{}_{}_{}",
        std::process::id(),
        nanos,
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn git_stdout(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "core.quotepath=false", "-C"])
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {:?} failed", args);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn sample_generates_valid_zh_and_en_repos_without_overwriting() {
    vibec_lang::set("zh");
    let parent = temp_dir("zh_en");

    let zh_dir = sample(&parent, "zh").unwrap();
    assert_eq!(zh_dir.file_name().unwrap(), "vibec-demo");
    assert_eq!(git_stdout(&zh_dir, &["branch", "--show-current"]), "main");
    assert_eq!(
        git_stdout(&zh_dir, &["config", "--local", "user.name"]),
        "Vibec Demo"
    );
    assert_eq!(
        git_stdout(&zh_dir, &["config", "--local", "user.email"]),
        "demo@vibec.local"
    );

    // Verify LF line endings
    let main_cpp = fs::read(zh_dir.join("src/main.cpp")).unwrap();
    assert!(!main_cpp.contains(&b'\r'), "expected LF line endings");

    // Verify real flow state: PR 1 merged, PR 2 in review
    let list = issues(&zh_dir).unwrap();
    assert_eq!(list.len(), 1);
    let issue = &list[0];
    assert!(!issue.unnamed);
    assert_eq!(issue.prs.len(), 2);
    assert_eq!(issue.prs[0].status, "merged");
    assert_eq!(issue.prs[1].status, "review");

    let wt = zh_dir.join(".vibec/work/1");
    let loaded = vibec_canvas::load(&vibec_canvas::Tree::Dir(wt)).unwrap();
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);

    let out2 = outside(&zh_dir, issue.id, 2).unwrap();
    let mut out2: Vec<_> = out2.files.iter().map(|f| f.path.as_str()).collect();
    out2.sort();
    assert_eq!(
        out2,
        [
            "config/greenhouse.yaml",
            "src/common/logger.cpp",
            "src/control/climate.cpp"
        ]
    );

    // Second call increments to vibec-demo-2 without overwriting
    let en_dir = sample(&parent, "en").unwrap();
    assert_eq!(en_dir.file_name().unwrap(), "vibec-demo-2");
    let en_issues = issues(&en_dir).unwrap();
    assert_eq!(en_issues.len(), 1);
    assert_eq!(en_issues[0].prs.len(), 2);
    assert_eq!(en_issues[0].prs[0].status, "merged");
    assert_eq!(en_issues[0].prs[1].status, "review");

    let en_two =
        vibec_canvas::load(&vibec_canvas::Tree::Dir(en_dir.join(".vibec/work/1"))).unwrap();
    assert!(en_two.problems.is_empty(), "{:?}", en_two.problems);

    // CLI creates vibec-demo-3
    let cli_out = Command::new(env!("CARGO_BIN_EXE_vbc"))
        .env("VIBEC_LANG", "zh")
        .env("VIBEC_DATA_DIR", &parent)
        .args(["sample", parent.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        cli_out.status.success(),
        "{}",
        String::from_utf8_lossy(&cli_out.stderr)
    );
    assert!(parent.join("vibec-demo-3").is_dir());

    // Passing a regular file fails clearly and leaves no stray dir
    let file_path = parent.join("not_a_dir.txt");
    fs::write(&file_path, "x").unwrap();
    assert!(sample(&file_path, "zh").is_err());

    let _ = fs::remove_dir_all(&parent);
}
