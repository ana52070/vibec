use encoding_rs::GBK;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vibec_files::{
    commit, commits, diff, graph, init, list, log, open, read, save, show, stamp, status, Ref, Row,
};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    dir: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        vibec_lang::set("zh");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "vibec_files_test_{tag}_{}_{}_{}",
            std::process::id(),
            nanos,
            seq
        ));
        fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn write(&self, rel: &str, content: &str) {
        self.write_bytes(rel, content.as_bytes());
    }

    fn write_bytes(&self, rel: &str, bytes: &[u8]) {
        let p = self.dir.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, bytes).unwrap();
    }

    fn read_bytes(&self, rel: &str) -> Vec<u8> {
        fs::read(self.dir.join(rel)).unwrap()
    }

    fn init_git(&self) {
        git_ok(&self.dir, &["init", "-b", "main"]);
        git_ok(&self.dir, &["config", "user.name", "t"]);
        git_ok(&self.dir, &["config", "user.email", "t@example.com"]);
    }

    fn git_commit(&self, msg: &str) {
        git_ok(&self.dir, &["add", "-A"]);
        git_ok(&self.dir, &["commit", "--allow-empty", "-m", msg]);
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn git_ok(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "core.quotepath=false", "-C"])
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn gbk_crlf_bom_and_readonly_cases() {
    let tmp = TempDir::new("encoding");

    // 1. GBK + CRLF 读改存：其余未改字节保持完全一致。
    let raw_str = "第一行：你好世界\r\n第二行：测试内容\r\n第三行：保持不变\r\n";
    let (gbk_bytes, _, had_err) = GBK.encode(raw_str);
    assert!(!had_err);
    tmp.write_bytes("gbk.txt", &gbk_bytes);

    let loaded = read(&tmp.dir, "gbk.txt").unwrap();
    assert_eq!(loaded.encoding, "gbk");
    assert_eq!(loaded.eol, "\r\n");
    assert!(!loaded.bom);
    assert!(loaded.readonly.is_none());
    assert_eq!(
        loaded.text,
        "第一行：你好世界\n第二行：测试内容\n第三行：保持不变\n"
    );

    let new_text = loaded.text.replace("测试内容", "已修改");
    let saved = save(&tmp.dir, "gbk.txt", &new_text, &loaded.hash).unwrap();
    assert_eq!(saved.encoding, "gbk");
    assert_eq!(saved.eol, "\r\n");
    let disk_after = tmp.read_bytes("gbk.txt");
    let (expected_after, _, _) =
        GBK.encode("第一行：你好世界\r\n第二行：已修改\r\n第三行：保持不变\r\n");
    assert_eq!(disk_after, expected_after.as_ref());
    // 第 1 行和第 3 行原始字节完全不变。
    let prefix_len = GBK.encode("第一行：你好世界\r\n").0.len();
    assert_eq!(&disk_after[..prefix_len], &gbk_bytes[..prefix_len]);
    let suffix = GBK.encode("第三行：保持不变\r\n").0;
    assert!(disk_after.ends_with(&suffix));

    // GBK 装不下的字符（emoji）必须拒绝且不破坏原文件。
    let err = save(&tmp.dir, "gbk.txt", "你好😀\n", &saved.hash).unwrap_err();
    assert!(err.contains("GBK"), "unexpected err: {err}");
    assert_eq!(tmp.read_bytes("gbk.txt"), disk_after);

    // 2. UTF-8 BOM + CRLF 保留。
    let mut bom_bytes = vec![0xEF, 0xBB, 0xBF];
    bom_bytes.extend_from_slice("中文A\r\n中文B\r\n".as_bytes());
    tmp.write_bytes("bom.txt", &bom_bytes);
    let b = read(&tmp.dir, "bom.txt").unwrap();
    assert_eq!(b.encoding, "utf-8");
    assert_eq!(b.eol, "\r\n");
    assert!(b.bom);
    assert!(b.readonly.is_none());
    let b2 = save(&tmp.dir, "bom.txt", "中文A\n中文C\n", &b.hash).unwrap();
    assert!(b2.bom);
    assert_eq!(b2.eol, "\r\n");
    let mut expect_bom = vec![0xEF, 0xBB, 0xBF];
    expect_bom.extend_from_slice("中文A\r\n中文C\r\n".as_bytes());
    assert_eq!(tmp.read_bytes("bom.txt"), expect_bom);

    // 3. 只读情况：混用换行、二进制、>2MB、非 UTF-8 非 GBK。
    tmp.write_bytes("mixed.txt", b"a\r\nb\nc\n");
    assert!(read(&tmp.dir, "mixed.txt").unwrap().readonly.is_some());

    tmp.write_bytes("bin.dat", &[0x61, 0x00, 0x62]);
    let bin = read(&tmp.dir, "bin.dat").unwrap();
    assert!(bin.text.is_empty());
    assert!(bin.readonly.is_some());

    let big = vec![b'x'; 2 * 1024 * 1024 + 1];
    tmp.write_bytes("big.txt", &big);
    let big_res = read(&tmp.dir, "big.txt").unwrap();
    assert!(big_res.text.is_empty());
    assert!(big_res.readonly.is_some());

    // 非法字节（0x80 0x01 既非合法 UTF-8 也非合法 GBK；去掉 0x00 避免判成二进制）。
    tmp.write_bytes("bad_enc.txt", &[0xFF, 0xFE, 0x80, 0x01]);
    assert!(read(&tmp.dir, "bad_enc.txt").unwrap().readonly.is_some());
}

