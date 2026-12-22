use encoding_rs::GBK;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vibec_files::{
    copy, empty_dirs, find, git_user, head_text, make, rename, reveal, set_git_user, symbols,
    terminal, trash, Find, GitUser, Symbol,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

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
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "vibec_new_api_test_{tag}_{}_{}_{}",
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

    fn init_git(&self) {
        git_ok(&self.dir, &["init", "-b", "main"]);
        git_ok(&self.dir, &["config", "--local", "user.name", "Tester"]);
        git_ok(
            &self.dir,
            &["config", "--local", "user.email", "t@example.com"],
        );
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

fn actual_entry_name(parent: &Path, target_lower: &str) -> Option<String> {
    for entry in fs::read_dir(parent).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_lowercase() == target_lower {
            return Some(name);
        }
    }
    None
}

fn utf16_slice(s: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    String::from_utf16(&units[start..end]).unwrap()
}

#[cfg(windows)]
fn try_create_dir_symlink_or_junction(target: &Path, link: &Path) -> bool {
    if std::os::windows::fs::symlink_dir(target, link).is_ok() {
        return true;
    }
    // 回退到无需管理员权限的目录 junction（mklink /J）
    Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn make_validation_security_and_chinese_paths() {
    let repo = TempDir::new("make");
    let outside = TempDir::new("make_out");
    outside.write("secret.txt", "no");

    // 正常创建文件与目录（含中文、空格、自动建中间目录）
    make(&repo.dir, "中文 目录/子 目录/笔记.txt", false).unwrap();
    assert!(repo.dir.join("中文 目录/子 目录/笔记.txt").is_file());
    assert_eq!(
        fs::read(repo.dir.join("中文 目录/子 目录/笔记.txt")).unwrap(),
        b""
    );

    make(&repo.dir, "空 目录/嵌套", true).unwrap();
    assert!(repo.dir.join("空 目录/嵌套").is_dir());

    // 已存在必须报错
    assert!(make(&repo.dir, "中文 目录/子 目录/笔记.txt", false).is_err());
    assert!(make(&repo.dir, "中文 目录/子 目录/笔记.txt", true).is_err());
    assert!(make(&repo.dir, "空 目录/嵌套", true).is_err());
    assert!(make(&repo.dir, "空 目录/嵌套", false).is_err());

    // .gitignore 等普通点文件允许操作
    make(&repo.dir, ".gitignore", false).unwrap();

    // 非法路径 / 保留名 / 特殊字符 / 结尾点或空格 / .git / .vibec
    for bad in [
        "",
        ".",
        "a/.",
        "a/./b",
        "../escape.txt",
        "a/../../escape.txt",
        "/abs.txt",
        "\\abs.txt",
        "C:\\Windows\\x.txt",
        "C:rel.txt",
        "a\0b.txt",
        "CON",
        "con.txt",
        "NUL",
        "nul.md",
        "COM1",
        "lpt9.log",
        "a<b.txt",
        "a>b.txt",
        "a:b.txt",
        "a\"b.txt",
        "a|b.txt",
        "a?b.txt",
        "a*b.txt",
        "trail.",
        "trail ",
        "dir./file.txt",
        "dir /file.txt",
        ".git",
        ".GIT/config",
        ".git/HEAD",
        "sub/.git/x",
        ".vibec",
        ".Vibec/canvas.json",
        "sub/.vibec/a.json",
    ] {
        assert!(
            make(&repo.dir, bad, false).is_err(),
            "make should reject {bad:?}"
        );
    }

    // 符号链接 / junction 逃逸拒绝
    #[cfg(windows)]
    {
        let link = repo.dir.join("esc_dir");
        if try_create_dir_symlink_or_junction(&outside.dir, &link) {
            assert!(make(&repo.dir, "esc_dir/hack.txt", false).is_err());
            assert!(!outside.dir.join("hack.txt").exists());
        } else {
            println!("SKIP_JUNCTION_TEST: 无法创建目录链接");
        }
    }
}

#[test]
fn rename_move_case_only_and_guards() {
    let repo = TempDir::new("rename");
    repo.write("中文 目录/旧名.txt", "hello");
    repo.write("exists.txt", "stay");
    repo.write("MyDir/inside.txt", "in");

    // 跨目录移动并自动建中间目录
    rename(&repo.dir, "中文 目录/旧名.txt", "新 目录/新名.txt").unwrap();
    assert!(!repo.dir.join("中文 目录/旧名.txt").exists());
    assert_eq!(
        fs::read_to_string(repo.dir.join("新 目录/新名.txt")).unwrap(),
        "hello"
    );

    // 目标已存在拒绝
    assert!(rename(&repo.dir, "新 目录/新名.txt", "exists.txt").is_err());
    assert!(rename(&repo.dir, "exists.txt", "exists.txt").is_err());

    // 只改大小写（文件与文件夹）必须允许并真实修改磁盘大小写
    repo.write("foo.txt", "case");
    rename(&repo.dir, "foo.txt", "FooBar.txt").unwrap();
    assert_eq!(
        actual_entry_name(&repo.dir, "foobar.txt").as_deref(),
        Some("FooBar.txt")
    );
    rename(&repo.dir, "FooBar.txt", "foobar.txt").unwrap();
    assert_eq!(
        actual_entry_name(&repo.dir, "foobar.txt").as_deref(),
        Some("foobar.txt")
    );

    rename(&repo.dir, "MyDir", "mydir").unwrap();
    assert_eq!(
        actual_entry_name(&repo.dir, "mydir").as_deref(),
        Some("mydir")
    );

    // 拒绝把文件夹移进自己里面（含大小写差异）
    assert!(rename(&repo.dir, "mydir", "mydir/sub").is_err());
    assert!(rename(&repo.dir, "mydir", "MYDIR/a/b").is_err());

    // 拒绝 .git / .vibec / 越界
    assert!(rename(&repo.dir, "exists.txt", ".git/x").is_err());
    assert!(rename(&repo.dir, "exists.txt", ".VIBEC/x").is_err());
    assert!(rename(&repo.dir, "exists.txt", "../out.txt").is_err());
    assert!(rename(&repo.dir, "missing.txt", "other.txt").is_err());
}

#[test]
fn copy_dedup_dirs_symlinks_and_rollback() {
    let repo = TempDir::new("copy");
    let outside = TempDir::new("copy_out");
    outside.write("out.txt", "outside_secret");
    repo.write("a.txt", "alpha");
    repo.write("README", "readme");
    repo.write(".gitignore", "*.log\n");
    repo.write("中文 文件夹/sub/f.txt", "nested");
    repo.write("dest/keep.txt", "keep");

    // 复制文件到项目根（重名自动递增）
    assert_eq!(copy(&repo.dir, "a.txt", "").unwrap(), "a - 副本.txt");
    assert_eq!(copy(&repo.dir, "a.txt", "").unwrap(), "a - 副本 (2).txt");
    assert_eq!(
        fs::read_to_string(repo.dir.join("a - 副本.txt")).unwrap(),
        "alpha"
    );

    // 无扩展名与点文件
    assert_eq!(copy(&repo.dir, "README", "").unwrap(), "README - 副本");
    assert_eq!(
        copy(&repo.dir, ".gitignore", "").unwrap(),
        ".gitignore - 副本"
    );

    // 复制文件夹到指定目录及根目录
    assert_eq!(
        copy(&repo.dir, "中文 文件夹", "").unwrap(),
        "中文 文件夹 - 副本"
    );
    assert_eq!(
        copy(&repo.dir, "中文 文件夹", "").unwrap(),
        "中文 文件夹 - 副本 (2)"
    );
    assert_eq!(
        fs::read_to_string(repo.dir.join("中文 文件夹 - 副本/sub/f.txt")).unwrap(),
        "nested"
    );
    assert_eq!(
        copy(&repo.dir, "中文 文件夹", "dest").unwrap(),
        "dest/中文 文件夹"
    );

    // 拒绝复制文件夹进自己里面
    assert!(copy(&repo.dir, "中文 文件夹", "中文 文件夹").is_err());
    assert!(copy(&repo.dir, "中文 文件夹", "中文 文件夹/sub").is_err());

    // 拒绝 .git / .vibec / 越界
    assert!(copy(&repo.dir, "a.txt", ".git").is_err());
    assert!(copy(&repo.dir, "a.txt", ".vibec").is_err());
    assert!(copy(&repo.dir, "../x.txt", "").is_err());

    // 目录内的符号链接 / junction 不应被跟随复制
    #[cfg(windows)]
    {
        let link = repo.dir.join("中文 文件夹/link_out");
        if try_create_dir_symlink_or_junction(&outside.dir, &link) {
            let copied = copy(&repo.dir, "中文 文件夹", "dest").unwrap();
            assert!(!repo.dir.join(&copied).join("link_out").exists());
        } else {
            println!("SKIP_COPY_SYMLINK_TEST: 无法创建目录链接");
        }
    }

    // 中途失败回滚：Windows 上用 share_mode(0) 独占锁定一个源文件制造读失败。
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        repo.write("rollback_src/01_ok.txt", "ok");
        repo.write("rollback_src/02_locked.txt", "locked");
        let _lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(repo.dir.join("rollback_src/02_locked.txt"))
            .unwrap();
        let err = copy(&repo.dir, "rollback_src", "dest");
        assert!(err.is_err(), "expected locked file copy to fail");
        assert!(
            !repo.dir.join("dest/rollback_src").exists(),
            "中途失败后新建的半成品目录必须被清理"
        );
        assert!(
            repo.dir.join("dest/keep.txt").is_file(),
            "目标目录原有文件绝不能被误删"
        );
    }
}

#[test]
fn trash_temp_items_and_rejects_protected() {
    let repo = TempDir::new("trash");
    repo.write("临时 文件.txt", "bye");
    fs::create_dir_all(repo.dir.join("临时 目录/inner")).unwrap();
    repo.write("临时 目录/inner/a.txt", "1");

    trash(&repo.dir, "临时 文件.txt").unwrap();
    assert!(!repo.dir.join("临时 文件.txt").exists());

    trash(&repo.dir, "临时 目录").unwrap();
    assert!(!repo.dir.join("临时 目录").exists());

    assert!(trash(&repo.dir, "不存在.txt").is_err());
    assert!(trash(&repo.dir, ".git").is_err());
    assert!(trash(&repo.dir, ".vibec/canvas.json").is_err());
    assert!(trash(&repo.dir, "../escape.txt").is_err());
}

#[test]
fn reveal_and_terminal_reject_invalid_paths_without_spawning() {
    let repo = TempDir::new("shell_guards");
    for bad in [
        "../out.txt",
        ".git",
        ".vibec/canvas.json",
        "CON",
        "missing.txt",
    ] {
        assert!(
            reveal(&repo.dir, bad).is_err(),
            "reveal should reject {bad}"
        );
        assert!(
            terminal(&repo.dir, bad).is_err(),
            "terminal should reject {bad}"
        );
    }
}

#[test]
fn empty_dirs_nested_gitignore_and_non_git() {
    // 非 git 目录
    let plain = TempDir::new("empty_plain");
    fs::create_dir_all(plain.dir.join("a/b/c")).unwrap();
    fs::create_dir_all(plain.dir.join("中文 空目录")).unwrap();
    fs::create_dir_all(plain.dir.join("non_empty/empty_child")).unwrap();
    fs::create_dir_all(plain.dir.join(".vibec/empty_v")).unwrap();
    plain.write("non_empty/file.txt", "x");
    let res = empty_dirs(&plain.dir).unwrap();
    assert_eq!(
        res,
        vec![
            "a".to_string(),
            "a/b".to_string(),
            "a/b/c".to_string(),
            "non_empty/empty_child".to_string(),
            "中文 空目录".to_string(),
        ]
    );

    // git 目录 + .gitignore
    let repo = TempDir::new("empty_git");
    repo.init_git();
    repo.write(".gitignore", "ignored_dir/\nbuild/\n");
    fs::create_dir_all(repo.dir.join("ignored_dir/sub")).unwrap();
    fs::create_dir_all(repo.dir.join("build")).unwrap();
    fs::create_dir_all(repo.dir.join("keep/nested")).unwrap();
    fs::create_dir_all(repo.dir.join(".vibec/vdir")).unwrap();
    let res_git = empty_dirs(&repo.dir).unwrap();
    assert_eq!(res_git, vec!["keep".to_string(), "keep/nested".to_string()]);
}

#[test]
fn find_gbk_utf16_emoji_long_line_globs_regex_and_caps() {
    let repo = TempDir::new("find");
    repo.write(
        "src/main.cpp",
        "中文😀abc hello world\nFoo bar fooBar FOO\n",
    );
    repo.write("src/sub/util.h", "int helper_fn();\n");
    repo.write("notes/readme.md", "abc outside src\n");
    repo.write(".vibec/canvas.json", "abc secret\n");
    repo.write_bytes("bin.dat", &[b'a', b'b', b'c', 0, b'd']);
    let big = vec![b'z'; 2 * 1024 * 1024 + 10];
    repo.write_bytes("big.txt", &big);

    // GBK 文件
    let (gbk, _, err) = GBK.encode("你好 世界 gbk命中\r\n第二行\r\n");
    assert!(!err);
    repo.write_bytes("src/gbk.txt", &gbk);

    // 空搜索词返回空
    let empty = find(&repo.dir, &Find::default()).unwrap();
    assert_eq!(empty.total, 0);
    assert!(!empty.cut);
    assert!(empty.files.is_empty());

    // 非法正则给出中文报错
    let bad_re = find(
        &repo.dir,
        &Find {
            text: "[unclosed".to_string(),
            regex: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(bad_re.contains("正则"), "unexpected regex err: {bad_re}");

    // 中文 + emoji 后的 UTF-16 下标
    let f_emoji = find(
        &repo.dir,
        &Find {
            text: "abc".to_string(),
            include: "*.cpp, src/gbk.txt".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_emoji.files.len(), 1);
    assert_eq!(f_emoji.files[0].path, "src/main.cpp");
    let hit = &f_emoji.files[0].hits[0];
    assert_eq!(hit.line, 1);
    assert_eq!(hit.at, vec![[4, 7]]);
    assert_eq!(utf16_slice(&hit.text, hit.at[0][0], hit.at[0][1]), "abc");

    // GBK 搜索
    let f_gbk = find(
        &repo.dir,
        &Find {
            text: "gbk命中".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_gbk.files.len(), 1);
    assert_eq!(f_gbk.files[0].path, "src/gbk.txt");
    let gh = &f_gbk.files[0].hits[0];
    assert_eq!(utf16_slice(&gh.text, gh.at[0][0], gh.at[0][1]), "gbk命中");

    // 区分大小写 + 全词匹配
    let f_word = find(
        &repo.dir,
        &Find {
            text: "foo".to_string(),
            case: false,
            word: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_word.total, 2); // Foo 和 FOO，不含 fooBar

    let f_case = find(
        &repo.dir,
        &Find {
            text: "FOO".to_string(),
            case: true,
            word: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_case.total, 1);

    // include/exclude 通配（目录名、src/**、*.cpp）
    let f_inc = find(
        &repo.dir,
        &Find {
            text: "abc".to_string(),
            include: "src".to_string(),
            exclude: "*.h".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_inc.files.len(), 1);
    assert_eq!(f_inc.files[0].path, "src/main.cpp");

    let f_glob = find(
        &repo.dir,
        &Find {
            text: "helper_fn".to_string(),
            include: "src/**".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_glob.files[0].path, "src/sub/util.h");

    // 长行（>400 字符）截断并换算 UTF-16 下标（含前置 emoji）
    let long_line = format!("{}😀NEEDLE{}", "头".repeat(250), "尾".repeat(250));
    repo.write("long.txt", &long_line);
    let f_long = find(
        &repo.dir,
        &Find {
            text: "NEEDLE".to_string(),
            include: "long.txt".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    let lh = &f_long.files[0].hits[0];
    assert!(lh.text.chars().count() <= 400);
    assert_eq!(utf16_slice(&lh.text, lh.at[0][0], lh.at[0][1]), "NEEDLE");

    // 每文件 200 处截断
    let many_hits = "tok tok\n".repeat(130);
    repo.write("cap_one.txt", &many_hits);
    let f_cap1 = find(
        &repo.dir,
        &Find {
            text: "tok".to_string(),
            include: "cap_one.txt".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_cap1.total, 200);
    assert!(f_cap1.cut);

    // 全局 3000 处截断
    for i in 0..20 {
        repo.write(&format!("caps/f_{i:02}.txt"), &"zzz\n".repeat(200));
    }
    let f_cap_all = find(
        &repo.dir,
        &Find {
            text: "zzz".to_string(),
            include: "caps/**".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f_cap_all.total, 3000);
    assert!(f_cap_all.cut);
}

#[test]
fn symbols_tricky_cpp_python_ts_ignores_and_cache() {
    let repo = TempDir::new("symbols");

    let cpp_sample = r#"#define MAX_BUF 1024
#define ADD(a, b) ((a) + (b)) \
    /* multiline */

// void fake_comment_fn(int x) {}
/* class FakeCommentClass { void nope(); }; */

const char* raw1 = R"(void fake_raw_fn() {} class FakeRaw {})";
const char* raw2 = R"delim(
int fake_raw_delim(int a) { return a; }
)delim";

typedef void (*Callback)(int, const char*);
using MyInt = int;
using namespace std;

enum class Color : int {
    Red = 1,
    Green,
};

extern int g_extern;
const int kGlobalConst = 42;
int (*g_fn_ptr)(int, double) = nullptr;

MY_REGISTER_MACRO(SomeArg);

namespace demo::core {

template <typename T>
class Box : public Base {
public:
    Box(T v, int n)
        : Base(n),
          value_(v),
          cb_([](int k) { if (k > 0) { return k; } return 0; })
    {
        int local_in_ctor = 1;
        if (local_in_ctor > 0) {
            return;
        }
        while (false) {
            helper(local_in_ctor);
        }
    }

    ~Box() {}

    void declared_only(int x);
    T get() const {
        int local_var = 99;
        return helper(local_var);
    }

    Box operator+(const Box& rhs) const { return rhs; }
    bool operator==(const Box& rhs) const = default;
    int operator()(int x) const { return x; }
    int& operator[](int i) { return items_[i]; }
    explicit operator bool() const { return true; }

private:
    T value_;
    int items_[4];
};

template <typename T>
void Box<T>::declared_only(int x) {
    int local_def = x;
    if (local_def) {
        return helper(local_def);
    }
}

} // namespace demo::core

struct Foo {
    int bar(int a, int b);
};

int Foo::bar(int a, int b) {
    return a + b;
}

int global_fn(int very_long_parameter_name_one, int very_long_parameter_name_two, int very_long_parameter_name_three, int very_long_parameter_name_four, int very_long_parameter_name_five) {
    return very_long_parameter_name_one;
}
"#;
    repo.write("src/tricky.cpp", cpp_sample);
    repo.write("src/build.cpp", "void not_ignored_build_file() {}\n");

    // 应跳过的目录（按路径段匹配）与 >1MB 文件
    repo.write("3rdparty/a.cpp", "void skip_3rdparty() {}\n");
    repo.write("third_party/a.cpp", "void skip_third_party() {}\n");
    repo.write("node_modules/a.js", "function skip_nm() {}\n");
    repo.write("build/a.cpp", "void skip_build() {}\n");
    repo.write("dist/a.js", "function skip_dist() {}\n");
    repo.write("vendor/a.cpp", "void skip_vendor() {}\n");
    repo.write("external/a.cpp", "void skip_external() {}\n");
    repo.write(
        "src/huge.cpp",
        &format!("void skip_huge() {{}}\n{}", " ".repeat(1024 * 1024 + 10)),
    );

    let py_sample = r#"
"""
中文注释：只读说明
def fake_in_doc():
    pass
"""
API_LIMIT = 100
count = 0

class Service:
    def run(self, x: int) -> int:
        """中文行内三引号"""
        local_py = x + 1
        return local_py

async def fetch_data(url: str):
    temp = url
    return temp
"#;
    repo.write("scripts/app.py", py_sample);

    let ts_sample = r#"
export interface Config {
  name: string;
}
export type Id = string;
export enum Mode {
  Fast,
  Slow,
}
export declare function ext_fn(x: number): void;
export class Worker {
  readonly tag: string = "w";
  work(n: number): number {
    const localTs = n * 2;
    return localTs;
  }
}
export const arrowFn = (a: number): number => {
  let inner = a;
  return inner;
};
export const MAX_RETRY = 3;
"#;
    repo.write("web/app.ts", ts_sample);

    let syms = symbols(&repo.dir).unwrap();
    let find_sym = |name: &str, kind: Option<&str>, def: Option<bool>| -> Option<&Symbol> {
        syms.iter().find(|s| {
            s.name == name && kind.is_none_or(|k| s.kind == k) && def.is_none_or(|d| s.def == d)
        })
    };

    // C++ 正例
    assert!(find_sym("MAX_BUF", Some("const"), Some(true)).is_some());
    assert!(find_sym("ADD", Some("const"), Some(true)).is_some());
    assert!(find_sym("Callback", Some("type"), Some(true)).is_some());
    assert!(find_sym("MyInt", Some("type"), Some(true)).is_some());
    assert!(find_sym("Color", Some("enum"), Some(true)).is_some());
    assert!(find_sym("Red", Some("const"), Some(true)).is_some());
    assert!(find_sym("Green", Some("const"), Some(true)).is_some());
    assert!(find_sym("g_extern", Some("var"), Some(false)).is_some());
    assert!(find_sym("kGlobalConst", Some("const"), Some(true)).is_some());
    assert!(find_sym("g_fn_ptr", Some("var"), Some(true)).is_some());
    assert!(find_sym("Box", Some("class"), Some(true)).is_some());
    assert!(find_sym("Box", Some("method"), Some(true)).is_some());
    assert!(find_sym("~Box", Some("method"), Some(true)).is_some());
    assert!(find_sym("declared_only", Some("method"), Some(false)).is_some());
    assert!(find_sym("declared_only", Some("method"), Some(true)).is_some());
    assert!(find_sym("get", Some("method"), Some(true)).is_some());
    assert!(find_sym("operator+", Some("method"), Some(true)).is_some());
    assert!(find_sym("operator==", Some("method"), Some(true)).is_some());
    assert!(find_sym("operator()", Some("method"), Some(true)).is_some());
    assert!(find_sym("operator[]", Some("method"), Some(true)).is_some());
    assert!(find_sym("operator bool", Some("method"), Some(true)).is_some());
    assert!(find_sym("value_", Some("var"), Some(true)).is_some());
    let foo_bar_def = find_sym("bar", Some("method"), Some(true)).expect("Foo::bar def missing");
    assert_eq!(foo_bar_def.owner, "Foo");
    let gf = find_sym("global_fn", Some("fn"), Some(true)).expect("global_fn missing");
    assert!(gf.sig.chars().count() <= 160);
    assert!(find_sym("not_ignored_build_file", Some("fn"), Some(true)).is_some());

    // C++ 反例（绝不应出现）
    for bad in [
        "fake_comment_fn",
        "FakeCommentClass",
        "nope",
        "fake_raw_fn",
        "FakeRaw",
        "fake_raw_delim",
        "MY_REGISTER_MACRO",
        "if",
        "while",
        "return",
        "helper",
        "local_in_ctor",
        "local_var",
        "local_def",
        "cb_",
        "skip_3rdparty",
        "skip_third_party",
        "skip_nm",
        "skip_build",
        "skip_dist",
        "skip_vendor",
        "skip_external",
        "skip_huge",
        "fake_in_doc",
        "local_py",
        "temp",
        "localTs",
        "inner",
    ] {
        assert!(
            !syms.iter().any(|s| s.name == bad),
            "should NOT extract {bad:?}, got: {:?}",
            syms.iter().filter(|s| s.name == bad).collect::<Vec<_>>()
        );
    }

    // Python / TS 正例
    assert!(find_sym("API_LIMIT", Some("const"), Some(true)).is_some());
    assert!(find_sym("count", Some("var"), Some(true)).is_some());
    assert!(find_sym("Service", Some("class"), Some(true)).is_some());
    assert!(find_sym("run", Some("method"), Some(true)).is_some());
    assert!(find_sym("fetch_data", Some("fn"), Some(true)).is_some());
    assert!(find_sym("Config", Some("type"), Some(true)).is_some());
    assert!(find_sym("Id", Some("type"), Some(true)).is_some());
    assert!(find_sym("Mode", Some("enum"), Some(true)).is_some());
    assert!(find_sym("Fast", Some("const"), Some(true)).is_some());
    assert!(find_sym("ext_fn", Some("fn"), Some(false)).is_some());
    assert!(find_sym("Worker", Some("class"), Some(true)).is_some());
    assert!(find_sym("work", Some("method"), Some(true)).is_some());
    assert!(find_sym("tag", Some("const"), Some(true)).is_some());
    assert!(find_sym("arrowFn", Some("fn"), Some(true)).is_some());
    assert!(find_sym("MAX_RETRY", Some("const"), Some(true)).is_some());

    // 缓存更新验证 + 不同 root 隔离
    let other_repo = TempDir::new("symbols_other");
    other_repo.write("src/other.cpp", "void other_root_only() {}\n");
    let other_syms = symbols(&other_repo.dir).unwrap();
    assert!(other_syms.iter().any(|s| s.name == "other_root_only"));
    assert!(!other_syms.iter().any(|s| s.name == "global_fn"));

    thread::sleep(Duration::from_millis(25));
    repo.write("src/build.cpp", "void updated_after_cache() {}\n");
    let syms2 = symbols(&repo.dir).unwrap();
    assert!(syms2.iter().any(|s| s.name == "updated_after_cache"));
    assert!(!syms2.iter().any(|s| s.name == "not_ignored_build_file"));
    assert!(!syms2.iter().any(|s| s.name == "other_root_only"));
}

#[test]
fn head_text_and_git_user_local_only() {
    // 非 git 目录
    let plain = TempDir::new("git_plain");
    plain.write("a.txt", "hello\n");
    assert_eq!(head_text(&plain.dir, "a.txt").unwrap(), None);
    assert!(set_git_user(&plain.dir, "A", "a@b.com").is_err());

    // 空 git 仓库（无提交）
    let repo = TempDir::new("git_ext");
    git_ok(&repo.dir, &["init", "-b", "main"]);
    let u0 = git_user(&repo.dir).unwrap();
    assert!(!u0.local);
    assert_eq!(head_text(&repo.dir, "a.txt").unwrap(), None);

    // 身份设置校验：只填一个 / 换行符
    assert!(set_git_user(&repo.dir, "OnlyName", "").is_err());
    assert!(set_git_user(&repo.dir, "", "only@email.com").is_err());
    assert!(set_git_user(&repo.dir, "Bad\nName", "a@b.com").is_err());
    assert!(set_git_user(&repo.dir, "Good", "a@b.com\r\n").is_err());

    // 写本仓库 config
    let u1 = set_git_user(&repo.dir, "Vibec Local", "local@vibec.test").unwrap();
    assert_eq!(
        u1,
        GitUser {
            name: "Vibec Local".to_string(),
            email: "local@vibec.test".to_string(),
            local: true,
        }
    );
    let cfg = fs::read_to_string(repo.dir.join(".git/config")).unwrap();
    assert!(cfg.contains("Vibec Local"));
    assert!(cfg.contains("local@vibec.test"));

    // 验证 JSON 序列化字段
    let json = serde_json::to_value(&u1).unwrap();
    assert_eq!(json["name"], "Vibec Local");
    assert_eq!(json["email"], "local@vibec.test");
    assert_eq!(json["local"], true);

    // 提交 UTF-8 CRLF、GBK CRLF 与二进制文件
    repo.write_bytes("crlf.txt", b"line1\r\nline2\r\n");
    let (gbk, _, err) = GBK.encode("第一行\r\n第二行\r\n");
    assert!(!err);
    repo.write_bytes("gbk.txt", &gbk);
    repo.write_bytes("bin.dat", &[0x01, 0x00, 0x02]);
    repo.git_commit("init");

    assert_eq!(
        head_text(&repo.dir, "crlf.txt").unwrap().as_deref(),
        Some("line1\nline2\n")
    );
    assert_eq!(
        head_text(&repo.dir, "gbk.txt").unwrap().as_deref(),
        Some("第一行\n第二行\n")
    );
    assert_eq!(head_text(&repo.dir, "bin.dat").unwrap(), None);
    assert_eq!(head_text(&repo.dir, "never_committed.txt").unwrap(), None);
    assert!(head_text(&repo.dir, "../escape.txt").is_err());
    assert!(head_text(&repo.dir, ".git/config").is_err());

    // 取消本仓库设置（两次调用都不应报错）
    let u2 = set_git_user(&repo.dir, "", "").unwrap();
    assert!(!u2.local);
    let u3 = set_git_user(&repo.dir, "", "").unwrap();
    assert!(!u3.local);
}

#[test]
fn perf_2000_files_find_and_symbols() {
    let repo = TempDir::new("perf_2000");
    for i in 0..2000usize {
        let dir = i / 50;
        match i % 3 {
            0 => repo.write(
                &format!("mod_{dir:02}/item_{i:04}.cpp"),
                &format!(
                    "#define DEF_{i} {i}\nclass Item{i} {{\npublic:\n    int compute_{i}(int x) {{ return x + {i}; }}\n}};\n"
                ),
            ),
            1 => repo.write(
                &format!("mod_{dir:02}/item_{i:04}.py"),
                &format!(
                    "CONST_{i} = {i}\nclass PyItem{i}:\n    def work_{i}(self, x):\n        return x + {i}\n"
                ),
            ),
            _ => repo.write(
                &format!("mod_{dir:02}/item_{i:04}.ts"),
                &format!(
                    "export const TAG_{i} = 't{i}';\nexport function run_{i}(x: number): number {{ return x + {i}; }}\n"
                ),
            ),
        }
    }

    let t_find = Instant::now();
    let f = find(
        &repo.dir,
        &Find {
            text: "compute_100".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    let find_ms = t_find.elapsed().as_millis();
    assert!(!f.files.is_empty());

    let t_cold = Instant::now();
    let syms_cold = symbols(&repo.dir).unwrap();
    let cold_ms = t_cold.elapsed().as_millis();

    let t_warm = Instant::now();
    let syms_warm = symbols(&repo.dir).unwrap();
    let warm_ms = t_warm.elapsed().as_millis();

    assert_eq!(syms_cold.len(), syms_warm.len());
    assert!(syms_cold.len() >= 4000);
    println!(
        "PERF_2000_FILES: find_ms={find_ms} symbols_cold_ms={cold_ms} symbols_warm_ms={warm_ms} count={}",
        syms_cold.len()
    );
    #[cfg(not(debug_assertions))]
    {
        assert!(
            cold_ms < 2000,
            "symbols cold took {cold_ms} ms (>= 2000 ms)"
        );
        assert!(warm_ms < 200, "symbols warm took {warm_ms} ms (>= 200 ms)");
    }
}

#[test]
fn own_code_comes_before_vendored_libraries() {
    let t = TempDir::new("vendor");
    for (rel, text) in [
        ("3rdpart/a/lib.cpp", "int shared_name() { return 1; }\n"),
        ("Third-Party/b/lib.cpp", "int shared_name() { return 2; }\n"),
        ("src/mine.cpp", "int shared_name() { return 3; }\n"),
        ("src/vendoring.cpp", "int shared_name() { return 4; }\n"),
    ] {
        t.write(rel, text);
    }
    let want = [
        "src/mine.cpp",
        "src/vendoring.cpp",
        "3rdpart/a/lib.cpp",
        "Third-Party/b/lib.cpp",
    ];
    let s = symbols(&t.dir).unwrap();
    assert_eq!(s.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), want);
    let f = find(
        &t.dir,
        &Find {
            text: "shared_name".to_string(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        f.files.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(),
        want
    );
}
