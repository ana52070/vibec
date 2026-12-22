//! 只读解析 `~/.ssh/config`、管理保存的 SSH 连接（ssh.json）并安全构造 ssh.exe 参数。

use crate::detect::{clean_path_str, find_exe_in_path};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_INCLUDE_DEPTH: usize = 8;

/// 从 `~/.ssh/config` 解析出的主机条目（只读，不读取私钥内容）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SshHost {
    pub alias: String,
    pub host: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub key: Option<String>,
}

/// 用户保存的 SSH 连接配置（不含密码）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Conn {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub dir: Option<String>,
    #[serde(default)]
    pub start: Option<String>,
}

/// 打开 SSH 终端时的目标：配置别名或保存的连接二选一。
#[derive(Debug, Clone, Deserialize)]
pub struct SshTarget {
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub conn: Option<Conn>,
}

#[derive(Debug, Clone, Default)]
struct HostBlock {
    patterns: Vec<String>,
    host: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    key: Option<String>,
}

/// 只读解析本机 `~/.ssh/config`。
pub fn ssh_hosts() -> Vec<SshHost> {
    let Some(ssh_dir) = user_ssh_dir() else {
        return Vec::new();
    };
    let config = ssh_dir.join("config");
    if !config.is_file() {
        return Vec::new();
    }
    parse_ssh_config_file(&config, &ssh_dir)
}

/// 可测试版本：解析指定路径的 SSH 配置文件，支持 Include 相对路径与通配符。
pub fn parse_ssh_config_file(config_path: &Path, ssh_dir: &Path) -> Vec<SshHost> {
    let mut blocks = Vec::new();
    let mut visited = HashSet::new();
    parse_file_recursive(config_path, ssh_dir, 0, &mut visited, &mut blocks);

    // 收集所有非通配符、非否定的具体别名（按首次出现顺序）
    let mut aliases: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for block in &blocks {
        for pat in &block.patterns {
            if is_concrete_alias(pat) {
                let key = pat.to_ascii_lowercase();
                if seen.insert(key) {
                    aliases.push(pat.clone());
                }
            }
        }
    }

    // OpenSSH 语义：对每个具体别名，按配置顺序采用第一个匹配块里的字段
    let mut out = Vec::new();
    for alias in aliases {
        let mut host = None;
        let mut user = None;
        let mut port = None;
        let mut key = None;
        for block in &blocks {
            if matches_host_patterns(&alias, &block.patterns) {
                if host.is_none() {
                    host.clone_from(&block.host);
                }
                if user.is_none() {
                    user.clone_from(&block.user);
                }
                if port.is_none() {
                    port = block.port;
                }
                if key.is_none() {
                    key.clone_from(&block.key);
                }
            }
        }
        out.push(SshHost {
            host: host.unwrap_or_else(|| alias.clone()),
            alias,
            user,
            port,
            key,
        });
    }
    out
}

