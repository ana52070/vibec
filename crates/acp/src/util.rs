//! 通用工具：时间、原子写、临时目录守卫、安全路径与输入校验。

use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;
use vibec_lang::tr;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 去掉 Windows `\\?\` 扩展路径前缀。
pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        if let Some(unc) = rest.strip_prefix(r"UNC\") {
            PathBuf::from(format!(r"\\{unc}"))
        } else {
            PathBuf::from(rest)
        }
    } else {
        path
    }
}

/// 规范化为正斜杠展示路径（去除 `\\?\`）。
pub fn normalize_slash(path: &Path) -> String {
    strip_verbatim(path.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/")
}

/// 先写同目录临时文件再原子替换，避免半成品损坏。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| {
        let p = path.display();
        tr!("无效路径：{p}", "Invalid path: {p}")
    })?;
    fs::create_dir_all(parent).map_err(|e| {
        let p = parent.display();
        tr!("无法创建目录 {p}：{e}", "Could not create folder {p}: {e}")
    })?;

    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("tmp");
    let tmp_path = parent.join(format!(
        ".{file_name}.tmp.{}.{nanos}.{seq}",
        std::process::id()
    ));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(tr!(
            "写入临时文件失败：{e}",
            "Could not write temp file: {e}"
        ));
    }

    let mut last_err = None;
    for _ in 0..8 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    let p = path.display();
    let detail = last_err
        .map(|e| e.to_string())
        .unwrap_or_else(|| tr!("未知错误", "unknown error"));
    Err(tr!(
        "替换文件失败（{p}）：{detail}",
        "Could not replace file ({p}): {detail}"
    ))
}

/// 在指定父目录下创建唯一临时目录（同盘，便于后续原子 rename）。
pub fn make_temp_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(parent)
        .map_err(|e| tr!("创建目录失败：{e}", "Failed to create directory: {e}"))?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..16u32 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let p = parent.join(format!(
            "{prefix}-{}-{nanos}-{seq}-{attempt}",
            std::process::id()
        ));
        if fs::create_dir(&p).is_ok() {
            return Ok(p);
        }
    }
    Err(tr!(
        "无法创建临时目录，请检查磁盘空间与权限",
        "Failed to create temporary directory; check disk space and permissions"
    ))
}

/// 临时目录守卫：Drop 时自动删除；成功换入后调用 `defuse()`。
pub struct TempDirGuard(PathBuf);

impl TempDirGuard {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn defuse(self) -> PathBuf {
        let p = self.0.clone();
        std::mem::forget(self);
        p
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 解析项目主工作区：若是 Git linked worktree 则回到主工作区，非 Git 目录直接返回原目录。
pub fn resolve_main_root(dir: &Path) -> Result<PathBuf, String> {
    if !dir.exists() {
        let p = dir.display();
        return Err(tr!(
            "项目目录不存在：{p}",
            "Project folder does not exist: {p}"
        ));
    }
    if !dir.is_dir() {
        let p = dir.display();
        return Err(tr!(
            "项目路径不是文件夹：{p}",
            "Project path is not a folder: {p}"
        ));
    }
    let abs = fs::canonicalize(dir)
        .map(strip_verbatim)
        .unwrap_or_else(|_| strip_verbatim(dir.to_path_buf()));

    let mut cmd = Command::new("git");
    cmd.args([
        "-c",
        "core.quotepath=false",
        "-C",
        &abs.to_string_lossy(),
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ])
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_EDITOR", "true")
    .env("LC_ALL", "C");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            let common_raw = s.trim();
            if !common_raw.is_empty() {
                let common = fs::canonicalize(common_raw)
                    .map(strip_verbatim)
                    .unwrap_or_else(|_| strip_verbatim(PathBuf::from(common_raw)));
                if common
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
                {
                    if let Some(parent) = common.parent() {
                        return Ok(strip_verbatim(parent.to_path_buf()));
                    }
                }
            }
        }
    }
    Ok(abs)
}

/// 校验官方清单 Agent ID：仅允许 `[a-z0-9._-]`，长度 1..=64，不以 `.` 开头、不含 `..`。
pub fn validate_registry_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 64 {
        return Err(tr!(
            "Agent 编号长度不合法：{id}",
            "Invalid agent id length: {id}"
        ));
    }
    if id.starts_with('.') || id.contains("..") {
        return Err(tr!("Agent 编号不安全：{id}", "Unsafe agent id: {id}"));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(tr!(
            "Agent 编号只能包含小写字母、数字、点、下划线和连字符：{id}",
            "Agent id may only contain lowercase letters, digits, '.', '_', and '-': {id}"
        ));
    }
    Ok(())
}

/// 校验任意 Agent ID（官方 ID 或 `custom:<slug>`）。
pub fn validate_agent_id(id: &str) -> Result<(), String> {
    if let Some(slug) = id.strip_prefix("custom:") {
        validate_registry_id(slug)
    } else {
        validate_registry_id(id)
    }
}

/// 校验版本号字符串，防止作为目录名时发生路径穿越。
pub fn validate_version(version: &str) -> Result<(), String> {
    if version.is_empty() || version.len() > 64 {
        return Err(tr!(
            "版本号长度不合法：{version}",
            "Invalid version length: {version}"
        ));
    }
    if version.starts_with('.') || version.contains("..") {
        return Err(tr!(
            "版本号包含非法片段：{version}",
            "Version contains illegal segment: {version}"
        ));
    }
    if !version
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
    {
        return Err(tr!(
            "版本号包含非法字符：{version}",
            "Version contains illegal characters: {version}"
        ));
    }
    Ok(())
}

/// 校验对话 ID，防止目录穿越。
pub fn validate_chat_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 96 || id == "." || id == ".." {
        return Err(tr!("对话编号不合法：{id}", "Invalid chat id: {id}"));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(tr!("对话编号包含非法字符：{id}", "Invalid chat id: {id}"));
    }
    Ok(())
}

/// 校验下载地址或链接必须是合法 `https://` URL。
pub fn validate_https_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(tr!(
            "地址为空或包含非法字符",
            "URL is empty or contains invalid characters"
        ));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| tr!("地址格式无效：{trimmed}", "Invalid URL format: {trimmed}"))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err(tr!(
            "出于安全考虑，只允许 https:// 地址：{trimmed}",
            "For security reasons, only https:// URLs are allowed: {trimmed}"
        ));
    }
    Ok(parsed)
}

