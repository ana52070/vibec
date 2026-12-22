use crate::path;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use vibec_lang::tr;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub raw_args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub creation_flags: u32,
    pub stdio_null: bool,
}

pub fn reveal(root: &Path, rel_raw: &str) -> Result<(), String> {
    let (target, select) = resolve_reveal_target(root, rel_raw)?;
    let spec = build_reveal_spec(&target, select)?;
    spawn_detached(&spec)
}

pub fn terminal(root: &Path, rel_raw: &str) -> Result<(), String> {
    let dir = resolve_terminal_dir(root, rel_raw)?;
    let wt_spec = build_terminal_spec(&dir, true)?;
    match spawn_detached_raw(&wt_spec) {
        Ok(()) => Ok(()),
        Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::NotFound => {
            let cmd_spec = build_terminal_spec(&dir, false)?;
            spawn_detached(&cmd_spec)
        }
        Err(e) => {
            let prog = &wt_spec.program;
            Err(tr!(
                "打开终端失败（{prog}）：{e}",
                "Could not open terminal ({prog}): {e}"
            ))
        }
    }
}

pub(crate) fn resolve_reveal_target(root: &Path, rel_raw: &str) -> Result<(PathBuf, bool), String> {
    path::ensure_dir(root)?;
    if rel_raw.is_empty() {
        let canon = fs::canonicalize(root).map_err(|e| {
            let dir = root.display();
            tr!(
                "无法解析目录 {dir}：{e}",
                "Could not resolve directory {dir}: {e}"
            )
        })?;
        return Ok((canon, false));
    }
    let rel = path::validate_mutable_path(rel_raw)?;
    let full = path::resolve_safe_dir_file(root, &rel)?;
    fs::symlink_metadata(&full).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            tr!("目标不存在：{rel}", "Target does not exist: {rel}")
        } else {
            tr!("检查目标失败（{rel}）：{e}", "Could not inspect {rel}: {e}")
        }
    })?;
    let canon = fs::canonicalize(&full)
        .map_err(|e| tr!("无法解析路径（{rel}）：{e}", "Could not resolve {rel}: {e}"))?;
    Ok((canon, true))
}

pub(crate) fn resolve_terminal_dir(root: &Path, rel_raw: &str) -> Result<PathBuf, String> {
    path::ensure_dir(root)?;
    if rel_raw.is_empty() {
        return fs::canonicalize(root).map_err(|e| {
            let dir = root.display();
            tr!(
                "无法解析目录 {dir}：{e}",
                "Could not resolve directory {dir}: {e}"
            )
        });
    }
    let rel = path::validate_mutable_path(rel_raw)?;
    let full = path::resolve_safe_dir_file(root, &rel)?;
    let meta = fs::symlink_metadata(&full).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            tr!("目标不存在：{rel}", "Target does not exist: {rel}")
        } else {
            tr!("检查目标失败（{rel}）：{e}", "Could not inspect {rel}: {e}")
        }
    })?;
    let dir = if meta.is_dir() {
        full
    } else {
        full.parent().unwrap_or(root).to_path_buf()
    };
    fs::canonicalize(&dir).map_err(|e| {
        tr!(
            "无法解析目录（{rel}）：{e}",
            "Could not resolve folder {rel}: {e}"
        )
    })
}

pub(crate) fn clean_native_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    let stripped = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.into_owned()
    };
    #[cfg(windows)]
    {
        let mut out = stripped.replace('/', r"\");
        while out.len() > 3 && out.ends_with('\\') {
            out.pop();
        }
        out
    }
    #[cfg(not(windows))]
    {
        stripped
    }
}

pub(crate) fn build_reveal_spec(target: &Path, select: bool) -> Result<LaunchSpec, String> {
    let clean = clean_native_path(target);
    if clean.contains('\0') || clean.contains('"') {
        return Err(tr!(
            "路径包含无法传递给资源管理器的字符：{clean}",
            "Path contains characters that cannot be passed to the file manager: {clean}"
        ));
    }

    #[cfg(windows)]
    {
        let raw_arg = if select {
            format!("/select,\"{clean}\"")
        } else if clean.ends_with('\\') {
            clean
        } else {
            format!("\"{clean}\"")
        };
        Ok(LaunchSpec {
            program: "explorer.exe".to_string(),
            args: Vec::new(),
            raw_args: vec![raw_arg],
            cwd: None,
            creation_flags: 0,
            stdio_null: true,
        })
    }

    #[cfg(target_os = "macos")]
    {
        let mut args = Vec::new();
        if select {
            args.push("-R".to_string());
        }
        args.push(clean);
        Ok(LaunchSpec {
            program: "open".to_string(),
            args,
            raw_args: Vec::new(),
            cwd: None,
            creation_flags: 0,
            stdio_null: true,
        })
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let dir = if select {
            target.parent().unwrap_or(target)
        } else {
            target
        };
        Ok(LaunchSpec {
            program: "xdg-open".to_string(),
            args: vec![clean_native_path(dir)],
            raw_args: Vec::new(),
            cwd: None,
            creation_flags: 0,
            stdio_null: true,
        })
    }
}