fn parse_file_recursive(
    path: &Path,
    ssh_dir: &Path,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
    blocks: &mut Vec<HostBlock>,
) {
    if depth > MAX_INCLUDE_DEPTH {
        return;
    }
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !visited.insert(canon) {
        return;
    }
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };

    let mut current: Option<HostBlock> = None;
    let mut in_match = false;

    for raw_line in content.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = split_kv(line) else {
            continue;
        };
        let key_lower = key.to_ascii_lowercase();

        match key_lower.as_str() {
            "include" => {
                // Include 出现在 Host 块前或块中都展开为独立的块顺序
                if let Some(block) = current.take() {
                    blocks.push(block);
                }
                in_match = false;
                for pat in split_tokens(value) {
                    let expanded = expand_include_pattern(&pat, ssh_dir);
                    for inc_path in expanded {
                        parse_file_recursive(&inc_path, ssh_dir, depth + 1, visited, blocks);
                    }
                }
            }
            "host" => {
                if let Some(block) = current.take() {
                    blocks.push(block);
                }
                in_match = false;
                let patterns = split_tokens(value);
                if !patterns.is_empty() {
                    current = Some(HostBlock {
                        patterns,
                        ..Default::default()
                    });
                }
            }
            "match" => {
                if let Some(block) = current.take() {
                    blocks.push(block);
                }
                in_match = true;
            }
            _ if in_match => {
                // 暂不把 Match 块里的参数混入全局或具体 Host
            }
            "hostname" => {
                let target = current.get_or_insert_with(|| HostBlock {
                    patterns: vec!["*".to_string()],
                    ..Default::default()
                });
                if target.host.is_none() {
                    let v = unquote(value);
                    if !v.is_empty() {
                        target.host = Some(v);
                    }
                }
            }
            "user" => {
                let target = current.get_or_insert_with(|| HostBlock {
                    patterns: vec!["*".to_string()],
                    ..Default::default()
                });
                if target.user.is_none() {
                    let v = unquote(value);
                    if !v.is_empty() {
                        target.user = Some(v);
                    }
                }
            }
            "port" => {
                let target = current.get_or_insert_with(|| HostBlock {
                    patterns: vec!["*".to_string()],
                    ..Default::default()
                });
                if target.port.is_none() {
                    if let Ok(p) = unquote(value).parse::<u16>() {
                        if p > 0 {
                            target.port = Some(p);
                        }
                    }
                }
            }
            "identityfile" => {
                let target = current.get_or_insert_with(|| HostBlock {
                    patterns: vec!["*".to_string()],
                    ..Default::default()
                });
                if target.key.is_none() {
                    let v = unquote(value);
                    if !v.is_empty() {
                        target.key = Some(v);
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(block) = current {
        blocks.push(block);
    }
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == '#' && !in_quotes {
            return &line[..idx];
        }
    }
    line
}

/// 拆分 `Key Value` 或 `Key=Value` 或 `Key = Value`。
fn split_kv(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let sep = trimmed.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = trimmed[..sep].trim();
    let mut rest = trimmed[sep..].trim_start();
    if let Some(after_eq) = rest.strip_prefix('=') {
        rest = after_eq.trim_start();
    }
    if key.is_empty() || rest.is_empty() {
        return None;
    }
    Some((key, rest))
}

fn split_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in input.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn is_concrete_alias(pat: &str) -> bool {
    !pat.is_empty() && !pat.starts_with('!') && !pat.contains('*') && !pat.contains('?')
}

fn matches_host_patterns(alias: &str, patterns: &[String]) -> bool {
    let mut matched = false;
    let alias_lower = alias.to_ascii_lowercase();
    for pat in patterns {
        if let Some(neg) = pat.strip_prefix('!') {
            if wildcard_match(&neg.to_ascii_lowercase(), &alias_lower) {
                return false;
            }
        } else if wildcard_match(&pat.to_ascii_lowercase(), &alias_lower) {
            matched = true;
        }
    }
    matched
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn expand_include_pattern(raw: &str, ssh_dir: &Path) -> Vec<PathBuf> {
    let expanded_tilde = expand_tilde(raw);
    let normalized = expanded_tilde.replace('/', std::path::MAIN_SEPARATOR_STR);
    let path = Path::new(&normalized);
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        ssh_dir.join(path)
    };

    let abs_str = abs.to_string_lossy();
    if !abs_str.contains('*') && !abs_str.contains('?') {
        return if abs.is_file() { vec![abs] } else { Vec::new() };
    }

    // 只展开文件名通配符（覆盖 `config.d/*`、`conf.d/*.conf` 等常见写法）
    let Some(parent) = abs.parent() else {
        return Vec::new();
    };
    let Some(file_pat) = abs.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let pat_lower = file_pat.to_ascii_lowercase();
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| wildcard_match(&pat_lower, &n.to_ascii_lowercase()))
        })
        .collect();
    files.sort();
    files
}

