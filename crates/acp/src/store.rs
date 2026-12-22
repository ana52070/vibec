//! 对话记录存储：`<主工作区>/.vibec/issues/chats/<id>/chat.json`、`log.jsonl`、`pics/`。
//! 相邻同类文字片段合并落盘；单条工具输出超过 200 KB 截断；坏行跳过；存盘失败只报一次不影响对话。

use crate::types::Chat;
use crate::util::{is_symlink_or_reparse, now_ms, truncate_utf8, validate_chat_id, write_atomic};
use base64::Engine;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use vibec_lang::tr;

/// 单条工具输出上限：200 KB（同时用于推送与落盘）。
pub const MAX_TOOL_OUTPUT_BYTES: usize = 200 * 1024;
/// 用户上传图片解码后上限：20 MB。
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;

static CHAT_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn chats_dir(main_root: &Path) -> PathBuf {
    main_root.join(".vibec").join("issues").join("chats")
}

pub fn chat_dir(main_root: &Path, chat_id: &str) -> PathBuf {
    chats_dir(main_root).join(chat_id)
}

pub fn chat_meta_path(main_root: &Path, chat_id: &str) -> PathBuf {
    chat_dir(main_root, chat_id).join("chat.json")
}

pub fn chat_log_path(main_root: &Path, chat_id: &str) -> PathBuf {
    chat_dir(main_root, chat_id).join("log.jsonl")
}

pub fn chat_pics_dir(main_root: &Path, chat_id: &str) -> PathBuf {
    chat_dir(main_root, chat_id).join("pics")
}

/// 列出项目下的全部对话，按 `updated` 倒序（坏记录跳过）。
pub fn list_chats(main_root: &Path) -> Vec<Chat> {
    let dir = chats_dir(main_root);
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || validate_chat_id(&name).is_err() {
            continue;
        }
        let path = entry.path().join("chat.json");
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(chat) = serde_json::from_str::<Chat>(&text) {
            out.push(chat);
        }
    }
    out.sort_by(|a, b| {
        b.updated
            .cmp(&a.updated)
            .then_with(|| b.created.cmp(&a.created))
    });
    out
}

/// 新建对话记录（只落盘 `chat.json`，不启动进程）。
pub fn create_chat(main_root: &Path, agent_id: &str, issue: Option<u64>) -> Result<Chat, String> {
    vibec_flow::ensure_gitignore(main_root)?;
    let now = now_ms();
    let seq = CHAT_SEQ.fetch_add(1, Ordering::Relaxed);
    let id = format!("c-{now}-{seq}");
    let chat = Chat {
        id: id.clone(),
        agent: agent_id.to_string(),
        title: tr!("新对话", "New chat"),
        issue,
        created: now,
        updated: now,
        session: String::new(),
        turns: 0,
    };
    save_chat(main_root, &chat)?;
    Ok(chat)
}

pub fn load_chat(main_root: &Path, chat_id: &str) -> Result<Chat, String> {
    validate_chat_id(chat_id)?;
    let path = chat_meta_path(main_root, chat_id);
    let text = fs::read_to_string(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            tr!("找不到对话：{chat_id}", "Chat not found: {chat_id}")
        } else {
            tr!("读取对话信息失败：{e}", "Failed to read chat metadata: {e}")
        }
    })?;
    serde_json::from_str(&text)
        .map_err(|e| tr!("对话信息已损坏：{e}", "Chat metadata is corrupted: {e}"))
}

pub fn save_chat(main_root: &Path, chat: &Chat) -> Result<(), String> {
    validate_chat_id(&chat.id)?;
    let bytes = serde_json::to_vec_pretty(chat)
        .map_err(|e| tr!("序列化对话信息失败：{e}", "Failed to serialize chat: {e}"))?;
    write_atomic(&chat_meta_path(main_root, &chat.id), &bytes)
}

/// 改对话信息。名字、会话号、时间由不同线程改，读和写之间不能被别人插进来。
pub fn edit_chat(
    main_root: &Path,
    chat_id: &str,
    change: impl FnOnce(&mut Chat),
) -> Result<Chat, String> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut chat = load_chat(main_root, chat_id)?;
    change(&mut chat);
    save_chat(main_root, &chat)?;
    Ok(chat)
}

pub fn rename_chat(main_root: &Path, chat_id: &str, title: &str) -> Result<Chat, String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(tr!("对话标题不能为空", "Chat title cannot be empty"));
    }
    edit_chat(main_root, chat_id, |chat| {
        chat.title = trimmed.chars().take(120).collect();
    })
}

