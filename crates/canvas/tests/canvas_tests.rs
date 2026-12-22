use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use vibec_canvas::{load, review, Tree};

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
            "vibec_canvas_test_{tag}_{}_{}_{}",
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

fn count_steps(steps: &Value) -> usize {
    let Some(arr) = steps.as_array() else {
        return 0;
    };
    let mut n = 0;
    for s in arr {
        n += 1;
        for key in ["body", "yes", "no"] {
            if let Some(sub) = s.get(key) {
                if sub.is_array() {
                    n += count_steps(sub);
                }
            }
        }
    }
    n
}

fn total_steps(graph: &Value) -> usize {
    graph["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| count_steps(&f["steps"]))
        .sum()
}

#[test]
fn before_and_after_canvas_review() {
    vibec_lang::set("zh");
    let before_cpp = "\
void processReading(int v) {
    int normalized = v * 2;
    publish(normalized);
}
";
    let after_cpp = "\
void processReading(int v) {
    if (v < 0) return;
    int normalized = v * 2;
    publish(normalized);
}
";
    let graph_before = json!({
        "project": "demo",
        "root": "processReading",
        "functions": [{
            "id": "processReading",
            "title": "processReading()",
            "file": "src/processor.cpp",
            "sig": "void processReading(",
            "steps": [
                {"id": "s1", "t": "归一化输入", "m": "int normalized = v * 2;"},
                {"id": "s2", "t": "输出读数", "m": "publish(normalized);"}
            ]
        }]
    });
    let graph_after = json!({
        "project": "demo",
        "root": "processReading",
        "functions": [{
            "id": "processReading",
            "title": "processReading()",
            "file": "src/processor.cpp",
            "sig": "void processReading(",
            "steps": [
                {"id": "q0", "kind": "guard", "t": "输入非负？", "no": "否：跳过", "m": "if (v < 0) return;"},
                {"id": "s1", "t": "归一化输入", "m": "int normalized = v * 2;"},
                {"id": "s2", "t": "输出读数", "m": "publish(normalized);"}
            ]
        }]
    });

    let repo = TempRepo::new("synthetic_sample");
    repo.write("src/processor.cpp", before_cpp);
    repo.write(
        ".vibec/canvas.json",
        &serde_json::to_string_pretty(&graph_before).unwrap(),
    );
    let base = repo.commit("before");

    repo.write("src/processor.cpp", after_cpp);
    repo.write(
        ".vibec/canvas.json",
        &serde_json::to_string_pretty(&graph_after).unwrap(),
    );
    let head = repo.commit("after");

    let loaded_base = load(&Tree::Rev {
        repo: repo.dir.clone(),
        rev: base.clone(),
    })
    .unwrap();
    assert!(
        loaded_base.problems.is_empty(),
        "base problems: {:?}",
        loaded_base.problems
    );
    assert_eq!(total_steps(&loaded_base.graph), 2);

    let loaded_head = load(&Tree::Rev {
        repo: repo.dir.clone(),
        rev: head.clone(),
    })
    .unwrap();
    assert!(
        loaded_head.problems.is_empty(),
        "head problems: {:?}",
        loaded_head.problems
    );
    assert_eq!(total_steps(&loaded_head.graph), 3);

    // 验证 load 去掉了 sig / m / occ。
    for f in loaded_head.graph["functions"].as_array().unwrap() {
        assert!(f.get("sig").is_none());
        assert!(f["line"].as_u64().unwrap() >= 1);
        assert!(!f["code"].as_array().unwrap().is_empty());
    }

    let rev = review(&repo.dir, &base, &head).unwrap();
    let r = &rev["review"];
    assert_eq!(r["base"], json!(base));
    assert_eq!(r["head"], json!(head));
    assert!(r["problems"].as_array().unwrap().is_empty());
    assert_eq!(r["files"], json!([["src/processor.cpp", 1, 0]]));
    assert_eq!(r["outside"], json!([]));
    assert_eq!(r["fns"], json!(["processReading"]));
    assert_eq!(r["new_fns"], json!([]));
    assert_eq!(r["gone_fns"], json!([]));
    assert_eq!(r["steps"], json!({ "q0": "new" }));
    assert_eq!(r["gone"], json!([]));
    assert_eq!(r["quiet"], json!([]));
    assert_eq!(r["size"]["add"], json!(1));
    assert_eq!(r["size"]["cut"], json!(0));
    assert_eq!(r["size"]["files"], json!(1));
    assert_eq!(r["size"]["fns"], json!(1));
    assert_eq!(r["size"]["steps"], json!(1));

    let proc_fn = rev["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "processReading")
        .unwrap();
    let plus_count = proc_fn["diff"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row[0] == "+")
        .count();
    assert_eq!(plus_count, 1);
}

