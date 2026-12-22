use serde_json::json;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use vibec_canvas::{outside, review, OutsideNote};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempRepo {
    dir: PathBuf,
}

impl TempRepo {
    fn new(tag: &str) -> Self {
        vibec_lang::set("zh");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "vibec_outside_test_{tag}_{}_{}_{}",
            std::process::id(),
            nanos,
            seq
        ));
        fs::create_dir_all(&dir).unwrap();
        git_ok(&dir, &["init", "-b", "main"]);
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

    fn remove(&self, rel: &str) {
        let p = self.dir.join(rel);
        if p.exists() {
            fs::remove_file(p).unwrap();
        }
    }

    fn commit(&self, msg: &str) -> String {
        git_ok(&self.dir, &["add", "-A"]);
        git_ok(
            &self.dir,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "--allow-empty",
                "-m",
                msg,
            ],
        );
        git_stdout(&self.dir, &["rev-parse", "HEAD"])
            .trim()
            .to_string()
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn git_cmd(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotepath=false", "-C"])
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C");
    cmd
}

fn git_ok(dir: &Path, args: &[&str]) {
    let out = git_cmd(dir, args).output().unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn git_stdout(dir: &Path, args: &[&str]) -> String {
    let out = git_cmd(dir, args).output().unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed:\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// 照前端约定：把 vibec_files::diff 返回行中连续的 `+` / `-` 切成段。
fn frontend_hunks(rows: &[vibec_files::Row]) -> Vec<(usize, usize, usize)> {
    // 返回 (new_start_or_0, new_count, old_count)
    let mut out = Vec::new();
    let mut in_run = false;
    let mut new_start = 0usize;
    let mut new_count = 0usize;
    let mut old_count = 0usize;
    for r in rows {
        match r.0.as_str() {
            "+" => {
                if !in_run {
                    in_run = true;
                    new_start = r.1.unwrap_or(0);
                    new_count = 0;
                    old_count = 0;
                } else if new_count == 0 {
                    new_start = r.1.unwrap_or(0);
                }
                new_count += 1;
            }
            "-" => {
                if !in_run {
                    in_run = true;
                    new_start = 0;
                    new_count = 0;
                    old_count = 0;
                }
                old_count += 1;
            }
            _ => {
                if in_run {
                    out.push((new_start, new_count, old_count));
                    in_run = false;
                }
            }
        }
    }
    if in_run {
        out.push((new_start, new_count, old_count));
    }
    out
}

#[test]
fn hunks_align_with_vibec_files_diff() {
    let repo = TempRepo::new("hunk_align");
    let mut multi_base = String::new();
    let mut multi_head = String::new();
    for i in 1..=30 {
        multi_base.push_str(&format!("line {i}\n"));
        if i == 2 {
            multi_head.push_str("line 2 changed\n");
        } else if i == 15 {
            // 纯删第 15 行
        } else if i == 25 {
            multi_head.push_str("line 25\ninserted after 25\n");
        } else {
            multi_head.push_str(&format!("line {i}\n"));
        }
    }
    repo.write("src/multi.cpp", &multi_base);
    repo.write("src/deleted.cpp", "int d1 = 1;\nint d2 = 2;\n");
    repo.write(
        "src/old_mod.cpp",
        "int same() { return 1; }\nint chg() { return 2; }\n",
    );
    repo.write("src/empty_file.txt", "");
    repo.write_bytes("assets/bin.dat", &[0, 1, 2, 3]);
    let mut big_base = String::new();
    let mut big_head = String::new();
    for i in 1..=4500 {
        big_base.push_str(&format!("b{i}\n"));
        big_head.push_str(&format!("h{i}\n"));
    }
    repo.write("src/big.txt", &big_base);
    let base = repo.commit("base");

    repo.write("src/multi.cpp", &multi_head);
    repo.write("src/added.cpp", "int a1 = 1;\nint a2 = 2;\n");
    repo.remove("src/deleted.cpp");
    git_ok(&repo.dir, &["mv", "src/old_mod.cpp", "src/new_mod.cpp"]);
    repo.write(
        "src/new_mod.cpp",
        "int same() { return 1; }\nint chg() { return 99; }\n",
    );
    repo.write("src/empty_added.txt", "");
    repo.write_bytes("assets/bin.dat", &[0, 1, 9, 3]);
    repo.write("src/big.txt", &big_head);
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let rev = review(&repo.dir, &base, &head).unwrap();
    let rev_files: Vec<&str> = rev["review"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f[0].as_str().unwrap())
        .collect();
    let out_files: Vec<&str> = out.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(out_files, rev_files);

    for f in &out.files {
        let rows = vibec_files::diff(&repo.dir, &f.path, Some(&base), Some(&head)).unwrap();
        if f.path == "assets/bin.dat" {
            assert_eq!(f.kind, "other");
            assert!(f.hunks.is_empty());
            continue;
        }
        let fe = frontend_hunks(&rows);
        assert_eq!(
            f.hunks.len(),
            fe.len(),
            "file {} hunk count mismatch:\nout={:?}\nfe={:?}",
            f.path,
            f.hunks,
            fe
        );
        for (idx, (oh, &(fe_ns, fe_nc, fe_oc))) in f.hunks.iter().zip(fe.iter()).enumerate() {
            assert_eq!(oh.new[1], fe_nc, "file {} hunk {idx} new len", f.path);
            assert_eq!(oh.old[1], fe_oc, "file {} hunk {idx} old len", f.path);
            if fe_nc > 0 {
                assert_eq!(oh.new[0], fe_ns, "file {} hunk {idx} new start", f.path);
            }
        }
    }

    // 验证改名文件 fns 只报真实改动的 chg()，不误报 same()
    let ren = out
        .files
        .iter()
        .find(|f| f.path == "src/new_mod.cpp")
        .unwrap();
    let fn_names: Vec<(&str, &str)> = ren
        .fns
        .iter()
        .map(|x| (x.name.as_str(), x.mark.as_str()))
        .collect();
    assert_eq!(fn_names, vec![("chg", "chg")]);

    // 验证纯删第 15 行的 hunk：old=[15,1], new=[14,0]
    let multi = out
        .files
        .iter()
        .find(|f| f.path == "src/multi.cpp")
        .unwrap();
    assert_eq!(multi.hunks[1].old, [15, 1]);
    assert_eq!(multi.hunks[1].new, [14, 0]);
    // 纯增在 25 行后（因第 15 行已删，新文件里位于第 25 行）：old=[25,0], new=[25,1]
    assert_eq!(multi.hunks[2].old, [25, 0]);
    assert_eq!(multi.hunks[2].new, [25, 1]);
}

#[test]
fn mixed_canvas_and_outside_and_vibec_excluded() {
    let repo = TempRepo::new("mixed");
    let src_base = "\
void outsideFn() {
    int a = 1;
}

void canvasFn() {
    int b = 2;
}
";
    let src_head = "\
void outsideFn() {
    int a = 10;
}

void canvasFn() {
    int b = 20;
}
";
    let canvas = json!({
        "project": "demo",
        "root": "canvasFn",
        "functions": [{
            "id": "c_fn",
            "title": "canvasFn()",
            "file": "src/app.cpp",
            "sig": "void canvasFn(",
            "steps": [{"id": "s1", "t": "赋 b", "m": "int b = 2;"}]
        }]
    });
    repo.write("src/app.cpp", src_base);
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let base = repo.commit("base");

    repo.write("src/app.cpp", src_head);
    repo.write(".vibec/extra.txt", "ignored");
    let canvas_after = json!({
        "project": "demo",
        "root": "canvasFn",
        "functions": [{
            "id": "c_fn",
            "title": "canvasFn()",
            "file": "src/app.cpp",
            "sig": "void canvasFn(",
            "steps": [{"id": "s1", "t": "赋 b", "m": "int b = 20;"}]
        }]
    });
    repo.write(".vibec/canvas.json", &canvas_after.to_string());
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    assert_eq!(out.files.len(), 1);
    let f = &out.files[0];
    assert_eq!(f.path, "src/app.cpp");
    assert_eq!(f.kind, "code");
    assert_eq!(f.hunks.len(), 2);
    assert_eq!(f.hunks[0].inside, "");
    assert_eq!(f.hunks[0].func, "outsideFn");
    assert_eq!(f.hunks[1].inside, "c_fn");
    assert_eq!(f.hunks[1].func, "canvasFn");
    assert_eq!(f.fns.len(), 1);
    assert_eq!(f.fns[0].name, "outsideFn");
    assert_eq!(f.fns[0].mark, "chg");
}

