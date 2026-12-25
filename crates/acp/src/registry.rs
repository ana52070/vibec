//! 官方清单拉取/缓存/内置快照、图标缓存、开关/环境变量/默认值与自定义 Agent 持久化。

use crate::env_tools::{find_node_22, find_system_agent, find_uv, system_spec};
use crate::svg::sanitize_svg;
use crate::types::{Agent, AgentCan, CustomAgentInput, Installed};
use crate::util::{
    now_secs, safe_join_inside, sanitize_rel_path, slugify_id, strip_verbatim, validate_agent_id,
    validate_env_pairs, validate_https_url, validate_registry_id, validate_version, write_atomic,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant};
use vibec_lang::tr;

pub const REGISTRY_URL: &str =
    "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
pub const REGISTRY_CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_REGISTRY_BYTES: u64 = 10 * 1024 * 1024;
const MAX_ICON_BYTES: u64 = 128 * 1024;
const ICON_FETCH_BUDGET: Duration = Duration::from_secs(8);

const SNAPSHOT_REGISTRY_JSON: &str = include_str!("../registry.json");
const SNAPSHOT_ICONS_JSON: &str = include_str!("../icons.json");

/// 官方清单里没有、由 Vibec 自带的 Agent，都从 npm 装。
/// `version` 是我们试过的版本；刷新清单时会去 npm 查有没有更新的。
struct ExtraAgent {
    id: &'static str,
    name: &'static str,
    version: &'static str,
    description: &'static str,
    website: &'static str,
    package: &'static str,
}

const EXTRA_AGENTS: &[ExtraAgent] = &[ExtraAgent {
    id: "deepseek-acp",
    name: "DeepSeek Harness",
    version: "0.14.0",
    description: "DeepSeek Harness, through the community adapter deepseek-acp",
    website: "https://github.com/xintaofei/deepseek-acp",
    package: "deepseek-acp",
}];

impl ExtraAgent {
    fn entry(&self, version: &str) -> RawAgent {
        RawAgent {
            id: self.id.to_string(),
            name: self.name.to_string(),
            version: version.to_string(),
            description: self.description.to_string(),
            website: self.website.to_string(),
            icon: String::new(),
            distribution: RawDistribution {
                npx: Some(RawPkgDist {
                    package: format!("{}@{version}", self.package),
                    args: Vec::new(),
                    env: BTreeMap::new(),
                }),
                ..Default::default()
            },
        }
    }
}

/// 正式版本号 `a.b.c`；带后缀的测试版不算。
fn release_number(v: &str) -> Option<[u64; 3]> {
    let mut parts = v.split('.').map(|p| p.parse::<u64>().ok());
    let n = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(n)
}

/// 把自带的 Agent 补进清单。官方清单有了同名的就用官方的；
/// 缓存里记的比自带的旧（升级过 Vibec）就用自带的。
fn add_extra_agents(raw: &mut RawRegistry, latest: impl Fn(&str) -> Option<String>) {
    for extra in EXTRA_AGENTS {
        let known = raw.agents.iter().position(|a| a.id == extra.id);
        let ours = known.is_none_or(|k| raw.agents[k].website == extra.website);
        if !ours {
            continue;
        }
        let version = known
            .map(|k| raw.agents[k].version.clone())
            .into_iter()
            .chain(latest(extra.package))
            .filter(|v| release_number(v) > release_number(extra.version))
            .max_by_key(|v| release_number(v))
            .unwrap_or_else(|| extra.version.to_string());
        let entry = extra.entry(&version);
        match known {
            Some(k) => raw.agents[k] = entry,
            None => raw.agents.push(entry),
        }
    }
}

/// 去 npm 查最新的正式版；查不到就算了，用自带的版本。
fn npm_latest(package: &str) -> Option<String> {
    let resp = http_client(Duration::from_secs(8))
        .ok()?
        .get(format!("https://registry.npmjs.org/{package}/latest"))
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut buf = Vec::new();
    resp.take(MAX_ICON_BYTES).read_to_end(&mut buf).ok()?;
    let info: Value = serde_json::from_slice(&buf).ok()?;
    Some(info.get("version")?.as_str()?.to_string())
}

static TLS_INIT: Once = Once::new();

