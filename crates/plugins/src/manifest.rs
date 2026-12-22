//! 插件清单（plugin.json）严格校验、安全路径解析与多语言展开。

use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// 当前客户端版本，用于匹配清单中的 `vibec` semver 要求。
pub const VIBEC_VERSION: &str = "1.0.0";

/// 允许的静态权限列表。
pub const KNOWN_PERMISSIONS: &[&str] = &[
    "project.read",
    "project.write",
    "git.read",
    "canvas.read",
    "issues.read",
    "terminal",
    "clipboard.write",
];

/// 可双语的字符串字段：支持直接字符串或 `{"zh": "...", "en": "..."}`。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum LocalizedText {
    Plain(String),
    Map {
        #[serde(default)]
        zh: Option<String>,
        #[serde(default)]
        en: Option<String>,
    },
}

impl LocalizedText {
    pub fn resolve(&self) -> String {
        match self {
            Self::Plain(s) => s.clone(),
            Self::Map { zh, en } => {
                if vibec_lang::en() {
                    en.as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| zh.as_deref().filter(|s| !s.trim().is_empty()))
                        .unwrap_or("")
                        .to_string()
                } else {
                    zh.as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| en.as_deref().filter(|s| !s.trim().is_empty()))
                        .unwrap_or("")
                        .to_string()
                }
            }
        }
    }

    fn validate(&self, field: &str) -> Result<(), String> {
        match self {
            Self::Plain(s) => {
                if s.trim().is_empty() {
                    return Err(vibec_lang::tr!(
                        "字段 {field} 不能为空",
                        "Field {field} cannot be empty"
                    ));
                }
                Ok(())
            }
            Self::Map { zh, en } => {
                let has_zh = zh.as_deref().is_some_and(|s| !s.trim().is_empty());
                let has_en = en.as_deref().is_some_and(|s| !s.trim().is_empty());
                if !has_zh && !has_en {
                    return Err(vibec_lang::tr!(
                        "字段 {field} 至少需要提供 zh 或 en 文案",
                        "Field {field} must provide at least one of zh or en"
                    ));
                }
                Ok(())
            }
        }
    }
}

