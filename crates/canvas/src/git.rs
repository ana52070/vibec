use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use vibec_lang::tr;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn git_cmd(repo: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotepath=false", "-C"])
        .arg(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn norm_display(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    s.strip_prefix("//?/").unwrap_or(&s).to_string()
}

fn map_spawn_err(e: io::Error, op: &str) -> String {
    if e.kind() == io::ErrorKind::NotFound {
        tr!(
            "找不到 Git。请先安装 Git（2.38 或以上版本），确认 git 在 PATH 中后重试。",
            "Git was not found. Install Git 2.38 or later, make sure git is in your PATH, and try again."
        )
    } else {
        tr!(
            "无法启动 {op}：{e}。请检查 Git 是否安装正常。",
            "Could not start {op}: {e}. Check that Git is installed properly."
        )
    }
}

fn classify_git_stderr(repo: &Path, stderr: &str) -> Option<String> {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("dubious ownership") || lower.contains("safe.directory") {
        let p = norm_display(repo);
        return Some(tr!(
            "Git 拒绝访问这个仓库，因为目录属主与当前用户不同。请在终端运行：git config --global --add safe.directory \"{p}\"",
            "Git blocked access because this repository is owned by another user. Run: git config --global --add safe.directory \"{p}\""
        ));
    }
    None
}

pub fn rev_parse_commit(repo: &Path, rev: &str) -> Result<String, String> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(tr!(
            "无效的提交标识：{rev}",
            "Invalid commit reference: {rev}"
        ));
    }
    let out = git_cmd(repo)
        .args(["rev-parse", "--verify", &format!("{rev}^{{commit}}")])
        .output()
        .map_err(|e| map_spawn_err(e, "git"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if let Some(msg) = classify_git_stderr(repo, &err) {
            return Err(msg);
        }
        return Err(tr!(
            "找不到提交 {rev}：{err}",
            "Commit {rev} not found: {err}"
        ));
    }
    let hash = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if hash.is_empty() {
        return Err(tr!("找不到提交 {rev}", "Commit {rev} not found"));
    }
    Ok(hash)
}

/// 批量读取 git blob（支持 `<rev>:<path>` 或 `<oid>`）。缺失或非 blob 记为 `None`。
pub fn cat_file_batch(
    repo: &Path,
    queries: &[String],
) -> Result<HashMap<String, Option<Vec<u8>>>, String> {
    let mut unique = Vec::new();
    let mut seen = HashSet::new();
    for q in queries {
        if seen.insert(q.as_str()) {
            unique.push(q.clone());
        }
    }
    if unique.is_empty() {
        return Ok(HashMap::new());
    }

    let mut child = git_cmd(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| map_spawn_err(e, "git cat-file"))?;

    let mut stdin = child.stdin.take().ok_or_else(|| {
        tr!(
            "无法打开 git cat-file 标准输入",
            "Could not open git cat-file stdin"
        )
    })?;
    let stdout = child.stdout.take().ok_or_else(|| {
        tr!(
            "无法打开 git cat-file 标准输出",
            "Could not open git cat-file stdout"
        )
    })?;
    let mut stderr = child.stderr.take().ok_or_else(|| {
        tr!(
            "无法打开 git cat-file 标准错误",
            "Could not open git cat-file stderr"
        )
    })?;

    let (read_res, stderr_text) = std::thread::scope(|s| {
        // 独立线程写入查询并读走 stderr，避免管道写满造成死锁。
        let writer = s.spawn(|| {
            for q in &unique {
                if stdin.write_all(q.as_bytes()).is_err() || stdin.write_all(b"\n").is_err() {
                    break;
                }
            }
            let _ = stdin.flush();
            drop(stdin);
        });
        let err_reader = s.spawn(|| {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).trim().to_string()
        });

        let mut reader = BufReader::new(stdout);
        let mut results = HashMap::with_capacity(unique.len());
        let mut header = Vec::new();
        let mut res: Result<(), String> = Ok(());

        for q in &unique {
            header.clear();
            let n = match reader.read_until(b'\n', &mut header) {
                Ok(n) => n,
                Err(e) => {
                    res = Err(tr!(
                        "读取 git cat-file 输出失败：{e}",
                        "Could not read git cat-file output: {e}"
                    ));
                    break;
                }
            };
            if n == 0 {
                res = Err(tr!(
                    "git cat-file 提前结束（查询：{q}）",
                    "git cat-file exited early while reading {q}"
                ));
                break;
            }
            while matches!(header.last(), Some(b'\n' | b'\r')) {
                header.pop();
            }
            if let Some((obj_type, size)) = parse_batch_header(&header) {
                let mut content = vec![0u8; size];
                if let Err(e) = reader.read_exact(&mut content) {
                    res = Err(tr!(
                        "读取 git 对象内容失败（{q}）：{e}",
                        "Could not read Git object {q}: {e}"
                    ));
                    break;
                }
                let mut lf = [0u8; 1];
                if let Err(e) = reader.read_exact(&mut lf) {
                    res = Err(tr!(
                        "读取 git 对象分隔符失败（{q}）：{e}",
                        "Could not read Git object terminator for {q}: {e}"
                    ));
                    break;
                }
                if obj_type == b"blob" {
                    results.insert(q.clone(), Some(content));
                } else {
                    results.insert(q.clone(), None);
                }
            } else {
                // `<query> missing` 或 `ambiguous` 等都视作不存在。
                results.insert(q.clone(), None);
            }
        }

        let _ = writer.join();
        let err_text = err_reader.join().unwrap_or_default();
        (res.map(|()| results), err_text)
    });

    let status = child.wait().map_err(|e| {
        tr!(
            "等待 git cat-file 退出失败：{e}",
            "Failed waiting for git cat-file: {e}"
        )
    })?;
    if !status.success() {
        if let Some(msg) = classify_git_stderr(repo, &stderr_text) {
            return Err(msg);
        }
        return Err(tr!(
            "git cat-file 执行失败：{stderr_text}",
            "git cat-file failed: {stderr_text}"
        ));
    }
    read_res.map_err(|e| {
        if stderr_text.is_empty() {
            e
        } else {
            tr!("{e}：{stderr_text}", "{e}: {stderr_text}")
        }
    })
}