/// 校验环境变量名/值列表。
pub fn validate_env_pairs(env: &[(String, String)]) -> Result<(), String> {
    for (k, v) in env {
        let key = k.trim();
        if key.is_empty()
            || key.contains('=')
            || key.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n')
        {
            return Err(tr!(
                "环境变量名不合法：{k}",
                "Invalid environment variable name: {k}"
            ));
        }
        if v.bytes().any(|b| b == 0) {
            return Err(tr!(
                "环境变量 {key} 的值包含非法空字符",
                "Environment variable {key} contains a NUL byte"
            ));
        }
    }
    Ok(())
}

/// 校验并规范化相对路径（禁止空、控制字符、绝对路径、盘符、`..`）。
pub fn sanitize_rel_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.bytes().any(|b| b == 0 || b < 0x20) {
        return Err(tr!(
            "路径为空或包含非法控制字符：{raw}",
            "Path is empty or contains invalid control characters: {raw}"
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || raw.contains(':') {
        return Err(tr!(
            "路径必须是相对路径，不能带盘符或根目录：{raw}",
            "Path must be relative with no drive letter or root prefix: {raw}"
        ));
    }
    let normalized = raw.replace('\\', "/");
    let mut out = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(c) => out.push(c),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(tr!(
                    "路径不允许包含越界片段：{raw}",
                    "Path must not contain traversal segments: {raw}"
                ));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(tr!("相对路径不能为空：{raw}", "Relative path is empty"));
    }
    Ok(out)
}

/// 校验压缩包条目相对路径：目录本身（如 `./`）返回 `Ok(None)`，越界立即报错。
pub fn sanitize_archive_rel_path(name: &str) -> Result<Option<PathBuf>, String> {
    if name.bytes().any(|b| b == 0) {
        return Err(tr!(
            "压缩包路径包含非法空字符",
            "Archive entry path contains NUL byte"
        ));
    }
    if name.starts_with('/') || name.starts_with('\\') || name.contains(':') {
        return Err(tr!(
            "压缩包包含非法绝对路径：{name}",
            "Archive contains illegal absolute path: {name}"
        ));
    }
    let normalized = name.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut out = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(c) => out.push(c),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(tr!(
                    "压缩包包含越界路径：{name}",
                    "Archive contains path traversal entry: {name}"
                ));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Ok(None);
    }
    Ok(Some(out))
}

