use std::path::{Component, Path, PathBuf};
use vibec_lang::tr;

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

/// 在工作目录 `root` 下安全解析 `rel`，阻止符号链接逃逸到仓库之外。
pub fn resolve_safe_dir_file(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let canon_root = std::fs::canonicalize(root).map_err(|e| {
        let dir = root.display();
        tr!(
            "无法解析目录 {dir}：{e}",
            "Could not resolve directory {dir}: {e}"
        )
    })?;
    let mut full = root.to_path_buf();
    for seg in rel.split('/') {
        full.push(seg);
    }

    // 逐级找最近存在的位置：避免中间目录或目标本身是悬空/越界符号链接。
    let mut probe = full.as_path();
    loop {
        match std::fs::symlink_metadata(probe) {
            Ok(_) => {
                let canon_probe = std::fs::canonicalize(probe).map_err(|e| {
                    tr!(
                        "路径包含无效或不可解析的符号链接（{rel}）：{e}",
                        "Path contains a broken or unreadable symlink ({rel}): {e}"
                    )
                })?;
                if !canon_probe.starts_with(&canon_root) {
                    return Err(tr!(
                        "路径越界，指向了仓库之外：{rel}",
                        "Path escapes the repository folder: {rel}"
                    ));
                }
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let Some(parent) = probe.parent() else {
                    break;
                };
                if parent == probe {
                    break;
                }
                probe = parent;
            }
            Err(e) => {
                return Err(tr!(
                    "检查路径失败（{rel}）：{e}",
                    "Could not inspect path ({rel}): {e}"
                ));
            }
        }
    }
    Ok(full)
}

pub fn is_vibec_path(rel: &str) -> bool {
    rel == ".vibec" || rel.starts_with(".vibec/")
}

/// 是不是别人写的库。和 vibec-files 里那份一致。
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