fn parse_batch_header(header: &[u8]) -> Option<(&[u8], usize)> {
    // 正常响应形如 `<oid> <type> <size>`；缺失响应为 `<query> missing`。
    let mut parts = header.split(|&b| b == b' ');
    let oid = parts.next()?;
    let obj_type = parts.next()?;
    let size_bytes = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if !(oid.len() == 40 || oid.len() == 64) || !oid.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if !obj_type.iter().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let size_str = std::str::from_utf8(size_bytes).ok()?;
    let size = size_str.parse::<usize>().ok()?;
    Some((obj_type, size))
}

#[derive(Clone, Debug)]
pub struct DiffEntry {
    pub old_mode: String,
    pub new_mode: String,
    pub old_oid: String,
    pub new_oid: String,
    pub status: char,
    pub old_path: String,
    pub new_path: String,
}

pub fn diff_raw(repo: &Path, base_hash: &str, head_hash: &str) -> Result<Vec<DiffEntry>, String> {
    let out = git_cmd(repo)
        .args([
            "diff",
            "--raw",
            "--no-abbrev",
            "-M",
            "-z",
            base_hash,
            head_hash,
            "--",
        ])
        .output()
        .map_err(|e| map_spawn_err(e, "git diff"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if let Some(msg) = classify_git_stderr(repo, &err) {
            return Err(msg);
        }
        return Err(tr!("git diff 失败：{err}", "git diff failed: {err}"));
    }

    let raw = &out.stdout;
    let mut pos = 0usize;
    let mut entries = Vec::new();
    while pos < raw.len() {
        let meta_end = match raw[pos..].iter().position(|&b| b == 0) {
            Some(i) => pos + i,
            None => break,
        };
        let meta = String::from_utf8_lossy(&raw[pos..meta_end]);
        pos = meta_end + 1;
        let meta = meta.strip_prefix(':').unwrap_or(&meta);
        let mut fields = meta.split_whitespace();
        let (Some(old_mode), Some(new_mode), Some(old_oid), Some(new_oid), Some(status_str)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(tr!(
                "无法解析 git diff 输出：{meta}",
                "Could not parse git diff output: {meta}"
            ));
        };
        let p1 = read_nul_string(raw, &mut pos)?;
        let status = status_str.chars().next().unwrap_or('M');
        let (old_path, new_path) = if status == 'R' || status == 'C' {
            let p2 = read_nul_string(raw, &mut pos)?;
            (p1, p2)
        } else {
            (p1.clone(), p1)
        };
        entries.push(DiffEntry {
            old_mode: old_mode.to_string(),
            new_mode: new_mode.to_string(),
            old_oid: old_oid.to_string(),
            new_oid: new_oid.to_string(),
            status,
            old_path,
            new_path,
        });
    }
    Ok(entries)
}

fn read_nul_string(buf: &[u8], pos: &mut usize) -> Result<String, String> {
    if *pos >= buf.len() {
        return Err(tr!(
            "git diff 输出缺少文件路径",
            "git diff output is missing a file path"
        ));
    }
    let end = buf[*pos..]
        .iter()
        .position(|&b| b == 0)
        .map(|i| *pos + i)
        .unwrap_or(buf.len());
    let s = String::from_utf8_lossy(&buf[*pos..end]).into_owned();
    *pos = (end + 1).min(buf.len());
    Ok(s)
}

pub fn is_zero_oid(oid: &str) -> bool {
    !oid.is_empty() && oid.bytes().all(|b| b == b'0')
}

#[derive(Clone, Debug)]
pub struct TreeBlob {
    pub path: String,
    pub oid: String,
}

/// 批量列出某个提交树下所有非 `.vibec/` 的普通 blob 文件。
pub fn ls_tree_blobs(repo: &Path, rev: &str) -> Result<Vec<TreeBlob>, String> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(tr!(
            "无效的提交标识：{rev}",
            "Invalid commit reference: {rev}"
        ));
    }
    let out = git_cmd(repo)
        .args(["ls-tree", "-r", "-z", "--full-tree", rev])
        .output()
        .map_err(|e| map_spawn_err(e, "git ls-tree"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if let Some(msg) = classify_git_stderr(repo, &err) {
            return Err(msg);
        }
        return Err(tr!("git ls-tree 失败：{err}", "git ls-tree failed: {err}"));
    }

    let raw = &out.stdout;
    let mut pos = 0usize;
    let mut blobs = Vec::new();
    while pos < raw.len() {
        let end = raw[pos..]
            .iter()
            .position(|&b| b == 0)
            .map(|i| pos + i)
            .unwrap_or(raw.len());
        let rec = &raw[pos..end];
        pos = (end + 1).min(raw.len());
        if rec.is_empty() {
            continue;
        }
        let Some(tab) = rec.iter().position(|&b| b == b'\t') else {
            continue;
        };
        let meta = String::from_utf8_lossy(&rec[..tab]);
        let mut fields = meta.split_whitespace();
        let (Some(mode), Some(obj_type), Some(oid)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if obj_type != "blob" || mode == "160000" {
            continue;
        }
        let path = String::from_utf8_lossy(&rec[tab + 1..]).into_owned();
        if crate::path::is_vibec_path(&path) {
            continue;
        }
        blobs.push(TreeBlob {
            path,
            oid: oid.to_string(),
        });
    }
    Ok(blobs)
}