/// Windows 下同时检测符号链接和重解析点（如目录联接 junction）。
pub fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// 安全拼接目录内文件：逐段禁止符号链接/联接，`canonicalize` 后仍须在 `dir` 内且为普通文件。
pub fn safe_join_inside(dir: &Path, rel: &str) -> Result<PathBuf, String> {
    let clean_rel = sanitize_rel_path(rel)?;
    let root_meta = fs::symlink_metadata(dir)
        .map_err(|e| tr!("无法访问目录：{e}", "Failed to access directory: {e}"))?;
    if is_symlink_or_reparse(&root_meta) {
        return Err(tr!(
            "根目录不能是符号链接或联接",
            "Root directory must not be a symlink or junction"
        ));
    }
    let canon_root = fs::canonicalize(dir)
        .map_err(|e| tr!("无法解析目录：{e}", "Failed to canonicalize directory: {e}"))?;

    let mut cur = dir.to_path_buf();
    for comp in clean_rel.components() {
        if let Component::Normal(seg) = comp {
            cur.push(seg);
            let meta = fs::symlink_metadata(&cur).map_err(|_| {
                tr!(
                    "找不到目标文件：{rel}",
                    "Referenced file does not exist: {rel}"
                )
            })?;
            if is_symlink_or_reparse(&meta) {
                return Err(tr!(
                    "目标路径不能包含符号链接或联接：{rel}",
                    "Path must not traverse symlinks or junctions: {rel}"
                ));
            }
        }
    }
    if !cur.is_file() {
        return Err(tr!(
            "目标路径不是普通文件：{rel}",
            "Target path is not a regular file: {rel}"
        ));
    }
    let canon_target = fs::canonicalize(&cur)
        .map_err(|_| tr!("无法解析目标文件：{rel}", "Failed to resolve file: {rel}"))?;
    if !canon_target.starts_with(&canon_root) {
        return Err(tr!(
            "目标文件超出了允许目录：{rel}",
            "Target file escapes the allowed directory: {rel}"
        ));
    }
    Ok(strip_verbatim(canon_target))
}

/// 按 UTF-8 字符边界截断字符串。
pub fn truncate_utf8(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    &input[..end]
}

/// 根据名称生成用于 `custom:<slug>` 的安全短名。
pub fn slugify_id(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches(['-', '.', '_']).to_string();
    let limited: String = trimmed.chars().take(40).collect();
    if limited.is_empty() {
        "agent".to_string()
    } else {
        limited
    }
}

/// 字节数组转小写十六进制字符串。
pub fn bytes_to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// 计算字节数组的 SHA-256 小写十六进制摘要。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    bytes_to_lower_hex(&hasher.finalize())
}

/// 读取当前 Git 分支名；不是仓库、游离 HEAD 或调用失败时一律返回空串（不能阻断发消息）。
/// 注：`vibec_flow::git` 为私有模块未导出 `current_branch`，这里沿用同一组 git 参数。
pub fn current_branch(dir: &Path) -> String {
    let mut cmd = Command::new("git");
    cmd.args([
        "-c",
        "core.quotepath=false",
        "-C",
        &dir.to_string_lossy(),
        "symbolic-ref",
        "--short",
        "-q",
        "HEAD",
    ])
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_EDITOR", "true")
    .env("LC_ALL", "C");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let Ok(out) = cmd.output() else {
        return String::new();
    };
    if !out.status.success() {
        return String::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches(&['\r', '\n'][..])
        .to_string()
}

/// 规范化目录路径用于跨平台比较（Windows 不区分大小写与斜杠方向，忽略尾部多余斜杠）。
pub fn paths_same_dir(a: &str, b: &str) -> bool {
    let na = normalize_dir_for_cmp(a);
    let nb = normalize_dir_for_cmp(b);
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if cfg!(windows) {
        na.eq_ignore_ascii_case(&nb)
    } else {
        na == nb
    }
}

fn normalize_dir_for_cmp(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/UNC/") {
        s = format!("//{rest}");
    } else if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_string();
    }
    // 有的工具从网址里截出来，写成 `/D:/x`
    let b = s.as_bytes();
    if b.len() > 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        s.remove(0);
    }
    while s.len() > 1 && s.ends_with('/') {
        // 保留 Windows 盘符根 `C:/`
        if s.len() == 3 && s.as_bytes()[1] == b':' {
            break;
        }
        s.pop();
    }
    s
}