/// 将对话目录移入系统回收站。
pub fn delete_chat(main_root: &Path, chat_id: &str) -> Result<(), String> {
    validate_chat_id(chat_id)?;
    let base = chats_dir(main_root);
    let dir = chat_dir(main_root, chat_id);
    if !dir.exists() {
        return Ok(());
    }
    let meta = fs::symlink_metadata(&dir)
        .map_err(|e| tr!("检查对话目录失败：{e}", "Failed to inspect chat dir: {e}"))?;
    if is_symlink_or_reparse(&meta) {
        return Err(tr!(
            "对话目录是符号链接或联接，拒绝删除",
            "Chat directory is a symlink or junction; refusing to delete"
        ));
    }
    let canon_base = fs::canonicalize(&base)
        .map_err(|e| tr!("解析目录失败：{e}", "Failed to canonicalize chats dir: {e}"))?;
    let canon_dir = fs::canonicalize(&dir)
        .map_err(|e| tr!("解析目录失败：{e}", "Failed to canonicalize chat dir: {e}"))?;
    if canon_dir.parent() != Some(canon_base.as_path()) {
        return Err(tr!(
            "对话路径超出允许范围，拒绝删除",
            "Chat path is outside chats directory"
        ));
    }
    trash::delete(&dir).map_err(|e| {
        tr!(
            "移入回收站失败：{e}",
            "Failed to move chat folder to Recycle Bin: {e}"
        )
    })
}

/// 处理用户消息中的图片块：解码存到 `pics/`，返回 `(发给 Agent 的原块, 推界面/落盘的 path 块)`。
pub fn prepare_user_blocks(
    main_root: &Path,
    chat_id: &str,
    blocks: Vec<Value>,
) -> Result<(Vec<Value>, Vec<Value>), String> {
    let mut for_agent = Vec::with_capacity(blocks.len());
    let mut for_log = Vec::with_capacity(blocks.len());
    let mut next_pic: Option<u32> = None;

    for block in blocks {
        let is_image = block.get("type").and_then(Value::as_str) == Some("image");
        let data_opt = block.get("data").and_then(Value::as_str);
        if is_image {
            if let Some(b64) = data_opt {
                let mime = block
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .unwrap_or("image/png");
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(b64.trim())
                    .map_err(|e| tr!("图片编码无效：{e}", "Invalid image base64 data: {e}"))?;
                if bytes.is_empty() {
                    return Err(tr!("图片内容为空", "Image data is empty"));
                }
                if bytes.len() > MAX_IMAGE_BYTES {
                    return Err(tr!(
                        "单张图片不能超过 20 MB",
                        "Single image exceeds 20 MB limit"
                    ));
                }
                let pics = chat_pics_dir(main_root, chat_id);
                fs::create_dir_all(&pics)
                    .map_err(|e| tr!("创建图片目录失败：{e}", "Failed to create pics dir: {e}"))?;
                let idx = match next_pic {
                    Some(n) => n,
                    None => next_pic_index(&pics),
                };
                next_pic = Some(idx + 1);
                let ext = mime_to_ext(mime);
                let file_name = format!("{idx}.{ext}");
                let dest = pics.join(&file_name);
                fs::write(&dest, &bytes)
                    .map_err(|e| tr!("保存图片失败：{e}", "Failed to save image: {e}"))?;
                let rel = format!(".vibec/issues/chats/{chat_id}/pics/{file_name}");

                let mut stored = block.clone();
                if let Some(obj) = stored.as_object_mut() {
                    obj.remove("data");
                    obj.insert("path".to_string(), Value::String(rel));
                }
                for_agent.push(block);
                for_log.push(stored);
                continue;
            }
        }
        for_agent.push(block.clone());
        for_log.push(block);
    }
    Ok((for_agent, for_log))
}

fn next_pic_index(pics_dir: &Path) -> u32 {
    let mut max_idx = 0u32;
    if let Ok(entries) = fs::read_dir(pics_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some((stem, _)) = name.split_once('.') {
                if let Ok(n) = stem.parse::<u32>() {
                    max_idx = max_idx.max(n);
                }
            }
        }
    }
    max_idx + 1
}