#[test]
fn sneaky_tampering_detection() {
    let repo = TempRepo::new("sneaky");
    let src = "\
// header line 1
void helper() {
    int h = 1;
}

void mainFn() {
    int a = 1;
    int b = 2;
}
";
    let canvas = json!({
        "project": "demo",
        "root": "mainFn",
        "functions": [{
            "id": "mainFn",
            "title": "mainFn()",
            "file": "src/app.cpp",
            "sig": "void mainFn(",
            "steps": [
                {"id": "s1", "t": "初始化 a", "m": "int a = 1;"},
                {"id": "s2", "t": "初始化 b", "m": "int b = 2;"}
            ]
        }]
    });
    repo.write("src/app.cpp", src);
    repo.write("src/to_del.cpp", "int del = 1;\nint del2 = 2;\n");
    repo.write("src/old_name.cpp", "int keep = 1;\n");
    repo.write_bytes("assets/data.bin", &[1, 2, 0, 4]);
    repo.write("src/chmod.sh", "echo hi\n");
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let base = repo.commit("base");

    // 1. 文件顶部加一行 + 2. 画布外函数改一行 + 3. 画布内函数改了但图没变（quiet）
    let src_after = "\
// header line 1
// sneaky top line
void helper() {
    int h = 999;
}

void mainFn() {
    int a = 1;
    int b = 200;
}
";
    repo.write("src/app.cpp", src_after);
    // 4. 新增文件
    repo.write("src/added.cpp", "int x = 1;\n");
    // 5. 删除文件
    repo.remove("src/to_del.cpp");
    // 6. 改名文件（内容不变）
    git_ok(&repo.dir, &["mv", "src/old_name.cpp", "src/new_name.cpp"]);
    // 7. 二进制文件修改
    repo.write_bytes("assets/data.bin", &[1, 9, 0, 4]);
    // 8. 权限变化（通过 git update-index --chmod=+x，在 Windows 也有效）
    git_ok(&repo.dir, &["update-index", "--chmod=+x", "src/chmod.sh"]);
    // 9. .vibec/ 下的额外文件不计入 files / outside / size
    repo.write(".vibec/notes.txt", "ignored\n");
    let canvas_after = json!({
        "project": "demo",
        "root": "mainFn",
        "functions": [{
            "id": "mainFn",
            "title": "mainFn()",
            "file": "src/app.cpp",
            "sig": "void mainFn(",
            "steps": [
                {"id": "s1", "t": "初始化 a", "m": "int a = 1;"},
                {"id": "s2", "t": "初始化 b", "m": "int b = 200;"}
            ]
        }]
    });
    repo.write(".vibec/canvas.json", &canvas_after.to_string());
    let head = repo.commit("head");

    let rev = review(&repo.dir, &base, &head).unwrap();
    let r = &rev["review"];
    let file_names: HashSet<&str> = r["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f[0].as_str().unwrap())
        .collect();
    let outside_files: HashSet<&str> = r["outside"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["file"].as_str().unwrap())
        .collect();

    for expected in [
        "src/app.cpp",
        "src/added.cpp",
        "src/to_del.cpp",
        "src/new_name.cpp",
        "assets/data.bin",
        "src/chmod.sh",
    ] {
        assert!(
            file_names.contains(expected),
            "files 漏报了 {expected}，实际：{file_names:?}"
        );
        assert!(
            outside_files.contains(expected),
            "outside 漏报了 {expected}，实际：{outside_files:?}"
        );
    }
    assert!(!file_names.iter().any(|p| p.starts_with(".vibec")));
    assert!(!outside_files.iter().any(|p| p.starts_with(".vibec")));
    // src/app.cpp 至少有两处 outside（顶部加行、helper 改行）。
    let app_outside_count = r["outside"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["file"] == "src/app.cpp")
        .count();
    assert!(
        app_outside_count >= 2,
        "expected >= 2 outside entries for src/app.cpp, got {:?}",
        r["outside"]
    );
    // 代码变了但图上步骤没变 -> quiet。
    assert_eq!(r["quiet"], json!(["mainFn"]));
}

#[test]
fn step_changes_moves_and_deletions() {
    let repo = TempRepo::new("step_chg");
    let src = "void f1() {\n  int x = 1;\n  int y = 2;\n}\nvoid f2() {\n  int z = 3;\n}\nvoid f3() {\n  int w = 4;\n}\n";
    let g1 = json!({
        "project": "p",
        "root": "f1",
        "functions": [
            {"id":"f1","title":"F1","file":"a.cpp","sig":"void f1(","steps":[
                {"id":"s1","t":"旧步骤","m":"int x = 1;"},
                {"id":"s2","t":"将移动","m":"int y = 2;"},
                {"id":"s3","t":"将删除","m":"int x = 1;"}
            ]},
            {"id":"f2","title":"F2","file":"a.cpp","sig":"void f2(","steps":[
                {"id":"s4","t":"保持","m":"int z = 3;"}
            ]},
            {"id":"f3","title":"F3","file":"a.cpp","sig":"void f3(","steps":[]}
        ]
    });
    repo.write("a.cpp", src);
    repo.write(".vibec/canvas.json", &g1.to_string());
    let base = repo.commit("base");

    let g2 = json!({
        "project": "p",
        "root": "f1",
        "functions": [
            {"id":"f1","title":"F1","file":"a.cpp","sig":"void f1(","steps":[
                {"id":"s1","t":"新步骤文字","m":"int x = 1;"}
            ]},
            {"id":"f2","title":"F2","file":"a.cpp","sig":"void f2(","steps":[
                {"id":"s4","t":"保持","m":"int z = 3;"},
                {"id":"s2","t":"将移动","m":"int x = 1;"}
            ]},
            {"id":"f4","title":"F4","file":"a.cpp","sig":"void f3(","steps":[
                {"id":"s5","t":"新增步骤","m":"int w = 4;"}
            ]}
        ]
    });
    repo.write(".vibec/canvas.json", &g2.to_string());
    let head = repo.commit("head");

    let rev = review(&repo.dir, &base, &head).unwrap();
    let r = &rev["review"];
    assert_eq!(r["new_fns"], json!(["f4"]));
    assert_eq!(r["gone_fns"], json!(["F3"]));
    assert_eq!(r["steps"]["s1"], json!("chg"));
    assert_eq!(r["steps"]["s2"], json!("chg"));
    assert_eq!(r["steps"]["s5"], json!("new"));
    assert!(r["steps"].get("s4").is_none());
    assert_eq!(r["gone"], json!(["将删除（F1）"]));
}

#[test]
fn crlf_and_unicode_space_paths() {
    let repo = TempRepo::new("crlf_cn");
    let rel = "源码 目录/测试 文件.cpp";
    let base_src = "int run() {\r\n    int a = 1;\r\n    return a;\r\n}\r\n";
    let head_src = "int run() {\r\n    int a = 2;\r\n    return a;\r\n}\r\n";
    let canvas = json!({
        "project": "中文",
        "root": "run",
        "functions": [{
            "id": "run",
            "title": "运行()",
            "file": rel,
            "sig": "int run(",
            "steps": [{"id": "s1", "t": "返回", "m": "return a;"}]
        }]
    });
    repo.write(rel, base_src);
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let base = repo.commit("base");

    repo.write(rel, head_src);
    let head = repo.commit("head");

    let loaded = load(&Tree::Dir(repo.dir.clone())).unwrap();
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
    assert_eq!(loaded.graph["functions"][0]["line"], json!(1));
    assert_eq!(loaded.graph["functions"][0]["steps"][0]["line"], json!(3));

    let rev = review(&repo.dir, &base, &head).unwrap();
    assert_eq!(rev["review"]["files"], json!([[rel, 1, 1]]));
    assert_eq!(rev["review"]["outside"], json!([]));
    assert_eq!(rev["review"]["quiet"], json!(["run"]));
}

#[test]
fn forward_decl_and_cpp_lexer_edges() {
    let repo = TempRepo::new("cpp_edges");
    let code = r##"// void target(int x) { fake comment body }
void target(int x);
void caller() {
    if (target(1)) {
        return;
    }
}
void target(int x) {
    int money = 1'000'000;
    const char* s = "not closing } { here";
    char c = '}';
    const char* raw = R"xx( } } )xx";
    /* block comment with } } */
    int done = money + x;
}

class Box {
public:
    Box(int a, int b) : a_{a}, b_{b} {
        int sum = a_ + b_;
    }
    int a_;
    int b_;
};

class Direct {
public:
    Direct(int a) : a_{a} {
        int ok = a_;
    }
    int a_;
};
"##;
    let canvas = json!({
        "project": "cpp",
        "root": "target",
        "functions": [
            {
                "id": "target",
                "title": "target",
                "file": "a.cpp",
                "sig": "void target(int x)",
                "steps": [{"id": "t1", "t": "计算 done", "m": "int done = money + x;"}]
            },
            {
                "id": "box",
                "title": "Box",
                "file": "a.cpp",
                "sig": "Box(int a, int b)",
                "steps": [{"id": "b1", "t": "求和", "m": "int sum = a_ + b_;"}]
            },
            {
                "id": "direct",
                "title": "Direct",
                "file": "a.cpp",
                "sig": "Direct(int a) : a_{a} {",
                "steps": [{"id": "d1", "t": "赋值", "m": "int ok = a_;"}]
            }
        ]
    });
    repo.write("a.cpp", code);
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let loaded = load(&Tree::Dir(repo.dir.clone())).unwrap();
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
    let fns = loaded.graph["functions"].as_array().unwrap();
    assert_eq!(fns[0]["line"], json!(8));
    assert_eq!(fns[0]["steps"][0]["line"], json!(14));
    assert_eq!(fns[1]["line"], json!(19));
    assert_eq!(fns[1]["steps"][0]["line"], json!(20));
    assert_eq!(fns[2]["line"], json!(28));
    assert_eq!(fns[2]["steps"][0]["line"], json!(29));
}

#[test]
fn js_template_literal_and_python_multiline_header() {
    let repo = TempRepo::new("js_py");
    let js = "\
function render(name) {
  const s = `hi } ${ { label: name }.label } end }`;
  return s;
}
";
    let py = "\
\"\"\"
def target(a):
    return 0
\"\"\"

def target(
    a: int,
    b: str = 'x:y',
) -> int:
    \"\"\"doc
not indented
    \"\"\"
    x = a + len(b)

    return x

def after():
    return 1
";
    let canvas = json!({
        "project": "mix",
        "root": "render",
        "functions": [
            {
                "id": "render",
                "title": "render",
                "file": "a.ts",
                "sig": "function render(",
                "steps": [{"id": "j1", "t": "返回", "m": "return s;"}]
            },
            {
                "id": "pyfn",
                "title": "target",
                "file": "b.py",
                "sig": "def target(",
                "steps": [{"id": "p1", "t": "返回", "m": "return x"}]
            }
        ]
    });
    repo.write("a.ts", js);
    repo.write("b.py", py);
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let loaded = load(&Tree::Dir(repo.dir.clone())).unwrap();
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
    let fns = loaded.graph["functions"].as_array().unwrap();
    assert_eq!(fns[0]["steps"][0]["line"], json!(3));
    assert_eq!(fns[0]["code"].as_array().unwrap().len(), 4);
    assert_eq!(fns[1]["line"], json!(6));
    assert_eq!(fns[1]["steps"][0]["line"], json!(15));
    assert_eq!(fns[1]["code"].as_array().unwrap().len(), 10);
}

