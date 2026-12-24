//! 对话记录存储：`<主工作区>/.vibec/issues/chats/<id>/chat.json`、`log.jsonl`、`pics/`。
//! 相邻同类文字片段合并落盘；单条工具输出超过 200 KB 截断；坏行跳过；存盘失败只报一次不影响对话。

use crate::types::{
    Chat, ChatContext, ChatForkFrom, ChatMarkChange, ChatSearchMatch, ChatSearchResult, ChatTokens,
};
use crate::util::{
    is_symlink_or_reparse, now_ms, safe_join_inside, sanitize_rel_path, sha256_hex, strip_verbatim,
    truncate_utf8, validate_chat_id, write_atomic, TempDirGuard,
};
use base64::Engine;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use vibec_lang::tr;

/// 单条工具输出上限：200 KB（同时用于推送与落盘）。
pub const MAX_TOOL_OUTPUT_BYTES: usize = 200 * 1024;
/// 用户上传图片解码后上限：20 MB。
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
/// 搜索最多返回的对话数与每对话命中数上限。
pub const MAX_SEARCH_CHATS: usize = 50;
pub const MAX_SEARCH_HITS_PER_CHAT: usize = 3;

const FORK_SUFFIX_ZH: &str = "（分叉）";
const FORK_SUFFIX_EN: &str = " (fork)";

static CHAT_SEQ: AtomicU64 = AtomicU64::new(1);
static CHAT_EDIT_LOCK: Mutex<()> = Mutex::new(());

pub fn next_chat_id(now: i64) -> String {
    let seq = CHAT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("c-{now}-{seq}")
}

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
    let id = next_chat_id(now);
    let chat = Chat {
        id,
        agent: agent_id.to_string(),
        title: tr!("新对话", "New chat"),
        issue,
        created: now,
        updated: now,
        session: String::new(),
        turns: 0,
        status: "doing".to_string(),
        pinned: 0,
        ended: 0,
        seen: 0,
        model: String::new(),
        branch: String::new(),
        tokens: ChatTokens::default(),
        context: ChatContext::default(),
        spent: 0,
        from: None,
        source: String::new(),
        named: false,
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
    let _guard = CHAT_EDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut chat = load_chat(main_root, chat_id)?;
    change(&mut chat);
    save_chat(main_root, &chat)?;
    Ok(chat)
}

/// 在同一把锁下按条件修改对话信息；闭包返回 `false` 时不写盘并返回 `Ok(None)`。
pub fn edit_chat_if(
    main_root: &Path,
    chat_id: &str,
    change: impl FnOnce(&mut Chat) -> bool,
) -> Result<Option<Chat>, String> {
    let _guard = CHAT_EDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut chat = load_chat(main_root, chat_id)?;
    if !change(&mut chat) {
        return Ok(None);
    }
    save_chat(main_root, &chat)?;
    Ok(Some(chat))
}

pub fn rename_chat(main_root: &Path, chat_id: &str, title: &str) -> Result<Chat, String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(tr!("对话标题不能为空", "Chat title cannot be empty"));
    }
    edit_chat(main_root, chat_id, |chat| {
        chat.title = trimmed.chars().take(120).collect();
        chat.named = true;
    })
}

pub fn validate_chat_status(status: &str) -> Result<(), String> {
    match status {
        "doing" | "review" | "done" | "cancelled" => Ok(()),
        _ => Err(tr!(
            "不支持的对话状态：{status}",
            "Unsupported chat status: {status}"
        )),
    }
}

/// 标记对话状态、置顶或已读；不修改 `updated`。
pub fn mark_chat(main_root: &Path, chat_id: &str, change: &ChatMarkChange) -> Result<Chat, String> {
    if let Some(status) = change.status.as_deref() {
        validate_chat_status(status)?;
    }
    let now = now_ms();
    edit_chat(main_root, chat_id, |chat| {
        if let Some(status) = change.status.as_deref() {
            chat.status = status.to_string();
        }
        if let Some(pinned) = change.pinned {
            if pinned {
                if chat.pinned == 0 {
                    chat.pinned = now.max(0) as u64;
                }
            } else {
                chat.pinned = 0;
            }
        }
        if let Some(seen) = change.seen {
            chat.seen = if seen { now.max(chat.ended) } else { 0 };
        }
    })
}

