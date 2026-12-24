//! Vibec ACP 后台库：官方清单拉取/缓存/安装、自定义 Agent、ACP 会话与聊天记录管理。

pub mod env_tools;
pub mod install;
pub mod job;
pub mod protocol;
pub mod registry;
pub mod session;
pub mod store;
pub mod svg;
pub mod types;
pub mod util;

pub use session::{AcpManager, EventSink, LogSink, DEFAULT_INIT_TIMEOUT};
pub use types::{
    Agent, AgentCan, Chat, ChatContext, ChatEventEnvelope, ChatForkFrom, ChatMarkChange,
    ChatSearchMatch, ChatSearchResult, ChatTokens, CustomAgentInput, ImportFailed, ImportProgress,
    ImportResult, ImportSessionItem, Installed, OpenChatResult, Progress, RemoteSession,
    TerminalCommand,
};
