use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibec_core::flow;

struct Project(PathBuf);
impl Project {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "vibec-init-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

#[test]
fn preview_is_read_only_and_counts_the_draft_including_vibec_data() {
    let p = Project::new();
    p.write("main.cpp", "abc");
    p.write("build/main.o", "ignored");
    p.write(".vibec/config.json", "{}");
    p.write(".vibec/annotations.json", "{}");
    p.write(".vibec/layout.json", "ignored");
    p.write(".vibec/symbols-cache-v1.json", "ignored");
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert!(!p.0.join(".git").exists());
    assert!(!p.0.join(".gitignore").exists());
    assert!(preview.gitignore.contains("build/"));
    assert!(!preview.appended);
    assert_eq!(preview.files, 4);
    assert_eq!(preview.bytes, 7 + preview.gitignore.len() as u64);
    let edited = format!("{}main.cpp\n", preview.gitignore);
    let next = flow::init_preview(&p.0, Some(&edited)).unwrap();
    assert_eq!(next.files, 3);
    assert_eq!(fs::read_to_string(p.0.join("main.cpp")).unwrap(), "abc");
}

#[test]
fn initialization_creates_one_main_commit_and_honors_ignore() {
    let p = Project::new();
    p.write("main.c", "int main() {}\n");
    p.write("build/main.o", "binary");
    let preview = flow::init_preview(&p.0, None).unwrap();
    let state = flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert!(state.is_repo);
    assert!(state.main_head.is_some());
    assert_eq!(git(&p.0, &["branch", "--show-current"]), "main");
    assert_eq!(git(&p.0, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(git(&p.0, &["log", "-1", "--format=%s"]), "初始工程");
    let tracked = git(&p.0, &["ls-files"]);
    assert!(tracked.contains("main.c"));
    assert!(!tracked.contains("main.o"));
    assert_eq!(
        git(&p.0, &["ls-files"]).lines().count() as u64,
        preview.files
    );
    assert!(flow::state(&p.0).unwrap().main_head.is_some());
    p.write("later.txt", "keep");
    assert!(flow::init_repo(&p.0, "changed", "again").is_err());
    assert_eq!(
        fs::read_to_string(p.0.join(".gitignore")).unwrap(),
        preview.gitignore
    );
    assert_eq!(git(&p.0, &["rev-list", "--count", "HEAD"]), "1");
}

#[test]
fn existing_ignore_is_only_appended_and_language_rules_are_selective() {
    let p = Project::new();
    let original = "# 自定义\r\nprivate/\r\nnode_modules/\r\n";
    p.write(".gitignore", original);
    p.write("package.json", "{}");
    p.write("node_modules/a.js", "x");
    p.write("private/key", "secret");
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert!(preview.appended);
    assert!(preview.gitignore.starts_with(original));
    assert_eq!(preview.gitignore.matches("node_modules/").count(), 1);
    assert!(!preview.gitignore.contains("__pycache__"));
    assert_eq!(
        fs::read_to_string(p.0.join(".gitignore")).unwrap(),
        original
    );
    assert_eq!(preview.files, 2);
    flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert!(
        fs::read_to_string(p.0.join(".gitignore"))
            .unwrap()
            .starts_with(original)
    );
}

#[test]
fn unborn_repository_is_normalized_to_main_and_staged_files_counted() {
    let p = Project::new();
    git(&p.0, &["init", "-b", "develop"]);
    p.write("a.py", "print(1)");
    p.write("__pycache__/a.pyc", "cached");
    p.write("already.log", "staged");
    git(&p.0, &["add", "already.log"]);
    let before = fs::read(p.0.join(".git/index")).unwrap();
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert_eq!(fs::read(p.0.join(".git/index")).unwrap(), before);
    assert_eq!(preview.files, 3);
    let state = flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert!(state.main_head.is_some());
    assert_eq!(git(&p.0, &["branch", "--show-current"]), "main");
}

#[test]
fn nested_ignore_negation_and_largest_files_match_git() {
    let p = Project::new();
    p.write("src/.gitignore", "*.tmp\n!keep.tmp\n");
    p.write("src/hide.tmp", "hidden");
    p.write("src/keep.tmp", "keep");
    for i in 0..12 {
        p.write(&format!("file{i}"), &"a".repeat(1000 + i));
    }
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert_eq!(preview.files, 15);
    assert_eq!(preview.largest.len(), 10);
    assert_eq!(preview.largest[0].path, "file11");
    flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert_eq!(
        git(&p.0, &["ls-files"]).lines().count() as u64,
        preview.files
    );
}

#[test]
fn tracked_file_in_ignored_directory_does_not_include_untracked_siblings() {
    let p = Project::new();
    git(&p.0, &["init", "-b", "main"]);
    p.write("build/old.o", "staged");
    git(&p.0, &["add", "build/old.o"]);
    p.write("build/new.o", "ignore me");
    p.write("main.c", "source");
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert_eq!(preview.files, 3);
    flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert_eq!(
        git(&p.0, &["ls-files"]).lines().count() as u64,
        preview.files
    );
}

#[test]
fn preview_obeys_git_case_setting() {
    let p = Project::new();
    git(&p.0, &["init", "-b", "main"]);
    git(&p.0, &["config", "core.ignorecase", "true"]);
    p.write("UPPER.LOG", "ignored");
    p.write("keep.txt", "yes");
    let preview = flow::init_preview(&p.0, Some("*.log\n")).unwrap();
    assert_eq!(preview.files, 2);
    flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert_eq!(
        git(&p.0, &["ls-files"]).lines().count() as u64,
        preview.files
    );
}

#[test]
fn global_excludes_can_exclude_new_gitignore_from_preview() {
    let p = Project::new();
    git(&p.0, &["init", "-b", "main"]);
    p.write(".git/global-ignore", ".gitignore\nsecret.txt\n");
    let excludes = p.0.join(".git/global-ignore");
    git(
        &p.0,
        &["config", "core.excludesfile", excludes.to_str().unwrap()],
    );
    p.write("keep.txt", "yes");
    p.write("secret.txt", "secret");
    let preview = flow::init_preview(&p.0, Some("*.log\n")).unwrap();
    assert_eq!(preview.files, 1);
    flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert_eq!(
        git(&p.0, &["ls-files"]).lines().count() as u64,
        preview.files
    );
}

#[test]
fn invalid_message_and_parent_repository_are_rejected_before_writes() {
    let p = Project::new();
    p.write("keep.txt", "keep");
    assert!(flow::init_repo(&p.0, "*.log\n", " ").is_err());
    assert!(!p.0.join(".git").exists());
    assert!(!p.0.join(".gitignore").exists());
    git(&p.0, &["init", "-b", "main"]);
    p.write("child/a.txt", "child");
    assert!(flow::init_preview(&p.0.join("child"), None).is_err());
    assert!(flow::init_repo(&p.0.join("child"), "", "初始工程").is_err());
    assert!(!p.0.join("child/.gitignore").exists());
    assert!(!p.0.join("child/.git").exists());
}

#[test]
fn confirmed_snapshot_rejects_changed_ignore_and_new_large_files() {
    let p = Project::new();
    p.write(".gitignore", "old/\n");
    p.write("keep.txt", "keep");
    let preview = flow::init_preview(&p.0, None).unwrap();
    p.write(".gitignore", "");
    assert!(
        flow::init_repo_checked(&p.0, &preview.gitignore, "初始工程", &preview.fingerprint)
            .is_err()
    );
    assert_eq!(fs::read_to_string(p.0.join(".gitignore")).unwrap(), "");
    assert!(!p.0.join(".git").exists());
    let preview = flow::init_preview(&p.0, None).unwrap();
    p.write("large.dat", &"x".repeat(6 * 1024 * 1024));
    assert!(
        flow::init_repo_checked(&p.0, &preview.gitignore, "初始工程", &preview.fingerprint)
            .is_err()
    );
    assert!(!p.0.join(".git").exists());
    let next = flow::init_preview(&p.0, Some(&preview.gitignore)).unwrap();
    assert_eq!(next.largest[0].size, 6 * 1024 * 1024);
    flow::init_repo_checked(&p.0, &next.gitignore, "初始工程", &next.fingerprint).unwrap();
}

#[test]
fn failed_commit_preserves_original_index_and_retry_can_ignore_new_files() {
    let p = Project::new();
    git(&p.0, &["init", "-b", "main"]);
    p.write("part.txt", "staged version");
    git(&p.0, &["add", "part.txt"]);
    let original_index = fs::read(p.0.join(".git/index")).unwrap();
    p.write("part.txt", "working version");
    p.write("new.txt", "ignore after failure");
    p.write(".git/hooks/pre-commit", "#!/bin/sh\nexit 1\n");
    git(&p.0, &["config", "core.hooksPath", ".git/hooks"]);
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert!(flow::init_repo(&p.0, &preview.gitignore, "初始工程").is_err());
    assert_eq!(fs::read(p.0.join(".git/index")).unwrap(), original_index);
    assert_eq!(git(&p.0, &["show", ":part.txt"]), "staged version");
    fs::remove_file(p.0.join(".git/hooks/pre-commit")).unwrap();
    let draft = format!("{}new.txt\n", preview.gitignore);
    flow::init_repo(&p.0, &draft, "初始工程").unwrap();
    assert!(!git(&p.0, &["ls-files"]).contains("new.txt"));
    assert_eq!(git(&p.0, &["status", "--porcelain"]), "");
}

#[test]
fn bom_prefixed_negation_matches_git() {
    let p = Project::new();
    git(&p.0, &["init", "-b", "main"]);
    p.write(".git/global-ignore", "*.bin\n");
    let excludes = p.0.join(".git/global-ignore");
    git(
        &p.0,
        &["config", "core.excludesfile", excludes.to_str().unwrap()],
    );
    p.write(".gitignore", "\u{feff}!keep.bin\n");
    p.write("keep.bin", "keep");
    p.write("hide.bin", "ignored");
    let preview = flow::init_preview(&p.0, Some("\u{feff}!keep.bin\n")).unwrap();
    assert_eq!(preview.files, 2);
    flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    assert_eq!(
        git(&p.0, &["ls-files"]).lines().count() as u64,
        preview.files
    );
}

#[test]
fn nested_repository_returns_editable_draft_and_can_be_excluded() {
    let p = Project::new();
    p.write("vendor/keep.txt", "nested");
    p.write("main.c", "source");
    git(&p.0.join("vendor"), &["init", "-b", "main"]);
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert_eq!(preview.warnings.len(), 1);
    assert!(preview.gitignore.contains("build/"));
    assert!(
        flow::init_repo_checked(&p.0, &preview.gitignore, "初始工程", &preview.fingerprint)
            .is_err()
    );
    assert!(!p.0.join(".git").exists());
    let draft = format!("{}vendor/\n", preview.gitignore);
    let next = flow::init_preview(&p.0, Some(&draft)).unwrap();
    assert!(next.warnings.is_empty());
    flow::init_repo_checked(&p.0, &draft, "初始工程", &next.fingerprint).unwrap();
    assert!(!git(&p.0, &["ls-files"]).contains("vendor"));
}

#[test]
fn existing_git_index_lock_is_preserved() {
    let p = Project::new();
    git(&p.0, &["init", "-b", "main"]);
    p.write("keep.txt", "keep");
    p.write(".git/index.lock", "another process");
    let preview = flow::init_preview(&p.0, None).unwrap();
    assert!(flow::init_repo(&p.0, &preview.gitignore, "初始工程").is_err());
    assert_eq!(
        fs::read_to_string(p.0.join(".git/index.lock")).unwrap(),
        "another process"
    );
    assert!(!p.0.join(".git/index").exists());
    assert!(!p.0.join(".gitignore").exists());
}

/// 先在非 git 状态打开工程（SKILL.md 写到 .vibec/），再一键初始化：
/// 提示词指向的 .git/vibec/SKILL.md 必须存在，旧的 .vibec/SKILL.md 不进初始提交。
#[test]
fn skill_follows_project_into_git_after_init() {
    let p = Project::new();
    p.write("main.c", "int main(void){return 0;}\n");
    assert_eq!(vibec_core::store::ensure_skill(&p.0).unwrap(), "created");
    assert!(p.0.join(".vibec/SKILL.md").exists());
    let preview = flow::init_preview(&p.0, None).unwrap();
    flow::init_repo(&p.0, &preview.gitignore, "初始工程").unwrap();
    let skill = vibec_core::store::skill_path(&p.0);
    assert!(skill.exists(), "初始化后应立即写好 {}", skill.display());
    assert!(!git(&p.0, &["ls-files"]).contains(".vibec/SKILL.md"));
    // 即便 SKILL.md 被删，生成提示词时也会补回
    fs::remove_file(&skill).unwrap();
    let prompt = flow::build_prompt(&p.0, vec![], vec![], String::new()).unwrap();
    assert!(skill.exists());
    assert!(prompt.contains("SKILL.md"));
}