/// 取用户消息里第一个 text 块的第一行，去空白后最多 40 个字。
pub fn extract_first_line_title(blocks: &[Value]) -> Option<String> {
    let raw = blocks.iter().find_map(|b| {
        (b.get("type").and_then(Value::as_str) == Some("text"))
            .then(|| b.get("text").and_then(Value::as_str))
            .flatten()
    })?;
    let line = raw.trim().lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(40).collect())
}

/// 规范化 Agent 推送的自动标题（取第一行、去空白、最多 120 字）。
pub fn normalize_auto_title(raw: &str) -> Option<String> {
    let line = raw.trim().lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(120).collect())
}

/// 将 ACP `PromptResponse.usage` 累加到对话统计中。
pub fn add_usage_to_tokens(tokens: &mut ChatTokens, usage: &Value) {
    if !usage.is_object() {
        return;
    }
    let input = usage
        .get("inputTokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let output = usage
        .get("outputTokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_read = usage
        .get("cachedReadTokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_write = usage
        .get("cachedWriteTokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total = usage
        .get("totalTokens")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| {
            input
                .saturating_add(output)
                .saturating_add(cache_read)
                .saturating_add(cache_write)
        });
    tokens.input = tokens.input.saturating_add(input);
    tokens.output = tokens.output.saturating_add(output);
    tokens.cache_read = tokens.cache_read.saturating_add(cache_read);
    tokens.cache_write = tokens.cache_write.saturating_add(cache_write);
    tokens.total = tokens.total.saturating_add(total);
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

/// 处理用户消息中的图片块：
/// - 带 `data`：解码存到当前对话 `pics/`，记录里改成 `path`；
/// - 只有 `path`：校验位于 `.vibec/issues/chats/<合法 id>/pics/` 且无越界/符号链接，读出 base64 发给 Agent（来自别的对话时复制到本对话 `pics/`）。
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
        if is_image {
            if let Some(b64) = block.get("data").and_then(Value::as_str) {
                let mime = block
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .unwrap_or("image/png");
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(b64.trim())
                    .map_err(|e| tr!("图片编码无效：{e}", "Invalid image base64 data: {e}"))?;
                let rel =
                    save_pic_bytes(main_root, chat_id, mime_to_ext(mime), &bytes, &mut next_pic)?;
                let mut stored = block.clone();
                if let Some(obj) = stored.as_object_mut() {
                    obj.remove("data");
                    obj.insert("path".to_string(), Value::String(rel));
                }
                for_agent.push(block);
                for_log.push(stored);
                continue;
            }
            if let Some(raw_path) = block.get("path").and_then(Value::as_str) {
                let (src_chat_id, resolved, norm_rel) = resolve_chat_pic_path(main_root, raw_path)?;
                let bytes = read_image_limited(&resolved, raw_path)?;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                let ext = resolved
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("png");
                let mime = block
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| ext_to_mime(ext))
                    .to_string();

                let mut agent_block = block.clone();
                if let Some(obj) = agent_block.as_object_mut() {
                    obj.remove("path");
                    obj.insert("mimeType".to_string(), Value::String(mime.clone()));
                    obj.insert("data".to_string(), Value::String(b64));
                }

                let log_rel = if src_chat_id == chat_id {
                    norm_rel
                } else {
                    save_pic_bytes(
                        main_root,
                        chat_id,
                        mime_to_ext(&mime),
                        &bytes,
                        &mut next_pic,
                    )?
                };
                let mut stored = block;
                if let Some(obj) = stored.as_object_mut() {
                    obj.remove("data");
                    obj.insert("mimeType".to_string(), Value::String(mime));
                    obj.insert("path".to_string(), Value::String(log_rel));
                }
                for_agent.push(agent_block);
                for_log.push(stored);
                continue;
            }
        }
        for_agent.push(block.clone());
        for_log.push(block);
    }
    Ok((for_agent, for_log))
}

fn save_pic_bytes(
    main_root: &Path,
    chat_id: &str,
    ext: &str,
    bytes: &[u8],
    next_pic: &mut Option<u32>,
) -> Result<String, String> {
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
    let idx = match *next_pic {
        Some(n) => n,
        None => next_pic_index(&pics),
    };
    *next_pic = Some(idx + 1);
    let file_name = format!("{idx}.{ext}");
    let dest = pics.join(&file_name);
    fs::write(&dest, bytes).map_err(|e| tr!("保存图片失败：{e}", "Failed to save image: {e}"))?;
    Ok(format!(".vibec/issues/chats/{chat_id}/pics/{file_name}"))
}

fn resolve_chat_pic_path(
    main_root: &Path,
    raw_path: &str,
) -> Result<(String, PathBuf, String), String> {
    let clean_rel = sanitize_rel_path(raw_path)?;
    let parts: Vec<String> = clean_rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if parts.len() != 6
        || parts[0] != ".vibec"
        || parts[1] != "issues"
        || parts[2] != "chats"
        || parts[4] != "pics"
    {
        return Err(tr!(
            "图片路径必须位于 .vibec/issues/chats/<对话id>/pics/ 下：{raw_path}",
            "Image path must be inside .vibec/issues/chats/<chat_id>/pics/: {raw_path}"
        ));
    }
    let src_chat_id = parts[3].clone();
    validate_chat_id(&src_chat_id)?;
    let file_name = &parts[5];
    if file_name.is_empty() || file_name == "." || file_name == ".." {
        return Err(tr!(
            "图片文件名不合法：{raw_path}",
            "Invalid image file name: {raw_path}"
        ));
    }
    let norm_rel = parts.join("/");
    let resolved = safe_join_inside(main_root, &norm_rel)?;
    let pics_dir = chat_pics_dir(main_root, &src_chat_id);
    let canon_pics = fs::canonicalize(&pics_dir)
        .map(strip_verbatim)
        .map_err(|_| {
            tr!(
                "图片目录不存在：{raw_path}",
                "Image folder not found: {raw_path}"
            )
        })?;
    if resolved.parent() != Some(canon_pics.as_path()) {
        return Err(tr!(
            "图片路径超出了对话图片目录：{raw_path}",
            "Image path escapes chat pics folder: {raw_path}"
        ));
    }
    Ok((src_chat_id, resolved, norm_rel))
}

fn read_image_limited(path: &Path, display: &str) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| {
        tr!(
            "读取图片失败（{display}）：{e}",
            "Failed to read image ({display}): {e}"
        )
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            tr!(
                "读取图片失败（{display}）：{e}",
                "Failed to read image ({display}): {e}"
            )
        })?;
    if bytes.is_empty() {
        return Err(tr!("图片内容为空", "Image data is empty"));
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(tr!(
            "单张图片不能超过 20 MB",
            "Single image exceeds 20 MB limit"
        ));
    }
    Ok(bytes)
}

