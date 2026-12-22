use std::fs;
use std::path::{Component, Path, PathBuf};
use vibec_lang::tr;

pub(crate) fn ensure_dir(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        let p = dir.display();
        return Err(tr!(
            "目录不存在或不是文件夹：{p}",
            "Directory does not exist or is not a folder: {p}"
        ));
    }
    Ok(())
}

pub(crate) fn io_write_err(e: &std::io::Error, target: &str) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        tr!(
            "目录或文件只读，没有写入权限（{target}）。请检查权限或取消只读属性后重试。",
            "No write permission for {target} (it may be read-only). Check permissions and try again."
        )
    } else {
        tr!("{target}：{e}", "{target}: {e}")
    }
}

/// 校验来自前端或 JSON 的相对路径：拒绝空串、NUL、绝对路径、盘符和 `..`，返回正斜杠规范路径。
pub fn validate_rel_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err(tr!("路径不能为空", "Path cannot be empty"));
    }
    if raw.contains('\0') {
        return Err(tr!(
            "路径包含非法字符：{raw}",
            "Path contains an invalid character: {raw}"
        ));
    }
    let bytes = raw.as_bytes();
    if bytes[0] == b'/' || bytes[0] == b'\\' {
        return Err(tr!(
            "不允许使用绝对路径：{raw}",
            "Absolute paths are not allowed: {raw}"
        ));
    }
    if bytes.len() >= 2 && bytes[1] == b':' {
        return Err(tr!(
            "不允许使用盘符路径：{raw}",
            "Drive-letter paths are not allowed: {raw}"
        ));
    }
    for comp in Path::new(raw).components() {
        match comp {
            Component::Prefix(_) | Component::RootDir => {
                return Err(tr!(
                    "不允许使用绝对路径或盘符路径：{raw}",
                    "Absolute or drive-letter paths are not allowed: {raw}"
                ));
            }
            Component::ParentDir => {
                return Err(tr!(
                    "不允许使用上级目录 .. ：{raw}",
                    "Parent directory segments (..) are not allowed: {raw}"
                ));
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }
    let mut parts = Vec::new();
    for seg in raw.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(tr!(
                "不允许使用上级目录 .. ：{raw}",
                "Parent directory segments (..) are not allowed: {raw}"
            ));
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err(tr!("路径不能为空：{raw}", "Path cannot be empty: {raw}"));
    }
    Ok(parts.join("/"))
}

/// 严格校验相对路径：在 `validate_rel_path` 基础上额外拒绝 `.` 段、Windows 非法字符、
/// 控制字符、结尾的点或空格以及 Windows 保留设备名。
pub(crate) fn validate_safe_rel_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err(tr!("路径不能为空", "Path cannot be empty"));
    }
    if raw.contains('\0') {
        return Err(tr!(
            "路径包含非法字符：{raw}",
            "Path contains an invalid character: {raw}"
        ));
    }
    for seg in raw.split(['/', '\\']) {
        if seg == "." {
            return Err(tr!(
                "不允许使用当前目录段 . ：{raw}",
                "Current directory segments (.) are not allowed: {raw}"
            ));
        }
        if seg == ".." {
            return Err(tr!(
                "不允许使用上级目录 .. ：{raw}",
                "Parent directory segments (..) are not allowed: {raw}"
            ));
        }
    }
    let norm = validate_rel_path(raw)?;
    for seg in norm.split('/') {
        if seg
            .chars()
            .any(|c| (c as u32) < 0x20 || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        {
            return Err(tr!(
                "文件名包含非法字符：{seg}",
                "File name contains an invalid character: {seg}"
            ));
        }
        if seg.ends_with('.') || seg.ends_with(' ') {
            return Err(tr!(
                "文件名不能以点或空格结尾：{seg}",
                "File name cannot end with a dot or space: {seg}"
            ));
        }
        let stem = seg.split('.').next().unwrap_or("").trim_end();
        if is_windows_reserved_name(stem) {
            return Err(tr!(
                "文件名不能使用 Windows 保留名：{seg}",
                "File name uses a reserved Windows name: {seg}"
            ));
        }
    }
    Ok(norm)
}

