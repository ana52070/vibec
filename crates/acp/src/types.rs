//! 对外与前端约定的数据结构（字段名严格对应《后台约定》§9）。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 已安装状态。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Installed {
    /// "managed" | "system" | "custom"
    pub how: String,
    pub version: String,
    pub path: String,
}

/// Agent 上次或当前握手声明的能力（对应 `caps.json`）。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentCan {
    #[serde(default)]
    pub fork: bool,
    #[serde(default)]
    pub list: bool,
    #[serde(default)]
    pub load: bool,
    #[serde(default)]
    pub resume: bool,
}

/// 返回给界面的 Agent 条目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub description: String,
    pub website: String,
    pub icon: String,
    /// "registry" | "custom"
    pub source: String,
    pub installed: Option<Installed>,
    pub latest: String,
    /// "" | "node" | "uv"
    pub needs: String,
    pub enabled: bool,
    /// 自动同意权限请求开关（默认 false，每次问人）。
    #[serde(default)]
    pub trust: bool,
    pub env: Vec<(String, String)>,
    pub command: String,
    pub args: Vec<String>,
    /// 上次握手记下的能力；没连过为 null。
    #[serde(default)]
    pub can: Option<AgentCan>,
}

/// 新增或编辑自定义 Agent 的入参。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAgentInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

/// 安装进度事件。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Progress {
    /// "download" | "check" | "unpack" | "npm" | "done"
    pub step: String,
    pub text: String,
    pub done: u64,
    pub total: u64,
}

/// 对话累计 Token 用量。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatTokens {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
    #[serde(default)]
    pub total: u64,
}

/// 最近一次 `usage_update` 的上下文窗口占用。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatContext {
    #[serde(default)]
    pub used: u64,
    #[serde(default)]
    pub size: u64,
}

/// 分叉来源信息。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatForkFrom {
    pub chat: String,
    pub title: String,
    pub turn: u32,
}

#[derive(Deserialize)]
struct ChatRaw {
    id: String,
    agent: String,
    title: String,
    #[serde(default)]
    issue: Option<u64>,
    created: i64,
    updated: i64,
    #[serde(default)]
    session: String,
    #[serde(default)]
    turns: u32,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    pinned: u64,
    #[serde(default)]
    ended: i64,
    #[serde(default)]
    seen: i64,
    #[serde(default)]
    model: String,
    #[serde(default)]
    branch: String,
    #[serde(default)]
    tokens: ChatTokens,
    #[serde(default)]
    context: ChatContext,
    #[serde(default)]
    spent: u64,
    #[serde(default)]
    from: Option<ChatForkFrom>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    named: bool,
}

impl From<ChatRaw> for Chat {
    fn from(raw: ChatRaw) -> Self {
        let status = raw.status.filter(|s| !s.is_empty()).unwrap_or_else(|| {
            if raw.turns > 0 {
                "review".to_string()
            } else {
                "doing".to_string()
            }
        });
        Self {
            id: raw.id,
            agent: raw.agent,
            title: raw.title,
            issue: raw.issue,
            created: raw.created,
            updated: raw.updated,
            session: raw.session,
            turns: raw.turns,
            status,
            pinned: raw.pinned,
            ended: raw.ended,
            seen: raw.seen,
            model: raw.model,
            branch: raw.branch,
            tokens: raw.tokens,
            context: raw.context,
            spent: raw.spent,
            from: raw.from,
            source: raw.source,
            named: raw.named,
        }
    }
}

/// 对话元数据（chat.json）。旧记录缺新字段时按默认值读出，缺 `status` 时按 `turns` 推断。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(from = "ChatRaw")]
pub struct Chat {
    pub id: String,
    pub agent: String,
    pub title: String,
    pub issue: Option<u64>,
    pub created: i64,
    pub updated: i64,
    #[serde(default)]
    pub session: String,
    #[serde(default)]
    pub turns: u32,
    pub status: String,
    pub pinned: u64,
    pub ended: i64,
    pub seen: i64,
    pub model: String,
    pub branch: String,
    pub tokens: ChatTokens,
    pub context: ChatContext,
    pub spent: u64,
    pub from: Option<ChatForkFrom>,
    pub source: String,
    pub named: bool,
}

/// `chat_open` 返回值。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenChatResult {
    pub chat: Chat,
    pub events: Vec<Value>,
    /// null | "starting" | "ready" | "running"
    pub live: Option<String>,
    pub asks: Vec<Value>,
    /// 对话在跑就用当前握手结果，否则用 `caps.json` 缓存。
    #[serde(default)]
    pub can: Option<AgentCan>,
}

/// `chat_mark` 变更内容。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatMarkChange {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub seen: Option<bool>,
}

/// `chat_search` 单条命中。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatSearchMatch {
    pub turn: u32,
    /// "user" | "agent"
    pub who: String,
    pub text: String,
}

/// `chat_search` 单个对话结果。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatSearchResult {
    pub id: String,
    pub hits: Vec<ChatSearchMatch>,
}

/// `chat_sessions` 返回条目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemoteSession {
    pub session: String,
    pub title: String,
    pub updated: i64,
    pub known: Option<String>,
}

/// `chat_import` 单条入参。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportSessionItem {
    pub session: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub updated: i64,
}

/// `chat_import` 进度事件。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
}

/// `chat_import` 失败条目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportFailed {
    pub session: String,
    pub error: String,
}

/// `chat_import` 返回值。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub done: Vec<Chat>,
    pub failed: Vec<ImportFailed>,
}

/// 终端登录命令。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TerminalCommand {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// 推给 `chat_listen` Channel 的包裹结构。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEventEnvelope {
    pub chat: String,
    pub e: Value,
}