pub fn ext_to_mime(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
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

/// 流式读取 `log.jsonl` 搜索用户消息和 Agent 正文（不搜思考和工具输出）。
/// 英文不分大小写，中文按原样；相邻的 Agent 正文片段拼接后再搜，被工具调用隔开的分别搜。
pub fn search_chats(main_root: &Path, query: &str) -> Vec<ChatSearchResult> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let needle = q.to_ascii_lowercase();
    let mut results = Vec::new();
    for chat in list_chats(main_root) {
        if results.len() >= MAX_SEARCH_CHATS {
            break;
        }
        let hits = search_single_log(&chat_log_path(main_root, &chat.id), &needle);
        if !hits.is_empty() {
            results.push(ChatSearchResult { id: chat.id, hits });
        }
    }
    results
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn search_single_log(path: &Path, needle_lower: &str) -> Vec<ChatSearchMatch> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut reader = BufReader::new(file);
    let mut raw_line = Vec::with_capacity(1024);
    let mut hits = Vec::new();
    let mut turn: Option<u32> = None;
    let mut agent_buf = String::new();
    let mut agent_buf_turn: u32 = 0;

    loop {
        raw_line.clear();
        match reader.read_until(b'\n', &mut raw_line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        // 快路径：跳过思考、工具输出、opts、turn 等不含待搜文本的行，避免无谓 JSON 解析
        let maybe_user = contains_bytes(&raw_line, b"\"user\"");
        let maybe_agent = contains_bytes(&raw_line, b"\"agent_message_chunk\"");
        if !maybe_user && !maybe_agent {
            if !agent_buf.is_empty() {
                collect_hits(&agent_buf, needle_lower, agent_buf_turn, "agent", &mut hits);
                agent_buf.clear();
                if hits.len() >= MAX_SEARCH_HITS_PER_CHAT {
                    break;
                }
            }
            continue;
        }
        let line = String::from_utf8_lossy(&raw_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        match v.get("k").and_then(Value::as_str) {
            Some("user") => {
                if !agent_buf.is_empty() {
                    collect_hits(&agent_buf, needle_lower, agent_buf_turn, "agent", &mut hits);
                    agent_buf.clear();
                    if hits.len() >= MAX_SEARCH_HITS_PER_CHAT {
                        break;
                    }
                }
                let cur_turn = match turn {
                    Some(n) => n + 1,
                    None => 0,
                };
                turn = Some(cur_turn);
                if let Some(blocks) = v.get("blocks").and_then(Value::as_array) {
                    let user_text = blocks
                        .iter()
                        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                        .filter_map(|b| b.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !user_text.is_empty() {
                        collect_hits(&user_text, needle_lower, cur_turn, "user", &mut hits);
                        if hits.len() >= MAX_SEARCH_HITS_PER_CHAT {
                            break;
                        }
                    }
                }
            }
            Some("up") => {
                let u = v.get("u");
                let is_agent_text = u
                    .and_then(|u| u.get("sessionUpdate"))
                    .and_then(Value::as_str)
                    == Some("agent_message_chunk")
                    && u.and_then(|u| u.get("content"))
                        .and_then(|c| c.get("type"))
                        .and_then(Value::as_str)
                        == Some("text");
                if is_agent_text {
                    if let Some(text) = u
                        .and_then(|u| u.get("content"))
                        .and_then(|c| c.get("text"))
                        .and_then(Value::as_str)
                    {
                        if agent_buf.is_empty() {
                            agent_buf_turn = turn.unwrap_or(0);
                        }
                        agent_buf.push_str(text);
                    }
                } else if !agent_buf.is_empty() {
                    collect_hits(&agent_buf, needle_lower, agent_buf_turn, "agent", &mut hits);
                    agent_buf.clear();
                    if hits.len() >= MAX_SEARCH_HITS_PER_CHAT {
                        break;
                    }
                }
            }
            _ => {
                if !agent_buf.is_empty() {
                    collect_hits(&agent_buf, needle_lower, agent_buf_turn, "agent", &mut hits);
                    agent_buf.clear();
                    if hits.len() >= MAX_SEARCH_HITS_PER_CHAT {
                        break;
                    }
                }
            }
        }
    }

    if hits.len() < MAX_SEARCH_HITS_PER_CHAT && !agent_buf.is_empty() {
        collect_hits(&agent_buf, needle_lower, agent_buf_turn, "agent", &mut hits);
    }
    hits
}

fn collect_hits(
    text: &str,
    needle_lower: &str,
    turn: u32,
    who: &str,
    hits: &mut Vec<ChatSearchMatch>,
) {
    if hits.len() >= MAX_SEARCH_HITS_PER_CHAT || text.is_empty() || needle_lower.is_empty() {
        return;
    }
    // to_ascii_lowercase 对单字节 ASCII 一对一替换、保留全部多字节 UTF-8，字节下标可直接映射回原文
    let lower = text.to_ascii_lowercase();
    let mut from = 0usize;
    while hits.len() < MAX_SEARCH_HITS_PER_CHAT && from < lower.len() {
        let Some(rel) = lower[from..].find(needle_lower) else {
            break;
        };
        let pos = from + rel;
        let excerpt = make_excerpt(text, pos, needle_lower.len());
        hits.push(ChatSearchMatch {
            turn,
            who: who.to_string(),
            text: excerpt,
        });
        from = pos + needle_lower.len();
    }
}

/// 以命中处为中心截取前后约 80 个字符的单行摘录（严格按 UTF-8 字符边界切片）。
fn make_excerpt(text: &str, byte_start: usize, byte_len: usize) -> String {
    let total_chars = text.chars().count();
    let mut match_start_char = 0usize;
    let mut match_end_char = total_chars;
    let byte_end = byte_start.saturating_add(byte_len);

    for (char_idx, (b_idx, _)) in text.char_indices().enumerate() {
        if b_idx == byte_start {
            match_start_char = char_idx;
        }
        if b_idx == byte_end {
            match_end_char = char_idx;
            break;
        }
    }

    let mut before = 40usize;
    let mut after = 40usize;
    let avail_before = match_start_char;
    let avail_after = total_chars.saturating_sub(match_end_char);
    if avail_before < before {
        after += before - avail_before;
    } else if avail_after < after {
        before += after - avail_after;
    }

    let win_start = match_start_char.saturating_sub(before);
    let win_end = (match_end_char + after).min(total_chars);

    let mut out = String::new();
    if win_start > 0 {
        out.push('…');
    }
    let mut prev_space = false;
    for ch in text.chars().skip(win_start).take(win_end - win_start) {
        if matches!(ch, '\r' | '\n' | '\t') || ch == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if win_end < total_chars {
        out.push('…');
    }
    out.trim().to_string()
}

/// 分叉计划：保留到第 `target_turn` 轮（含其 `turn end`），并保存中间分叉所需的 `_meta`。
pub struct ForkPlan {
    pub is_tail: bool,
    pub target_turn: u32,
    pub copied_turns: u32,
    pub events: Vec<Value>,
    pub last_end_t: i64,
    pub last_model: String,
    pub meta_fork: Option<Value>,
}

fn read_raw_log_events(main_root: &Path, chat_id: &str) -> Vec<Value> {
    let path = chat_log_path(main_root, chat_id);
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut events = Vec::new();
    for raw_line in reader.split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&raw_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if v.is_object() {
            events.push(v);
        }
    }
    events
}

fn strip_segment_suffix(mid: &str) -> &str {
    if let Some((prefix, seg)) = mid.rsplit_once(":segment:") {
        if !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()) {
            return prefix;
        }
    }
    mid
}

/// 根据日志计算分叉截断范围和 `_meta.jetbrains.air.fork`。
pub fn prepare_fork_plan(
    main_root: &Path,
    chat_id: &str,
    turn: Option<u32>,
) -> Result<ForkPlan, String> {
    let raw_events = read_raw_log_events(main_root, chat_id);
    let user_indices: Vec<usize> = raw_events
        .iter()
        .enumerate()
        .filter_map(|(i, e)| (e.get("k").and_then(Value::as_str) == Some("user")).then_some(i))
        .collect();

    if user_indices.is_empty() {
        if turn.is_some() {
            return Err(tr!(
                "这个对话还没有任何轮次，不能按指定轮次分叉",
                "This chat has no turns to fork from"
            ));
        }
        return Ok(ForkPlan {
            is_tail: true,
            target_turn: 0,
            copied_turns: 0,
            events: raw_events,
            last_end_t: 0,
            last_model: String::new(),
            meta_fork: None,
        });
    }

    let last_turn = (user_indices.len() - 1) as u32;
    let target_turn = match turn {
        Some(t) if t <= last_turn => t,
        Some(t) => {
            return Err(tr!(
                "分叉轮次超出范围：{t}（共有 {n} 轮）",
                "Fork turn out of range: {t} ({n} turns total)",
                n = user_indices.len()
            ));
        }
        None => last_turn,
    };

    let is_tail = turn.is_none() || target_turn == last_turn;
    let start_idx = user_indices[target_turn as usize];
    let next_user_idx = user_indices
        .get(target_turn as usize + 1)
        .copied()
        .unwrap_or(raw_events.len());
    let cut_len = raw_events[start_idx..next_user_idx]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(rel, e)| {
            (e.get("k").and_then(Value::as_str) == Some("turn")
                && e.get("state").and_then(Value::as_str) == Some("end"))
            .then_some(start_idx + rel + 1)
        })
        .unwrap_or(next_user_idx);

    let meta_fork = if is_tail {
        None
    } else {
        // 计算 0..=target_turn 每轮正文指纹与第 target_turn 轮最后一个 messageId
        let mut fingerprints = Vec::with_capacity(target_turn as usize + 1);
        let mut target_mid: Option<String> = None;
        let mut target_text_non_empty = false;

        for t_idx in 0..=(target_turn as usize) {
            let s = user_indices[t_idx];
            let e = user_indices
                .get(t_idx + 1)
                .copied()
                .unwrap_or(raw_events.len());
            let mut body = String::new();
            let mut last_mid: Option<String> = None;
            for ev in &raw_events[s..e] {
                if ev.get("k").and_then(Value::as_str) != Some("up") {
                    continue;
                }
                let Some(u) = ev.get("u") else {
                    continue;
                };
                if u.get("sessionUpdate").and_then(Value::as_str) != Some("agent_message_chunk") {
                    continue;
                }
                if let Some(mid) = u
                    .get("messageId")
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty())
                {
                    last_mid = Some(strip_segment_suffix(mid).to_string());
                }
                if u.get("content")
                    .and_then(|c| c.get("type"))
                    .and_then(Value::as_str)
                    == Some("text")
                {
                    if let Some(txt) = u
                        .get("content")
                        .and_then(|c| c.get("text"))
                        .and_then(Value::as_str)
                    {
                        body.push_str(txt);
                    }
                }
            }
            if t_idx == target_turn as usize {
                target_mid = last_mid;
                target_text_non_empty = !body.is_empty();
            }
            fingerprints.push(format!("sha256:{}", sha256_hex(body.as_bytes())));
        }

        if target_mid.is_none() && !target_text_non_empty {
            return Err(tr!(
                "这一轮没有可定位的回复内容（既没有 messageId 也没有正文），无法从这里分叉",
                "Cannot fork at this turn: it has neither a messageId nor reply text"
            ));
        }
        let message_id = target_mid.unwrap_or_else(|| format!("turn-{target_turn}"));
        let target_fp = &fingerprints[target_turn as usize];
        let occurrence = fingerprints[..target_turn as usize]
            .iter()
            .filter(|fp| *fp == target_fp)
            .count() as u32
            + 1;

        Some(json!({
            "version": 1,
            "messageId": message_id,
            "messageFingerprint": target_fp,
            "messageOccurrence": occurrence,
        }))
    };

    let events: Vec<Value> = raw_events.into_iter().take(cut_len).collect();
    let last_end_t = events
        .iter()
        .rev()
        .find(|e| {
            e.get("k").and_then(Value::as_str) == Some("turn")
                && e.get("state").and_then(Value::as_str) == Some("end")
        })
        .and_then(|e| e.get("t").and_then(Value::as_i64))
        .unwrap_or(0);
    let last_model = events
        .iter()
        .rev()
        .find(|e| {
            e.get("k").and_then(Value::as_str) == Some("turn")
                && e.get("state").and_then(Value::as_str) == Some("start")
        })
        .and_then(|e| e.get("model").and_then(Value::as_str))
        .unwrap_or("")
        .to_string();

    Ok(ForkPlan {
        is_tail,
        target_turn,
        copied_turns: target_turn + 1,
        events,
        last_end_t,
        last_model,
        meta_fork,
    })
}