#[test]
fn external_modification_refuses_overwrite() {
    let tmp = TempDir::new("conflict");
    tmp.write("a.txt", "v1\n");
    let t = read(&tmp.dir, "a.txt").unwrap();
    tmp.write("a.txt", "external v2\n");
    let err = save(&tmp.dir, "a.txt", "my v3\n", &t.hash).unwrap_err();
    assert!(err.contains("文件在外面被改过"), "err was: {err}");
    assert_eq!(tmp.read_bytes("a.txt"), b"external v2\n");
}

#[test]
fn path_traversal_and_symlink_escape_rejected() {
    let repo = TempDir::new("security");
    let outside = TempDir::new("outside");
    outside.write("secret.txt", "TOP_SECRET");
    repo.write("ok.txt", "hello");

    for bad in [
        "../outside/secret.txt",
        "sub/../../secret.txt",
        "/etc/passwd",
        "\\Windows\\System32",
        "C:\\Windows\\System32",
        "C:rel.txt",
        "",
    ] {
        assert!(read(&repo.dir, bad).is_err(), "read should reject {bad}");
        assert!(
            save(&repo.dir, bad, "x", "").is_err(),
            "save should reject {bad}"
        );
        assert!(
            diff(&repo.dir, bad, None, None).is_err(),
            "diff should reject {bad}"
        );
    }

    // 尝试创建指向仓库外的符号链接；Windows 若无权限则跳过并说明。
    #[cfg(windows)]
    let sym_res = std::os::windows::fs::symlink_file(
        outside.dir.join("secret.txt"),
        repo.dir.join("link.txt"),
    );
    #[cfg(not(windows))]
    let sym_res =
        std::os::unix::fs::symlink(outside.dir.join("secret.txt"), repo.dir.join("link.txt"));

    match sym_res {
        Ok(()) => {
            let err = read(&repo.dir, "link.txt").unwrap_err();
            assert!(err.contains("越界"), "unexpected symlink read err: {err}");
            assert!(save(&repo.dir, "link.txt", "hack", "").is_err());
            assert!(diff(&repo.dir, "link.txt", None, None).is_err());
        }
        Err(e) => {
            println!("SKIP_SYMLINK_TEST: 当前环境无法创建符号链接（{e}）");
        }
    }
}

#[test]
fn selective_commit_preserves_other_staged_and_handles_rename_delete() {
    let tmp = TempDir::new("commit");
    tmp.init_git();
    tmp.write("a.txt", "a1\n");
    tmp.write("b.txt", "b1\n");
    tmp.write("del.txt", "d1\n");
    tmp.write("old.txt", "r1\n");
    tmp.write("other.txt", "o1\n");
    tmp.git_commit("init");

    // 把 other.txt 提前暂存，并且新增 staged_new.txt 提前暂存。
    tmp.write("other.txt", "o2_staged\n");
    tmp.write("staged_new.txt", "sn1\n");
    git_ok(&tmp.dir, &["add", "other.txt", "staged_new.txt"]);

    // 准备本次提交的目标：改 a.txt、新增 c.txt、删 del.txt、改名 old.txt -> new.txt。
    tmp.write("a.txt", "a2\n");
    tmp.write("c.txt", "c1\n");
    fs::remove_file(tmp.dir.join("del.txt")).unwrap();
    git_ok(&tmp.dir, &["mv", "old.txt", "new.txt"]);

    let short = commit(
        &tmp.dir,
        &[
            "a.txt".to_string(),
            "c.txt".to_string(),
            "del.txt".to_string(),
            "new.txt".to_string(),
        ],
        "只提交选中文件",
    )
    .unwrap();
    assert!(!short.is_empty());

    // 验证 HEAD 里包含了选中改动，但不包含 other.txt 的新内容或 staged_new.txt。
    let head_a = git_ok(&tmp.dir, &["show", "HEAD:a.txt"]);
    assert_eq!(head_a, "a2\n");
    let head_c = git_ok(&tmp.dir, &["show", "HEAD:c.txt"]);
    assert_eq!(head_c, "c1\n");
    let head_new = git_ok(&tmp.dir, &["show", "HEAD:new.txt"]);
    assert_eq!(head_new, "r1\n");
    let head_files = git_ok(&tmp.dir, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(!head_files.lines().any(|l| l == "del.txt"));
    assert!(!head_files.lines().any(|l| l == "old.txt"));
    assert!(!head_files.lines().any(|l| l == "staged_new.txt"));
    assert_eq!(git_ok(&tmp.dir, &["show", "HEAD:other.txt"]), "o1\n");

    // 验证 other.txt 和 staged_new.txt 仍然处于已暂存状态！
    let cached = git_ok(&tmp.dir, &["diff", "--cached", "--name-status"]);
    assert!(cached.contains("M\tother.txt"), "cached was:\n{cached}");
    assert!(
        cached.contains("A\tstaged_new.txt"),
        "cached was:\n{cached}"
    );

    // 验证 log。
    let entries = log(&tmp.dir, 5).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].hash, short);
    assert_eq!(entries[0].title, "只提交选中文件");
    assert_eq!(entries[0].author, "t");
    assert!(entries[0].at > 1_000_000_000_000);
}