#[test]
fn broken_canvas_and_unbalanced_source_no_panic() {
    // 1. 没有 canvas.json -> 空图无 problem
    let empty_repo = TempRepo::new("empty");
    let res = load(&Tree::Dir(empty_repo.dir.clone())).unwrap();
    assert_eq!(res.graph["functions"], json!([]));
    assert!(res.problems.is_empty());

    // 2. 坏 JSON / 顶层错 -> Err
    empty_repo.write(".vibec/canvas.json", "{not json");
    assert!(load(&Tree::Dir(empty_repo.dir.clone())).is_err());
    empty_repo.write(".vibec/canvas.json", "[]");
    assert!(load(&Tree::Dir(empty_repo.dir.clone())).is_err());
    empty_repo.write(".vibec/canvas.json", r#"{"project":"x"}"#);
    assert!(load(&Tree::Dir(empty_repo.dir.clone())).is_err());

    // 3. 各种坏字段、重复 id、悬空 call、越界路径、未知 kind、不匹配分支、不配对花括号
    empty_repo.write("ok.cpp", "void ok() {\n  int a = 1;\n}\n");
    empty_repo.write("broken.cpp", "void broken() {\n  if (1) {\n  int x = 1;\n");
    empty_repo.write("raw.cpp", "void unclosed() {\n  auto s = R\"d( abc \n");
    empty_repo.write("cmt.cpp", "void unclosed_c() {\n  /* forever \n");
    let bad = json!({
        "project": "bad",
        "root": "no_such_root",
        "functions": [
            {
                "id": "ok",
                "title": "ok",
                "file": "ok.cpp",
                "sig": "void ok(",
                "steps": [
                    {"id": "s1", "t": "正常", "m": "int a = 1;", "call": "missing_fn"},
                    {"id": "s1", "t": "重复步骤", "m": "int a = 1;"},
                    {"id": "s2", "kind": "guard", "t": "缺 no", "m": "int a = 1;"},
                    {"id": "s3", "kind": "if", "t": "缺分支", "m": "int a = 1;"},
                    {"id": "s4", "kind": "loop", "t": "缺 body", "m": "int a = 1;"},
                    {"id": "s5", "kind": "weird", "t": "未知 kind", "m": "int a = 1;"},
                    {"t": "缺 id"},
                    {"id": "s6", "m": "not_found_anchor"}
                ]
            },
            {
                "id": "ok",
                "title": "dup",
                "file": "ok.cpp",
                "sig": "void ok(",
                "steps": []
            },
            {
                "id": "escape",
                "title": "escape",
                "file": "../outside.cpp",
                "sig": "void x(",
                "steps": [{"id": "e1", "t": "step", "m": "x"}]
            },
            {
                "id": "brk",
                "title": "brk",
                "file": "broken.cpp",
                "sig": "void broken(",
                "steps": [{"id": "b1", "t": "step", "m": "int x = 1;"}]
            },
            {
                "id": "raw",
                "title": "raw",
                "file": "raw.cpp",
                "sig": "void unclosed(",
                "steps": []
            },
            {
                "id": "cmt",
                "title": "cmt",
                "file": "cmt.cpp",
                "sig": "void unclosed_c(",
                "steps": []
            }
        ]
    });
    empty_repo.write(".vibec/canvas.json", &bad.to_string());
    let loaded = load(&Tree::Dir(empty_repo.dir.clone())).unwrap();
    assert!(!loaded.problems.is_empty());

    let fns = loaded.graph["functions"].as_array().unwrap();
    // 重复 id "ok" 被丢弃。
    assert_eq!(fns.iter().filter(|f| f["id"] == "ok").count(), 1);
    let ok_fn = &fns[0];
    let steps = ok_fn["steps"].as_array().unwrap();
    // 悬空 call 被去掉。
    assert!(steps[0].get("call").is_none());
    // 重复步骤 s1 被丢弃。
    assert_eq!(steps.iter().filter(|s| s["id"] == "s1").count(), 1);
    // guard 补空串 no，if 补空数组 yes/no，loop 补空数组 body，未知 kind 被移除。
    let s2 = steps.iter().find(|s| s["id"] == "s2").unwrap();
    assert_eq!(s2["no"], json!(""));
    let s3 = steps.iter().find(|s| s["id"] == "s3").unwrap();
    assert_eq!(s3["yes"], json!([]));
    assert_eq!(s3["no"], json!([]));
    let s4 = steps.iter().find(|s| s["id"] == "s4").unwrap();
    assert_eq!(s4["body"], json!([]));
    let s5 = steps.iter().find(|s| s["id"] == "s5").unwrap();
    assert!(s5.get("kind").is_none());
    let s6 = steps.iter().find(|s| s["id"] == "s6").unwrap();
    assert_eq!(s6["bad"], json!(true));
    assert!(s6.get("line").is_none());

    for bad_id in ["escape", "brk", "raw", "cmt"] {
        let f = fns.iter().find(|f| f["id"] == bad_id).unwrap();
        assert_eq!(f["bad"], json!(true));
        assert_eq!(f["line"], json!(0));
        assert_eq!(f["code"], json!([]));
        for st in f["steps"].as_array().unwrap() {
            assert_eq!(st["bad"], json!(true));
            assert!(st.get("line").is_none());
        }
    }

    // Tree::read 直接面对越界路径返回 Err。
    assert!(Tree::Dir(empty_repo.dir.clone()).read("../x").is_err());
    assert!(Tree::Dir(empty_repo.dir.clone()).read("C:/x").is_err());
}

#[test]
fn perf_300_changed_files() {
    let repo = TempRepo::new("perf300");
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
    let rev = review(&repo.dir, &base, &head).unwrap();
    let elapsed = start.elapsed();
    println!("PERF_300_FILES_REVIEW_MS={}", elapsed.as_millis());

    assert_eq!(rev["review"]["files"].as_array().unwrap().len(), 300);
    assert_eq!(rev["review"]["fns"].as_array().unwrap().len(), 50);
    // 250 个无画布文件各有 2 处改动段（line 1、line 3），50 个有画布文件各有 1 处画布外改动段（line 1）。
    assert_eq!(rev["review"]["outside"].as_array().unwrap().len(), 550);
    assert!(elapsed.as_secs() < 15, "review too slow: {elapsed:?}");
}

#[test]
fn gbk_decode_anchors_and_review_changes() {
    let repo = TempRepo::new("gbk_decode");
    git_ok(&repo.dir, &["config", "core.autocrlf", "false"]);

    let base_utf8 = "\
// 外层甲
void work() {
    // 读取配置
    const char* mode = \"允许\";
}
";
    let (base_gbk, _, had_err) = encoding_rs::GBK.encode(base_utf8);
    assert!(!had_err);
    assert!(std::str::from_utf8(&base_gbk).is_err());

    let canvas = json!({
        "project": "gbk",
        "root": "work",
        "functions": [{
            "id": "work",
            "title": "work()",
            "file": "src/gbk.cpp",
            "sig": "void work(",
            "steps": [{"id": "s1", "t": "读取配置", "m": "// 读取配置"}]
        }]
    });
    repo.write_bytes("src/gbk.cpp", &base_gbk);
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let base = repo.commit("base");

    let dir_text = Tree::Dir(repo.dir.clone())
        .read("src/gbk.cpp")
        .unwrap()
        .unwrap();
    let rev_text = Tree::Rev {
        repo: repo.dir.clone(),
        rev: base.clone(),
    }
    .read("src/gbk.cpp")
    .unwrap()
    .unwrap();
    assert_eq!(dir_text, rev_text);
    assert!(dir_text.contains("// 读取配置"), "dir_text={dir_text:?}");
    assert!(dir_text.contains("允许"), "dir_text={dir_text:?}");

    let loaded_dir = load(&Tree::Dir(repo.dir.clone())).unwrap();
    assert!(loaded_dir.problems.is_empty(), "{:?}", loaded_dir.problems);
    assert_eq!(
        loaded_dir.graph["functions"][0]["steps"][0]["line"],
        json!(3)
    );

    let loaded_rev = load(&Tree::Rev {
        repo: repo.dir.clone(),
        rev: base.clone(),
    })
    .unwrap();
    assert!(loaded_rev.problems.is_empty(), "{:?}", loaded_rev.problems);
    assert_eq!(
        loaded_rev.graph["functions"][0]["steps"][0]["line"],
        json!(3)
    );

    // head1：画布函数内等字节 GBK 替换（"允许" -> "拒绝"）。
    let head1_utf8 = base_utf8.replace("允许", "拒绝");
    let (head1_gbk, _, had_err) = encoding_rs::GBK.encode(&head1_utf8);
    assert!(!had_err);
    assert_eq!(base_gbk.len(), head1_gbk.len());
    repo.write_bytes("src/gbk.cpp", &head1_gbk);
    let head1 = repo.commit("head1");

    let rev1 = review(&repo.dir, &base, &head1).unwrap();
    let r1 = &rev1["review"];
    assert_eq!(r1["files"], json!([["src/gbk.cpp", 1, 1]]));
    assert_eq!(r1["fns"], json!(["work"]));
    assert_eq!(r1["quiet"], json!(["work"]));
    assert_eq!(r1["outside"], json!([]));
    let work_diff = rev1["functions"][0]["diff"].as_array().unwrap();
    assert!(work_diff
        .iter()
        .any(|row| row[0] == "-" && row[2].as_str().unwrap().contains("允许")));
    assert!(work_diff
        .iter()
        .any(|row| row[0] == "+" && row[2].as_str().unwrap().contains("拒绝")));

    // head2：画布外等字节 GBK 替换（"// 外层甲" -> "// 外层乙"）。
    let head2_utf8 = head1_utf8.replace("外层甲", "外层乙");
    let (head2_gbk, _, had_err) = encoding_rs::GBK.encode(&head2_utf8);
    assert!(!had_err);
    assert_eq!(head1_gbk.len(), head2_gbk.len());
    repo.write_bytes("src/gbk.cpp", &head2_gbk);
    let head2 = repo.commit("head2");

    let rev2 = review(&repo.dir, &head1, &head2).unwrap();
    let r2 = &rev2["review"];
    assert_eq!(r2["files"], json!([["src/gbk.cpp", 1, 1]]));
    assert!(
        r2["outside"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["file"] == "src/gbk.cpp" && o["add"] == 1 && o["cut"] == 1),
        "outside={:?}",
        r2["outside"]
    );
}

#[test]
fn byte_only_and_lossy_changes_not_skipped() {
    let repo = TempRepo::new("byte_lossy");
    git_ok(&repo.dir, &["config", "core.autocrlf", "false"]);

    let eol_base = b"int e = 1;\nint f = 2;\n";
    let eol_head = b"int e = 1;\r\nint f = 2;\r\n";

    let bom_base = b"void bomFn() {\n    int x = 1;\n}\n";
    let mut bom_head = vec![0xEF, 0xBB, 0xBF];
    bom_head.extend_from_slice(bom_base);

    let reenc_utf8 = "int 中文函数() {\n    // 说明文字\n    return 1;\n}\n";
    let (reenc_gbk, _, had_err) = encoding_rs::GBK.encode(reenc_utf8);
    assert!(!had_err);

    let lossy_only_base: &[u8] = b"void lossyOnly() {\n    // \xFF\n}\n";
    let lossy_only_head: &[u8] = b"void lossyOnly() {\n    // \xFE\n}\n";

    let lossy_mixed_base: &[u8] = b"void lossyMixed() {\n    int v = 1;\n    // \xFF\n}\n";
    let lossy_mixed_head: &[u8] = b"void lossyMixed() {\n    int v = 2;\n    // \xFE\n}\n";

    let canvas = json!({
        "project": "bytes",
        "root": "bomFn",
        "functions": [
            {
                "id": "bomFn",
                "title": "bomFn()",
                "file": "src/bom.cpp",
                "sig": "void bomFn(",
                "steps": [{"id": "b1", "t": "x", "m": "int x = 1;"}]
            },
            {
                "id": "fn_lossy",
                "title": "lossyOnly()",
                "file": "src/lossy_only.cpp",
                "sig": "void lossyOnly(",
                "steps": []
            },
            {
                "id": "fn_mixed",
                "title": "lossyMixed()",
                "file": "src/lossy_mixed.cpp",
                "sig": "void lossyMixed(",
                "steps": [{"id": "m1", "t": "v", "m": "int v ="}]
            }
        ]
    });

    repo.write_bytes("src/eol.cpp", eol_base);
    repo.write_bytes("src/bom.cpp", bom_base);
    repo.write_bytes("src/reenc.cpp", &reenc_gbk);
    repo.write_bytes("src/lossy_only.cpp", lossy_only_base);
    repo.write_bytes("src/lossy_mixed.cpp", lossy_mixed_base);
    repo.write(".vibec/canvas.json", &canvas.to_string());
    let base = repo.commit("base");

    repo.write_bytes("src/eol.cpp", eol_head);
    repo.write_bytes("src/bom.cpp", &bom_head);
    repo.write_bytes("src/reenc.cpp", reenc_utf8.as_bytes());
    repo.write_bytes("src/lossy_only.cpp", lossy_only_head);
    repo.write_bytes("src/lossy_mixed.cpp", lossy_mixed_head);
    let head = repo.commit("head");

    let loaded_dir = load(&Tree::Dir(repo.dir.clone())).unwrap();
    let loaded_rev = load(&Tree::Rev {
        repo: repo.dir.clone(),
        rev: head.clone(),
    })
    .unwrap();
    assert!(loaded_dir.problems.is_empty(), "{:?}", loaded_dir.problems);
    assert!(loaded_rev.problems.is_empty(), "{:?}", loaded_rev.problems);
    assert_eq!(loaded_dir.graph["functions"][0]["line"], json!(1));
    assert_eq!(loaded_rev.graph["functions"][0]["line"], json!(1));

    let rev = review(&repo.dir, &base, &head).unwrap();
    let r = &rev["review"];
    let files = r["files"].as_array().unwrap();
    let outside = r["outside"].as_array().unwrap();

    for path in [
        "src/eol.cpp",
        "src/bom.cpp",
        "src/reenc.cpp",
        "src/lossy_only.cpp",
    ] {
        assert!(
            files.contains(&json!([path, 0, 0])),
            "files 缺少 [{path}, 0, 0]，实际：{files:?}"
        );
        assert!(
            outside
                .iter()
                .any(|o| o["file"] == path && o["line"] == 1 && o["add"] == 0 && o["cut"] == 0),
            "outside 缺少 {path} 的 0/0 记录，实际：{outside:?}"
        );
    }

    assert!(
        files.contains(&json!(["src/lossy_mixed.cpp", 1, 1])),
        "files={files:?}"
    );
    assert!(
        r["fns"].as_array().unwrap().contains(&json!("fn_mixed")),
        "fns={:?}",
        r["fns"]
    );
    assert!(
        outside.iter().any(|o| o["file"] == "src/lossy_mixed.cpp"),
        "lossy_mixed 隐藏字节改动未进入 outside，实际：{outside:?}"
    );
}

#[test]
fn removed_or_bad_canvas_fn_deletions_reported_outside() {
    let repo = TempRepo::new("drop_or_bad_fn");

    let drop_partial_base = "\
void dropPartial() {
    int a = 1;
    int b = 2;
    int c = 3;
}
";
    let drop_partial_head = "\
void dropPartial() {
    int c = 3;
}
";

    let drop_whole_base = "\
void keep() {
    int k = 1;
}
void doomed() {
    int d1 = 1;
    int d2 = 2;
}
";
    let drop_whole_head = "\
void keep() {
    int k = 1;
}
";

    let bad_head_base = "\
void broken() {
    int x = 1;
    int y = 2;
}
";
    let bad_head_head = "\
void brokenRenamed() {
}
";

    let canvas_base = json!({
        "project": "p",
        "root": "keep",
        "functions": [
            {
                "id": "drop_partial",
                "title": "dropPartial()",
                "file": "src/drop_partial.cpp",
                "sig": "void dropPartial(",
                "steps": []
            },
            {
                "id": "keep",
                "title": "keep()",
                "file": "src/drop_whole.cpp",
                "sig": "void keep(",
                "steps": []
            },
            {
                "id": "doomed",
                "title": "doomed()",
                "file": "src/drop_whole.cpp",
                "sig": "void doomed(",
                "steps": []
            },
            {
                "id": "broken",
                "title": "broken()",
                "file": "src/bad_head.cpp",
                "sig": "void broken(",
                "steps": []
            }
        ]
    });
    repo.write("src/drop_partial.cpp", drop_partial_base);
    repo.write("src/drop_whole.cpp", drop_whole_base);
    repo.write("src/bad_head.cpp", bad_head_base);
    repo.write(".vibec/canvas.json", &canvas_base.to_string());
    let base = repo.commit("base");

    let canvas_head = json!({
        "project": "p",
        "root": "keep",
        "functions": [
            {
                "id": "keep",
                "title": "keep()",
                "file": "src/drop_whole.cpp",
                "sig": "void keep(",
                "steps": []
            },
            {
                "id": "broken",
                "title": "broken()",
                "file": "src/bad_head.cpp",
                "sig": "void broken(",
                "steps": []
            }
        ]
    });
    repo.write("src/drop_partial.cpp", drop_partial_head);
    repo.write("src/drop_whole.cpp", drop_whole_head);
    repo.write("src/bad_head.cpp", bad_head_head);
    repo.write(".vibec/canvas.json", &canvas_head.to_string());
    let head = repo.commit("head");

    let rev = review(&repo.dir, &base, &head).unwrap();
    let r = &rev["review"];
    let files = r["files"].as_array().unwrap();
    let outside = r["outside"].as_array().unwrap();

    let cut_sum = |path: &str| -> u64 {
        outside
            .iter()
            .filter(|o| o["file"] == path)
            .map(|o| o["cut"].as_u64().unwrap_or(0))
            .sum()
    };

    assert!(r["gone_fns"]
        .as_array()
        .unwrap()
        .contains(&json!("dropPartial()")));
    assert!(files.contains(&json!(["src/drop_partial.cpp", 0, 2])));
    assert_eq!(cut_sum("src/drop_partial.cpp"), 2, "outside={outside:?}");

    assert!(files.contains(&json!(["src/drop_whole.cpp", 0, 4])));
    assert_eq!(cut_sum("src/drop_whole.cpp"), 4, "outside={outside:?}");

    assert!(!r["problems"].as_array().unwrap().is_empty());
    // `}` 行在 base 和 head 中相同，实际删除 3 行（函数签名 + x + y），新增 1 行（brokenRenamed）。
    assert!(
        files.contains(&json!(["src/bad_head.cpp", 1, 3])),
        "files={files:?}"
    );
    assert_eq!(cut_sum("src/bad_head.cpp"), 3, "outside={outside:?}");
}