pub(crate) fn build_terminal_spec(dir: &Path, use_wt: bool) -> Result<LaunchSpec, String> {
    let clean = clean_native_path(dir);
    if clean.contains('\0') {
        return Err(tr!(
            "路径包含非法字符：{clean}",
            "Path contains an invalid character: {clean}"
        ));
    }

    #[cfg(windows)]
    {
        if use_wt {
            Ok(LaunchSpec {
                program: "wt.exe".to_string(),
                args: vec!["-d".to_string(), clean.clone()],
                raw_args: Vec::new(),
                cwd: Some(PathBuf::from(clean)),
                creation_flags: 0,
                stdio_null: true,
            })
        } else {
            Ok(LaunchSpec {
                program: "cmd.exe".to_string(),
                args: Vec::new(),
                raw_args: Vec::new(),
                cwd: Some(PathBuf::from(clean)),
                creation_flags: CREATE_NEW_CONSOLE,
                stdio_null: false,
            })
        }
    }

    #[cfg(not(windows))]
    {
        let _ = use_wt;
        Ok(LaunchSpec {
            program: "sh".to_string(),
            args: Vec::new(),
            raw_args: Vec::new(),
            cwd: Some(PathBuf::from(clean)),
            creation_flags: 0,
            stdio_null: false,
        })
    }
}

fn spawn_detached(spec: &LaunchSpec) -> Result<(), String> {
    spawn_detached_raw(spec).map_err(|e| {
        let prog = &spec.program;
        tr!("启动 {prog} 失败：{e}", "Could not start {prog}: {e}")
    })
}

fn spawn_detached_raw(spec: &LaunchSpec) -> io::Result<()> {
    let mut cmd = Command::new(&spec.program);
    for arg in &spec.args {
        cmd.arg(arg);
    }
    #[cfg(windows)]
    {
        for raw in &spec.raw_args {
            cmd.raw_arg(raw);
        }
        if spec.creation_flags != 0 {
            cmd.creation_flags(spec.creation_flags);
        }
    }
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    if spec.stdio_null {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }
    let _child = cmd.spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(windows)]
    #[test]
    fn reveal_and_terminal_specs_handle_spaces_chinese_commas_and_verbatim() {
        let p = Path::new(r"\\?\D:\中文 目录\a, b\file,1.txt");
        let sel = build_reveal_spec(p, true).unwrap();
        assert_eq!(sel.program, "explorer.exe");
        assert!(sel.args.is_empty());
        assert_eq!(
            sel.raw_args,
            vec![r#"/select,"D:\中文 目录\a, b\file,1.txt""#]
        );
        assert!(sel.stdio_null);

        let root_open = build_reveal_spec(Path::new(r"\\?\D:\中文 目录\a, b\"), false).unwrap();
        assert_eq!(root_open.raw_args, vec![r#""D:\中文 目录\a, b""#]);

        let drive_root = build_reveal_spec(Path::new(r"\\?\D:\"), false).unwrap();
        assert_eq!(drive_root.raw_args, vec![r"D:\"]);

        let wt = build_terminal_spec(Path::new(r"\\?\D:\中文 目录\a, b"), true).unwrap();
        assert_eq!(wt.program, "wt.exe");
        assert_eq!(wt.args, vec!["-d", r"D:\中文 目录\a, b"]);
        assert_eq!(wt.cwd, Some(PathBuf::from(r"D:\中文 目录\a, b")));
        assert_eq!(wt.creation_flags, 0);
        assert!(wt.stdio_null);

        let cmd = build_terminal_spec(Path::new(r"\\?\D:\中文 目录\a, b"), false).unwrap();
        assert_eq!(cmd.program, "cmd.exe");
        assert!(cmd.args.is_empty());
        assert!(cmd.raw_args.is_empty());
        assert_eq!(cmd.cwd, Some(PathBuf::from(r"D:\中文 目录\a, b")));
        assert_eq!(cmd.creation_flags, CREATE_NEW_CONSOLE);
        assert!(!cmd.stdio_null);
    }

    #[test]
    fn reveal_rejects_quote_and_nul() {
        assert!(build_reveal_spec(Path::new("a\"b.txt"), true).is_err());
        assert!(build_reveal_spec(Path::new("a\0b.txt"), true).is_err());
        assert!(build_terminal_spec(Path::new("a\0b"), true).is_err());
    }

    #[test]
    fn resolve_terminal_dir_uses_parent_for_file_and_self_for_dir() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("vibec_shell_test_{nanos}"));
        let sub = tmp.join("中文, 目录");
        fs::create_dir_all(&sub).unwrap();
        let file = sub.join("测试, 文件.txt");
        fs::write(&file, "hi").unwrap();

        let root_resolved = resolve_terminal_dir(&tmp, "").unwrap();
        assert_eq!(root_resolved, fs::canonicalize(&tmp).unwrap());

        let dir_resolved = resolve_terminal_dir(&tmp, "中文, 目录").unwrap();
        assert_eq!(dir_resolved, fs::canonicalize(&sub).unwrap());

        let file_resolved = resolve_terminal_dir(&tmp, "中文, 目录/测试, 文件.txt").unwrap();
        assert_eq!(file_resolved, fs::canonicalize(&sub).unwrap());

        let (rev_root, rev_root_sel) = resolve_reveal_target(&tmp, "").unwrap();
        assert_eq!(rev_root, fs::canonicalize(&tmp).unwrap());
        assert!(!rev_root_sel);

        let (rev_file, rev_file_sel) =
            resolve_reveal_target(&tmp, "中文, 目录/测试, 文件.txt").unwrap();
        assert_eq!(rev_file, fs::canonicalize(&file).unwrap());
        assert!(rev_file_sel);

        let _ = fs::remove_dir_all(&tmp);
    }
}
