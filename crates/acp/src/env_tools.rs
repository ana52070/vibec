//! 运行时探测（Node >= 22、npm、uv）、本机 CLI 映射表与安全的子进程构造（含 .cmd 垫片与环境变量清理）。

use crate::util::CREATE_NO_WINDOW;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use vibec_lang::tr;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// npm 调用方式：优先直接 `node <npm-cli.js>`，避免 cmd/ps1 垫片与引号问题。
#[derive(Debug, Clone)]
pub enum NpmRunner {
    NodeScript { node: PathBuf, script: PathBuf },
    Executable(PathBuf),
}

/// 本机已安装的命令行工具到官方清单 Agent 的映射。
pub struct SystemAgentSpec {
    pub id: &'static str,
    pub commands: &'static [&'static str],
    pub default_args: &'static [&'static str],
    pub default_env: &'static [(&'static str, &'static str)],
}

pub const SYSTEM_AGENTS: &[SystemAgentSpec] = &[
    SystemAgentSpec {
        id: "antigravity-acp",
        commands: &["agy", "antigravity"],
        default_args: &["acp", "--process-per-session"],
        default_env: &[("AGY_CLI_DISABLE_AUTO_UPDATE", "true")],
    },
    SystemAgentSpec {
        id: "gemini",
        commands: &["gemini"],
        default_args: &["--acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "opencode",
        commands: &["opencode"],
        default_args: &["acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "codebuddy-code",
        commands: &["codebuddy"],
        default_args: &["--acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "kimi-code",
        commands: &["kimi"],
        default_args: &["acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "claude-acp",
        commands: &["claude-agent-acp"],
        default_args: &[],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "deepseek-acp",
        commands: &["deepseek-acp"],
        default_args: &[],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "codex-acp",
        commands: &["codex-acp"],
        default_args: &[],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "cline",
        commands: &["cline"],
        default_args: &["--acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "cursor",
        commands: &["cursor-agent"],
        default_args: &["acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "qwen-code",
        commands: &["qwen"],
        default_args: &["--acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "goose",
        commands: &["goose"],
        default_args: &["acp"],
        default_env: &[],
    },
    SystemAgentSpec {
        id: "qoder",
        commands: &["qodercli"],
        default_args: &["--acp"],
        default_env: &[],
    },
];

pub fn system_spec(id: &str) -> Option<&'static SystemAgentSpec> {
    SYSTEM_AGENTS.iter().find(|s| s.id == id)
}

/// 在 PATH 与常见安装目录查找 Node.js；返回 `(路径, 主版本号)`。
pub fn find_node() -> Option<(PathBuf, u32)> {
    let mut best: Option<(PathBuf, u32)> = None;
    for candidate in node_candidates() {
        if !candidate.is_file() {
            continue;
        }
        if let Some(major) = probe_node_major(&candidate) {
            if major >= 22 {
                return Some((candidate, major));
            }
            if best.as_ref().is_none_or(|(_, m)| major > *m) {
                best = Some((candidate, major));
            }
        }
    }
    best
}

/// 查找满足 >= 22 要求的 Node.js。
pub fn find_node_22() -> Option<(PathBuf, u32)> {
    find_node().filter(|(_, major)| *major >= 22)
}

fn node_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.iter().any(|x: &PathBuf| x == &p) {
            out.push(p);
        }
    };
    if let Some(p) = find_exe_in_path("node.exe") {
        push(p);
    }
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(var) {
            push(PathBuf::from(base).join("nodejs").join("node.exe"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        push(
            PathBuf::from(local)
                .join("Programs")
                .join("nodejs")
                .join("node.exe"),
        );
    }
    if let Some(nvm) = std::env::var_os("NVM_SYMLINK") {
        push(PathBuf::from(nvm).join("node.exe"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = PathBuf::from(home);
        push(h.join(".volta").join("bin").join("node.exe"));
        push(h.join("scoop").join("shims").join("node.exe"));
    }
    out
}

fn probe_node_major(node: &Path) -> Option<u32> {
    let mut cmd = Command::new(node);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let ok = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    if !ok {
        return None;
    }
    let bytes = reader.join().ok()?;
    let text = String::from_utf8_lossy(&bytes);
    parse_node_major(&text)
}

pub fn parse_node_major(version_output: &str) -> Option<u32> {
    let s = version_output.trim().trim_start_matches(['v', 'V']);
    s.split('.').next()?.parse::<u32>().ok()
}

/// 查找与给定 node 配套的 npm 运行方式。
pub fn find_npm_for_node(node: &Path) -> Option<NpmRunner> {
    if let Some(dir) = node.parent() {
        let cli_js = dir
            .join("node_modules")
            .join("npm")
            .join("bin")
            .join("npm-cli.js");
        if cli_js.is_file() {
            return Some(NpmRunner::NodeScript {
                node: node.to_path_buf(),
                script: cli_js,
            });
        }
        for name in ["npm.cmd", "npm.exe"] {
            let sibling = dir.join(name);
            if sibling.is_file() {
                return Some(NpmRunner::Executable(sibling));
            }
        }
    }
    for name in ["npm.cmd", "npm.exe"] {
        if let Some(p) = find_exe_in_path(name) {
            return Some(NpmRunner::Executable(p));
        }
    }
    None
}

/// 查找 uv 可执行文件。
pub fn find_uv() -> Option<PathBuf> {
    if let Some(p) = find_exe_in_path("uv.exe") {
        return Some(p);
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = PathBuf::from(home);
        for rel in [r".local\bin\uv.exe", r".cargo\bin\uv.exe"] {
            let p = h.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(local)
            .join("Programs")
            .join("uv")
            .join("uv.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// 查找本机已安装的命令行 Agent（只查 PATH，优先 Windows PATHEXT 可执行文件）。
pub fn find_system_agent(id: &str) -> Option<PathBuf> {
    let spec = system_spec(id)?;
    for cmd in spec.commands {
        let resolved = resolve_program(cmd);
        if resolved.is_file() {
            return Some(crate::util::strip_verbatim(resolved));
        }
    }
    None
}

/// 解析要执行的程序路径；裸命令名优先按 PATHEXT 查找，避免命中 npm 的无后缀 sh 垫片。
pub fn resolve_program(program: &str) -> PathBuf {
    let raw = Path::new(program);
    if raw.is_absolute() || program.contains('\\') || program.contains('/') {
        if raw.is_file() {
            return raw.to_path_buf();
        }
        if raw.extension().is_none() {
            for ext in executable_exts() {
                let candidate = PathBuf::from(format!("{program}{ext}"));
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
        return raw.to_path_buf();
    }

    let path_env = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path_env).collect();
    if raw.extension().is_some() {
        for dir in &dirs {
            let c = dir.join(program);
            if c.is_file() {
                return c;
            }
        }
        return raw.to_path_buf();
    }

    let exts = executable_exts();
    for dir in &dirs {
        for ext in &exts {
            let c = dir.join(format!("{program}{ext}"));
            if c.is_file() {
                return c;
            }
        }
    }
    raw.to_path_buf()
}

pub fn find_exe_in_path(name: &str) -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_env) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn executable_exts() -> Vec<String> {
    let pathext = std::env::var_os("PATHEXT").unwrap_or_default();
    let mut exts = parse_pathext(&pathext);
    // 尽量排在前面：exe > cmd > bat > com
    exts.sort_by_key(|e| match e.as_str() {
        ".exe" => 0,
        ".cmd" => 1,
        ".bat" => 2,
        ".com" => 3,
        _ => 4,
    });
    exts
}

fn parse_pathext(pathext_env: &OsStr) -> Vec<String> {
    let raw = pathext_env.to_string_lossy();
    let mut exts: Vec<String> = raw
        .split(';')
        .map(str::trim)
        .filter(|s| s.starts_with('.') && s.len() > 1)
        .map(|s| s.to_ascii_lowercase())
        .collect();
    if exts.is_empty() {
        exts = vec![
            ".exe".to_string(),
            ".cmd".to_string(),
            ".bat".to_string(),
            ".com".to_string(),
        ];
    }
    exts
}

fn find_cmd_exe() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
        let p = PathBuf::from(root).join("System32").join("cmd.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("cmd.exe")
}

/// 构造干净的子进程环境变量：去掉会导致嵌套误判的变量，保留 ANTHROPIC_*，并将 Vibec 目录置入 PATH 最前。
pub fn build_child_env(
    extra: &[(String, String)],
    vibec_dir: Option<&Path>,
) -> Vec<(String, String)> {
    // Windows 环境变量名不区分大小写，用小写键去重同时保留原始键名
    let mut map: HashMap<String, (String, String)> = HashMap::new();
    for (k, v) in std::env::vars() {
        let upper = k.to_ascii_uppercase();
        if is_stripped_nested_var(&upper) {
            continue;
        }
        map.insert(k.to_ascii_lowercase(), (k, v));
    }

    if let Some(vdir) = vibec_dir {
        let vdir_str = crate::util::strip_verbatim(vdir.to_path_buf())
            .to_string_lossy()
            .into_owned();
        if !vdir_str.is_empty() {
            let (orig_key, cur_val) = map
                .remove("path")
                .unwrap_or_else(|| ("PATH".to_string(), String::new()));
            let next_val = if cur_val.is_empty() {
                vdir_str
            } else {
                format!("{vdir_str};{cur_val}")
            };
            map.insert("path".to_string(), (orig_key, next_val));
        }
    }

    for (k, v) in extra {
        let trimmed = k.trim();
        if trimmed.is_empty() {
            continue;
        }
        map.insert(
            trimmed.to_ascii_lowercase(),
            (trimmed.to_string(), v.clone()),
        );
    }

    let mut out: Vec<(String, String)> = map.into_values().collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn is_stripped_nested_var(upper_key: &str) -> bool {
    upper_key == "CLAUDECODE"
        || upper_key.starts_with("CLAUDE_CODE_")
        || upper_key == "CLAUDE_AGENT_SDK_VERSION"
}

/// 构造不弹窗、带安全 .cmd 垫片封装与清理后环境变量的子进程命令。
pub fn build_spawn_command(
    program: &str,
    args: &[String],
    cwd: &Path,
    extra_env: &[(String, String)],
) -> Result<Command, String> {
    let resolved = resolve_program(program);
    let vibec_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let env_list = build_child_env(extra_env, vibec_dir.as_deref());

    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    let mut cmd = match ext.as_deref() {
        Some("cmd") | Some("bat") => build_cmd_shim_command(&resolved, args, env_list)?,
        _ => {
            let mut c = Command::new(&resolved);
            c.args(args);
            c.env_clear();
            for (k, v) in env_list {
                c.env(k, v);
            }
            c
        }
    };

    cmd.current_dir(cwd);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    Ok(cmd)
}

/// 安全启动 `.cmd`/`.bat` 垫片：使用 `/d /v:off /c` + 环境变量单次展开，防止空格、&、|、>、<、^、%、! 注入。
fn build_cmd_shim_command(
    script: &Path,
    args: &[String],
    env_list: Vec<(String, String)>,
) -> Result<Command, String> {
    let script_str = script.to_string_lossy();
    if contains_cmd_forbidden_ctrl(&script_str) {
        return Err(tr!(
            "脚本路径包含非法换行或空字符",
            "Script path contains illegal newline or NUL character"
        ));
    }
    for (i, arg) in args.iter().enumerate() {
        if contains_cmd_forbidden_ctrl(arg) {
            return Err(tr!(
                "第 {n} 个参数包含非法换行或空字符，无法安全传给批处理脚本",
                "Argument {n} contains illegal newline or NUL character",
                n = i + 1
            ));
        }
    }

    let mut cmd = Command::new(find_cmd_exe());
    cmd.env_clear();
    for (k, v) in env_list {
        cmd.env(k, v);
    }
    cmd.arg("/d").arg("/v:off").arg("/c");

    #[cfg(windows)]
    {
        // 通过环境变量单次展开传参，cmd.exe 不会把参数里的 % / & / | / ^ / ! 当元字符解释
        cmd.env("__VIBEC_Q", "\"");
        cmd.env("__VIBEC_A0", script_str.as_ref());
        let mut raw = String::from("%__VIBEC_Q%%__VIBEC_A0%%__VIBEC_Q%");
        for (idx, arg) in args.iter().enumerate() {
            raw.push(' ');
            if arg.is_empty() {
                raw.push_str("%__VIBEC_Q%%__VIBEC_Q%");
            } else {
                let var = format!("__VIBEC_A{}", idx + 1);
                cmd.env(&var, encode_cmd_shim_arg(arg));
                raw.push_str(&format!("%__VIBEC_Q%%{var}%%__VIBEC_Q%"));
            }
        }
        cmd.raw_arg(raw);
    }
    #[cfg(not(windows))]
    {
        cmd.arg(script);
        cmd.args(args);
    }
    Ok(cmd)
}

fn contains_cmd_forbidden_ctrl(s: &str) -> bool {
    s.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n')
}

/// 编码传给外层 `"..."` 的单个参数（与 crates/term/src/pty.rs 保持一致）。
#[cfg(windows)]
fn encode_cmd_shim_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 8);
    let mut bs = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            bs += 1;
        } else if ch == '"' {
            for _ in 0..(bs * 2) {
                out.push('\\');
            }
            bs = 0;
            out.push_str("\"\"");
        } else {
            for _ in 0..bs {
                out.push('\\');
            }
            bs = 0;
            out.push(ch);
        }
    }
    for _ in 0..(bs * 2) {
        out.push('\\');
    }
    out
}

/// 为 `build_spawn_command` 准备 npm 执行命令（用于安装 npm 包）。
pub fn build_npm_install_command(
    runner: &NpmRunner,
    prefix: &Path,
    package: &str,
) -> Result<Command, String> {
    let args = vec![
        "install".to_string(),
        "--prefix".to_string(),
        prefix.to_string_lossy().into_owned(),
        "--no-audit".to_string(),
        "--no-fund".to_string(),
        "--loglevel=info".to_string(),
        package.to_string(),
    ];
    match runner {
        NpmRunner::NodeScript { node, script } => {
            let mut cmd = Command::new(node);
            cmd.arg(script).args(args);
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);
            Ok(cmd)
        }
        NpmRunner::Executable(exe) => {
            let cwd = prefix.parent().unwrap_or(prefix);
            let mut cmd = build_spawn_command(&exe.to_string_lossy(), &args, cwd, &[])?;
            cmd.current_dir(cwd);
            Ok(cmd)
        }
    }
}
