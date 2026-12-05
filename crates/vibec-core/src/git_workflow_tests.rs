use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

struct Repo(std::path::PathBuf);
impl Repo {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!("vibec-git-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-b", "master"]).unwrap();
        git(&root, &["config", "user.name", "测试用户"]).unwrap();
        git(&root, &["config", "user.email", "test@example.com"]).unwrap();
        Self(root)
    }
    fn git(&self, args: &[&str]) -> String { git_s(&self.0, args).unwrap() }
    fn write(&self, p: &str, text: &str) { std::fs::write(self.0.join(p), text).unwrap(); }
}
impl Drop for Repo { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
fn paths(items: &[FileStatus]) -> Vec<&str> { items.iter().map(|s| s.path.as_str()).collect() }

#[test]
fn 初始仓库暂存取消暂存与多行中文提交() {
    let r = Repo::new();
    r.write("中文 文件.cpp", "int test() { return 1; }\n");
    let s = status(&r.0).unwrap();
    assert!(s.staged.is_empty());
    assert_eq!(s.unstaged[0].status, "U");
    assert_eq!(paths(&s.unstaged), ["中文 文件.cpp"]);
    assert!(info(&r.0, None, None).base.is_none());
    assert!(changes(&r.0, &Config::default(), "worktree").is_ok());
    stage(&r.0, &["中文 文件.cpp".into()]).unwrap();
    assert_eq!(status(&r.0).unwrap().staged[0].status, "A");
    unstage(&r.0, &["中文 文件.cpp".into()]).unwrap();
    assert!(status(&r.0).unwrap().staged.is_empty());
    stage(&r.0, &["中文 文件.cpp".into()]).unwrap();
    let sha = commit(&r.0, "添加中文文件\n\n第二段说明").unwrap();
    assert_eq!(sha, git_s(&r.0, &["rev-parse", "HEAD"]).unwrap());
    assert_eq!(git_s(&r.0, &["log", "-1", "--format=%B"]).unwrap(), "添加中文文件\n\n第二段说明");
    assert!(status(&r.0).unwrap().unstaged.is_empty());
    assert!(commit(&r.0, " \n ").is_err());
}

#[test]
fn 修改删除重命名混合状态与字面路径() {
    let r = Repo::new();
    for p in ["修改.cpp", "删除.cpp", "原名.cpp", "[a].cpp", "a.cpp"] { r.write(p, "原始内容\n"); }
    stage(&r.0, &[".".into()]).unwrap();
    commit(&r.0, "基线").unwrap();
    r.write("修改.cpp", "修改一次\n");
    std::fs::remove_file(r.0.join("删除.cpp")).unwrap();
    git(&r.0, &["mv", "原名.cpp", "新名.cpp"]).unwrap();
    let s = status(&r.0).unwrap();
    assert_eq!(s.staged[0].status, "R");
    assert_eq!(s.staged[0].original_path.as_deref(), Some("原名.cpp"));
    assert_eq!(s.staged[0].path, "新名.cpp");
    assert!(s.unstaged.iter().any(|f| f.path == "删除.cpp" && f.status == "D"));
    assert!(s.unstaged.iter().any(|f| f.path == "修改.cpp" && f.status == "M"));
    assert_eq!(info(&r.0, None, None).dirty, 3);
    stage(&r.0, &["修改.cpp".into(), "删除.cpp".into()]).unwrap();
    r.write("修改.cpp", "修改两次\n");
    let s = status(&r.0).unwrap();
    assert!(paths(&s.staged).contains(&"修改.cpp"));
    assert_eq!(paths(&s.unstaged), ["修改.cpp"]);
    unstage(&r.0, &["新名.cpp".into(), "原名.cpp".into(), "删除.cpp".into()]).unwrap();
    assert_eq!(paths(&status(&r.0).unwrap().staged), ["修改.cpp"]);
    r.write("[a].cpp", "只暂存此文件\n");
    r.write("a.cpp", "不要暂存此文件\n");
    stage(&r.0, &["[a].cpp".into()]).unwrap();
    assert!(!paths(&status(&r.0).unwrap().staged).contains(&"a.cpp"));
}

#[test]
fn 身份缺失与路径校验() {
    let r = Repo::new();
    r.write("a.cpp", "x\n");
    stage(&r.0, &["a.cpp".into()]).unwrap();
    git(&r.0, &["config", "user.name", ""]).unwrap();
    git(&r.0, &["config", "user.email", ""]).unwrap();
    assert!(commit(&r.0, "提交").unwrap_err().to_string().contains("请先配置 git 用户名和邮箱"));
    for p in ["../escape", "/absolute", "C:/absolute", "a/../../escape", "", ".git/config"] {
        assert!(stage(&r.0, &[p.into()]).is_err(), "{p}");
        assert!(unstage(&r.0, &[p.into()]).is_err(), "{p}");
    }
    assert!(stage(&r.0, &[]).is_err());
}

#[test]
fn 主线分支同时存在时都没有本分支比较目标() {
    let r = Repo::new();
    r.write("a.cpp", "x\n");
    stage(&r.0, &["a.cpp".into()]).unwrap();
    commit(&r.0, "基线").unwrap();
    git(&r.0, &["branch", "main"]).unwrap();
    assert!(info(&r.0, None, None).base.is_none());
}

#[test]
fn 子目录工程只返回工程内相对路径() {
    let r = Repo::new();
    std::fs::create_dir(r.0.join("sub")).unwrap();
    r.write("sub/a.cpp", "inside\n");
    r.write("outside.cpp", "outside\n");
    stage(&r.0, &[".".into()]).unwrap();
    commit(&r.0, "基线").unwrap();
    r.write("sub/a.cpp", "changed\n");
    r.write("outside.cpp", "changed outside\n");
    let sub = r.0.join("sub");
    assert_eq!(paths(&status(&sub).unwrap().unstaged), ["a.cpp"]);
    stage(&sub, &["a.cpp".into()]).unwrap();
    assert_eq!(paths(&status(&sub).unwrap().staged), ["a.cpp"]);
    unstage(&sub, &["a.cpp".into()]).unwrap();
    // 跨工程边界的重命名只操作工程内的一侧。
    r.write("sub/a.cpp", "inside\n");
    r.write("outside.cpp", "outside\n");
    git(&r.0, &["mv", "sub/a.cpp", "moved.cpp"]).unwrap();
    let s = status(&sub).unwrap();
    assert_eq!(s.staged[0].path, "a.cpp");
    assert_eq!(s.staged[0].status, "D");
    assert!(s.staged[0].original_path.is_none());
    git(&r.0, &["mv", "outside.cpp", "sub/new.cpp"]).unwrap();
    let s = status(&sub).unwrap();
    assert!(s.staged.iter().any(|f| f.path == "new.cpp" && f.status == "A" && f.original_path.is_none()));
}

#[test]
fn review_snapshot_preserves_index_and_head() {
    let r = Repo::new();
    r.write("main.c", "int run(void) { return 1; }\n");
    r.git(&["add", "."]);
    r.git(&["commit", "-m", "initial"]);
    r.write("main.c", "int run(void) { return 2; }\n");
    r.git(&["add", "."]);
    r.write("main.c", "int run(void) { return 3; }\n");
    let before = r.git(&["status", "--porcelain=v1"]);
    let head = r.git(&["rev-parse", "HEAD"]);
    let index = r.git(&["write-tree"]);
    let index_bytes = std::fs::read(r.0.join(".git/index")).unwrap();
    super::review_mark(&r.0).unwrap();
    assert!(super::changes(&r.0, &Config::default(), "review").unwrap().functions.is_empty());
    assert_eq!(before, r.git(&["status", "--porcelain=v1"]));
    r.write("main.c", "int run(void) { return 4; }\n");
    r.write("new.c", "int fresh(void) { return 5; }\n");
    let c = super::changes(&r.0, &Config::default(), "review").unwrap();
    assert!(c.functions.iter().any(|f| f.name == "run" && f.kind == ChangeKind::Modified));
    assert!(c.functions.iter().any(|f| f.name == "fresh" && f.kind == ChangeKind::Added));
    assert_eq!(index_bytes, std::fs::read(r.0.join(".git/index")).unwrap());
    assert_eq!(index, r.git(&["write-tree"]));
    assert_eq!(head, r.git(&["rev-parse", "HEAD"]));
    assert!(before.contains("MM main.c"));
    assert!(r.git(&["status", "--porcelain=v1"]).contains("MM main.c"));
    assert!(super::review_info(&r.0).unwrap().sha.is_some());
}

#[test]
fn review_initial_ignored_deleted_and_subdirectory() {
    let r = Repo::new();
    assert!(review_info(&r.0).unwrap().sha.is_none());
    r.write(".gitignore", "ignored.c\n");
    r.write("ignored.c", "int ignored(void) { return 0; }\n");
    std::fs::create_dir(r.0.join("src")).unwrap();
    r.write("src/a.c", "int first(void) { return 1; }\n");
    r.write("outside.c", "int outside(void) { return 9; }\n");
    let c = changes(&r.0.join("src"), &Config::default(), "review").unwrap();
    assert_eq!(c.functions.len(), 1);
    assert_eq!(c.functions[0].file, "a.c");
    assert_eq!(c.functions[0].name, "first");
    review_mark(&r.0).unwrap();
    assert!(git(&r.0, &["rev-parse", "--verify", "HEAD"]).is_err());
    std::fs::remove_file(r.0.join("src/a.c")).unwrap();
    let c = changes(&r.0.join("src"), &Config::default(), "review").unwrap();
    assert_eq!(c.functions.len(), 1);
    assert_eq!(c.functions[0].kind, ChangeKind::Deleted);
}

#[test]
fn review_annotation_roundtrip_and_legacy_default() {
    let r = Repo::new();
    r.write("a.c", "int run(void) { return 0; }\n");
    let mut p = crate::Project::open(&r.0).unwrap();
    let input = serde_json::from_str(r#"{"functions":[{"id":"run","summary":"执行一次任务","review":["检查返回值","运行一次任务"]}]}"#).unwrap();
    assert_eq!(p.annotate(input).unwrap().0, 1);
    let p = crate::Project::open(&r.0).unwrap();
    assert_eq!(p.ann.functions.values().next().unwrap().review.len(), 2);
    let old: crate::store::Annotation = serde_json::from_str(r#"{"hash":"abc","summary":"旧说明"}"#).unwrap();
    assert!(old.review.is_empty());
    assert!(serde_json::to_value(old).unwrap().get("review").is_none());
}