/// 复制分叉日志与图片并创建新对话记录；任意一步失败都会清理新目录，不留半成品。
pub fn create_forked_chat(
    main_root: &Path,
    orig: &Chat,
    plan: &ForkPlan,
    new_session_id: String,
) -> Result<Chat, String> {
    vibec_flow::ensure_gitignore(main_root)?;
    let now = now_ms();
    let new_id = next_chat_id(now);
    let new_dir = chat_dir(main_root, &new_id);
    fs::create_dir_all(&new_dir).map_err(|e| {
        tr!(
            "创建分叉对话目录失败：{e}",
            "Failed to create forked chat dir: {e}"
        )
    })?;
    let guard = TempDirGuard::new(new_dir.clone());

    let old_prefix = format!(".vibec/issues/chats/{}/pics/", orig.id);
    let new_prefix = format!(".vibec/issues/chats/{new_id}/pics/");
    let old_pics_dir = chat_pics_dir(main_root, &orig.id);
    let new_pics_dir = chat_pics_dir(main_root, &new_id);

    let mut rewritten_events = plan.events.clone();
    let mut created_pics_dir = false;
    for ev in &mut rewritten_events {
        if ev.get("k").and_then(Value::as_str) != Some("user") {
            continue;
        }
        let Some(blocks) = ev.get_mut("blocks").and_then(Value::as_array_mut) else {
            continue;
        };
        for block in blocks {
            if block.get("type").and_then(Value::as_str) != Some("image") {
                continue;
            }
            let Some(path_str) = block
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let normalized = path_str.replace('\\', "/");
            if let Some(file_name) = normalized.strip_prefix(&old_prefix) {
                if file_name.is_empty()
                    || file_name.contains('/')
                    || file_name.contains('\\')
                    || file_name == "."
                    || file_name == ".."
                {
                    return Err(tr!(
                        "原对话图片路径非法：{path_str}",
                        "Invalid image path in source chat: {path_str}"
                    ));
                }
                let src = safe_join_inside(&old_pics_dir, file_name)?;
                if !created_pics_dir {
                    fs::create_dir_all(&new_pics_dir).map_err(|e| {
                        tr!("创建图片目录失败：{e}", "Failed to create pics dir: {e}")
                    })?;
                    created_pics_dir = true;
                }
                let dst = new_pics_dir.join(file_name);
                fs::copy(&src, &dst).map_err(|e| {
                    tr!(
                        "复制分叉图片失败（{file_name}）：{e}",
                        "Failed to copy forked image ({file_name}): {e}"
                    )
                })?;
                if let Some(obj) = block.as_object_mut() {
                    obj.insert(
                        "path".to_string(),
                        Value::String(format!("{new_prefix}{file_name}")),
                    );
                }
            }
        }
    }

    if !rewritten_events.is_empty() {
        let mut buf = Vec::new();
        for ev in &rewritten_events {
            let line = serde_json::to_vec(ev).map_err(|e| {
                tr!(
                    "序列化分叉日志失败：{e}",
                    "Failed to serialize forked log: {e}"
                )
            })?;
            buf.extend_from_slice(&line);
            buf.push(b'\n');
        }
        write_atomic(&chat_log_path(main_root, &new_id), &buf)?;
    }

    let title = if orig.title.ends_with(FORK_SUFFIX_ZH) || orig.title.ends_with(FORK_SUFFIX_EN) {
        orig.title.clone()
    } else {
        format!("{}{}", orig.title, tr!("（分叉）", " (fork)"))
    };

    let chat = Chat {
        id: new_id,
        agent: orig.agent.clone(),
        title,
        issue: orig.issue,
        created: now,
        updated: now,
        session: new_session_id,
        turns: plan.copied_turns,
        status: if plan.copied_turns > 0 {
            "review".to_string()
        } else {
            "doing".to_string()
        },
        pinned: 0,
        ended: plan.last_end_t,
        seen: now.max(plan.last_end_t),
        model: if plan.last_model.is_empty() {
            orig.model.clone()
        } else {
            plan.last_model.clone()
        },
        branch: orig.branch.clone(),
        tokens: ChatTokens::default(),
        context: ChatContext::default(),
        spent: 0,
        from: Some(ChatForkFrom {
            chat: orig.id.clone(),
            title: orig.title.clone(),
            turn: plan.target_turn,
        }),
        source: String::new(),
        named: orig.named,
    };
    save_chat(main_root, &chat)?;
    let _ = guard.defuse();
    Ok(chat)
}