fn expand_tilde(raw: &str) -> String {
    if raw == "~" {
        if let Some(home) = user_home_dir() {
            return clean_path_str(&home);
        }
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = user_home_dir() {
            return clean_path_str(&home.join(rest));
        }
    }
    raw.to_string()
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn user_ssh_dir() -> Option<PathBuf> {
    user_home_dir().map(|h| h.join(".ssh"))
}

/// 读取保存的 SSH 连接列表（`data_dir()/ssh.json`）。
pub fn conns() -> Vec<Conn> {
    conns_in(&vibec_lang::data_dir())
}

pub fn conns_in(data_dir: &Path) -> Vec<Conn> {
    let path = data_dir.join("ssh.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<Conn>>(&raw).unwrap_or_default()
}

/// 新增或更新保存的 SSH 连接（按 id 覆盖，原子写入）。
pub fn save_conn(conn: Conn) -> Result<Vec<Conn>, String> {
    save_conn_in(&vibec_lang::data_dir(), conn)
}

pub fn save_conn_in(data_dir: &Path, mut conn: Conn) -> Result<Vec<Conn>, String> {
    conn.id = conn.id.trim().to_string();
    conn.name = conn.name.trim().to_string();
    conn.host = conn.host.trim().to_string();
    conn.user = conn
        .user
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    conn.key = conn
        .key
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    conn.dir = conn
        .dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    conn.start = conn
        .start
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if conn.id.is_empty() {
        return Err(vibec_lang::tr!(
            "连接 id 不能为空",
            "Connection id cannot be empty"
        ));
    }
    if conn.name.is_empty() {
        conn.name.clone_from(&conn.host);
    }
    validate_ssh_host(&conn.host)?;
    if let Some(u) = &conn.user {
        validate_ssh_user(u)?;
    }
    if let Some(p) = conn.port {
        if p == 0 {
            return Err(vibec_lang::tr!(
                "端口必须是 1 到 65535 之间的整数",
                "Port must be an integer between 1 and 65535"
            ));
        }
    }
    if let Some(k) = &conn.key {
        validate_ssh_key(k)?;
    }

    let mut list = conns_in(data_dir);
    if let Some(existing) = list.iter_mut().find(|c| c.id == conn.id) {
        *existing = conn;
    } else {
        list.push(conn);
    }
    write_json_atomic(&data_dir.join("ssh.json"), &list)?;
    Ok(list)
}

/// 删除指定 id 的 SSH 连接（原子写入）。
pub fn remove_conn(id: &str) -> Result<Vec<Conn>, String> {
    remove_conn_in(&vibec_lang::data_dir(), id)
}

pub fn remove_conn_in(data_dir: &Path, id: &str) -> Result<Vec<Conn>, String> {
    let mut list = conns_in(data_dir);
    list.retain(|c| c.id != id);
    write_json_atomic(&data_dir.join("ssh.json"), &list)?;
    Ok(list)
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            vibec_lang::tr!(
                "无法创建配置目录：{e}",
                "Failed to create config directory: {e}"
            )
        })?;
    }
    let data = serde_json::to_vec_pretty(value).map_err(|e| {
        vibec_lang::tr!(
            "无法序列化 SSH 配置：{e}",
            "Failed to serialize SSH config: {e}"
        )
    })?;
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, &data).map_err(|e| {
        vibec_lang::tr!(
            "写入临时配置文件失败：{e}",
            "Failed to write temporary config file: {e}"
        )
    })?;
    // Windows 下目标文件存在时 rename 会失败，先移除或使用替代方案
    if path.exists() {
        let backup = path.with_extension("bak");
        let _ = fs::remove_file(&backup);
        fs::rename(path, &backup).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            vibec_lang::tr!(
                "更新 SSH 配置文件失败：{e}",
                "Failed to replace SSH config file: {e}"
            )
        })?;
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::rename(&backup, path);
            let _ = fs::remove_file(&tmp);
            return Err(vibec_lang::tr!(
                "更新 SSH 配置文件失败：{e}",
                "Failed to replace SSH config file: {e}"
            ));
        }
        let _ = fs::remove_file(&backup);
    } else {
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            vibec_lang::tr!(
                "保存 SSH 配置文件失败：{e}",
                "Failed to save SSH config file: {e}"
            )
        })?;
    }
    Ok(())
}

/// 根据别名或连接配置构造系统 `ssh.exe` 路径与参数列表。
pub fn build_ssh_command(target: &SshTarget) -> Result<(String, Vec<String>), String> {
    let ssh_exe = find_ssh_exe().ok_or_else(|| {
        vibec_lang::tr!(
            "本机没有找到 ssh.exe。请在 Windows「设置 → 系统 → 可选功能」中安装 OpenSSH 客户端，或安装 Git for Windows 后重试。",
            "ssh.exe was not found. Install OpenSSH Client in Windows Settings -> System -> Optional features, or install Git for Windows and try again."
        )
    })?;

    let mut args = Vec::new();
    let destination = match (&target.alias, &target.conn) {
        (Some(alias), None) => {
            let alias = alias.trim();
            validate_ssh_alias(alias)?;
            alias.to_string()
        }
        (None, Some(conn)) => {
            let host = conn.host.trim();
            validate_ssh_host(host)?;

            let mut dest = host.to_string();
            if let Some(user) = conn
                .user
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                validate_ssh_user(user)?;
                dest = format!("{user}@{host}");
            }
            if let Some(port) = conn.port {
                if port == 0 {
                    return Err(vibec_lang::tr!(
                        "SSH 端口必须是 1 到 65535 之间的整数",
                        "SSH port must be an integer between 1 and 65535"
                    ));
                }
                args.push("-p".to_string());
                args.push(port.to_string());
            }
            if let Some(key) = conn.key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                validate_ssh_key(key)?;
                args.push("-i".to_string());
                args.push(key.to_string());
            }

            let remote_cmd = build_remote_command(conn.dir.as_deref(), conn.start.as_deref());
            if let Some(rc) = remote_cmd {
                args.push("-t".to_string());
                args.push("--".to_string());
                args.push(dest);
                args.push(rc);
                return Ok((clean_path_str(&ssh_exe), args));
            }
            dest
        }
        _ => {
            return Err(vibec_lang::tr!(
                "请指定 SSH 配置别名或连接配置（二选一）",
                "Provide either an SSH config alias or a connection object"
            ));
        }
    };

    args.push("--".to_string());
    args.push(destination);
    Ok((clean_path_str(&ssh_exe), args))
}

