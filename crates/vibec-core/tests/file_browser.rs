use std::{fs, path::Path, process::Command};
use vibec_core::{flow, git};

fn run(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(root).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().into()
}
#[test]
fn 初始化身份与文件统计差异保留真实内容() {
    let root = std::env::temp_dir().join(format!("vibec-browser-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.txt"), "a\nb\n").unwrap();
    let state = flow::init_repo(&root, "", "初始工程").unwrap();
    let json = serde_json::to_value(&state).unwrap();
    assert_eq!(json["graph"]["commits"][0]["actor"], "vibec");
    assert!(run(&root, &["log", "-1", "--format=%B"]).contains("Vibec-Actor: vibec"));
    fs::write(root.join("a.txt"), "a\nB\nc\n").unwrap();
    fs::write(root.join("新文件.txt"), "one\ntwo").unwrap();
    let status = serde_json::to_value(git::status(&root).unwrap()).unwrap();
    let files = status["unstaged"].as_array().unwrap();
    let a = files.iter().find(|x| x["path"] == "a.txt").unwrap();
    assert_eq!(a["additions"], 2); assert_eq!(a["deletions"], 1);
    assert_eq!(files.iter().find(|x| x["path"] == "新文件.txt").unwrap()["additions"], 2);
    let patch = git::file_patch(&root, "a.txt").unwrap();
    assert!(patch.contains("-b\n+B\n+c"));
    assert!(git::file_patch(&root, "../outside").is_err());
    assert!(git::file_patch(&root, "新文件.txt").unwrap().contains("+two"));
    fs::remove_file(root.join("a.txt")).unwrap();
    assert!(git::file_patch(&root, "a.txt").unwrap().contains("-b"));
    fs::remove_dir_all(root).unwrap();
}