/// 校验可修改/可操作的文件或目录路径：额外禁止 `.git` 和 `.vibec` 目录本身及其内容（大小写不敏感）。
pub(crate) fn validate_mutable_path(raw: &str) -> Result<String, String> {
    let rel = validate_safe_rel_path(raw)?;
    if is_protected_path(&rel) {
        return Err(tr!(
            "不允许操作 .git 或 .vibec 目录及其内部文件：{rel}",
            "Modifying .git or .vibec files is not allowed: {rel}"
        ));
    }
    Ok(rel)
}

fn is_windows_reserved_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// 在工作目录 `root` 下安全解析 `rel`，逐段检查符号链接/junction，阻止逃逸到仓库之外。
pub fn resolve_safe_dir_file(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let canon_root = fs::canonicalize(root).map_err(|e| {
        let dir = root.display();
        tr!(
            "无法解析目录 {dir}：{e}",
            "Could not resolve directory {dir}: {e}"
        )
    })?;
    let mut cur = root.to_path_buf();

    for seg in rel.split('/') {
        if seg.is_empty() {
            continue;
        }
        cur.push(seg);
        match fs::symlink_metadata(&cur) {
            Ok(_) => {
                let canon_cur = fs::canonicalize(&cur).map_err(|e| {
                    tr!(
                        "路径包含无效或不可解析的符号链接（{rel}）：{e}",
                        "Path contains a broken or unreadable symlink ({rel}): {e}"
                    )
                })?;
                if !canon_cur.starts_with(&canon_root) {
                    return Err(tr!(
                        "路径越界，指向了仓库之外：{rel}",
                        "Path escapes the repository folder: {rel}"
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // 该段尚不存在；后续拼上剩余路径段即可（父链已逐段确认未越界）。
                let mut full = root.to_path_buf();
                for s in rel.split('/') {
                    if !s.is_empty() {
                        full.push(s);
                    }
                }
                return Ok(full);
            }
            Err(e) => {
                return Err(tr!(
                    "检查路径失败（{rel}）：{e}",
                    "Could not inspect path ({rel}): {e}"
                ));
            }
        }
    }
    Ok(cur)
}

pub(crate) fn join_rel(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    for seg in rel.split('/') {
        if !seg.is_empty() {
            p.push(seg);
        }
    }
    p
}

pub(crate) fn is_symlink_or_junction(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        let attrs = meta.file_attributes();
        if (attrs & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT))
            == (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
        {
            return true;
        }
    }
    false
}

/// 清理 Windows `\\?\` 前缀并统一为正斜杠。
pub fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    let clean = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!("//{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.into_owned()
    };
    clean.replace('\\', "/")
}

pub fn is_vibec_path(rel: &str) -> bool {
    rel == ".vibec" || rel.starts_with(".vibec/")
}

/// 是不是别人写的库。清单有条数上限，自己的代码要排在它们前面，才不会被挤掉。
pub(crate) fn is_vendor_path(rel: &str) -> bool {
    let Some((dirs, _)) = rel.rsplit_once('/') else {
        return false;
    };
    dirs.split('/').any(|d| {
        let d: String = d
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        d.starts_with("3rdpart")
            || d.starts_with("thirdpart")
            || matches!(
                d.as_str(),
                "vendor"
                    | "vendors"
                    | "vendored"
                    | "external"
                    | "externals"
                    | "extern"
                    | "deps"
                    | "submodules"
            )
    })
}

pub(crate) fn is_git_meta_path(rel: &str) -> bool {
    rel.split('/').any(|seg| seg.eq_ignore_ascii_case(".git"))
}

pub(crate) fn is_protected_path(rel: &str) -> bool {
    rel.split('/')
        .any(|seg| seg.eq_ignore_ascii_case(".git") || seg.eq_ignore_ascii_case(".vibec"))
}
