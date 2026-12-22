//! 本地诊断日志：`data_dir()/logs/vibec.log`，超过 1 MB 自动轮换保留一份备份。
//! 绝不记录文件内容、终端输出或提示词。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// 单个日志文件上限：1 MB。
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;
/// 前端上报单条错误最大长度：8 KB。
pub const MAX_FRONTEND_ERROR_BYTES: usize = 8 * 1024;

static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();

pub fn logs_dir() -> PathBuf {
    vibec_lang::data_dir().join("logs")
}

/// 初始化日志目录并安装全局 panic 钩子（幂等）。
pub fn init() {
    let _ = fs::create_dir_all(logs_dir());
    PANIC_HOOK_INSTALLED.get_or_init(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".to_string());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };
            let msg = format!("location={loc} message={payload}");
            write_line("PANIC", &msg);
            prev(info);
        }));
    });
}

/// 写入一条后台日志。
pub fn write_line(level: &str, text: &str) {
    let _ = write_line_in(&logs_dir(), level, text);
}

/// 写入一条前端上报的错误（单条截断到 8 KB）。
pub fn log_frontend_error(text: &str) -> Result<(), String> {
    let truncated = truncate_utf8(text, MAX_FRONTEND_ERROR_BYTES);
    write_line_in(&logs_dir(), "UI_ERROR", truncated)
}

/// 可测试版本：把日志写入指定目录，超出 1 MB 时轮换保留一份 `vibec.log.1`。
pub fn write_line_in(dir: &Path, level: &str, text: &str) -> Result<(), String> {
    let lock = LOG_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());

    fs::create_dir_all(dir).map_err(|e| {
        vibec_lang::tr!(
            "无法创建日志目录：{e}",
            "Failed to create logs directory: {e}"
        )
    })?;
    let path = dir.join("vibec.log");
    let backup = dir.join("vibec.log.1");

    let safe_text = truncate_utf8(text, MAX_FRONTEND_ERROR_BYTES);
    let ts = format_unix_secs();
    let line = format!("[{ts}] [{level}] {safe_text}\n");

    // 超过 1 MB 先轮换，仅保留一份历史文件 vibec.log.1
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len().saturating_add(line.len() as u64) > MAX_LOG_BYTES {
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(&path, &backup);
        }
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| vibec_lang::tr!("无法打开日志文件：{e}", "Failed to open log file: {e}"))?;
    file.write_all(line.as_bytes()).map_err(|e| {
        vibec_lang::tr!("写入日志文件失败：{e}", "Failed to write to log file: {e}")
    })?;
    Ok(())
}

/// 按 UTF-8 字符边界安全截断字符串到不超过 max_bytes 字节。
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

fn format_unix_secs() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_utf8_safely_at_8kb() {
        let s = "中".repeat(4000);
        let t = truncate_utf8(&s, MAX_FRONTEND_ERROR_BYTES);
        assert!(t.len() <= MAX_FRONTEND_ERROR_BYTES);
        assert_eq!(t.len() % 3, 0);
    }

    #[test]
    fn rotates_when_exceeding_one_mb() {
        let dir = std::env::temp_dir().join(format!("vibec-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let big = "a".repeat(8000);
        for _ in 0..140 {
            write_line_in(&dir, "INFO", &big).unwrap();
        }
        assert!(dir.join("vibec.log").is_file());
        assert!(dir.join("vibec.log.1").is_file());
        assert!(fs::metadata(dir.join("vibec.log")).unwrap().len() <= MAX_LOG_BYTES);
        let _ = fs::remove_dir_all(&dir);
    }
}