fn mime_to_ext(mime: &str) -> &'static str {
    let lower = mime.to_ascii_lowercase();
    if lower.contains("png") {
        "png"
    } else if lower.contains("jpeg") || lower.contains("jpg") {
        "jpg"
    } else if lower.contains("webp") {
        "webp"
    } else if lower.contains("gif") {
        "gif"
    } else if lower.contains("bmp") {
        "bmp"
    } else {
        "bin"
    }
}

/// 截断工具调用更新中超过 200 KB 的文本字段（推送和落盘前均调用）。
pub fn truncate_tool_update(update: &mut Value) {
    let Some(obj) = update.as_object_mut() else {
        return;
    };
    let kind = obj
        .get("sessionUpdate")
        .and_then(Value::as_str)
        .unwrap_or("");
    let is_tool =
        matches!(kind, "tool_call" | "tool_call_update") || obj.contains_key("toolCallId");
    if !is_tool {
        return;
    }

    if let Some(Value::Array(items)) = obj.get_mut("content") {
        let mut budget = MAX_TOOL_OUTPUT_BYTES;
        for item in items.iter_mut() {
            truncate_tool_content_item(item, &mut budget);
        }
    }
    if let Some(raw_out) = obj.get_mut("rawOutput") {
        truncate_json_field(raw_out, MAX_TOOL_OUTPUT_BYTES);
    }
    if let Some(Value::Object(meta)) = obj.get_mut("_meta") {
        if let Some(Value::Object(cc)) = meta.get_mut("claudeCode") {
            if let Some(resp) = cc.get_mut("toolResponse") {
                truncate_json_field(resp, MAX_TOOL_OUTPUT_BYTES);
            }
        }
    }
}

fn truncate_tool_content_item(item: &mut Value, budget: &mut usize) {
    let Some(obj) = item.as_object_mut() else {
        return;
    };
    if let Some(Value::Object(inner)) = obj.get_mut("content") {
        if let Some(Value::String(text)) = inner.get_mut("text") {
            truncate_string_in_place(text, budget);
        }
    }
    for key in ["newText", "oldText"] {
        if let Some(Value::String(text)) = obj.get_mut(key) {
            let mut local = MAX_TOOL_OUTPUT_BYTES;
            truncate_string_in_place(text, &mut local);
        }
    }
}

fn truncate_json_field(val: &mut Value, max_bytes: usize) {
    match val {
        Value::String(s) => {
            let mut budget = max_bytes;
            truncate_string_in_place(s, &mut budget);
        }
        Value::Object(map) => {
            let serialized_len = serde_json::to_string(map).map(|s| s.len()).unwrap_or(0);
            if serialized_len <= max_bytes {
                return;
            }
            let mut budget = max_bytes;
            for (_, v) in map.iter_mut() {
                if let Value::String(s) = v {
                    truncate_string_in_place(s, &mut budget);
                }
            }
            let after_len = serde_json::to_string(map).map(|s| s.len()).unwrap_or(0);
            if after_len > max_bytes {
                let raw = serde_json::to_string(map).unwrap_or_default();
                let mut s = raw;
                let mut b = max_bytes;
                truncate_string_in_place(&mut s, &mut b);
                *val = Value::String(s);
            }
        }
        other => {
            let raw = serde_json::to_string(&*other).unwrap_or_default();
            if raw.len() > max_bytes {
                let mut s = raw;
                let mut b = max_bytes;
                truncate_string_in_place(&mut s, &mut b);
                *other = Value::String(s);
            }
        }
    }
}

fn truncate_string_in_place(s: &mut String, budget: &mut usize) {
    if s.len() <= *budget {
        *budget -= s.len();
        return;
    }
    let orig = s.len();
    let head = truncate_utf8(s, *budget).to_string();
    let note = tr!(
        "\n…（输出超过 200 KB，已截断，原长 {orig} 字节）",
        "\n…(truncated: output exceeded 200 KB, original {orig} bytes)"
    );
    *s = format!("{head}{note}");
    *budget = 0;
}

/// 追加写 `log.jsonl`，相邻同类的文字片段合并后再写；写入失败只报一次，不中断对话。
pub struct ChatLogWriter {
    path: PathBuf,
    pending_chunk: Option<Value>,
    failed_reported: bool,
}

