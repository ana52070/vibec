use crate::{Event, Issue, Rules};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vibec_lang::tr;

fn io_write_err(e: &std::io::Error, target: &str) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        tr!(
            "目录或文件只读，没有写入权限（{target}）。请检查权限或取消只读属性后重试。",
            "No write permission for {target} (it may be read-only). Check permissions and try again."
        )
    } else {
        tr!("{target}：{e}", "{target}: {e}")
    }
}

const LOCK_WAIT_LIMIT: Duration = Duration::from_secs(5);
const LOCK_STALE_AGE: Duration = Duration::from_secs(30);
const LOCK_POLL_INTERVAL: Duration = Duration::from_millis(25);

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn issues_dir(main_root: &Path) -> PathBuf {
    main_root.join(".vibec").join("issues")
}

pub fn issue_path(main_root: &Path, id: u64) -> PathBuf {
    issues_dir(main_root).join(format!("{id}.json"))
}

pub fn drawing_path(main_root: &Path, id: u64) -> PathBuf {
    issues_dir(main_root).join(format!("{id}.drawing"))
}

pub fn uat_dir(main_root: &Path, id: u64) -> PathBuf {
    issues_dir(main_root).join(format!("{id}.uat"))
}

pub fn rules_path(main_root: &Path) -> PathBuf {
    issues_dir(main_root).join("rules.json")
}

/// 读取项目审查尺度；缺失、损坏或字段超范围时回退默认值（不影响正常流程）。
pub fn load_rules_or_default(main_root: &Path) -> Rules {
    let path = rules_path(main_root);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Rules::default();
    };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let Ok(r) = serde_json::from_str::<Rules>(clean) else {
        return Rules::default();
    };
    let def = Rules::default();
    Rules {
        waiting: if (1..=10).contains(&r.waiting) {
            r.waiting
        } else {
            def.waiting
        },
        steps: if (3..=50).contains(&r.steps) {
            r.steps
        } else {
            def.steps
        },
        lines: if (50..=2000).contains(&r.lines) {
            r.lines
        } else {
            def.lines
        },
    }
}

/// 旧数据没有 events 时，读取时用 submitted / merged_at 补出 submit、merge，不改写文件。
fn backfill_issue(issue: &mut Issue) {
    for pr in &mut issue.prs {
        if !pr.events.is_empty() {
            continue;
        }
        if pr.submitted > 0 {
            pr.events.push(Event {
                kind: "submit".to_string(),
                at: pr.submitted,
                round: pr.round,
                head: pr.head.clone(),
                text: String::new(),
                by: String::new(),
            });
        }
        if pr.merged_at > 0 {
            pr.events.push(Event {
                kind: "merge".to_string(),
                at: pr.merged_at,
                round: pr.round,
                head: pr.head.clone(),
                text: String::new(),
                by: String::new(),
            });
        }
    }
}

/// 保证 `.vibec/.gitignore` 忽略本机状态和它自己（不给用户的“没提交的改动”添乱），保留原有内容。
pub fn ensure_gitignore(main_root: &Path) -> Result<(), String> {
    let vibec_dir = main_root.join(".vibec");
    fs::create_dir_all(&vibec_dir).map_err(|e| {
        let target = tr!("无法创建 .vibec 目录", "Could not create .vibec folder");
        io_write_err(&e, &target)
    })?;
    let path = vibec_dir.join(".gitignore");
    let existing = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            return Err(tr!(
                "无法读取 .vibec/.gitignore：{e}",
                "Could not read .vibec/.gitignore: {e}"
            ));
        }
    };

    let normalized = existing.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().map(|l| l.trim()).collect();
    let mut to_add = Vec::new();
    for required in [".gitignore", "issues/", "work/"] {
        if !lines.contains(&required) {
            to_add.push(required);
        }
    }
    if to_add.is_empty() && path.exists() {
        return Ok(());
    }

    let mut content = existing;
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    for line in to_add {
        content.push_str(line);
        content.push('\n');
    }
    write_atomic(&path, content.as_bytes())
}

/// 先写临时文件再原子替换目标文件。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| {
        let p = path.display();
        tr!("无效路径：{p}", "Invalid path: {p}")
    })?;
    fs::create_dir_all(parent).map_err(|e| {
        let p = parent.display();
        let target = tr!("无法创建目录 {p}", "Could not create folder {p}");
        io_write_err(&e, &target)
    })?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("tmp");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{}", std::process::id(), nanos));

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
        let p = tmp_path.display();
        let target = tr!("写入临时文件失败（{p}）", "Could not write temp file ({p})");
        return Err(io_write_err(&e, &target));
    }

    let mut last_err = None;
    for _ in 0..5 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    let p = path.display();
    if let Some(err) = last_err {
        let target = tr!("替换文件失败（{p}）", "Could not replace file ({p})");
        Err(io_write_err(&err, &target))
    } else {
        let unknown = tr!("未知错误", "unknown error");
        Err(tr!(
            "替换文件失败：{p}：{unknown}",
            "Could not replace {p}: {unknown}"
        ))
    }
}