/// 纯 Rust 解析 ISO-8601 / RFC3339 时间戳为 Unix 毫秒。
pub fn parse_iso8601_ms(input: &str) -> Option<i64> {
    let s = input.trim();
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let year = parse_ascii_uint(&s[0..4])? as i64;
    if b[4] != b'-' {
        return None;
    }
    let month = parse_ascii_uint(&s[5..7])? as u32;
    if b[7] != b'-' {
        return None;
    }
    let day = parse_ascii_uint(&s[8..10])? as u32;
    if !matches!(b[10], b'T' | b't' | b' ') {
        return None;
    }
    let hour = parse_ascii_uint(&s[11..13])? as i64;
    if b[13] != b':' {
        return None;
    }
    let min = parse_ascii_uint(&s[14..16])? as i64;
    if b[16] != b':' {
        return None;
    }
    let sec = parse_ascii_uint(&s[17..19])? as i64;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || day > days_in_month(year, month) {
        return None;
    }
    if !(0..=23).contains(&hour) || !(0..=59).contains(&min) || !(0..=60).contains(&sec) {
        return None;
    }

    let mut pos = 19usize;
    let mut frac_ms: i64 = 0;
    if pos < b.len() && b[pos] == b'.' {
        pos += 1;
        let start = pos;
        while pos < b.len() && b[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == start {
            return None;
        }
        let frac = &b[start..pos];
        // 取前 3 位补零作为毫秒，多余精度截断
        for i in 0..3 {
            let d = if i < frac.len() {
                (frac[i] - b'0') as i64
            } else {
                0
            };
            frac_ms = frac_ms * 10 + d;
        }
    }

    let tz_offset_secs: i64 = if pos == b.len() {
        0
    } else if matches!(b[pos], b'Z' | b'z') {
        if pos + 1 != b.len() {
            return None;
        }
        0
    } else if matches!(b[pos], b'+' | b'-') {
        let sign = if b[pos] == b'+' { 1i64 } else { -1i64 };
        let tz = &s[pos + 1..];
        let (tz_h, tz_m) = if tz.len() == 5 && tz.as_bytes()[2] == b':' {
            (
                parse_ascii_uint(&tz[0..2])? as i64,
                parse_ascii_uint(&tz[3..5])? as i64,
            )
        } else if tz.len() == 4 {
            (
                parse_ascii_uint(&tz[0..2])? as i64,
                parse_ascii_uint(&tz[2..4])? as i64,
            )
        } else {
            return None;
        };
        if tz_h > 23 || tz_m > 59 {
            return None;
        }
        sign * (tz_h * 3600 + tz_m * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month as i64, day as i64);
    let secs = days
        .checked_mul(86_400)?
        .checked_add(hour * 3600 + min * 60 + sec)?
        .checked_sub(tz_offset_secs)?;
    secs.checked_mul(1000)?.checked_add(frac_ms)
}

fn parse_ascii_uint(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u64>().ok()
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Howard Hinnant 算法：将公历日期转换为距 1970-01-01 的天数。
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso8601_variants() {
        assert_eq!(parse_iso8601_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso8601_ms("2024-02-29T12:34:56.789Z"),
            Some(1_709_210_096_789)
        );
        assert_eq!(
            parse_iso8601_ms("2024-02-29T20:34:56.7+08:00"),
            Some(1_709_210_096_700)
        );
        assert_eq!(
            parse_iso8601_ms("2024-02-29 07:34:56-0500"),
            Some(1_709_210_096_000)
        );
        assert_eq!(parse_iso8601_ms("2023-02-29T00:00:00Z"), None);
        assert_eq!(parse_iso8601_ms("not-a-date"), None);
    }

    #[test]
    fn compares_dirs_normalizing_slashes_and_case() {
        if cfg!(windows) {
            assert!(paths_same_dir(r"D:\Proj\Demo\", "d:/proj/demo"));
            assert!(paths_same_dir(r"\\?\D:\Proj\Demo", "D:/Proj/Demo/"));
            assert!(paths_same_dir("/D:/Proj/Demo", r"D:\Proj\Demo"));
            assert!(!paths_same_dir(r"D:\Proj\Demo", r"D:\Proj\Other"));
        } else {
            assert!(paths_same_dir("/tmp/demo/", "/tmp/demo"));
            assert!(!paths_same_dir("/tmp/demo", "/tmp/other"));
        }
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