fn find_ssh_exe() -> Option<PathBuf> {
    if let Some(p) = find_exe_in_path("ssh.exe") {
        return Some(p);
    }
    if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
        let p = PathBuf::from(root)
            .join("System32")
            .join("OpenSSH")
            .join("ssh.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    for var in ["ProgramFiles", "ProgramW6432"] {
        if let Some(base) = std::env::var_os(var) {
            let p = PathBuf::from(base)
                .join("Git")
                .join("usr")
                .join("bin")
                .join("ssh.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn validate_no_flag_ws_ctrl(value: &str, label_zh: &str, label_en: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err(vibec_lang::tr!(
            "{label_zh}不能为空",
            "{label_en} cannot be empty"
        ));
    }
    if value.starts_with('-') {
        return Err(vibec_lang::tr!(
            "{label_zh}不能以 '-' 开头",
            "{label_en} cannot start with '-'"
        ));
    }
    if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(vibec_lang::tr!(
            "{label_zh}不能包含空白或控制字符",
            "{label_en} cannot contain whitespace or control characters"
        ));
    }
    Ok(())
}

fn validate_ssh_alias(alias: &str) -> Result<(), String> {
    validate_no_flag_ws_ctrl(alias, "SSH 主机别名", "SSH host alias")?;
    if alias.contains('*') || alias.contains('?') {
        return Err(vibec_lang::tr!(
            "SSH 主机别名不能包含通配符",
            "SSH host alias cannot contain wildcards"
        ));
    }
    Ok(())
}

fn validate_ssh_host(host: &str) -> Result<(), String> {
    validate_no_flag_ws_ctrl(host, "SSH 主机地址", "SSH host")?;
    if host.contains('@') {
        return Err(vibec_lang::tr!(
            "SSH 主机地址不能包含 '@'，请把用户名填到单独的字段",
            "SSH host cannot contain '@'; put the username in the user field"
        ));
    }
    Ok(())
}

fn validate_ssh_user(user: &str) -> Result<(), String> {
    validate_no_flag_ws_ctrl(user, "SSH 用户名", "SSH user")?;
    if user.contains('@') {
        return Err(vibec_lang::tr!(
            "SSH 用户名不能包含 '@'",
            "SSH user cannot contain '@'"
        ));
    }
    Ok(())
}

fn validate_ssh_key(key: &str) -> Result<(), String> {
    if key.starts_with('-') {
        return Err(vibec_lang::tr!(
            "SSH 私钥路径不能以 '-' 开头",
            "SSH key path cannot start with '-'"
        ));
    }
    if key.chars().any(char::is_control) {
        return Err(vibec_lang::tr!(
            "SSH 私钥路径不能包含控制字符",
            "SSH key path cannot contain control characters"
        ));
    }
    Ok(())
}

/// 构造远端命令：对目录做 POSIX 单引号转义，执行完后留在登录 shell 中。
fn build_remote_command(dir: Option<&str>, start: Option<&str>) -> Option<String> {
    let dir = dir.map(str::trim).filter(|s| !s.is_empty());
    let start = start.map(str::trim).filter(|s| !s.is_empty());
    match (dir, start) {
        (None, None) => None,
        (Some(d), None) => Some(format!(
            "cd -- {} && exec \"${{SHELL:-/bin/sh}}\" -l",
            posix_single_quote(d)
        )),
        (None, Some(s)) => Some(format!("{s}; exec \"${{SHELL:-/bin/sh}}\" -l")),
        (Some(d), Some(s)) => Some(format!(
            "cd -- {} && {s}; exec \"${{SHELL:-/bin/sh}}\" -l",
            posix_single_quote(d)
        )),
    }
}

/// POSIX 单引号转义：把 `'` 转成 `'\''` 后整体包在 `'...'` 中。
pub(crate) fn posix_single_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// 按 alias 建索引，供内部测试辅助使用。
#[allow(dead_code)]
fn _hosts_map(hosts: Vec<SshHost>) -> HashMap<String, SshHost> {
    hosts.into_iter().map(|h| (h.alias.clone(), h)).collect()
}