impl ChatLogWriter {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            pending_chunk: None,
            failed_reported: false,
        }
    }

    pub fn push(&mut self, event: &Value) -> Option<String> {
        if let Some((kind, mid, chunk_text)) = extract_mergeable_text_chunk(event) {
            if let Some(prev) = &mut self.pending_chunk {
                if let Some((p_kind, p_mid, _)) = extract_mergeable_text_chunk(prev) {
                    if p_kind == kind && p_mid == mid {
                        if let Some(dst) = prev
                            .get("u")
                            .and_then(|u| u.get("content"))
                            .and_then(|c| c.get("text"))
                            .and_then(Value::as_str)
                            .map(str::to_string)
                        {
                            let merged = format!("{dst}{chunk_text}");
                            if let Some(slot) = prev
                                .get_mut("u")
                                .and_then(|u| u.get_mut("content"))
                                .and_then(|c| c.get_mut("text"))
                            {
                                *slot = Value::String(merged);
                                return None;
                            }
                        }
                    }
                }
            }
            let err = self.flush();
            self.pending_chunk = Some(event.clone());
            return err;
        }

        let first_err = self.flush();
        let second_err = self.append_line(event);
        first_err.or(second_err)
    }

    pub fn flush(&mut self) -> Option<String> {
        let event = self.pending_chunk.take()?;
        self.append_line(&event)
    }

    fn append_line(&mut self, event: &Value) -> Option<String> {
        let res = (|| -> std::io::Result<()> {
            if let Some(parent) = self.path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)?;
            let line = serde_json::to_string(event)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            file.write_all(line.as_bytes())?;
            file.write_all(b"\n")?;
            Ok(())
        })();
        match res {
            Ok(()) => None,
            Err(e) => {
                if self.failed_reported {
                    return None;
                }
                self.failed_reported = true;
                Some(tr!(
                    "保存对话记录失败（不影响当前对话）：{e}",
                    "Failed to save chat log (conversation continues): {e}"
                ))
            }
        }
    }
}

impl Drop for ChatLogWriter {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

fn extract_mergeable_text_chunk(event: &Value) -> Option<(&str, &str, &str)> {
    if event.get("k")?.as_str()? != "up" {
        return None;
    }
    let u = event.get("u")?;
    let kind = u.get("sessionUpdate")?.as_str()?;
    if !matches!(kind, "agent_message_chunk" | "agent_thought_chunk") {
        return None;
    }
    let content = u.get("content")?;
    if content.get("type")?.as_str()? != "text" {
        return None;
    }
    let text = content.get("text")?.as_str()?;
    let mid = u.get("messageId").and_then(Value::as_str).unwrap_or("");
    Some((kind, mid, text))
}

/// 读回对话记录：坏行跳过；`opts`、`usage_update`、`available_commands_update` 各只保留最后一条。
pub fn read_chat_log(main_root: &Path, chat_id: &str) -> Vec<Value> {
    let path = chat_log_path(main_root, chat_id);
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut events = Vec::new();
    let mut last_opts: Option<usize> = None;
    let mut last_usage: Option<usize> = None;
    let mut last_cmds: Option<usize> = None;

    for raw_line in reader.split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&raw_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if !v.is_object() {
            continue;
        }
        let idx = events.len();
        match v.get("k").and_then(Value::as_str) {
            Some("opts") => last_opts = Some(idx),
            Some("up") => match v
                .get("u")
                .and_then(|u| u.get("sessionUpdate"))
                .and_then(Value::as_str)
            {
                Some("usage_update") => last_usage = Some(idx),
                Some("available_commands_update") => last_cmds = Some(idx),
                _ => {}
            },
            _ => {}
        }
        events.push(v);
    }

    events
        .into_iter()
        .enumerate()
        .filter(|(idx, v)| match v.get("k").and_then(Value::as_str) {
            Some("opts") => last_opts == Some(*idx),
            Some("up") => match v
                .get("u")
                .and_then(|u| u.get("sessionUpdate"))
                .and_then(Value::as_str)
            {
                Some("usage_update") => last_usage == Some(*idx),
                Some("available_commands_update") => last_cmds == Some(*idx),
                _ => true,
            },
            _ => true,
        })
        .map(|(_, v)| v)
        .collect()
}

/// 构造一个带时间戳的空 state 事件。
pub fn state_event(
    state: &str,
    how: &str,
    code: Option<i64>,
    text: &str,
    auth: bool,
    methods: &[Value],
) -> Value {
    json!({
        "k": "state",
        "t": now_ms(),
        "state": state,
        "how": how,
        "code": code,
        "text": text,
        "auth": auth,
        "methods": methods,
    })
}