/// 构建 blocking HTTP 客户端（复用工作区已有 ring CryptoProvider）。
pub fn http_client(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    TLS_INIT.call_once(|| {
        // 与 tauri-plugin-updater 保持同一 ring provider，避免引入 aws-lc-rs
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    reqwest::blocking::Client::builder()
        .timeout(timeout)
        .user_agent(concat!("vibec/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| {
            tr!(
                "创建网络客户端失败：{e}",
                "Failed to build HTTP client: {e}"
            )
        })
}

pub fn agents_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("agents")
}

fn cache_path(data_dir: &Path) -> PathBuf {
    agents_dir(data_dir).join("registry_cache.json")
}

fn icons_cache_path(data_dir: &Path) -> PathBuf {
    agents_dir(data_dir).join("icons.json")
}

fn state_path(data_dir: &Path) -> PathBuf {
    agents_dir(data_dir).join("state.json")
}

fn custom_path(data_dir: &Path) -> PathBuf {
    agents_dir(data_dir).join("custom.json")
}

fn defaults_path(data_dir: &Path) -> PathBuf {
    agents_dir(data_dir).join("defaults.json")
}

fn caps_path(data_dir: &Path) -> PathBuf {
    agents_dir(data_dir).join("caps.json")
}

static CAPS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub const INSTALL_META_FILE: &str = ".vibec-install.json";

/// 已安装版本的元信息，写在 `data_dir()/agents/<id>/<version>/.vibec-install.json`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallMeta {
    /// "binary" | "npx" | "uvx"
    pub kind: String,
    pub version: String,
    /// binary: 相对解压目录的可执行文件；npx: 相对安装目录的 bin 脚本；uvx: 空
    #[serde(default)]
    pub entry: String,
    /// uvx 包名
    #[serde(default)]
    pub package: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

/// 原始清单条目（所有字段均为不可信输入，解析后再做严格过滤校验）。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RawRegistry {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub agents: Vec<RawAgent>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RawAgent {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub website: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub distribution: RawDistribution,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawDistribution {
    #[serde(default)]
    pub binary: Option<BTreeMap<String, RawBinaryTarget>>,
    #[serde(default)]
    pub npx: Option<RawPkgDist>,
    #[serde(default)]
    pub uvx: Option<RawPkgDist>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RawBinaryTarget {
    pub archive: String,
    pub cmd: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RawPkgDist {
    pub package: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub enum ChosenDist {
    Binary {
        archive: String,
        cmd: String,
        sha256: Option<String>,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    Npx {
        package: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    Uvx {
        package: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
}

impl ChosenDist {
    pub fn args(&self) -> &[String] {
        match self {
            Self::Binary { args, .. } | Self::Npx { args, .. } | Self::Uvx { args, .. } => args,
        }
    }

    pub fn env(&self) -> &[(String, String)] {
        match self {
            Self::Binary { env, .. } | Self::Npx { env, .. } | Self::Uvx { env, .. } => env,
        }
    }
}

/// 经过严格校验后的清单 Agent 条目。
#[derive(Debug, Clone)]
pub struct ValidRegistryAgent {
    pub id: String,
    pub name: String,
    pub description: String,
    pub website: String,
    pub icon_url: String,
    pub version: String,
    pub dist: ChosenDist,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RegistryCache {
    fetched_at: u64,
    registry: RawRegistry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStateRecord {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default)]
    pub active_version: Option<String>,
    #[serde(default)]
    pub trust: bool,
}

/// 新记下的 Agent 默认是开着的：刚装好、刚改过环境变量的都要马上能用。
impl Default for AgentStateRecord {
    fn default() -> Self {
        Self {
            enabled: true,
            env: Vec::new(),
            active_version: None,
            trust: false,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentsStateFile {
    #[serde(default)]
    pub agents: BTreeMap<String, AgentStateRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAgentRecord {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CustomAgentsFile {
    #[serde(default)]
    agents: Vec<CustomAgentRecord>,
}

/// 解析启动命令所需信息。
#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// managed 安装目录（用于保护正在运行的旧版本不被清理或卸载）。
    pub install_dir: Option<PathBuf>,
}

fn current_windows_arch_key() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "windows-aarch64"
    } else {
        "windows-x86_64"
    }
}

fn is_legacy_entry(id: &str, name: &str) -> bool {
    if matches!(id, "opencode-v2" | "kimi") {
        return true;
    }
    name.to_ascii_lowercase().contains("(legacy")
}

fn display_name_for(id: &str, raw_name: &str) -> String {
    if id == "claude-acp" {
        "Claude Code".to_string()
    } else {
        raw_name.trim().to_string()
    }
}

fn validate_pkg_spec(pkg: &str) -> bool {
    let t = pkg.trim();
    !t.is_empty()
        && t.len() <= 200
        && !t.starts_with('-')
        && !t.chars().any(|c| c.is_whitespace() || c.is_control())
        && !t.contains("://")
}

/// 解析并安全过滤原始清单 JSON，剔除一切不安全、旧版或当前平台不可用的条目。
pub fn parse_and_filter_registry(raw: &RawRegistry) -> Vec<ValidRegistryAgent> {
    let arch_key = current_windows_arch_key();
    let mut out = Vec::new();
    for entry in &raw.agents {
        if validate_registry_id(&entry.id).is_err() {
            continue;
        }
        if is_legacy_entry(&entry.id, &entry.name) {
            continue;
        }
        if validate_version(&entry.version).is_err() {
            continue;
        }
        let Some(dist) = pick_windows_dist(&entry.distribution, arch_key) else {
            continue;
        };
        let website = if validate_https_url(&entry.website).is_ok() {
            entry.website.trim().to_string()
        } else {
            String::new()
        };
        let icon_url = if validate_https_url(&entry.icon).is_ok() {
            entry.icon.trim().to_string()
        } else {
            String::new()
        };
        out.push(ValidRegistryAgent {
            id: entry.id.clone(),
            name: display_name_for(&entry.id, &entry.name),
            description: entry.description.trim().to_string(),
            website,
            icon_url,
            version: entry.version.clone(),
            dist,
        });
    }
    out
}

fn pick_windows_dist(dist: &RawDistribution, arch_key: &str) -> Option<ChosenDist> {
    // 优先使用原生二进制，其次 npx，最后 uvx
    if let Some(bins) = &dist.binary {
        if let Some(target) = bins.get(arch_key).or_else(|| {
            (arch_key == "windows-aarch64")
                .then(|| bins.get("windows-x86_64"))
                .flatten()
        }) {
            if validate_https_url(&target.archive).is_ok() && sanitize_rel_path(&target.cmd).is_ok()
            {
                let env: Vec<(String, String)> = target
                    .env
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                if validate_env_pairs(&env).is_ok() {
                    let sha256 = target
                        .sha256
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_ascii_lowercase());
                    return Some(ChosenDist::Binary {
                        archive: target.archive.trim().to_string(),
                        cmd: target.cmd.trim().to_string(),
                        sha256,
                        args: target.args.clone(),
                        env,
                    });
                }
            }
        }
    }

    if let Some(npx) = &dist.npx {
        let env: Vec<(String, String)> = npx
            .env
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if validate_pkg_spec(&npx.package) && validate_env_pairs(&env).is_ok() {
            return Some(ChosenDist::Npx {
                package: npx.package.trim().to_string(),
                args: npx.args.clone(),
                env,
            });
        }
    }

    if let Some(uvx) = &dist.uvx {
        let env: Vec<(String, String)> = uvx
            .env
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if validate_pkg_spec(&uvx.package) && validate_env_pairs(&env).is_ok() {
            return Some(ChosenDist::Uvx {
                package: uvx.package.trim().to_string(),
                args: uvx.args.clone(),
                env,
            });
        }
    }

    None
}

/// 加载官方清单（缓存 24h -> 联网拉取 -> 旧缓存兜底 -> 编译快照兜底）。
pub fn load_registry(
    data_dir: &Path,
    refresh: bool,
    allow_network: bool,
) -> (Vec<ValidRegistryAgent>, BTreeMap<String, String>) {
    let mut icons = load_icons(data_dir);
    let cached = read_registry_cache(data_dir);
    let now = now_secs();
    let cache_fresh = cached
        .as_ref()
        .is_some_and(|c| now.saturating_sub(c.fetched_at) < REGISTRY_CACHE_TTL_SECS);

    let (mut raw, fetched_fresh) = if !refresh && cache_fresh {
        (cached.unwrap().registry, false)
    } else if allow_network {
        match fetch_remote_registry() {
            Ok(mut fresh) => {
                add_extra_agents(&mut fresh, npm_latest);
                let cache = RegistryCache {
                    fetched_at: now,
                    registry: fresh.clone(),
                };
                if let Ok(bytes) = serde_json::to_vec(&cache) {
                    let _ = write_atomic(&cache_path(data_dir), &bytes);
                }
                (fresh, true)
            }
            Err(_) => {
                if let Some(stale) = cached {
                    (stale.registry, false)
                } else {
                    (load_snapshot_registry(), false)
                }
            }
        }
    } else if let Some(stale) = cached {
        (stale.registry, false)
    } else {
        (load_snapshot_registry(), false)
    };

    add_extra_agents(&mut raw, |_| None);
    let agents = parse_and_filter_registry(&raw);
    if fetched_fresh && allow_network {
        refresh_icons_if_needed(data_dir, &agents, &mut icons);
    }
    (agents, icons)
}

fn load_snapshot_registry() -> RawRegistry {
    serde_json::from_str(SNAPSHOT_REGISTRY_JSON).unwrap_or(RawRegistry {
        version: String::new(),
        agents: Vec::new(),
    })
}

fn read_registry_cache(data_dir: &Path) -> Option<RegistryCache> {
    let text = fs::read_to_string(cache_path(data_dir)).ok()?;
    serde_json::from_str(&text).ok()
}

fn fetch_remote_registry() -> Result<RawRegistry, String> {
    let client = http_client(Duration::from_secs(15))?;
    let resp = client
        .get(REGISTRY_URL)
        .send()
        .map_err(|e| tr!("拉取官方清单失败：{e}", "Failed to fetch registry: {e}"))?;
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        return Err(tr!(
            "官方清单返回错误状态：{code}",
            "Registry returned HTTP {code}"
        ));
    }
    let mut buf = Vec::new();
    resp.take(MAX_REGISTRY_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| tr!("读取官方清单失败：{e}", "Failed to read registry: {e}"))?;
    if buf.len() as u64 > MAX_REGISTRY_BYTES {
        return Err(tr!(
            "官方清单体积超过安全上限",
            "Registry exceeds size limit"
        ));
    }
    serde_json::from_slice(&buf)
        .map_err(|e| tr!("解析官方清单失败：{e}", "Failed to parse registry: {e}"))
}

fn load_icons(data_dir: &Path) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> =
        serde_json::from_str::<BTreeMap<String, String>>(SNAPSHOT_ICONS_JSON)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(k, v)| {
                let clean = sanitize_svg(&v);
                (!clean.is_empty()).then_some((k, clean))
            })
            .collect();

    if let Ok(text) = fs::read_to_string(icons_cache_path(data_dir)) {
        if let Ok(cached) = serde_json::from_str::<BTreeMap<String, String>>(&text) {
            for (k, v) in cached {
                let clean = sanitize_svg(&v);
                if !clean.is_empty() {
                    map.insert(k, clean);
                }
            }
        }
    }
    map
}

fn refresh_icons_if_needed(
    data_dir: &Path,
    agents: &[ValidRegistryAgent],
    icons: &mut BTreeMap<String, String>,
) {
    let Ok(client) = http_client(Duration::from_secs(5)) else {
        return;
    };
    let start = Instant::now();
    let mut updated = false;
    for a in agents {
        if start.elapsed() >= ICON_FETCH_BUDGET {
            break;
        }
        if icons.contains_key(&a.id) || a.icon_url.is_empty() {
            continue;
        }
        let Ok(resp) = client.get(&a.icon_url).send() else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let mut buf = Vec::new();
        if resp.take(MAX_ICON_BYTES + 1).read_to_end(&mut buf).is_err()
            || buf.len() as u64 > MAX_ICON_BYTES
        {
            continue;
        }
        let Ok(raw_svg) = String::from_utf8(buf) else {
            continue;
        };
        let clean = sanitize_svg(&raw_svg);
        if !clean.is_empty() {
            icons.insert(a.id.clone(), clean);
            updated = true;
        }
    }
    if updated {
        if let Ok(bytes) = serde_json::to_vec(icons) {
            let _ = write_atomic(&icons_cache_path(data_dir), &bytes);
        }
    }
}

pub fn load_state(data_dir: &Path) -> AgentsStateFile {
    let Ok(text) = fs::read_to_string(state_path(data_dir)) else {
        return AgentsStateFile::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_state(data_dir: &Path, state: &AgentsStateFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| tr!("保存 Agent 状态失败：{e}", "Failed to serialize state: {e}"))?;
    write_atomic(&state_path(data_dir), &bytes)
}

pub fn set_enabled(data_dir: &Path, id: &str, on: bool) -> Result<(), String> {
    validate_agent_id(id)?;
    let mut state = load_state(data_dir);
    state.agents.entry(id.to_string()).or_default().enabled = on;
    save_state(data_dir, &state)
}

pub fn set_trust(data_dir: &Path, id: &str, on: bool) -> Result<(), String> {
    validate_agent_id(id)?;
    let mut state = load_state(data_dir);
    state.agents.entry(id.to_string()).or_default().trust = on;
    save_state(data_dir, &state)
}

pub fn is_trusted(data_dir: &Path, id: &str) -> bool {
    load_state(data_dir).agents.get(id).is_some_and(|s| s.trust)
}

pub fn set_env(data_dir: &Path, id: &str, env: Vec<(String, String)>) -> Result<(), String> {
    validate_agent_id(id)?;
    validate_env_pairs(&env)?;
    let mut state = load_state(data_dir);
    state.agents.entry(id.to_string()).or_default().env = env;
    save_state(data_dir, &state)
}

pub fn set_active_version(
    data_dir: &Path,
    id: &str,
    version: Option<String>,
) -> Result<(), String> {
    validate_agent_id(id)?;
    let mut state = load_state(data_dir);
    state
        .agents
        .entry(id.to_string())
        .or_default()
        .active_version = version;
    save_state(data_dir, &state)
}

pub fn load_custom_agents(data_dir: &Path) -> Vec<CustomAgentRecord> {
    let Ok(text) = fs::read_to_string(custom_path(data_dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<CustomAgentsFile>(&text)
        .map(|f| f.agents)
        .unwrap_or_default()
}

fn save_custom_agents(data_dir: &Path, agents: &[CustomAgentRecord]) -> Result<(), String> {
    let file = CustomAgentsFile {
        agents: agents.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|e| {
        tr!(
            "保存自定义 Agent 失败：{e}",
            "Failed to serialize custom agents: {e}"
        )
    })?;
    write_atomic(&custom_path(data_dir), &bytes)
}

pub fn upsert_custom_agent(data_dir: &Path, input: CustomAgentInput) -> Result<Agent, String> {
    let name = input.name.trim().to_string();
    let command = input.command.trim().to_string();
    if name.is_empty() {
        return Err(tr!(
            "自定义 Agent 名称不能为空",
            "Custom agent name cannot be empty"
        ));
    }
    if command.is_empty() || command.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n') {
        return Err(tr!(
            "启动命令不能为空或包含换行",
            "Launch command cannot be empty or contain newlines"
        ));
    }
    validate_env_pairs(&input.env)?;

    let mut list = load_custom_agents(data_dir);
    let id = match input.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(existing) => {
            if !existing.starts_with("custom:") {
                return Err(tr!(
                    "自定义 Agent 编号必须以 custom: 开头：{existing}",
                    "Custom agent id must start with custom:: {existing}"
                ));
            }
            validate_agent_id(existing)?;
            existing.to_string()
        }
        None => {
            let base = slugify_id(&name);
            let mut candidate = format!("custom:{base}");
            let mut seq = 2u32;
            while list.iter().any(|a| a.id == candidate) {
                candidate = format!("custom:{base}-{seq}");
                seq += 1;
            }
            candidate
        }
    };

    let rec = CustomAgentRecord {
        id: id.clone(),
        name,
        command,
        args: input.args,
        env: input.env,
    };
    if let Some(pos) = list.iter().position(|a| a.id == id) {
        list[pos] = rec.clone();
    } else {
        list.push(rec.clone());
    }
    save_custom_agents(data_dir, &list)?;

    let state = load_state(data_dir);
    let st = state.agents.get(&id);
    let can = get_agent_caps(data_dir, &id);
    Ok(custom_to_agent(&rec, st, can))
}

pub fn remove_custom_agent(data_dir: &Path, id: &str) -> Result<(), String> {
    if !id.starts_with("custom:") {
        return Err(tr!(
            "只能删除自定义 Agent（{id}）",
            "Only custom agents can be removed ({id})"
        ));
    }
    validate_agent_id(id)?;
    let mut list = load_custom_agents(data_dir);
    list.retain(|a| a.id != id);
    save_custom_agents(data_dir, &list)?;

    let mut state = load_state(data_dir);
    state.agents.remove(id);
    let _ = save_state(data_dir, &state);

    let mut defs = load_defaults(data_dir);
    if defs.remove(id).is_some() {
        let _ = save_defaults(data_dir, &defs);
    }

    let _ = remove_agent_caps(data_dir, id);
    Ok(())
}

pub fn load_defaults(data_dir: &Path) -> BTreeMap<String, BTreeMap<String, Value>> {
    let Ok(text) = fs::read_to_string(defaults_path(data_dir)) else {
        return BTreeMap::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_defaults(
    data_dir: &Path,
    defs: &BTreeMap<String, BTreeMap<String, Value>>,
) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(defs)
        .map_err(|e| tr!("保存选项默认值失败：{e}", "Failed to save defaults: {e}"))?;
    write_atomic(&defaults_path(data_dir), &bytes)
}

pub fn save_default_option(
    data_dir: &Path,
    agent_id: &str,
    option_id: &str,
    value: Value,
) -> Result<(), String> {
    if option_id.trim().is_empty() {
        return Ok(());
    }
    let mut defs = load_defaults(data_dir);
    defs.entry(agent_id.to_string())
        .or_default()
        .insert(option_id.to_string(), value);
    save_defaults(data_dir, &defs)
}

pub fn get_agent_defaults(data_dir: &Path, agent_id: &str) -> BTreeMap<String, Value> {
    load_defaults(data_dir).remove(agent_id).unwrap_or_default()
}

pub fn load_caps(data_dir: &Path) -> BTreeMap<String, AgentCan> {
    let Ok(text) = fs::read_to_string(caps_path(data_dir)) else {
        return BTreeMap::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_caps(data_dir: &Path, caps: &BTreeMap<String, AgentCan>) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(caps)
        .map_err(|e| tr!("保存 Agent 能力失败：{e}", "Failed to save agent caps: {e}"))?;
    write_atomic(&caps_path(data_dir), &bytes)
}

pub fn save_agent_caps(data_dir: &Path, agent_id: &str, can: AgentCan) -> Result<(), String> {
    if agent_id.trim().is_empty() {
        return Ok(());
    }
    let _guard = CAPS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut caps = load_caps(data_dir);
    caps.insert(agent_id.to_string(), can);
    save_caps(data_dir, &caps)
}

pub fn get_agent_caps(data_dir: &Path, agent_id: &str) -> Option<AgentCan> {
    load_caps(data_dir).get(agent_id).copied()
}

fn remove_agent_caps(data_dir: &Path, agent_id: &str) -> Result<(), String> {
    let _guard = CAPS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut caps = load_caps(data_dir);
    if caps.remove(agent_id).is_some() {
        save_caps(data_dir, &caps)?;
    }
    Ok(())
}

/// 在 `data_dir/agents/<id>/` 下查找有效的托管安装版本（优先 `state.active_version`）。
pub fn find_managed_install(
    data_dir: &Path,
    id: &str,
    active_version: Option<&str>,
) -> Option<(PathBuf, InstallMeta)> {
    let base = agents_dir(data_dir).join(id);
    if !base.is_dir() {
        return None;
    }
    if let Some(ver) = active_version {
        if validate_version(ver).is_ok() {
            let dir = base.join(ver);
            if let Some(meta) = read_valid_install_meta(&dir) {
                return Some((dir, meta));
            }
        }
    }
    let mut candidates: Vec<(String, PathBuf, InstallMeta)> = fs::read_dir(&base)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || validate_version(&name).is_err() {
                return None;
            }
            let dir = e.path();
            let meta = read_valid_install_meta(&dir)?;
            Some((name, dir, meta))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, d, m)| (d, m))
}

fn read_valid_install_meta(dir: &Path) -> Option<InstallMeta> {
    let meta_path = dir.join(INSTALL_META_FILE);
    let text = fs::read_to_string(meta_path).ok()?;
    let meta: InstallMeta = serde_json::from_str(&text).ok()?;
    match meta.kind.as_str() {
        "binary" | "npx" => {
            safe_join_inside(dir, &meta.entry).ok()?;
            Some(meta)
        }
        "uvx" => {
            if validate_pkg_spec(&meta.package) {
                Some(meta)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn custom_to_agent(
    rec: &CustomAgentRecord,
    st: Option<&AgentStateRecord>,
    can: Option<AgentCan>,
) -> Agent {
    let enabled = st.is_none_or(|s| s.enabled);
    let trust = st.is_some_and(|s| s.trust);
    Agent {
        id: rec.id.clone(),
        name: rec.name.clone(),
        description: String::new(),
        website: String::new(),
        icon: String::new(),
        source: "custom".to_string(),
        installed: Some(Installed {
            how: "custom".to_string(),
            version: String::new(),
            path: rec.command.clone(),
        }),
        latest: String::new(),
        needs: String::new(),
        enabled,
        trust,
        env: rec.env.clone(),
        command: rec.command.clone(),
        args: rec.args.clone(),
        can,
    }
}

/// 组装对外展示的全部 Agent（官方 + 自定义）。
pub fn list_agents(data_dir: &Path, refresh: bool, allow_network: bool) -> Vec<Agent> {
    let (reg_agents, icons) = load_registry(data_dir, refresh, allow_network);
    let state = load_state(data_dir);
    let caps = load_caps(data_dir);
    let has_node_22 = find_node_22().is_some();
    let has_uv = find_uv().is_some();

    let mut out = Vec::new();
    for ra in &reg_agents {
        let st = state.agents.get(&ra.id);
        let enabled = st.is_none_or(|s| s.enabled);
        let trust = st.is_some_and(|s| s.trust);
        let env = st.map(|s| s.env.clone()).unwrap_or_default();
        let active_ver = st.and_then(|s| s.active_version.as_deref());
        let needs = match &ra.dist {
            ChosenDist::Npx { .. } if !has_node_22 => "node".to_string(),
            ChosenDist::Uvx { .. } if !has_uv => "uv".to_string(),
            _ => String::new(),
        };

        // managed 优先于 system
        let (installed, command, args) =
            if let Some((dir, meta)) = find_managed_install(data_dir, &ra.id, active_ver) {
                let path = match meta.kind.as_str() {
                    "binary" | "npx" => safe_join_inside(&dir, &meta.entry)
                        .map(|p| strip_verbatim(p).to_string_lossy().into_owned())
                        .unwrap_or_else(|_| dir.to_string_lossy().into_owned()),
                    "uvx" => meta.package.clone(),
                    _ => dir.to_string_lossy().into_owned(),
                };
                (
                    Some(Installed {
                        how: "managed".to_string(),
                        version: meta.version.clone(),
                        path,
                    }),
                    String::new(),
                    meta.args,
                )
            } else if let Some(sys_path) = find_system_agent(&ra.id) {
                let sys_args = if !ra.dist.args().is_empty() {
                    ra.dist.args().to_vec()
                } else if let Some(spec) = system_spec(&ra.id) {
                    spec.default_args.iter().map(|s| (*s).to_string()).collect()
                } else {
                    Vec::new()
                };
                (
                    Some(Installed {
                        how: "system".to_string(),
                        version: String::new(),
                        path: sys_path.to_string_lossy().into_owned(),
                    }),
                    sys_path.to_string_lossy().into_owned(),
                    sys_args,
                )
            } else {
                (None, String::new(), ra.dist.args().to_vec())
            };

        out.push(Agent {
            id: ra.id.clone(),
            name: ra.name.clone(),
            description: ra.description.clone(),
            website: ra.website.clone(),
            icon: icons.get(&ra.id).cloned().unwrap_or_default(),
            source: "registry".to_string(),
            installed,
            latest: ra.version.clone(),
            needs,
            enabled,
            trust,
            env,
            command,
            args,
            can: caps.get(&ra.id).copied(),
        });
    }

    for rec in load_custom_agents(data_dir) {
        let st = state.agents.get(&rec.id);
        let can = caps.get(&rec.id).copied();
        out.push(custom_to_agent(&rec, st, can));
    }

    out
}

/// 根据 Agent ID 解析最终可执行程序、参数与合并后的环境变量。
pub fn resolve_launch_spec(
    data_dir: &Path,
    agent_id: &str,
    allow_network: bool,
) -> Result<LaunchSpec, String> {
    validate_agent_id(agent_id)?;
    let state = load_state(data_dir);
    let st = state.agents.get(agent_id);
    let user_env = st.map(|s| s.env.clone()).unwrap_or_default();

    if agent_id.starts_with("custom:") {
        let custom = load_custom_agents(data_dir)
            .into_iter()
            .find(|a| a.id == agent_id)
            .ok_or_else(|| {
                tr!(
                    "找不到自定义 Agent：{agent_id}",
                    "Custom agent not found: {agent_id}"
                )
            })?;
        let mut env = custom.env;
        env.extend(user_env);
        return Ok(LaunchSpec {
            program: custom.command,
            args: custom.args,
            env,
            install_dir: None,
        });
    }

    let mut env = Vec::new();
    if let Some(spec) = system_spec(agent_id) {
        for &(k, v) in spec.default_env {
            env.push((k.to_string(), v.to_string()));
        }
    }

    let active_ver = st.and_then(|s| s.active_version.as_deref());
    if let Some((dir, meta)) = find_managed_install(data_dir, agent_id, active_ver) {
        env.extend(meta.env);
        env.extend(user_env);
        return match meta.kind.as_str() {
            "binary" => {
                let exe = safe_join_inside(&dir, &meta.entry)?;
                Ok(LaunchSpec {
                    program: exe.to_string_lossy().into_owned(),
                    args: meta.args,
                    env,
                    install_dir: Some(strip_verbatim(dir)),
                })
            }
            "npx" => {
                let (node, _) = find_node_22().ok_or_else(|| {
                    tr!(
                        "启动此 Agent 需要 Node.js 22 或以上版本，请先安装 Node.js 后重试",
                        "Node.js 22 or newer is required to run this agent"
                    )
                })?;
                let script = safe_join_inside(&dir, &meta.entry)?;
                let mut args = vec![script.to_string_lossy().into_owned()];
                args.extend(meta.args);
                Ok(LaunchSpec {
                    program: node.to_string_lossy().into_owned(),
                    args,
                    env,
                    install_dir: Some(strip_verbatim(dir)),
                })
            }
            "uvx" => {
                let uv = find_uv().ok_or_else(|| {
                    tr!(
                        "启动此 Agent 需要安装 uv，请先安装 uv 后重试",
                        "uv is required to run this agent"
                    )
                })?;
                let mut args = vec!["tool".to_string(), "run".to_string(), meta.package];
                args.extend(meta.args);
                Ok(LaunchSpec {
                    program: uv.to_string_lossy().into_owned(),
                    args,
                    env,
                    install_dir: Some(strip_verbatim(dir)),
                })
            }
            other => Err(tr!(
                "不支持的安装类型：{other}",
                "Unsupported install kind: {other}"
            )),
        };
    }

    if let Some(sys_path) = find_system_agent(agent_id) {
        let (reg_agents, _) = load_registry(data_dir, false, allow_network);
        let reg = reg_agents.into_iter().find(|a| a.id == agent_id);
        let args = if let Some(ra) = &reg {
            env.extend(ra.dist.env().iter().cloned());
            if !ra.dist.args().is_empty() {
                ra.dist.args().to_vec()
            } else {
                system_spec(agent_id)
                    .map(|s| s.default_args.iter().map(|x| (*x).to_string()).collect())
                    .unwrap_or_default()
            }
        } else {
            system_spec(agent_id)
                .map(|s| s.default_args.iter().map(|x| (*x).to_string()).collect())
                .unwrap_or_default()
        };
        env.extend(user_env);
        return Ok(LaunchSpec {
            program: sys_path.to_string_lossy().into_owned(),
            args,
            env,
            install_dir: None,
        });
    }

    Err(tr!(
        "Agent 尚未安装：{agent_id}。请先在 Agent 列表里安装后再开始对话。",
        "Agent is not installed: {agent_id}. Install it first before chatting."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version_after(cached: Option<&str>, website: &str, latest: Option<&str>) -> String {
        let extra = &EXTRA_AGENTS[0];
        let mut raw = RawRegistry {
            version: String::new(),
            agents: Vec::new(),
        };
        if let Some(v) = cached {
            let mut a = extra.entry(v);
            a.website = website.to_string();
            raw.agents.push(a);
        }
        add_extra_agents(&mut raw, |_| latest.map(str::to_string));
        assert_eq!(raw.agents.len(), 1);
        let valid = parse_and_filter_registry(&raw);
        assert_eq!(valid[0].name, extra.name);
        let ChosenDist::Npx { package, .. } = &valid[0].dist else {
            panic!("应该从 npm 装");
        };
        assert_eq!(package, &format!("{}@{}", extra.package, valid[0].version));
        valid[0].version.clone()
    }

    #[test]
    fn extra_agents_join_the_registry() {
        let ours = EXTRA_AGENTS[0].website;
        let pinned = EXTRA_AGENTS[0].version;
        assert_eq!(version_after(None, "", None), pinned);
        assert_eq!(version_after(None, "", Some("99.0.1")), "99.0.1");
        // 上次刷新查到的新版本留着；比自带的旧、测试版、乱写的都不要
        assert_eq!(version_after(Some("99.0.1"), ours, None), "99.0.1");
        assert_eq!(version_after(Some("0.1.0"), ours, None), pinned);
        assert_eq!(version_after(None, "", Some("99.0.0-rc.1")), pinned);
        assert_eq!(version_after(None, "", Some("../99")), pinned);
        // 官方清单以后收了它，就用官方的
        assert_eq!(
            version_after(Some("0.1.0"), "https://example.com", Some("99.0.0")),
            "0.1.0"
        );
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p = std::env::temp_dir()
                .join(format!("vibec-reg-test-{name}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn legacy_state_without_trust_defaults_to_false() {
        let tmp = TempDir::new("legacy-trust");
        let p = state_path(&tmp.0);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(
            &p,
            r#"{
                "agents": {
                    "goose": {
                        "enabled": false,
                        "env": [["FOO", "bar"]],
                        "active_version": "1.2.3"
                    }
                }
            }"#,
        )
        .unwrap();

        let state = load_state(&tmp.0);
        let rec = state.agents.get("goose").unwrap();
        assert!(!rec.enabled);
        assert_eq!(rec.env, vec![("FOO".to_string(), "bar".to_string())]);
        assert_eq!(rec.active_version.as_deref(), Some("1.2.3"));
        assert!(!rec.trust);
        assert!(!is_trusted(&tmp.0, "goose"));
        assert!(!is_trusted(&tmp.0, "missing"));
    }

    #[test]
    fn set_trust_persists_and_preserves_other_fields() {
        let tmp = TempDir::new("set-trust");
        assert!(!is_trusted(&tmp.0, "goose"));

        // 首次打开保持默认 enabled == true
        set_trust(&tmp.0, "goose", true).unwrap();
        assert!(is_trusted(&tmp.0, "goose"));
        let st = load_state(&tmp.0);
        assert!(st.agents["goose"].enabled);

        // 已有 enabled/env 时修改 trust 不覆盖其他字段
        set_enabled(&tmp.0, "goose", false).unwrap();
        set_env(&tmp.0, "goose", vec![("K".to_string(), "V".to_string())]).unwrap();
        set_trust(&tmp.0, "goose", false).unwrap();
        assert!(!is_trusted(&tmp.0, "goose"));
        set_trust(&tmp.0, "goose", true).unwrap();
        assert!(is_trusted(&tmp.0, "goose"));
        let st2 = load_state(&tmp.0);
        let rec = &st2.agents["goose"];
        assert!(!rec.enabled);
        assert_eq!(rec.env, vec![("K".to_string(), "V".to_string())]);
        assert!(rec.trust);

        // 自定义 Agent ID
        set_trust(&tmp.0, "custom:my-agent", true).unwrap();
        assert!(is_trusted(&tmp.0, "custom:my-agent"));
        set_trust(&tmp.0, "custom:my-agent", false).unwrap();
        assert!(!is_trusted(&tmp.0, "custom:my-agent"));

        // 非法 ID 报错
        assert!(set_trust(&tmp.0, "../bad", true).is_err());
    }
}