pub struct FileLock {
    path: PathBuf,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// 跨进程文件锁：等待上限 5 秒，超过 30 秒的旧锁视为失效自动清理。
pub fn acquire_lock(main_root: &Path, name: &str) -> Result<FileLock, String> {
    let dir = issues_dir(main_root);
    fs::create_dir_all(&dir).map_err(|e| {
        let target = tr!("无法创建 issues 目录", "Could not create issues folder");
        io_write_err(&e, &target)
    })?;
    let lock_path = dir.join(format!("{name}.lock"));
    let start = Instant::now();

    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(mut f) => {
                let info = format!("pid={} at={}\n", std::process::id(), now_ms());
                let _ = f.write_all(info.as_bytes());
                return Ok(FileLock { path: lock_path });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if let Ok(meta) = fs::metadata(&lock_path) {
                    if let Ok(modified) = meta.modified() {
                        if let Ok(age) = SystemTime::now().duration_since(modified) {
                            if age > LOCK_STALE_AGE {
                                let _ = fs::remove_file(&lock_path);
                                continue;
                            }
                        }
                    }
                }
                if start.elapsed() >= LOCK_WAIT_LIMIT {
                    let secs = LOCK_WAIT_LIMIT.as_secs();
                    let p = lock_path.display();
                    return Err(tr!(
                        "等待锁文件超时（{secs} 秒）：{p}，请稍后重试",
                        "Timed out waiting for lock file after {secs}s ({p}); try again in a moment."
                    ));
                }
                thread::sleep(LOCK_POLL_INTERVAL);
            }
            Err(e) => {
                let p = lock_path.display();
                let target = tr!("无法创建锁文件（{p}）", "Could not create lock file ({p})");
                return Err(io_write_err(&e, &target));
            }
        }
    }
}

pub fn load_issue(main_root: &Path, id: u64) -> Result<Issue, String> {
    let path = issue_path(main_root, id);
    let text = fs::read_to_string(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            tr!("找不到需求 #{id}", "Issue #{id} not found")
        } else {
            tr!("无法读取需求 #{id}：{e}", "Could not read issue #{id}: {e}")
        }
    })?;
    let mut issue: Issue = serde_json::from_str(&text).map_err(|e| {
        tr!(
            "需求 #{id} 的状态文件损坏：{e}",
            "Issue #{id} data file is corrupted: {e}"
        )
    })?;
    backfill_issue(&mut issue);
    Ok(issue)
}

pub fn save_issue(main_root: &Path, issue: &Issue) -> Result<(), String> {
    let path = issue_path(main_root, issue.id);
    let id = issue.id;
    let json = serde_json::to_string_pretty(issue).map_err(|e| {
        tr!(
            "无法序列化需求 #{id}：{e}",
            "Could not serialize issue #{id}: {e}"
        )
    })?;
    write_atomic(&path, json.as_bytes())
}

pub fn list_issues(main_root: &Path) -> Result<Vec<Issue>, String> {
    let dir = issues_dir(main_root);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| {
        tr!(
            "无法读取 issues 目录：{e}",
            "Could not read issues folder: {e}"
        )
    })?;
    for entry in entries {
        let entry =
            entry.map_err(|e| tr!("无法读取目录项：{e}", "Could not read directory entry: {e}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") || name.starts_with('.') {
            continue;
        }
        let stem = &name[..name.len() - 5];
        if stem.parse::<u64>().is_err() {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| {
            let p = path.display();
            tr!("无法读取 {p}：{e}", "Could not read {p}: {e}")
        })?;
        let mut issue: Issue = serde_json::from_str(&text).map_err(|e| {
            let p = path.display();
            tr!(
                "状态文件 {p} 损坏：{e}",
                "Issue data file {p} is corrupted: {e}"
            )
        })?;
        backfill_issue(&mut issue);
        items.push(issue);
    }
    items.sort_by_key(|b| std::cmp::Reverse(b.id));
    Ok(items)
}

pub fn next_id(main_root: &Path) -> Result<u64, String> {
    let dir = issues_dir(main_root);
    if !dir.exists() {
        return Ok(1);
    }
    let mut max_id = 0u64;
    let entries = fs::read_dir(&dir).map_err(|e| {
        tr!(
            "无法读取 issues 目录：{e}",
            "Could not read issues folder: {e}"
        )
    })?;
    for entry in entries {
        let entry =
            entry.map_err(|e| tr!("无法读取目录项：{e}", "Could not read directory entry: {e}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") || name.starts_with('.') {
            continue;
        }
        let stem = &name[..name.len() - 5];
        if let Ok(id) = stem.parse::<u64>() {
            max_id = max_id.max(id);
        }
    }
    Ok(max_id + 1)
}
