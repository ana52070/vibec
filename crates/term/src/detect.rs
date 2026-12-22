//! 探测本机可用的 shell、AI 命令行工具及程序路径解析。

use serde::Serialize;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 需要探测的 AI 命令行工具清单（按给定顺序）。
const AI_TOOLS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("gemini", "Gemini CLI"),
    ("opencode", "OpenCode"),
    ("qwen", "Qwen Code"),
    ("kimi", "Kimi Code"),
    ("copilot", "GitHub Copilot"),
    ("cursor-agent", "Cursor Agent"),
    ("aider", "Aider"),
    ("agy", "Antigravity"),
];

/// 可用的 shell 信息。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Shell {
    pub id: String,
    pub name: String,
    pub path: String,
    pub args: Vec<String>,
}

/// 可用的 AI 命令行工具信息。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub path: String,
}

/// 探测本机真实存在的 shell 列表。
pub fn shells() -> Vec<Shell> {
    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();

    if let Some(pwsh) = find_pwsh() {
        seen_ids.insert("pwsh".to_string());
        out.push(Shell {
            id: "pwsh".to_string(),
            name: "PowerShell 7".to_string(),
            path: clean_path_str(&pwsh),
            args: Vec::new(),
        });
    }

    if let Some(ps) = find_windows_powershell() {
        seen_ids.insert("powershell".to_string());
        out.push(Shell {
            id: "powershell".to_string(),
            name: "Windows PowerShell".to_string(),
            path: clean_path_str(&ps),
            args: Vec::new(),
        });
    }

    if let Some(cmd) = find_cmd() {
        seen_ids.insert("cmd".to_string());
        out.push(Shell {
            id: "cmd".to_string(),
            name: "Command Prompt".to_string(),
            path: clean_path_str(&cmd),
            args: Vec::new(),
        });
    }

    if let Some(git_bash) = find_git_bash() {
        seen_ids.insert("git-bash".to_string());
        out.push(Shell {
            id: "git-bash".to_string(),
            name: "Git Bash".to_string(),
            path: clean_path_str(&git_bash),
            args: vec!["--login".to_string(), "-i".to_string()],
        });
    }

    for distro in detect_wsl_distros() {
        let id = format!("wsl:{distro}");
        if seen_ids.insert(id.clone()) {
            let wsl_path = find_wsl_exe()
                .map(|p| clean_path_str(&p))
                .unwrap_or_else(|| "wsl.exe".to_string());
            out.push(Shell {
                id,
                name: format!("WSL ({distro})"),
                path: wsl_path,
                args: vec!["-d".to_string(), distro],
            });
        }
    }

    out
}

/// 返回默认 shell 路径：优先 pwsh，其次 Windows PowerShell，最后 cmd。
pub fn default_shell() -> Option<String> {
    find_pwsh()
        .or_else(find_windows_powershell)
        .or_else(find_cmd)
        .map(|p| clean_path_str(&p))
}

/// 探测 PATH 中的 AI 命令行工具（只查文件，不执行）。
pub fn tools() -> Vec<Tool> {
    let path_env = std::env::var_os("PATH").unwrap_or_default();
    let pathext_env = std::env::var_os("PATHEXT").unwrap_or_default();
    tools_in(&path_env, &pathext_env)
}

/// 可测试版本：在指定的 PATH 与 PATHEXT 下查找 AI 命令行工具。
pub fn tools_in(path_env: &OsStr, pathext_env: &OsStr) -> Vec<Tool> {
    let dirs: Vec<PathBuf> = std::env::split_paths(path_env).collect();
    let exts = parse_pathext(pathext_env);
    let mut out = Vec::new();
    for &(id, name) in AI_TOOLS {
        if let Some(found) = find_in_dirs(id, &dirs, &exts) {
            out.push(Tool {
                id: id.to_string(),
                name: name.to_string(),
                path: clean_path_str(&found),
            });
        }
    }
    out
}