#[test]
fn moved_fn_to_other_file_reports_old_file_deletions() {
    let repo = TempRepo::new("moved_fn");

    let old_base = "\
void stay() {
    int a = 1;
    int b = 2;
}
void moveMe() {
    int m1 = 1;
    int m2 = 2;
}
";
    let old_head = "\
void stay() {
    int a = 1;
}
";
    let new_head = "\
void moveMe() {
    int m1 = 1;
    int m2 = 2;
}
";

    let canvas_base = json!({
        "project": "p",
        "root": "stay",
        "functions": [
            {
                "id": "stay",
                "title": "stay()",
                "file": "src/old_mod.cpp",
                "sig": "void stay(",
                "steps": []
            },
            {
                "id": "move_me",
                "title": "moveMe()",
                "file": "src/old_mod.cpp",
                "sig": "void moveMe(",
                "steps": []
            }
        ]
    });
    repo.write("src/old_mod.cpp", old_base);
    repo.write(".vibec/canvas.json", &canvas_base.to_string());
    let base = repo.commit("base");

    let canvas_head = json!({
        "project": "p",
        "root": "stay",
        "functions": [
            {
                "id": "stay",
                "title": "stay()",
                "file": "src/old_mod.cpp",
                "sig": "void stay(",
                "steps": []
            },
            {
                "id": "move_me",
                "title": "moveMe()",
                "file": "src/new_mod.cpp",
                "sig": "void moveMe(",
                "steps": []
            }
        ]
    });
    repo.write("src/old_mod.cpp", old_head);
    repo.write("src/new_mod.cpp", new_head);
    repo.write(".vibec/canvas.json", &canvas_head.to_string());
    let head = repo.commit("head");

    let rev = review(&repo.dir, &base, &head).unwrap();
    let r = &rev["review"];
    let files = r["files"].as_array().unwrap();
    let outside = r["outside"].as_array().unwrap();

    assert!(
        r["problems"].as_array().unwrap().is_empty(),
        "{:?}",
        r["problems"]
    );
    assert!(
        files.contains(&json!(["src/old_mod.cpp", 0, 5])),
        "files={files:?}"
    );
    assert!(
        files.contains(&json!(["src/new_mod.cpp", 4, 0])),
        "files={files:?}"
    );
    assert!(r["fns"].as_array().unwrap().contains(&json!("stay")));

    // 末尾 `}` 在 head 与 base 的 moveMe() 末尾对齐，因此 diff 实际删除的是 stay 的 b=2、}`（均在 stay 旧范围内）
    // 以及 moveMe 的前 3 行（签名、m1、m2，不在 stay 范围内），outside 报出的 cut 为 3。
    let old_cut: u64 = outside
        .iter()
        .filter(|o| o["file"] == "src/old_mod.cpp")
        .map(|o| o["cut"].as_u64().unwrap_or(0))
        .sum();
    assert_eq!(old_cut, 3, "outside={outside:?}");
}