#[test]
fn init_open_list_and_worktree() {
    // 非 git 目录 open。
    let plain = TempDir::new("plain");
    plain.write("foo.txt", "1\n");
    let p = open(&plain.dir).unwrap();
    assert!(!p.is_git);
    assert!(!p.has_commit);
    assert_eq!(p.file_count, 1);

    // 空目录 init。
    let empty = TempDir::new("empty_init");
    init(&empty.dir).unwrap();
    let p2 = open(&empty.dir).unwrap();
    assert!(p2.is_git);
    assert!(p2.has_commit);
    assert_eq!(p2.branch, "main");
    assert!(!p2.head.is_empty());
    assert_eq!(p2.dirty, 0);
    assert_eq!(p2.file_count, 0);

    // 子目录与 linked worktree open 均指向主工作区。
    let sub = empty.dir.join("sub dir");
    fs::create_dir_all(&sub).unwrap();
    let p_sub = open(&sub).unwrap();
    assert_eq!(p_sub.root, p2.root);

    let wt_parent = TempDir::new("wt_holder");
    let wt_dir = wt_parent.dir.join("linked");
    git_ok(&empty.dir, &["config", "user.name", "t"]);
    git_ok(&empty.dir, &["config", "user.email", "t@example.com"]);
    git_ok(
        &empty.dir,
        &[
            "worktree",
            "add",
            "-b",
            "feature/wt",
            wt_dir.to_str().unwrap(),
        ],
    );
    let p_wt = open(&wt_dir).unwrap();
    assert_eq!(p_wt.root, p2.root);

    // list 过滤已删除文件与 .gitignore。
    empty.write(".gitignore", "ignored.log\n");
    empty.write("keep.txt", "1\n");
    empty.write("gone.txt", "2\n");
    empty.write("ignored.log", "3\n");
    empty.git_commit("files");
    fs::remove_file(empty.dir.join("gone.txt")).unwrap();
    let listed = list(&empty.dir).unwrap();
    assert!(listed.contains(&"keep.txt".to_string()));
    assert!(!listed.contains(&"gone.txt".to_string()));
    assert!(!listed.contains(&"ignored.log".to_string()));
    // 清理 worktree，避免临时目录删除前残留引用。
    let _ = git_ok(
        &empty.dir,
        &["worktree", "remove", "--force", wt_dir.to_str().unwrap()],
    );
}