/// 原始清单结构（忽略不认识的顶层字段）。
#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: LocalizedText,
    pub description: LocalizedText,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub vibec: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub main: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub contributes: Contributes,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Contributes {
    #[serde(default)]
    pub panels: Vec<PanelDef>,
    #[serde(default)]
    pub commands: Vec<CommandDef>,
    #[serde(default)]
    pub settings: Vec<SettingDef>,
    #[serde(default)]
    pub themes: Vec<ThemeDef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PanelDef {
    pub id: String,
    pub title: LocalizedText,
    pub page: String,
    #[serde(rename = "where")]
    pub location: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommandDef {
    pub id: String,
    pub title: LocalizedText,
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingOptionDef {
    pub value: String,
    pub title: LocalizedText,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingDef {
    pub id: String,
    pub title: LocalizedText,
    #[serde(default)]
    pub description: Option<LocalizedText>,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Vec<SettingOptionDef>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ThemeDef {
    pub id: String,
    pub title: LocalizedText,
    pub base: String,
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
    #[serde(default)]
    pub code: BTreeMap<String, String>,
}

/// 已按当前语言展开双语字段的清单，直接返回给前端。
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub homepage: Option<String>,
    pub vibec: Option<String>,
    pub icon: Option<String>,
    pub main: Option<String>,
    pub permissions: Vec<String>,
    pub contributes: ResolvedContributes,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedContributes {
    pub panels: Vec<ResolvedPanel>,
    pub commands: Vec<ResolvedCommand>,
    pub settings: Vec<ResolvedSetting>,
    pub themes: Vec<ResolvedTheme>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedPanel {
    pub id: String,
    pub title: String,
    pub page: String,
    #[serde(rename = "where")]
    pub location: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedCommand {
    pub id: String,
    pub title: String,
    pub key: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedSettingOption {
    pub value: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedSetting {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub default: Option<Value>,
    pub options: Vec<ResolvedSettingOption>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedTheme {
    pub id: String,
    pub title: String,
    pub base: String,
    pub vars: BTreeMap<String, String>,
    pub code: BTreeMap<String, String>,
}

impl Manifest {
    pub fn resolve(&self) -> ResolvedManifest {
        ResolvedManifest {
            id: self.id.clone(),
            name: self.name.resolve(),
            description: self.description.resolve(),
            version: self.version.clone(),
            author: self.author.clone(),
            homepage: self.homepage.clone(),
            vibec: self.vibec.clone(),
            icon: self.icon.clone(),
            main: self.main.clone(),
            permissions: self.permissions.clone(),
            contributes: ResolvedContributes {
                panels: self
                    .contributes
                    .panels
                    .iter()
                    .map(|p| ResolvedPanel {
                        id: p.id.clone(),
                        title: p.title.resolve(),
                        page: p.page.clone(),
                        location: p.location.clone(),
                    })
                    .collect(),
                commands: self
                    .contributes
                    .commands
                    .iter()
                    .map(|c| ResolvedCommand {
                        id: c.id.clone(),
                        title: c.title.resolve(),
                        key: c.key.clone(),
                    })
                    .collect(),
                settings: self
                    .contributes
                    .settings
                    .iter()
                    .map(|s| ResolvedSetting {
                        id: s.id.clone(),
                        title: s.title.resolve(),
                        description: s.description.as_ref().map(LocalizedText::resolve),
                        kind: s.kind.clone(),
                        default: s.default.clone(),
                        options: s
                            .options
                            .iter()
                            .map(|o| ResolvedSettingOption {
                                value: o.value.clone(),
                                title: o.title.resolve(),
                            })
                            .collect(),
                        min: s.min,
                        max: s.max,
                    })
                    .collect(),
                themes: self
                    .contributes
                    .themes
                    .iter()
                    .map(|t| ResolvedTheme {
                        id: t.id.clone(),
                        title: t.title.resolve(),
                        base: t.base.clone(),
                        vars: t.vars.clone(),
                        code: t.code.clone(),
                    })
                    .collect(),
            },
        }
    }

    /// 返回与当前 Vibec 版本不兼容的原因；兼容则返回 None。
    pub fn compatibility_problem(&self) -> Option<String> {
        let req_str = self.vibec.as_deref()?.trim();
        if req_str.is_empty() {
            return None;
        }
        let Ok(req) = VersionReq::parse(req_str) else {
            return Some(vibec_lang::tr!(
                "字段 vibec 的版本要求无效：{req_str}",
                "Invalid version requirement in field vibec: {req_str}"
            ));
        };
        let current = Version::parse(VIBEC_VERSION).expect("VIBEC_VERSION 必须是合法 semver");
        if !req.matches(&current) {
            Some(vibec_lang::tr!(
                "不兼容当前 Vibec {cur}（插件要求 {req_str}）",
                "Incompatible with Vibec {cur} (plugin requires {req_str})",
                cur = VIBEC_VERSION
            ))
        } else {
            None
        }
    }

    /// 提取已去重的合法 `net:` 源地址。
    pub fn net_origins(&self) -> Vec<String> {
        let mut out = Vec::new();
        for perm in &self.permissions {
            if let Some(origin) = perm.strip_prefix("net:") {
                if validate_net_permission(origin).is_ok() && !out.contains(&origin.to_string()) {
                    out.push(origin.to_string());
                }
            }
        }
        out
    }
}

/// 解析并校验 plugin.json 文本（不含文件系统引用检查）。
pub fn parse_manifest(json_text: &str) -> Result<Manifest, String> {
    let manifest: Manifest = serde_json::from_str(json_text).map_err(|e| {
        vibec_lang::tr!(
            "plugin.json 解析失败：{e}",
            "Failed to parse plugin.json: {e}"
        )
    })?;
    validate_manifest_fields(&manifest)?;
    Ok(manifest)
}

/// 从插件目录读取并完整校验 plugin.json（包含文件存在性与越界/符号链接检查）。
pub fn validate_manifest_dir(dir: &Path) -> Result<Manifest, String> {
    let manifest_path = safe_join_inside(dir, "plugin.json", "plugin.json")?;
    let text = std::fs::read_to_string(&manifest_path).map_err(|e| {
        vibec_lang::tr!(
            "读取 plugin.json 失败：{e}",
            "Failed to read plugin.json: {e}"
        )
    })?;
    let manifest = parse_manifest(&text)?;
    validate_manifest_files(dir, &manifest)?;
    Ok(manifest)
}

fn validate_manifest_fields(m: &Manifest) -> Result<(), String> {
    validate_plugin_id(&m.id)?;
    m.name.validate("name")?;
    m.description.validate("description")?;

    if Version::parse(&m.version).is_err() {
        return Err(vibec_lang::tr!(
            "字段 version 不是有效的 semver 版本号：{v}",
            "Field version is not a valid semver string: {v}",
            v = m.version
        ));
    }

    if let Some(req) = m.vibec.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if VersionReq::parse(req).is_err() {
            return Err(vibec_lang::tr!(
                "字段 vibec 不是有效的 semver 范围：{req}",
                "Field vibec is not a valid semver requirement: {req}"
            ));
        }
    }

    if let Some(hp) = m
        .homepage
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !hp.starts_with("https://") && !hp.starts_with("http://") {
            return Err(vibec_lang::tr!(
                "字段 homepage 必须以 https:// 或 http:// 开头：{hp}",
                "Field homepage must start with https:// or http://: {hp}"
            ));
        }
    }

    if let Some(icon) = m.icon.as_deref() {
        validate_relative_asset_path(icon, "icon")?;
    }
    if let Some(main) = m.main.as_deref() {
        validate_relative_asset_path(main, "main")?;
    }

    let mut seen_perms = HashSet::new();
    for (idx, perm) in m.permissions.iter().enumerate() {
        let field = format!("permissions[{idx}]");
        validate_permission(perm, &field)?;
        seen_perms.insert(perm.as_str());
    }
    let _ = seen_perms;

    // contributes.panels
    let mut panel_ids = HashSet::new();
    for (idx, p) in m.contributes.panels.iter().enumerate() {
        let prefix = format!("contributes.panels[{idx}]");
        validate_item_id(&p.id, &format!("{prefix}.id"))?;
        if !panel_ids.insert(p.id.as_str()) {
            return Err(vibec_lang::tr!(
                "字段 {prefix}.id 重复：{id}",
                "Duplicate field {prefix}.id: {id}",
                id = p.id
            ));
        }
        p.title.validate(&format!("{prefix}.title"))?;
        validate_relative_asset_path(&p.page, &format!("{prefix}.page"))?;
        if p.location != "side" && p.location != "bottom" {
            return Err(vibec_lang::tr!(
                "字段 {prefix}.where 只能是 \"side\" 或 \"bottom\"：{loc}",
                "Field {prefix}.where must be \"side\" or \"bottom\": {loc}",
                loc = p.location
            ));
        }
    }

    // contributes.commands
    let mut cmd_ids = HashSet::new();
    for (idx, c) in m.contributes.commands.iter().enumerate() {
        let prefix = format!("contributes.commands[{idx}]");
        validate_item_id(&c.id, &format!("{prefix}.id"))?;
        if !cmd_ids.insert(c.id.as_str()) {
            return Err(vibec_lang::tr!(
                "字段 {prefix}.id 重复：{id}",
                "Duplicate field {prefix}.id: {id}",
                id = c.id
            ));
        }
        c.title.validate(&format!("{prefix}.title"))?;
    }

    // contributes.settings
    let mut setting_ids = HashSet::new();
    for (idx, s) in m.contributes.settings.iter().enumerate() {
        let prefix = format!("contributes.settings[{idx}]");
        validate_item_id(&s.id, &format!("{prefix}.id"))?;
        if !setting_ids.insert(s.id.as_str()) {
            return Err(vibec_lang::tr!(
                "字段 {prefix}.id 重复：{id}",
                "Duplicate field {prefix}.id: {id}",
                id = s.id
            ));
        }
        s.title.validate(&format!("{prefix}.title"))?;
        if let Some(desc) = &s.description {
            desc.validate(&format!("{prefix}.description"))?;
        }
        validate_setting_def(s, &prefix)?;
    }

    // contributes.themes
    let mut theme_ids = HashSet::new();
    for (idx, t) in m.contributes.themes.iter().enumerate() {
        let prefix = format!("contributes.themes[{idx}]");
        validate_item_id(&t.id, &format!("{prefix}.id"))?;
        if !theme_ids.insert(t.id.as_str()) {
            return Err(vibec_lang::tr!(
                "字段 {prefix}.id 重复：{id}",
                "Duplicate field {prefix}.id: {id}",
                id = t.id
            ));
        }
        t.title.validate(&format!("{prefix}.title"))?;
        if t.base != "light" && t.base != "dark" {
            return Err(vibec_lang::tr!(
                "字段 {prefix}.base 只能是 \"light\" 或 \"dark\"：{b}",
                "Field {prefix}.base must be \"light\" or \"dark\": {b}",
                b = t.base
            ));
        }
        for (k, v) in &t.vars {
            validate_theme_token_name(k, &format!("{prefix}.vars.{k}"))?;
            validate_color(v, &format!("{prefix}.vars.{k}"))?;
        }
        for (k, v) in &t.code {
            validate_theme_token_name(k, &format!("{prefix}.code.{k}"))?;
            validate_color(v, &format!("{prefix}.code.{k}"))?;
        }
    }

    Ok(())
}

fn validate_manifest_files(dir: &Path, m: &Manifest) -> Result<(), String> {
    if let Some(icon) = m.icon.as_deref() {
        safe_join_inside(dir, icon, "icon")?;
    }
    if let Some(main) = m.main.as_deref() {
        safe_join_inside(dir, main, "main")?;
    }
    for (idx, p) in m.contributes.panels.iter().enumerate() {
        let field = format!("contributes.panels[{idx}].page");
        safe_join_inside(dir, &p.page, &field)?;
    }
    Ok(())
}

/// 校验插件 id：小写字母、数字和 `-`，中间必须恰好有一个点，总长不超过 64。
pub fn validate_plugin_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 64 {
        return Err(vibec_lang::tr!(
            "字段 id 长度必须在 1 到 64 之间：{id}",
            "Field id length must be between 1 and 64: {id}"
        ));
    }
    let parts: Vec<&str> = id.split('.').collect();
    if parts.len() != 2 {
        return Err(vibec_lang::tr!(
            "字段 id 必须形如 author.name（中间恰好一个点）：{id}",
            "Field id must be formatted as author.name (exactly one dot): {id}"
        ));
    }
    for part in parts {
        if part.is_empty() {
            return Err(vibec_lang::tr!(
                "字段 id 的点号两侧都不能为空：{id}",
                "Field id segments around '.' cannot be empty: {id}"
            ));
        }
        if !part
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(vibec_lang::tr!(
                "字段 id 只能包含小写字母、数字、'-' 和一个 '.'：{id}",
                "Field id may only contain lowercase letters, digits, '-', and one '.': {id}"
            ));
        }
        if part.starts_with('-') || part.ends_with('-') {
            return Err(vibec_lang::tr!(
                "字段 id 的各段不能以 '-' 开头或结尾：{id}",
                "Field id segments cannot start or end with '-': {id}"
            ));
        }
    }
    Ok(())
}

fn validate_item_id(id: &str, field: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(vibec_lang::tr!(
            "字段 {field} 只能包含小写字母、数字、'-' 或 '_'（1~64 字符）：{id}",
            "Field {field} must contain only lowercase letters, digits, '-', or '_' (1-64 chars): {id}"
        ));
    }
    Ok(())
}

/// 校验单个权限字符串；不认识或非法的 `net:` 权限都会报错并指出字段位置。
pub fn validate_permission(perm: &str, field: &str) -> Result<(), String> {
    if KNOWN_PERMISSIONS.contains(&perm) {
        return Ok(());
    }
    if let Some(origin) = perm.strip_prefix("net:") {
        validate_net_permission(origin).map_err(|reason| {
            vibec_lang::tr!(
                "字段 {field} 的网络权限无效（{perm}）：{reason}",
                "Invalid network permission in {field} ({perm}): {reason}"
            )
        })?;
        return Ok(());
    }
    Err(vibec_lang::tr!(
        "字段 {field} 包含不认识的权限：{perm}",
        "Field {field} contains an unknown permission: {perm}"
    ))
}

/// 校验 `net:` 后的源地址：
/// - `https://<主机名>[:端口]`（禁止路径、查询、片段、用户名密码、通配符）
/// - 或 `http://localhost:<端口>` / `http://127.0.0.1:<端口>`（必须显式带端口）
pub fn validate_net_permission(origin: &str) -> Result<(), String> {
    if origin.is_empty()
        || origin.chars().any(|c| c.is_whitespace() || c.is_control())
        || origin.contains('*')
        || origin.contains('@')
        || origin.contains('?')
        || origin.contains('#')
    {
        return Err(vibec_lang::tr!(
            "不能包含空白、控制字符、通配符、用户信息、查询串或片段",
            "must not contain whitespace, control characters, wildcards, userinfo, query, or fragment"
        ));
    }

    let (is_https, rest) = if let Some(r) = origin.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = origin.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(vibec_lang::tr!(
            "只允许 https:// 或本地 http://localhost:端口 / http://127.0.0.1:端口",
            "only https:// or http://localhost:<port> / http://127.0.0.1:<port> are allowed"
        ));
    };

    if rest.is_empty() || rest.contains('/') || rest.contains('\\') {
        return Err(vibec_lang::tr!("不能包含路径", "must not contain a path"));
    }

    let (host, port_opt) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };

    if host.is_empty()
        || host.contains(':')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
        || host.starts_with('-')
        || host.ends_with('-')
    {
        return Err(vibec_lang::tr!(
            "主机名不合法：{host}",
            "invalid hostname: {host}"
        ));
    }

    if let Some(port_str) = port_opt {
        if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err(vibec_lang::tr!(
                "端口号不合法：{port_str}",
                "invalid port: {port_str}"
            ));
        }
        let port = port_str.parse::<u16>().unwrap_or(0);
        if port == 0 {
            return Err(vibec_lang::tr!(
                "端口必须在 1 到 65535 之间",
                "port must be between 1 and 65535"
            ));
        }
    }

    if !is_https {
        let host_lower = host.to_ascii_lowercase();
        if (host_lower != "localhost" && host_lower != "127.0.0.1") || port_opt.is_none() {
            return Err(vibec_lang::tr!(
                "http:// 只允许 localhost:端口 或 127.0.0.1:端口",
                "http:// is only allowed for localhost:<port> or 127.0.0.1:<port>"
            ));
        }
    }

    Ok(())
}

fn validate_setting_def(s: &SettingDef, prefix: &str) -> Result<(), String> {
    match s.kind.as_str() {
        "boolean" => {
            if let Some(d) = &s.default {
                if !d.is_boolean() {
                    return Err(vibec_lang::tr!(
                        "字段 {prefix}.default 必须是布尔值",
                        "Field {prefix}.default must be a boolean"
                    ));
                }
            }
        }
        "string" => {
            if let Some(d) = &s.default {
                if !d.is_string() {
                    return Err(vibec_lang::tr!(
                        "字段 {prefix}.default 必须是字符串",
                        "Field {prefix}.default must be a string"
                    ));
                }
            }
        }
        "number" => {
            if let (Some(min), Some(max)) = (s.min, s.max) {
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(vibec_lang::tr!(
                        "字段 {prefix}.min / max 范围无效",
                        "Invalid min/max range in {prefix}"
                    ));
                }
            }
            if let Some(d) = &s.default {
                let Some(n) = d.as_f64().filter(|x| x.is_finite()) else {
                    return Err(vibec_lang::tr!(
                        "字段 {prefix}.default 必须是数字",
                        "Field {prefix}.default must be a number"
                    ));
                };
                if let Some(min) = s.min {
                    if n < min {
                        return Err(vibec_lang::tr!(
                            "字段 {prefix}.default 小于 min（{min}）",
                            "Field {prefix}.default is smaller than min ({min})"
                        ));
                    }
                }
                if let Some(max) = s.max {
                    if n > max {
                        return Err(vibec_lang::tr!(
                            "字段 {prefix}.default 大于 max（{max}）",
                            "Field {prefix}.default is greater than max ({max})"
                        ));
                    }
                }
            }
        }
        "select" => {
            if s.options.is_empty() {
                return Err(vibec_lang::tr!(
                    "字段 {prefix}.options 不能为空",
                    "Field {prefix}.options cannot be empty"
                ));
            }
            for (oi, opt) in s.options.iter().enumerate() {
                opt.title
                    .validate(&format!("{prefix}.options[{oi}].title"))?;
            }
            if let Some(d) = &s.default {
                let Some(ds) = d.as_str() else {
                    return Err(vibec_lang::tr!(
                        "字段 {prefix}.default 必须是字符串选项值",
                        "Field {prefix}.default must be a string option value"
                    ));
                };
                if !s.options.iter().any(|o| o.value == ds) {
                    return Err(vibec_lang::tr!(
                        "字段 {prefix}.default 不在 options 中：{ds}",
                        "Field {prefix}.default is not listed in options: {ds}"
                    ));
                }
            }
        }
        other => {
            return Err(vibec_lang::tr!(
                "字段 {prefix}.type 不受支持：{other}",
                "Unsupported setting type in {prefix}.type: {other}"
            ));
        }
    }
    Ok(())
}

/// 校验单个设置值是否符合清单声明的类型与范围。
pub(crate) fn validate_setting_value(s: &ResolvedSetting, val: &Value) -> Result<(), String> {
    match s.kind.as_str() {
        "boolean" => {
            if !val.is_boolean() {
                return Err(vibec_lang::tr!(
                    "设置 {id} 需要布尔值",
                    "Setting {id} requires a boolean",
                    id = s.id
                ));
            }
        }
        "string" => {
            if !val.is_string() {
                return Err(vibec_lang::tr!(
                    "设置 {id} 需要字符串",
                    "Setting {id} requires a string",
                    id = s.id
                ));
            }
        }
        "number" => {
            let Some(n) = val.as_f64().filter(|x| x.is_finite()) else {
                return Err(vibec_lang::tr!(
                    "设置 {id} 需要有效数字",
                    "Setting {id} requires a finite number",
                    id = s.id
                ));
            };
            if let Some(min) = s.min {
                if n < min {
                    return Err(vibec_lang::tr!(
                        "设置 {id} 不能小于 {min}",
                        "Setting {id} cannot be less than {min}",
                        id = s.id
                    ));
                }
            }
            if let Some(max) = s.max {
                if n > max {
                    return Err(vibec_lang::tr!(
                        "设置 {id} 不能大于 {max}",
                        "Setting {id} cannot be greater than {max}",
                        id = s.id
                    ));
                }
            }
        }
        "select" => {
            let Some(vs) = val.as_str() else {
                return Err(vibec_lang::tr!(
                    "设置 {id} 需要字符串选项",
                    "Setting {id} requires a string option",
                    id = s.id
                ));
            };
            if !s.options.iter().any(|o| o.value == vs) {
                return Err(vibec_lang::tr!(
                    "设置 {id} 的值不在可选范围内：{vs}",
                    "Setting {id} value is not in allowed options: {vs}",
                    id = s.id
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_theme_token_name(name: &str, field: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(vibec_lang::tr!(
            "字段 {field} 的变量名不合法：{name}",
            "Invalid theme token name in {field}: {name}"
        ));
    }
    Ok(())
}

/// 颜色只允许 `#rgb/#rgba/#rrggbb/#rrggbbaa` 和数字写法 `rgb(...)` / `rgba(...)`。
pub(crate) fn validate_color(value: &str, field: &str) -> Result<(), String> {
    let s = value.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let len = hex.len();
        if matches!(len, 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(());
        }
    } else if let Some(inner) = s.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3 && parts.iter().all(|p| is_rgb_channel(p)) {
            return Ok(());
        }
    } else if let Some(inner) = s.strip_prefix("rgba(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 4 && parts[..3].iter().all(|p| is_rgb_channel(p)) && is_alpha(parts[3]) {
            return Ok(());
        }
    }

    Err(vibec_lang::tr!(
        "字段 {field} 的颜色格式无效（只允许 #rgb/#rgba/#rrggbb/#rrggbbaa 或 rgb()/rgba()）：{value}",
        "Invalid color in {field} (only #rgb/#rgba/#rrggbb/#rrggbbaa or rgb()/rgba() allowed): {value}"
    ))
}

fn is_rgb_channel(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u16>().is_ok_and(|n| n <= 255)
}

fn is_alpha(s: &str) -> bool {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return false;
    }
    s.parse::<f64>()
        .is_ok_and(|a| a.is_finite() && (0.0..=1.0).contains(&a))
}

/// 校验相对资源路径语法（禁止空、绝对路径、盘符、`..`、反斜杠开头、控制字符）。
pub(crate) fn validate_relative_asset_path(rel: &str, field: &str) -> Result<(), String> {
    if rel.is_empty() || rel.bytes().any(|b| b == 0 || b < 0x20) {
        return Err(vibec_lang::tr!(
            "字段 {field} 路径无效：{rel}",
            "Invalid path in {field}: {rel}"
        ));
    }
    if rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return Err(vibec_lang::tr!(
            "字段 {field} 必须是插件目录内的相对路径：{rel}",
            "Field {field} must be a relative path inside the plugin directory: {rel}"
        ));
    }
    let normalized = rel.replace('\\', "/");
    for seg in normalized.split('/') {
        if seg == ".." || seg == "." || seg.is_empty() {
            return Err(vibec_lang::tr!(
                "字段 {field} 不能包含 '..'、'.' 或空路径段：{rel}",
                "Field {field} must not contain '..', '.', or empty segments: {rel}"
            ));
        }
    }
    Ok(())
}

/// 安全拼接插件目录内的文件路径：逐段检查禁止符号链接，且 canonicalize 后必须仍在插件目录内。
pub(crate) fn safe_join_inside(dir: &Path, rel: &str, field: &str) -> Result<PathBuf, String> {
    validate_relative_asset_path(rel, field)?;
    let root_meta = std::fs::symlink_metadata(dir).map_err(|e| {
        vibec_lang::tr!(
            "无法访问插件目录：{e}",
            "Failed to access plugin directory: {e}"
        )
    })?;
    if root_meta.file_type().is_symlink() {
        return Err(vibec_lang::tr!(
            "插件目录不能是符号链接",
            "Plugin directory must not be a symlink"
        ));
    }
    let canon_root = std::fs::canonicalize(dir).map_err(|e| {
        vibec_lang::tr!(
            "无法解析插件目录：{e}",
            "Failed to canonicalize plugin directory: {e}"
        )
    })?;

    let mut cur = dir.to_path_buf();
    for seg in rel.replace('\\', "/").split('/') {
        cur.push(seg);
        let meta = std::fs::symlink_metadata(&cur).map_err(|_| {
            vibec_lang::tr!(
                "字段 {field} 引用的文件不存在：{rel}",
                "File referenced by {field} does not exist: {rel}"
            )
        })?;
        if is_symlink_or_reparse(&meta) {
            return Err(vibec_lang::tr!(
                "字段 {field} 不允许引用符号链接或目录联接：{rel}",
                "Field {field} must not reference a symlink or junction: {rel}"
            ));
        }
    }

    if !cur.is_file() {
        return Err(vibec_lang::tr!(
            "字段 {field} 必须指向普通文件：{rel}",
            "Field {field} must point to a regular file: {rel}"
        ));
    }
    let canon_target = std::fs::canonicalize(&cur).map_err(|_| {
        vibec_lang::tr!(
            "字段 {field} 引用的文件无法解析：{rel}",
            "Failed to resolve file referenced by {field}: {rel}"
        )
    })?;
    if !canon_target.starts_with(&canon_root) {
        return Err(vibec_lang::tr!(
            "字段 {field} 引用的文件超出插件目录：{rel}",
            "File referenced by {field} escapes the plugin directory: {rel}"
        ));
    }
    Ok(canon_target)
}

/// Windows 下同时检测 symlink 和 reparse point（如 junction）。
pub(crate) fn is_symlink_or_reparse(meta: &std::fs::Metadata) -> bool {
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

/// 校验 zip 条目相对路径，防 zip-slip。
pub(crate) fn sanitize_zip_rel_path(name: &str) -> Result<Option<PathBuf>, String> {
    if name.bytes().any(|b| b == 0) {
        return Err(vibec_lang::tr!(
            "压缩包路径包含空字符",
            "Archive entry path contains NUL byte"
        ));
    }
    if name.starts_with('/') || name.starts_with('\\') || name.contains(':') {
        return Err(vibec_lang::tr!(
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
                return Err(vibec_lang::tr!(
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
