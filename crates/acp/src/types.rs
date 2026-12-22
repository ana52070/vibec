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
    pub env: Vec<(String, String)>,
    pub command: String,
    pub args: Vec<String>,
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

/// 对话元数据（chat.json）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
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
}

/// `chat_open` 返回值。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenChatResult {
    pub chat: Chat,
    pub events: Vec<Value>,
    /// null | "starting" | "ready" | "running"
    pub live: Option<String>,
    pub asks: Vec<Value>,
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