#[test]
fn skip_space_positive_and_negative() {
    let repo = TempRepo::new("skip_space");
    repo.write("a.cpp", "int f() {\n    return a+b;\n}\n");
    repo.write("b_str.cpp", "const char* s = \"a b\";\n");
    repo.write("c_ident.cpp", "int ab = 1;\n");
    repo.write("d_op.cpp", "bool r = x <= y;\n");
    repo.write("e.py", "def f():\n    x=1\n    return x\n");
    repo.write("f_indent.py", "if ok:\n    run()\n    after()\n");
    repo.write("g.yaml", "a:\n  b: 1\n");
    repo.write("h.mk", "all:\n\techo hi\n");
    let base = repo.commit("base");

    repo.write("a.cpp", "int f() {\n    return a  +  b ;\n}\n");
    repo.write("b_str.cpp", "const char* s = \"a  b\";\n");
    repo.write("c_ident.cpp", "int a b = 1;\n");
    repo.write("d_op.cpp", "bool r = x < = y;\n");
    repo.write("e.py", "def f():\n    x = 1\n\n    return x\n");
    repo.write("f_indent.py", "if ok:\n    run()\nafter()\n");
    repo.write("g.yaml", "a:\nb: 1\n");
    repo.write("h.mk", "all:\n    echo hi\n");
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let skip_of = |p: &str| {
        out.files
            .iter()
            .find(|f| f.path == p)
            .unwrap()
            .hunks
            .iter()
            .map(|h| h.skip.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(skip_of("a.cpp"), vec!["space"]);
    assert_eq!(skip_of("e.py"), vec!["space"]);
    assert_eq!(skip_of("b_str.cpp"), vec![""]);
    assert_eq!(skip_of("c_ident.cpp"), vec![""]);
    assert_eq!(skip_of("d_op.cpp"), vec![""]);
    assert_eq!(skip_of("f_indent.py"), vec![""]);
    assert_eq!(skip_of("g.yaml"), vec![""]);
    assert_eq!(skip_of("h.mk"), vec![""]);
}

#[test]
fn skip_comment_positive_and_negative() {
    let repo = TempRepo::new("skip_comment");
    repo.write("c_pos.cpp", "// old\nint x = 1; // tail old\n");
    repo.write("py_pos.py", "# old\nx = 1\n");
    repo.write("html_pos.html", "<!-- old -->\n<div>hi</div>\n");
    repo.write("macro.cpp", "#define LIMIT 10\n");
    repo.write("py_doc.py", "s = \"\"\"\n# not comment\n\"\"\"\n");
    repo.write("nolint.cpp", "int x = 1;\n");
    repo.write("py_type.py", "x = get() # old\n");
    repo.write("pragma.cpp", "int x = 1;\n");
    repo.write("go_dir.go", "package main\nvar s string\n");
    repo.write("block_open.cpp", "int a = 1;\nint b = 2;\n");
    let base = repo.commit("base");

    repo.write("c_pos.cpp", "// new\nint x = 1; // tail new\n");
    repo.write("py_pos.py", "# new\nx = 1\n");
    repo.write("html_pos.html", "<!-- new -->\n<div>hi</div>\n");
    repo.write("macro.cpp", "#define LIMIT 20\n");
    repo.write("py_doc.py", "s = \"\"\"\n# changed string\n\"\"\"\n");
    repo.write("nolint.cpp", "int x = 1; // NOLINT\n");
    repo.write("py_type.py", "x = get() # type: ignore\n");
    repo.write("pragma.cpp", "int x = 1; /* #pragma once */\n");
    repo.write(
        "go_dir.go",
        "package main\n//go:embed data.txt\nvar s string\n",
    );
    repo.write("block_open.cpp", "/* open comment\nint b = 2;\n");
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let skip_of = |p: &str| {
        out.files.iter().find(|f| f.path == p).unwrap().hunks[0]
            .skip
            .as_str()
    };
    assert_eq!(skip_of("c_pos.cpp"), "comment");
    assert_eq!(skip_of("py_pos.py"), "comment");
    assert_eq!(skip_of("html_pos.html"), "comment");
    assert_eq!(skip_of("macro.cpp"), "");
    assert_eq!(skip_of("py_doc.py"), "");
    assert_eq!(skip_of("nolint.cpp"), "");
    assert_eq!(skip_of("py_type.py"), "");
    assert_eq!(skip_of("pragma.cpp"), "");
    assert_eq!(skip_of("go_dir.go"), "");
    assert_eq!(skip_of("block_open.cpp"), "");
}

#[test]
fn skip_include_positive_and_negative() {
    let repo = TempRepo::new("skip_include");
    repo.write("a.cpp", "#include <stdio.h>\nint x = 1;\n");
    repo.write("b_using.cpp", "int x = 1;\n");
    repo.write("c_mix.cpp", "#include <vector>\nint x = 1;\n");
    repo.write("d.py", "import os\n\nx = 1\n");
    repo.write("e_star.py", "x = 1\n");
    repo.write("f.ts", "import { a } from './a';\nconst x = 1;\n");
    repo.write("g_side.ts", "const x = 1;\n");
    repo.write("h.go", "package p\nimport \"fmt\"\nfunc f() {}\n");
    repo.write("i_blank.go", "package p\nfunc f() {}\n");
    repo.write("j.rs", "use std::fmt;\nfn f() {}\n");
    let base = repo.commit("base");

    repo.write(
        "a.cpp",
        "#include <stdio.h>\n#include <vector>\nint x = 1;\n",
    );
    repo.write("b_using.cpp", "using namespace std;\nint x = 1;\n");
    repo.write("c_mix.cpp", "#include <vector>\n#define X 1\nint x = 1;\n");
    repo.write("d.py", "import os\nfrom pathlib import Path\n\nx = 1\n");
    repo.write("e_star.py", "from os import *\nx = 1\n");
    repo.write(
        "f.ts",
        "import { a } from './a';\nimport { b } from './b';\nconst x = 1;\n",
    );
    repo.write("g_side.ts", "import './polyfill';\nconst x = 1;\n");
    repo.write(
        "h.go",
        "package p\nimport \"fmt\"\nimport \"strings\"\nfunc f() {}\n",
    );
    repo.write(
        "i_blank.go",
        "package p\nimport _ \"net/http/pprof\"\nfunc f() {}\n",
    );
    repo.write("j.rs", "use std::fmt;\nuse std::path::Path;\nfn f() {}\n");
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let skip_of = |p: &str| {
        out.files.iter().find(|f| f.path == p).unwrap().hunks[0]
            .skip
            .as_str()
    };
    assert_eq!(skip_of("a.cpp"), "include");
    assert_eq!(skip_of("d.py"), "include");
    assert_eq!(skip_of("f.ts"), "include");
    assert_eq!(skip_of("h.go"), "include");
    assert_eq!(skip_of("j.rs"), "include");
    assert_eq!(skip_of("b_using.cpp"), "");
    assert_eq!(skip_of("c_mix.cpp"), "");
    assert_eq!(skip_of("e_star.py"), "");
    assert_eq!(skip_of("g_side.ts"), "");
    assert_eq!(skip_of("i_blank.go"), "");
}

#[test]
fn skip_moved_same_file_cross_file_and_short_negative() {
    let repo = TempRepo::new("skip_moved");
    let mut same_base = String::new();
    for i in 1..=25 {
        if i == 2 {
            same_base.push_str("    int m1 = 1;\n    int m2 = 2;\n    int m3 = 3;\n");
        } else {
            same_base.push_str(&format!("line {i}\n"));
        }
    }
    let mut same_head = String::new();
    for i in 1..=25 {
        if i == 2 {
            continue;
        }
        same_head.push_str(&format!("line {i}\n"));
        if i == 22 {
            same_head.push_str("        int m1 = 1;\n        int m2 = 2;\n        int m3 = 3;\n");
        }
    }
    repo.write("same.cpp", &same_base);
    repo.write(
        "src_from.cpp",
        "int keep = 0;\nint c1 = 10;\nint c2 = 20;\nint c3 = 30;\nint end = 1;\n",
    );
    repo.write("src_to.cpp", "int head = 0;\nint tail = 1;\n");
    repo.write("short_a.cpp", "int s1 = 1;\nint s2 = 2;\nint tail = 0;\n");
    repo.write("short_b.cpp", "int base = 0;\n");
    let base = repo.commit("base");

    repo.write("same.cpp", &same_head);
    repo.write("src_from.cpp", "int keep = 0;\nint end = 1;\n");
    repo.write(
        "src_to.cpp",
        "int head = 0;\n  int c1 = 10;\n  int c2 = 20;\n  int c3 = 30;\nint tail = 1;\n",
    );
    repo.write("short_a.cpp", "int tail = 0;\n");
    repo.write("short_b.cpp", "int base = 0;\nint s1 = 1;\nint s2 = 2;\n");
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let same = out.files.iter().find(|f| f.path == "same.cpp").unwrap();
    assert_eq!(same.hunks.len(), 2);
    assert_eq!(same.hunks[0].skip, "moved");
    assert_eq!(same.hunks[0].from, 2);
    assert_eq!(same.hunks[1].skip, "moved");
    assert_eq!(same.hunks[1].from, 2);

    let from_f = out.files.iter().find(|f| f.path == "src_from.cpp").unwrap();
    let to_f = out.files.iter().find(|f| f.path == "src_to.cpp").unwrap();
    assert_eq!(from_f.hunks[0].skip, "moved");
    assert_eq!(from_f.hunks[0].from, 2);
    assert_eq!(to_f.hunks[0].skip, "moved");
    assert_eq!(to_f.hunks[0].from, 2);

    let short_a = out.files.iter().find(|f| f.path == "short_a.cpp").unwrap();
    let short_b = out.files.iter().find(|f| f.path == "short_b.cpp").unwrap();
    assert_eq!(short_a.hunks[0].skip, "");
    assert_eq!(short_b.hunks[0].skip, "");
}

#[test]
fn fns_and_users_mapping_and_filtering() {
    let repo = TempRepo::new("fns_users");
    let worker_h = "class Worker {\npublic:\n    void run(int x);\n};\n";
    let worker_cpp_base = "\
#include \"worker.h\"

void Worker::run(int x) {
    int v = x + 1;
}

void obsolete() {
    int old = 1;
}
";
    let worker_cpp_head = "\
#include \"worker.h\"

void Worker::run(int x) {
    int v = x + 2;
}

void freshHelper() {
    int n = 3;
}
";
    let main_cpp = "\
#include \"worker.h\"
// Worker::run(1); fake comment
const char* s = \"Worker::run(2);\";
void entry() {
    int a = 0;
    Worker w;
    w.run(a);
    int b = 1;
    freshHelper();
}
";
    let py_base = "def calc(a):\n    return a + 1\n";
    let py_head = "def calc(a):\n    return a + 2\n";
    let js_base = "function render(v) {\n  return v;\n}\n";
    let js_head = "function render(v) {\n  return v + 1;\n}\n";

    let mut common_calls = String::new();
    for i in 0..205 {
        common_calls.push_str(&format!("void c{i}() {{ busyFn(); }}\n"));
    }
    let common_base = "void busyFn() { int x = 1; }\n";
    let common_head = "void busyFn() { int x = 2; }\n";

    let canvas = json!({
        "project": "demo",
        "root": "entry",
        "functions": [{
            "id": "entry_id",
            "title": "entry()",
            "file": "src/main.cpp",
            "sig": "void entry(",
            "steps": [
                {"id": "st1", "t": "准备", "m": "int a = 0;"},
                {"id": "st2", "t": "执行", "m": "Worker w;"},
                {"id": "st3", "t": "收尾", "m": "int b = 1;"}
            ]
        }]
    });
    repo.write("src/worker.h", worker_h);
    repo.write("src/worker.cpp", worker_cpp_base);
    repo.write("src/main.cpp", main_cpp);
    repo.write("src/util.py", py_base);
    repo.write("src/view.js", js_base);
    repo.write("src/common.cpp", common_base);
    repo.write("src/common_users.cpp", &common_calls);
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let base = repo.commit("base");

    repo.write("src/worker.cpp", worker_cpp_head);
    repo.write("src/util.py", py_head);
    repo.write("src/view.js", js_head);
    repo.write("src/common.cpp", common_head);
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let wf = out
        .files
        .iter()
        .find(|f| f.path == "src/worker.cpp")
        .unwrap();
    let run_fn = wf.fns.iter().find(|f| f.name == "Worker::run").unwrap();
    assert_eq!(run_fn.mark, "chg");
    assert_eq!(run_fn.line, 3);
    // 只有 main.cpp 的 w.run(a) 命中；注释、字符串、头文件声明、自身定义均被过滤。
    assert_eq!(run_fn.users.len(), 1, "users={:?}", run_fn.users);
    assert_eq!(run_fn.users[0].path, "src/main.cpp");
    assert_eq!(run_fn.users[0].func, "entry_id");
    assert_eq!(run_fn.users[0].step, "st2");
    assert_eq!(run_fn.users[0].name, "entry");
    assert_eq!(run_fn.more, 0);

    let fresh_fn = wf.fns.iter().find(|f| f.name == "freshHelper").unwrap();
    assert_eq!(fresh_fn.mark, "new");
    assert_eq!(fresh_fn.users.len(), 1);
    assert_eq!(fresh_fn.users[0].step, "st3");

    let gone_fn = wf.fns.iter().find(|f| f.name == "obsolete").unwrap();
    assert_eq!(gone_fn.mark, "gone");
    assert_eq!(gone_fn.line, 7);

    let pyf = out.files.iter().find(|f| f.path == "src/util.py").unwrap();
    assert_eq!(pyf.fns[0].name, "calc");
    let jsf = out.files.iter().find(|f| f.path == "src/view.js").unwrap();
    assert_eq!(jsf.fns[0].name, "render");

    let cf = out
        .files
        .iter()
        .find(|f| f.path == "src/common.cpp")
        .unwrap();
    let busy = &cf.fns[0];
    assert_eq!(busy.name, "busyFn");
    assert_eq!(busy.users.len(), 12);
    assert_eq!(busy.more, 205 - 12);
}

#[test]
fn config_values_all_formats_and_broken_yaml() {
    let repo = TempRepo::new("cfg_vals");
    repo.write(
        "cfg/app.yaml",
        "base: &b\n  host: localhost\n  port: 8080\nserver:\n  <<: *b\n  tags:\n    - v1\n    - v2\nold_key: drop\n---\nsecond: 1\n",
    );
    repo.write("cfg/data.json", r#"{"a":{"b":[{"c":1}]},"del":true}"#);
    repo.write("cfg/data.jsonc", "{\n  // 注释\n  \"mode\": \"fast\",\n}\n");
    repo.write("cfg/set.toml", "[net]\ntimeout = 10\nports = [80, 443]\n");
    repo.write("cfg/app.ini", "[db]\nuser = root\n");
    repo.write("cfg/.env", "API_URL=http://old\n");
    repo.write("cfg/app.properties", "retry=3\nlong=x\n");
    repo.write("cfg/broken.yaml", "a: [1, 2\n");
    let base = repo.commit("base");

    let long_val = "L".repeat(250);
    repo.write(
        "cfg/app.yaml",
        "base: &b\n  host: 0.0.0.0\n  port: 8080\nserver:\n  <<: *b\n  tags:\n    - v1\n    - v3\nnew_key: add\n---\nsecond: 2\n",
    );
    repo.write("cfg/data.json", r#"{"a":{"b":[{"c":2}]}}"#);
    repo.write(
        "cfg/data.jsonc",
        "{\n  /* 块注释 */\n  \"mode\": \"safe\",\n}\n",
    );
    repo.write("cfg/set.toml", "[net]\ntimeout = 30\nports = [80, 8443]\n");
    repo.write("cfg/app.ini", "[db]\nuser = admin\n");
    repo.write("cfg/.env", "API_URL=http://new\n");
    repo.write("cfg/app.properties", &format!("retry=5\nlong={long_val}\n"));
    repo.write("cfg/broken.yaml", "a: [1, 2, 3\n");
    let head = repo.commit("head");

    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let vals = |p: &str| &out.files.iter().find(|f| f.path == p).unwrap().values;

    let yv = vals("cfg/app.yaml");
    assert!(yv.iter().any(|v| v.key == "[0].base.host"
        && v.old.as_deref() == Some("localhost")
        && v.new.as_deref() == Some("0.0.0.0")));
    assert!(yv
        .iter()
        .any(|v| v.key == "[0].server.host" && v.new.as_deref() == Some("0.0.0.0")));
    assert!(yv.iter().any(|v| v.key == "[0].server.tags[1]"
        && v.old.as_deref() == Some("v2")
        && v.new.as_deref() == Some("v3")));
    assert!(yv
        .iter()
        .any(|v| v.key == "[0].old_key" && v.new.is_none() && v.line == 0));
    assert!(yv
        .iter()
        .any(|v| v.key == "[0].new_key" && v.old.is_none() && v.line > 0));
    assert!(yv.iter().any(|v| v.key == "[1].second"
        && v.old.as_deref() == Some("1")
        && v.new.as_deref() == Some("2")));

    let jv = vals("cfg/data.json");
    assert!(jv.iter().any(|v| v.key == "a.b[0].c"
        && v.old.as_deref() == Some("1")
        && v.new.as_deref() == Some("2")));
    assert!(jv
        .iter()
        .any(|v| v.key == "del" && v.new.is_none() && v.line == 0));

    let jcv = vals("cfg/data.jsonc");
    assert_eq!(jcv.len(), 1);
    assert_eq!(jcv[0].key, "mode");
    assert_eq!(jcv[0].new.as_deref(), Some("safe"));

    let tv = vals("cfg/set.toml");
    assert!(tv
        .iter()
        .any(|v| v.key == "net.timeout" && v.new.as_deref() == Some("30")));
    assert!(tv
        .iter()
        .any(|v| v.key == "net.ports[1]" && v.new.as_deref() == Some("8443")));

    let iv = vals("cfg/app.ini");
    assert_eq!(iv[0].key, "db.user");
    assert_eq!(iv[0].new.as_deref(), Some("admin"));

    let ev = vals("cfg/.env");
    assert_eq!(ev[0].key, "API_URL");
    assert_eq!(ev[0].new.as_deref(), Some("http://new"));

    let pv = vals("cfg/app.properties");
    assert!(pv
        .iter()
        .any(|v| v.key == "retry" && v.new.as_deref() == Some("5")));
    let long_item = pv.iter().find(|v| v.key == "long").unwrap();
    assert_eq!(long_item.new.as_ref().unwrap().chars().count(), 200);

    // 损坏文件返回空不报错
    assert!(vals("cfg/broken.yaml").is_empty());
}

#[test]
fn outside_notes_anchor_matching_cases() {
    let repo = TempRepo::new("notes");
    let base_src = "\
int same = 0;
int first() {
    int dup = 1;
    return dup;
}
int removed_only() {
    int gone = 9;
    return gone;
}
int second() {
    int dup = 1;
    return dup;
}
";
    let head_src = "\
int same = 0;
int first() {
    int dup = 1;
    return dup;
}
int second() {
    int dup = 1;
    int added = 2;
    return dup + added;
}
";
    repo.write("src/n.cpp", base_src);
    let base = repo.commit("base");
    repo.write("src/n.cpp", head_src);
    let head = repo.commit("head");

    let notes = vec![
        OutsideNote {
            file: "src/n.cpp".to_string(),
            m: "  int dup = 1;\r\n  int added = 2;  ".to_string(),
            say: "命中新增段".to_string(),
        },
        OutsideNote {
            file: "src/n.cpp".to_string(),
            m: "int gone = 9;".to_string(),
            say: "命中纯删段".to_string(),
        },
        OutsideNote {
            file: "src/n.cpp".to_string(),
            m: "int not_exist = 999;".to_string(),
            say: "找不到落点".to_string(),
        },
    ];
    let out = outside(&repo.dir, &base, &head, &notes).unwrap();
    let f = &out.files[0];
    assert_eq!(f.hunks.len(), 2);
    assert_eq!(f.hunks[0].say, vec!["命中纯删段"]);
    assert_eq!(f.hunks[1].say, vec!["命中新增段"]);
    assert_eq!(f.notes.len(), 1);
    assert_eq!(f.notes[0].m, "int not_exist = 999;");
}

#[test]
fn perf_300_changed_files_outside() {
    let repo = TempRepo::new("perf300_out");
    let mut funcs = Vec::new();
    for i in 0..300 {
        let rel = format!("src/mod_{i:03}.cpp");
        let content = format!(
            "int helper_{i}() {{ return {i}; }}\nint fn_{i}(int x) {{\n    int v = x + {i};\n    return v;\n}}\n"
        );
        repo.write(&rel, &content);
        if i < 50 {
            funcs.push(json!({
                "id": format!("fn_{i}"),
                "title": format!("fn_{i}()"),
                "file": rel,
                "sig": format!("int fn_{i}("),
                "steps": [
                    {"id": format!("st_{i}_1"), "t": "计算", "m": format!("int v = x + {i};")},
                    {"id": format!("st_{i}_2"), "t": "返回", "m": "return v;"}
                ]
            }));
        }
    }
    repo.write(
        ".vibec/canvas.json",
        &json!({"project": "perf", "root": "fn_0", "functions": funcs}).to_string(),
    );
    let base = repo.commit("base");

    for i in 0..300 {
        let rel = format!("src/mod_{i:03}.cpp");
        let content = format!(
            "int helper_{i}() {{ return {}; }}\nint fn_{i}(int x) {{\n    int v = x + {};\n    return v;\n}}\n",
            i + 1,
            i + 10
        );
        repo.write(&rel, &content);
    }
    let head = repo.commit("head");

    let start = Instant::now();
    let out = outside(&repo.dir, &base, &head, &[]).unwrap();
    let elapsed = start.elapsed();
    println!("PERF_300_FILES_OUTSIDE_MS={}", elapsed.as_millis());

    assert_eq!(out.files.len(), 300);
    let names: HashSet<&str> = out.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names.len(), 300);
    assert!(
        elapsed.as_millis() < 2000,
        "outside took too long: {elapsed:?}"
    );
}

/// 在含有中文注释的调用点后面，按字节往后看不应切在多字节字符中间导致崩溃。
#[test]
fn chinese_right_after_a_call_never_panics() {
    vibec_lang::set("zh");
    let r = TempRepo::new("chinese");
    let calls: String = (0..30)
        .map(|n| {
            format!(
                "void user{n}() {{\n    target(1);{} // 读取状态前先判断是否需要重试\n}}\n",
                " ".repeat(n)
            )
        })
        .collect();
    r.write("src/use.cpp", &calls);
    r.write("src/a.cpp", "int target(int v) {\n    return v;\n}\n");
    let base = r.commit("a");
    r.write("src/a.cpp", "int target(int v) {\n    return v + 1;\n}\n");
    let head = r.commit("b");
    let o = outside(&r.dir, &base, &head, &[]).unwrap();
    let f = &o.files[0].fns[0];
    assert_eq!(f.users.len() + f.more, 30);
}