#[test]
fn review_before_matches_base_load_and_preserves_deleted() {
    let repo = TempRepo::new("review_before");
    let src = "\
void alpha() {
    int a = 1;
    int b = 2;
    int c = 3;
}

void beta() {
    int x = 10;
}
";
    let g_base = json!({
        "project": "p",
        "root": "alpha",
        "functions": [
            {
                "id": "alpha",
                "title": "Alpha()",
                "file": "src/a.cpp",
                "sig": "void alpha(",
                "steps": [
                    {"id": "s1", "t": "初始化 a", "m": "int a = 1;"},
                    {"id": "s2", "t": "将移动步骤", "m": "int b = 2;"},
                    {"id": "s3", "t": "将删除步骤", "m": "int c = 3;"},
                    {"id": "s_bad", "t": "坏锚点", "m": "not_exist();"}
                ]
            },
            {
                "id": "beta",
                "title": "Beta()",
                "file": "src/a.cpp",
                "sig": "void beta(",
                "steps": [
                    {"id": "b1", "t": "beta 步骤", "m": "int x = 10;"}
                ]
            },
            {
                "id": "missing_fn",
                "title": "Missing()",
                "file": "src/nope.cpp",
                "sig": "void nope(",
                "steps": [
                    {"id": "m1", "t": "丢失函数步骤", "m": "nope();"}
                ]
            }
        ]
    });
    repo.write("src/a.cpp", src);
    repo.write(".vibec/canvas.json", &g_base.to_string());
    let base = repo.commit("base");

    let g_head = json!({
        "project": "p",
        "root": "alpha",
        "functions": [
            {
                "id": "alpha",
                "title": "Alpha()",
                "file": "src/a.cpp",
                "sig": "void alpha(",
                "steps": [
                    {"id": "s1", "t": "初始化 a（已改）", "m": "int a = 1;"}
                ]
            },
            {
                "id": "gamma",
                "title": "Gamma()",
                "file": "src/a.cpp",
                "sig": "void beta(",
                "steps": [
                    {"id": "s2", "t": "将移动步骤", "m": "int x = 10;"}
                ]
            }
        ]
    });
    repo.write(".vibec/canvas.json", &g_head.to_string());
    let head = repo.commit("head");

    let loaded_base = load(&Tree::Rev {
        repo: repo.dir.clone(),
        rev: base.clone(),
    })
    .unwrap();
    let rev = review(&repo.dir, &base, &head).unwrap();
    let before = &rev["review"]["before"];
    assert_eq!(before, &loaded_base.graph);

    let before_fns = before["functions"].as_array().unwrap();
    // 确认去掉了 sig/m/occ，并保留了 line/code/bad。
    for f in before_fns {
        assert!(f.get("sig").is_none());
        assert!(f.get("line").is_some());
        assert!(f.get("code").is_some());
        for s in f["steps"].as_array().unwrap() {
            assert!(s.get("m").is_none());
            assert!(s.get("occ").is_none());
        }
    }

    // 坏函数和坏步骤仍带 bad: true。
    let missing_fn = before_fns.iter().find(|f| f["id"] == "missing_fn").unwrap();
    assert_eq!(missing_fn["bad"], json!(true));
    assert_eq!(missing_fn["line"], json!(0));
    assert_eq!(missing_fn["code"], json!([]));

    let alpha_before = before_fns.iter().find(|f| f["id"] == "alpha").unwrap();
    let alpha_steps = alpha_before["steps"].as_array().unwrap();
    let s_bad = alpha_steps.iter().find(|s| s["id"] == "s_bad").unwrap();
    assert_eq!(s_bad["bad"], json!(true));
    assert!(s_bad.get("line").is_none());

    // 被删步骤 s3 能在 before 里找到（含 id/t/line）。
    let s3 = alpha_steps.iter().find(|s| s["id"] == "s3").unwrap();
    assert_eq!(s3["t"], json!("将删除步骤"));
    assert_eq!(s3["line"], json!(4));

    // 被删函数 beta 能在 before 里找到（含 id/title/code/steps）。
    let beta_before = before_fns.iter().find(|f| f["id"] == "beta").unwrap();
    assert_eq!(beta_before["title"], json!("Beta()"));
    assert_eq!(beta_before["line"], json!(7));
    assert!(!beta_before["code"].as_array().unwrap().is_empty());
    assert_eq!(beta_before["steps"][0]["id"], json!("b1"));
    assert_eq!(beta_before["steps"][0]["line"], json!(8));
}

#[test]
fn review_before_empty_when_base_has_no_canvas() {
    let repo = TempRepo::new("review_before_empty");
    repo.write("src/a.cpp", "void f() {\n    int x = 1;\n}\n");
    let base = repo.commit("base");

    let g_head = json!({
        "project": "p",
        "root": "f",
        "functions": [{
            "id": "f",
            "title": "f()",
            "file": "src/a.cpp",
            "sig": "void f(",
            "steps": [{"id": "s1", "t": "初始化", "m": "int x = 1;"}]
        }]
    });
    repo.write(".vibec/canvas.json", &g_head.to_string());
    let head = repo.commit("head");

    let rev = review(&repo.dir, &base, &head).unwrap();
    assert_eq!(rev["review"]["before"], json!({"functions": []}));
}
