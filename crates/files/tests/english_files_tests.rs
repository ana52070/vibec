use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use vibec_files::{commit, copy, diff, init, open, read, save};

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

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "vibec_files_en_{tag}_{}_{}_{}",
        std::process::id(),
        nanos,
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn english_files_messages_and_copy_names_have_no_cjk() {
    vibec_lang::set("en");
    let dir = temp_dir("all");

    let missing_err = open(&dir.join("does_not_exist")).unwrap_err();
    assert_no_cjk("open missing", &missing_err);

    fs::write(dir.join("a.txt"), "hello\n").unwrap();
    let proj = open(&dir).unwrap();
    assert!(!proj.is_git);

    init(&dir).unwrap();
    let reinit_err = init(&dir).unwrap_err();
    assert_no_cjk("reinit", &reinit_err);

    let log_out = Command::new("git")
        .args(["-C", dir.to_str().unwrap(), "log", "-1", "--format=%s"])
        .output()
        .unwrap();
    let init_msg = String::from_utf8_lossy(&log_out.stdout).trim().to_string();
    assert_eq!(init_msg, "Initial commit");
    assert_no_cjk("init commit msg", &init_msg);

    // Copy naming
    let c1 = copy(&dir, "a.txt", "").unwrap();
    let c2 = copy(&dir, "a.txt", "").unwrap();
    assert_eq!(c1, "a - Copy.txt");
    assert_eq!(c2, "a - Copy (2).txt");

    // Read-only binary / conflict save errors
    fs::write(dir.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
    let bin = read(&dir, "bin.dat").unwrap();
    let ro = bin.readonly.as_deref().unwrap();
    assert_no_cjk("binary readonly", ro);
    let save_ro_err = save(&dir, "bin.dat", "x", &bin.hash).unwrap_err();
    assert_no_cjk("save readonly", &save_ro_err);

    let clash_err = save(&dir, "a.txt", "changed", "deadbeef").unwrap_err();
    assert!(clash_err.contains("outside Vibec"), "{clash_err}");
    assert_no_cjk("save conflict", &clash_err);

    // Binary diff & skipped lines diff
    let bdiff = diff(&dir, "bin.dat", None, None).unwrap();
    assert_no_cjk("binary diff", &bdiff[0].2);

    let mut long = String::new();
    for i in 1..=30 {
        long.push_str(&format!("line {i}\n"));
    }
    fs::write(dir.join("long.txt"), &long).unwrap();
    commit(&dir, &["long.txt".to_string()], "add long").unwrap_or_else(|e| {
        assert_no_cjk("commit error without identity", &e);
        // Set local identity and retry
        Command::new("git")
            .args(["-C", dir.to_str().unwrap(), "config", "user.name", "Tester"])
            .status()
            .unwrap();
        Command::new("git")
            .args([
                "-C",
                dir.to_str().unwrap(),
                "config",
                "user.email",
                "t@example.com",
            ])
            .status()
            .unwrap();
        commit(&dir, &["long.txt".to_string()], "add long").unwrap()
    });
    fs::write(dir.join("long.txt"), long.replace("line 25\n", "LINE 25\n")).unwrap();
    let ldiff = diff(&dir, "long.txt", None, None).unwrap();
    assert!(ldiff.iter().any(|r| r.0 == "@" && r.2.contains("skipped")));
    for r in &ldiff {
        assert_no_cjk("diff row", &r.2);
    }

    // Commit guards
    assert_no_cjk("empty commit paths", &commit(&dir, &[], "msg").unwrap_err());
    assert_no_cjk(
        "empty commit msg",
        &commit(&dir, &["a.txt".to_string()], "  ").unwrap_err(),
    );

    let _ = fs::remove_dir_all(&dir);
}