#[test]
fn chinese_path_status_diff_and_truncation() {
    let tmp = TempDir::new("cn_diff");
    tmp.init_git();
    let rel = "中文 目录/说明 文档.txt";
    let mut base_lines = Vec::new();
    for i in 1..=20 {
        base_lines.push(format!("第 {i} 行"));
    }
    tmp.write(rel, &(base_lines.join("\n") + "\n"));
    tmp.write(".vibec/canvas.json", "{}");
    tmp.git_commit("base");
    let c1 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();

    // 修改第 10 行，新增中文未跟踪文件，修改 .vibec/canvas.json。
    let mut new_lines = base_lines.clone();
    new_lines[9] = "第 10 行已改".to_string();
    tmp.write(rel, &(new_lines.join("\n") + "\n"));
    let untracked = "中文 目录/新文件.txt";
    tmp.write(untracked, "一\n二\n");
    tmp.write(".vibec/canvas.json", r#"{"functions":[]}"#);

    let proj = open(&tmp.dir).unwrap();
    assert_eq!(proj.dirty, 2);
    assert!(proj.has_canvas);
    assert!(proj.canvas_dirty);

    let st = status(&tmp.dir).unwrap();
    let mod_entry = st.iter().find(|c| c.path == rel).unwrap();
    assert_eq!(mod_entry.kind, "mod");
    assert_eq!(mod_entry.add, 1);
    assert_eq!(mod_entry.cut, 1);
    assert!(!mod_entry.vibec);
    let new_entry = st.iter().find(|c| c.path == untracked).unwrap();
    assert_eq!(new_entry.kind, "new");
    assert_eq!(new_entry.add, 2);
    assert!(!new_entry.vibec);
    let vb_entry = st.iter().find(|c| c.path == ".vibec/canvas.json").unwrap();
    assert!(vb_entry.vibec);

    // 工作区对 HEAD diff：上下文 4 行，有跳过段 "@"。
    let d_wt = diff(&tmp.dir, rel, None, None).unwrap();
    assert!(d_wt.iter().any(|r| r.0 == "@"));
    assert!(d_wt.iter().any(|r| r.0 == "-" && r.2 == "第 10 行"));
    assert!(d_wt.iter().any(|r| r.0 == "+" && r.2 == "第 10 行已改"));
    assert_eq!(d_wt.iter().filter(|r| r.0 == " ").count(), 8);

    // 未跟踪文件全是 "+"。
    let d_new = diff(&tmp.dir, untracked, None, None).unwrap();
    assert_eq!(d_new.len(), 2);
    assert!(d_new.iter().all(|r| r.0 == "+"));

    // 两提交间 diff + >4000 行截断。
    let huge: String = (0..4500).map(|i| format!("row_{i}\n")).collect();
    tmp.write(rel, &huge);
    tmp.git_commit("huge");
    let c2 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();
    let d_huge = diff(&tmp.dir, rel, Some(&c1), Some(&c2)).unwrap();
    assert_eq!(d_huge.len(), 4001);
    assert!(matches!(d_huge.last(), Some(Row(op, None, msg)) if op == "@" && msg.contains("4000")));
}

#[test]
fn stamp_tracks_source_canvas_issues_and_git() {
    let tmp = TempDir::new("stamp");
    tmp.init_git();
    tmp.write("src/a.cpp", "int a = 1;\n");
    tmp.write(
        ".vibec/canvas.json",
        r#"{"project":"p","root":"f","functions":[{"id":"f","file":"src/a.cpp","sig":"int","steps":[]}]}"#,
    );
    tmp.write(".vibec/issues/1.json", r#"{"id":1}"#);
    tmp.git_commit("init");

    let s0 = stamp(&tmp.dir).unwrap();

    // 改源码：只变 canvas。
    thread::sleep(Duration::from_millis(20));
    tmp.write("src/a.cpp", "int a = 222;\n");
    let s1 = stamp(&tmp.dir).unwrap();
    assert_ne!(s1.canvas, s0.canvas);
    assert_eq!(s1.issues, s0.issues);

    // 改 canvas.json：canvas 变化。
    thread::sleep(Duration::from_millis(20));
    tmp.write(
        ".vibec/canvas.json",
        r#"{"project":"p2","root":"f","functions":[{"id":"f","file":"src/a.cpp","sig":"int","steps":[]}]}"#,
    );
    let s2 = stamp(&tmp.dir).unwrap();
    assert_ne!(s2.canvas, s1.canvas);
    assert_eq!(s2.issues, s1.issues);

    // 改 issues：只变 issues。
    thread::sleep(Duration::from_millis(20));
    tmp.write(".vibec/issues/1.json", r#"{"id":1,"title":"hi"}"#);
    let s3 = stamp(&tmp.dir).unwrap();
    assert_ne!(s3.issues, s2.issues);
    assert_eq!(s3.canvas, s2.canvas);

    // 提交：git 变化。
    thread::sleep(Duration::from_millis(20));
    tmp.git_commit("update");
    let s4 = stamp(&tmp.dir).unwrap();
    assert_ne!(s4.git, s3.git);
}

#[test]
fn commit_refuses_mid_merge_and_treats_brackets_literally() {
    let t = TempDir::new("commit_guard");
    t.init_git();
    t.write("a1.txt", "1\n");
    t.write("a[1].txt", "1\n");
    t.git_commit("init");
    t.write("a1.txt", "2\n");
    t.write("a[1].txt", "2\n");
    commit(&t.dir, &["a[1].txt".to_string()], "只提交方括号那个").unwrap();
    assert_eq!(
        git_ok(&t.dir, &["show", "--name-only", "--format=", "HEAD"]).trim(),
        "a[1].txt"
    );

    git_ok(&t.dir, &["checkout", "-q", "--", "a1.txt"]);
    git_ok(&t.dir, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    t.write("b.txt", "side\n");
    t.git_commit("side");
    git_ok(&t.dir, &["merge", "--no-commit", "--no-ff", "main"]);
    let head = git_ok(&t.dir, &["rev-parse", "HEAD"]);
    t.write("a1.txt", "3\n");
    let err = commit(&t.dir, &["a1.txt".to_string()], "不该成功").unwrap_err();
    assert!(err.contains("合并"), "{err}");
    assert_eq!(git_ok(&t.dir, &["rev-parse", "HEAD"]), head);
}

fn git_ok_date(dir: &Path, args: &[&str], date: &str) -> String {
    let out = Command::new("git")
        .args(["-c", "core.quotepath=false", "-C"])
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C")
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn assert_children_before_parents(nodes: &[vibec_files::Node]) {
    let index: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.hash.as_str(), i))
        .collect();
    for (i, n) in nodes.iter().enumerate() {
        for p in &n.parents {
            if let Some(&pi) = index.get(p.as_str()) {
                assert!(
                    i < pi,
                    "提交 {} ({i}) 必须排在父提交 {} ({pi}) 前面",
                    n.hash,
                    p
                );
            }
        }
    }
}

#[test]
fn graph_merge_parallel_branches_refs_stash_and_special_titles() {
    // 1. 空仓库返回空数组。
    let empty = TempDir::new("graph_empty");
    empty.init_git();
    assert!(graph(&empty.dir, 100).unwrap().is_empty());

    // 2. 准备主仓库和本地 bare 远程（不联网）。
    let tmp = TempDir::new("graph_main");
    tmp.init_git();
    let remote = TempDir::new("graph_remote");
    git_ok(&remote.dir, &["init", "--bare", "-b", "main"]);

    tmp.write("a.txt", "base\n");
    git_ok(&tmp.dir, &["add", "-A"]);
    git_ok_date(
        &tmp.dir,
        &["commit", "-m", "初始提交"],
        "2025-01-05T00:00:00Z",
    );

    // 两条并行分支，刻意把子提交时间戳设得比父提交更早以验证 --date-order。
    let special_title = "修复 \"解析\" | %H %s \\t [a,b] (中文) & 'quotes' -> 100%";
    git_ok(&tmp.dir, &["checkout", "-q", "-b", "feat-a"]);
    tmp.write("fa.txt", "a\n");
    git_ok(&tmp.dir, &["add", "-A"]);
    git_ok_date(
        &tmp.dir,
        &["commit", "-m", special_title],
        "2025-01-01T10:00:00Z",
    );
    let a1 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();
    git_ok(&tmp.dir, &["tag", "v0.1"]);

    git_ok(&tmp.dir, &["checkout", "-q", "-b", "feat-b", "main"]);
    tmp.write("fb.txt", "b\n");
    git_ok(&tmp.dir, &["add", "-A"]);
    git_ok_date(
        &tmp.dir,
        &["commit", "-m", "并行分支 B"],
        "2025-01-01T12:00:00Z",
    );
    let b1 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();

    // 基于 feat-a 合并 feat-b，得到 parents = [a1, b1] 且时间更早的合并提交。
    git_ok(&tmp.dir, &["checkout", "-q", "main"]);
    git_ok(&tmp.dir, &["reset", "--hard", "-q", &a1]);
    git_ok_date(
        &tmp.dir,
        &["merge", "--no-ff", "-m", "合并 A 和 B", "feat-b"],
        "2024-12-31T00:00:00Z",
    );
    let m1 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();
    git_ok(&tmp.dir, &["tag", "-a", "v1.0", "-m", "发布 1.0"]);

    // 推送到本地 bare 远程，并建立 origin/HEAD。
    git_ok(
        &tmp.dir,
        &["remote", "add", "origin", remote.dir.to_str().unwrap()],
    );
    git_ok(&tmp.dir, &["push", "-q", "--all", "origin"]);
    git_ok(&tmp.dir, &["remote", "set-head", "origin", "-a"]);
    assert_eq!(
        git_ok(
            &tmp.dir,
            &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"]
        )
        .trim(),
        "refs/remotes/origin/main"
    );

    // 创建一个 stash，确保不出现在 graph 里。
    tmp.write("a.txt", "dirty-for-stash\n");
    git_ok(&tmp.dir, &["stash", "push", "-q", "-m", "stash-secret"]);

    assert!(graph(&tmp.dir, 0).unwrap().is_empty());
    let nodes = graph(&tmp.dir, 100).unwrap();
    assert_eq!(nodes.len(), 4);
    assert_children_before_parents(&nodes);

    let merge_node = nodes.iter().find(|n| n.hash == m1).unwrap();
    assert_eq!(merge_node.parents, vec![a1.clone(), b1.clone()]);
    assert!(merge_node.refs.contains(&Ref {
        name: "main".to_string(),
        kind: "branch".to_string(),
        current: true,
    }));
    assert!(merge_node.refs.contains(&Ref {
        name: "v1.0".to_string(),
        kind: "tag".to_string(),
        current: false,
    }));
    assert!(merge_node.refs.contains(&Ref {
        name: "origin/main".to_string(),
        kind: "remote".to_string(),
        current: false,
    }));

    let a_node = nodes.iter().find(|n| n.hash == a1).unwrap();
    assert_eq!(a_node.title, special_title);
    assert!(a_node.refs.contains(&Ref {
        name: "feat-a".to_string(),
        kind: "branch".to_string(),
        current: false,
    }));
    assert!(a_node.refs.contains(&Ref {
        name: "v0.1".to_string(),
        kind: "tag".to_string(),
        current: false,
    }));
    assert!(a_node.refs.contains(&Ref {
        name: "origin/feat-a".to_string(),
        kind: "remote".to_string(),
        current: false,
    }));

    for n in &nodes {
        assert!(!n.title.contains("stash-secret"));
        for r in &n.refs {
            assert!(!r.name.ends_with("/HEAD"), "不应包含远程 HEAD：{r:?}");
            assert!(!r.name.contains("stash"), "不应包含 stash：{r:?}");
        }
    }

    // 3. 游离 HEAD 场景。
    git_ok(&tmp.dir, &["checkout", "-q", "--detach", &b1]);
    tmp.write("det.txt", "detached\n");
    tmp.git_commit("游离提交");
    let d1 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();

    let det_nodes = graph(&tmp.dir, 100).unwrap();
    assert_children_before_parents(&det_nodes);
    let d_node = det_nodes.iter().find(|n| n.hash == d1).unwrap();
    assert!(d_node.refs.contains(&Ref {
        name: "HEAD".to_string(),
        kind: "head".to_string(),
        current: true,
    }));
    for n in &det_nodes {
        for r in &n.refs {
            if r.kind == "branch" {
                assert!(!r.current, "游离 HEAD 时分支不应标 current：{r:?}");
            }
        }
    }
}

#[test]
fn show_commits_diff_first_commit_rename_and_invalid_hashes() {
    let tmp = TempDir::new("show_commits");
    tmp.init_git();

    // 第一个提交：多行 body + 多个文件（含 .vibec/canvas.json）。
    tmp.write("a.txt", "line1\nline2\n");
    tmp.write("old_pure.txt", "p1\np2\n");
    tmp.write("old_mod.txt", "m1\nm2\nm3\n");
    tmp.write("del.txt", "d1\nd2\n");
    tmp.write(".vibec/canvas.json", "{}\n");
    git_ok(&tmp.dir, &["add", "-A"]);
    git_ok(
        &tmp.dir,
        &["commit", "-m", "初始标题\n\n第一行正文\n第二行正文"],
    );
    let c1 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();

    let d1 = show(&tmp.dir, &c1).unwrap();
    assert_eq!(d1.hash, c1);
    assert!(c1.starts_with(&d1.short));
    assert!(d1.parents.is_empty());
    assert_eq!(d1.title, "初始标题");
    assert_eq!(d1.body, "第一行正文\n第二行正文");
    let d1_a = d1.files.iter().find(|f| f.path == "a.txt").unwrap();
    assert_eq!(d1_a.kind, "new");
    assert_eq!((d1_a.add, d1_a.cut, d1_a.vibec), (2, 0, false));
    let d1_v = d1
        .files
        .iter()
        .find(|f| f.path == ".vibec/canvas.json")
        .unwrap();
    assert_eq!(d1_v.kind, "new");
    assert!(d1_v.vibec);

    // 第一个提交用空串 base 做 diff（空树）。
    let rows = diff(&tmp.dir, "a.txt", Some(""), Some(&c1)).unwrap();
    assert_eq!(
        rows,
        vec![
            Row("+".to_string(), Some(1), "line1".to_string()),
            Row("+".to_string(), Some(2), "line2".to_string()),
        ]
    );
    let rows_wt = diff(&tmp.dir, "a.txt", Some(""), None).unwrap();
    assert_eq!(rows_wt, rows);

    // 仅标题无 body 的提交 + 短 hash 查询。
    tmp.write("a.txt", "line1\nline2_changed\n");
    tmp.git_commit("只有标题");
    let c2 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();
    let d2 = show(&tmp.dir, &c2[..7]).unwrap();
    assert_eq!(d2.hash, c2);
    assert_eq!(d2.parents, vec![c1.clone()]);
    assert_eq!(d2.title, "只有标题");
    assert_eq!(d2.body, "");

    // 纯改名 + 改名并修改 + 删除文件。
    git_ok(&tmp.dir, &["mv", "old_pure.txt", "new_pure.txt"]);
    git_ok(&tmp.dir, &["mv", "old_mod.txt", "new_mod.txt"]);
    tmp.write("new_mod.txt", "m1\nm2x\nm3\n");
    fs::remove_file(tmp.dir.join("del.txt")).unwrap();
    tmp.git_commit("改名与删除");
    let c3 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();

    let d3 = show(&tmp.dir, &c3).unwrap();
    let pure = d3.files.iter().find(|f| f.path == "new_pure.txt").unwrap();
    assert_eq!((pure.kind.as_str(), pure.add, pure.cut), ("ren", 0, 0));
    let mod_ren = d3.files.iter().find(|f| f.path == "new_mod.txt").unwrap();
    assert_eq!(
        (mod_ren.kind.as_str(), mod_ren.add, mod_ren.cut),
        ("ren", 1, 1)
    );
    let del = d3.files.iter().find(|f| f.path == "del.txt").unwrap();
    assert_eq!((del.kind.as_str(), del.add, del.cut), ("del", 0, 2));
    assert!(!d3
        .files
        .iter()
        .any(|f| f.path == "old_pure.txt" || f.path == "old_mod.txt"));

    // 合并提交：files 相对第一个父提交 c3。
    git_ok(&tmp.dir, &["checkout", "-q", "-b", "side", &c2]);
    tmp.write("side.txt", "hello\n");
    tmp.git_commit("侧支提交");
    let cs = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();
    git_ok(&tmp.dir, &["checkout", "-q", "main"]);
    git_ok(&tmp.dir, &["merge", "--no-ff", "-m", "合并侧支", "side"]);
    let c4 = git_ok(&tmp.dir, &["rev-parse", "HEAD"]).trim().to_string();

    let d4 = show(&tmp.dir, &c4).unwrap();
    assert_eq!(d4.parents, vec![c3.clone(), cs.clone()]);
    assert_eq!(d4.files.len(), 1);
    assert_eq!(d4.files[0].path, "side.txt");
    assert_eq!(d4.files[0].kind, "new");

    // commits 区间顺序：旧的在前，refs 为空。
    let range = commits(&tmp.dir, &c1, &c3).unwrap();
    let hashes: Vec<&str> = range.iter().map(|n| n.hash.as_str()).collect();
    assert_eq!(hashes, vec![c2.as_str(), c3.as_str()]);
    assert!(range.iter().all(|n| n.refs.is_empty()));
    assert!(commits(&tmp.dir, &c3, &c3).unwrap().is_empty());

    // 非法 hash 全部拒绝。
    for bad in [
        "",
        "-p",
        "--stat",
        "--all",
        "-deadbeef",
        "HEAD",
        "main",
        "abc",
        "zzzz",
        "abcd..ef01",
        "dead beef",
    ] {
        assert!(show(&tmp.dir, bad).is_err(), "show should reject {bad:?}");
        assert!(
            commits(&tmp.dir, bad, &c1).is_err(),
            "commits(base) should reject {bad:?}"
        );
        assert!(
            commits(&tmp.dir, &c1, bad).is_err(),
            "commits(head) should reject {bad:?}"
        );
        assert!(
            diff(&tmp.dir, "a.txt", Some(&c1), Some(bad)).is_err(),
            "diff(head) should reject {bad:?}"
        );
        assert!(
            diff(&tmp.dir, "a.txt", Some(""), Some(bad)).is_err(),
            "diff(empty base, head) should reject {bad:?}"
        );
        if !bad.is_empty() {
            assert!(
                diff(&tmp.dir, "a.txt", Some(bad), Some(&c1)).is_err(),
                "diff(base) should reject {bad:?}"
            );
            assert!(
                diff(&tmp.dir, "a.txt", Some(bad), None).is_err(),
                "diff(base, None) should reject {bad:?}"
            );
        }
    }
}

#[test]
fn stamp_refs_tracks_linked_worktree_and_pack_refs() {
    let main = TempDir::new("stamp_refs_main");
    main.init_git();
    main.write("a.txt", "v1\n");
    main.git_commit("init");

    let wt_holder = TempDir::new("stamp_refs_wt");
    let wt_dir = wt_holder.dir.join("linked");
    git_ok(
        &main.dir,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "wt-branch",
            wt_dir.to_str().unwrap(),
        ],
    );

    let s0 = stamp(&main.dir).unwrap();
    assert_eq!(stamp(&wt_dir).unwrap().refs, s0.refs);

    // 在 linked worktree 新建提交，主工作区的 stamp.refs 必须变化。
    thread::sleep(Duration::from_millis(20));
    fs::write(wt_dir.join("wt.txt"), "wt1\n").unwrap();
    git_ok(&wt_dir, &["add", "-A"]);
    git_ok(&wt_dir, &["commit", "-m", "wt commit 1"]);
    let s1 = stamp(&main.dir).unwrap();
    assert_ne!(s1.refs, s0.refs);
    assert_eq!(stamp(&wt_dir).unwrap().refs, s1.refs);

    // pack-refs --all 之后 stamp.refs 变化。
    thread::sleep(Duration::from_millis(20));
    git_ok(&main.dir, &["pack-refs", "--all"]);
    let s2 = stamp(&main.dir).unwrap();
    assert_ne!(s2.refs, s1.refs);

    // pack-refs --all 之后在 linked worktree 继续提交，主工作区仍能感知。
    thread::sleep(Duration::from_millis(20));
    fs::write(wt_dir.join("wt.txt"), "wt2\n").unwrap();
    git_ok(&wt_dir, &["add", "-A"]);
    git_ok(&wt_dir, &["commit", "-m", "wt commit 2"]);
    let s3 = stamp(&main.dir).unwrap();
    assert_ne!(s3.refs, s2.refs);

    // 再建标签与删除分支，stamp.refs 也变化。
    thread::sleep(Duration::from_millis(20));
    git_ok(&main.dir, &["tag", "t1"]);
    let s4 = stamp(&main.dir).unwrap();
    assert_ne!(s4.refs, s3.refs);

    git_ok(
        &main.dir,
        &["worktree", "remove", "--force", wt_dir.to_str().unwrap()],
    );
    thread::sleep(Duration::from_millis(20));
    git_ok(&main.dir, &["branch", "-D", "wt-branch"]);
    let s5 = stamp(&main.dir).unwrap();
    assert_ne!(s5.refs, s4.refs);
}

#[test]
fn perf_graph_3000_commits_50_branches() {
    let tmp = TempDir::new("perf_graph");
    git_ok(&tmp.dir, &["init", "-q", "-b", "main"]);

    let mut child = Command::new("git")
        .args(["-C"])
        .arg(&tmp.dir)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let import_res = thread::scope(|s| {
        let writer = s.spawn(move || -> std::io::Result<()> {
            let mut prev_mark = vec![0usize; 50];
            let base_ts = 1_700_000_000i64;
            for i in 1..=3000usize {
                let idx = (i - 1) % 50;
                let branch = if idx == 0 {
                    "refs/heads/main".to_string()
                } else {
                    format!("refs/heads/branch-{idx:02}")
                };
                let msg = format!("commit {i}");
                let body = format!("v{i}\n");
                writeln!(stdin, "commit {branch}")?;
                writeln!(stdin, "mark :{i}")?;
                writeln!(
                    stdin,
                    "committer Perf <perf@example.com> {} +0000",
                    base_ts + i as i64
                )?;
                writeln!(stdin, "data {}\n{msg}", msg.len())?;
                if i == 1 {
                    // root
                } else if i <= 50 {
                    writeln!(stdin, "from :1")?;
                } else {
                    writeln!(stdin, "from :{}", prev_mark[idx])?;
                    if i % 25 == 0 {
                        let other = (idx + 7) % 50;
                        if prev_mark[other] > 0 && prev_mark[other] != prev_mark[idx] {
                            writeln!(stdin, "merge :{}", prev_mark[other])?;
                        }
                    }
                }
                writeln!(stdin, "M 100644 inline f.txt")?;
                writeln!(stdin, "data {}\n{body}", body.len())?;
                prev_mark[idx] = i;
            }
            writeln!(stdin, "done")?;
            stdin.flush()?;
            Ok(())
        });
        writer.join().unwrap()
    });
    import_res.unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "fast-import failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    git_ok(&tmp.dir, &["checkout", "-q", "-f", "main"]);
    let count = git_ok(&tmp.dir, &["rev-list", "--all", "--count"]);
    assert_eq!(count.trim(), "3000");
    let branch_lines = git_ok(&tmp.dir, &["for-each-ref", "refs/heads"]);
    assert_eq!(branch_lines.lines().count(), 50);

    let start = Instant::now();
    let nodes = graph(&tmp.dir, 500).unwrap();
    let elapsed = start.elapsed();
    println!(
        "PERF_3000_COMMITS_50_BRANCHES_GRAPH_500_MS={}",
        elapsed.as_millis()
    );

    assert_eq!(nodes.len(), 500);
    assert_children_before_parents(&nodes);
    assert!(nodes
        .iter()
        .any(|n| n.refs.iter().any(|r| r.name == "main" && r.current)));
}

#[test]
fn bytes_reads_raw_and_stays_inside_project() {
    let repo = TempDir::new("bytes");
    let outside = TempDir::new("bytes-out");
    outside.write("secret.png", "TOP");
    let raw = [0x89, b'P', b'N', b'G', 0, 0xff, 0xfe, 13, 10];
    repo.write_bytes("图/布局.png", &raw);
    assert_eq!(vibec_files::bytes(&repo.dir, "图/布局.png").unwrap(), raw);
    let up = format!(
        "../{}/secret.png",
        outside.dir.file_name().unwrap().to_string_lossy()
    );
    for bad in [up.as_str(), "图", "没有.png"] {
        assert!(vibec_files::bytes(&repo.dir, bad).is_err(), "{bad}");
    }
    let big = std::fs::File::create(repo.dir.join("big.png")).unwrap();
    big.set_len(20 * 1024 * 1024 + 1).unwrap();
    assert!(vibec_files::bytes(&repo.dir, "big.png")
        .unwrap_err()
        .contains("20 MB"));
}

#[test]
fn files_robustness_unborn_and_chinese_spaces_and_missing_identity() {
    let base = TempDir::new("robust");
    let repo = base.dir.join("中文 工程 目录");
    let sub = repo.join("子 目录");
    fs::create_dir_all(&sub).unwrap();
    fs::write(repo.join("hello.txt"), "hi\n").unwrap();

    // Unborn git repo
    git_ok(&repo, &["init", "-b", "main"]);
    let p = open(&sub).unwrap();
    assert!(p.is_git);
    assert!(!p.has_commit);

    // First commit on unborn repo works with explicit local identity
    let init_repo_err = init(&repo);
    assert!(init_repo_err.is_ok());
    let p2 = open(&sub).unwrap();
    assert!(p2.has_commit);
    assert_eq!(p2.branch, "main");
    let reinit_err = init(&sub).unwrap_err();
    assert!(
        reinit_err.contains("已经在包含提交的 Git 仓库里"),
        "{reinit_err}"
    );
}