/// 解析要执行的程序路径；裸命令名优先按 Windows 可执行扩展名查找，避免命中 npm 的无后缀 Unix 垫片。
pub fn resolve_program(program: &str) -> PathBuf {
    let raw = Path::new(program);
    // 带路径分隔符或本身是绝对路径：直接检查或按扩展名补全
    if raw.is_absolute() || program.contains('\\') || program.contains('/') {
        if raw.is_file() {
            return raw.to_path_buf();
        }
        if raw.extension().is_none() {
            let exts = executable_exts_with_ps1();
            for ext in &exts {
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
            let candidate = dir.join(program);
            if candidate.is_file() {
                return candidate;
            }
        }
        return raw.to_path_buf();
    }

    // 裸名无扩展名：只按 PATHEXT（外加 .PS1）查找，不选无扩展名的 sh 脚本
    let exts = executable_exts_with_ps1();
    if let Some(found) = find_in_dirs(program, &dirs, &exts) {
        return found;
    }
    raw.to_path_buf()
}

pub(crate) fn clean_path_str(path: &Path) -> String {
    let s = path.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

pub(crate) fn find_pwsh() -> Option<PathBuf> {
    if let Some(p) = find_exe_in_path("pwsh.exe") {
        return Some(p);
    }
    let mut candidates = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432"] {
        if let Some(base) = std::env::var_os(var) {
            let base = PathBuf::from(base).join("PowerShell");
            for ver in ["7", "7-preview"] {
                candidates.push(base.join(ver).join("pwsh.exe"));
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("Microsoft")
                .join("PowerShell")
                .join("pwsh.exe"),
        );
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub(crate) fn find_windows_powershell() -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
        let p = PathBuf::from(root)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    find_exe_in_path("powershell.exe")
}

pub(crate) fn find_cmd() -> Option<PathBuf> {
    if let Some(comspec) = std::env::var_os("ComSpec") {
        let p = PathBuf::from(comspec);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
        let p = PathBuf::from(root).join("System32").join("cmd.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    find_exe_in_path("cmd.exe")
}

pub(crate) fn find_git_bash() -> Option<PathBuf> {
    // 1. 从 git.exe 位置反推安装根目录
    if let Some(git_exe) = find_exe_in_path("git.exe") {
        if let Some(bash) = bash_from_git_exe(&git_exe) {
            return Some(bash);
        }
    }

    // 2. 从注册表读取 Git for Windows 安装路径
    #[cfg(windows)]
    if let Some(install_root) = git_install_path_from_registry() {
        for rel in [r"bin\bash.exe", r"usr\bin\bash.exe"] {
            let candidate = install_root.join(rel);
            if candidate.is_file() && !is_system_wsl_bash(&candidate) {
                return Some(candidate);
            }
        }
    }

    // 3. 常见默认安装目录兜底
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(var) {
            for rel in [r"Git\bin\bash.exe", r"Git\usr\bin\bash.exe"] {
                let candidate = PathBuf::from(&base).join(rel);
                if candidate.is_file() && !is_system_wsl_bash(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

fn bash_from_git_exe(git_exe: &Path) -> Option<PathBuf> {
    // git.exe 通常位于 <Git>\cmd\git.exe 或 <Git>\bin\git.exe 或 <Git>\mingw64\bin\git.exe
    let mut dir = git_exe.parent();
    for _ in 0..3 {
        let Some(root) = dir else { break };
        for rel in [r"bin\bash.exe", r"usr\bin\bash.exe"] {
            let candidate = root.join(rel);
            if candidate.is_file() && !is_system_wsl_bash(&candidate) {
                return Some(candidate);
            }
        }
        dir = root.parent();
    }
    None
}

/// 排除 System32\bash.exe、SysWOW64\bash.exe、WindowsApps\bash.exe，避免误认 WSL 启动器。
pub(crate) fn is_system_wsl_bash(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('/', "\\");
    norm.contains(r"\windows\system32\bash.exe")
        || norm.contains(r"\windows\syswow64\bash.exe")
        || norm.contains(r"\windowsapps\bash.exe")
}

#[cfg(windows)]
fn git_install_path_from_registry() -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let subkeys = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\GitForWindows"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\GitForWindows"),
        (HKEY_CURRENT_USER, r"SOFTWARE\GitForWindows"),
        (HKEY_CURRENT_USER, r"SOFTWARE\WOW6432Node\GitForWindows"),
    ];
    for (hive, subkey) in subkeys {
        if let Ok(key) = RegKey::predef(hive).open_subkey(subkey) {
            if let Ok(val) = key.get_value::<String, _>("InstallPath") {
                let path = PathBuf::from(val);
                if path.is_dir() {
                    return Some(path);
                }
            }
        }
    }
    None
}

fn find_wsl_exe() -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
        let p = PathBuf::from(root).join("System32").join("wsl.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    find_exe_in_path("wsl.exe")
}

/// 探测 WSL 发行版列表：带 CREATE_NO_WINDOW 和 2 秒超时，未安装或卡住时不阻塞。
fn detect_wsl_distros() -> Vec<String> {
    let Some(wsl_exe) = find_wsl_exe() else {
        return Vec::new();
    };
    let mut cmd = Command::new(&wsl_exe);
    cmd.args(["-l", "-q"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let Ok(mut child) = cmd.spawn() else {
        return Vec::new();
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Vec::new();
    };

    // 放到独立线程读取，防止管道缓冲区满导致等待超时失效
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };

    let Some(status) = status else {
        return Vec::new();
    };
    if !status.success() {
        return Vec::new();
    }
    let Ok(bytes) = reader.join() else {
        return Vec::new();
    };
    decode_wsl_list(&bytes)
}

/// 解码 `wsl -l -q` 输出：支持 UTF-16LE（带或不带 BOM）和 UTF-8。
pub(crate) fn decode_wsl_list(bytes: &[u8]) -> Vec<String> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let text = if bytes.starts_with(&[0xFF, 0xFE]) || bytes.contains(&0) {
        let slice = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
        let units: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };

    text.lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\0' || c == '\u{FEFF}'))
        .filter(|l| !l.is_empty())
        // 避免把极端错误提示误当作发行版名称
        .filter(|l| !l.contains(' '))
        .map(ToOwned::to_owned)
        .collect()
}

pub(crate) fn find_exe_in_path(name: &str) -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_env) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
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
            ".com".to_string(),
            ".exe".to_string(),
            ".bat".to_string(),
            ".cmd".to_string(),
        ];
    }
    exts
}

fn executable_exts_with_ps1() -> Vec<String> {
    let pathext_env = std::env::var_os("PATHEXT").unwrap_or_default();
    let mut exts = parse_pathext(&pathext_env);
    if !exts.iter().any(|e| e == ".ps1") {
        exts.push(".ps1".to_string());
    }
    exts
}

fn find_in_dirs(name: &str, dirs: &[PathBuf], exts: &[String]) -> Option<PathBuf> {
    // 优先按目录顺序查找，与 Windows 命令解析顺序一致；仅匹配 PATHEXT 扩展名
    for dir in dirs {
        for ext in exts {
            let candidate = dir.join(format!("{name}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
