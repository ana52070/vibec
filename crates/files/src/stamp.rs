//! 轻量级变更指纹：严禁启动任何子进程，只读文件修改时间和大小。

use crate::{hash, path, Stamp};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub fn stamp(root: &Path) -> Result<Stamp, String> {
    let git_dirs = find_git_dirs_no_spawn(root);
    Ok(Stamp {
        canvas: canvas_stamp(root),
        issues: issues_stamp(root),
        git: git_stamp(git_dirs.as_ref()),
        refs: refs_stamp(git_dirs.as_ref()),
    })
}

fn canvas_stamp(root: &Path) -> String {
    let mut acc = String::new();
    let canvas_path = root.join(".vibec").join("canvas.json");
    record_meta(&mut acc, ".vibec/canvas.json", &canvas_path);

    if let Ok(raw) = fs::read_to_string(&canvas_path) {
        let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        if let Ok(val) = serde_json::from_str::<Value>(clean) {
            let mut files = BTreeSet::new();
            if let Some(arr) = val.get("functions").and_then(Value::as_array) {
                for f in arr {
                    if let Some(p) = f.get("file").and_then(Value::as_str) {
                        if let Ok(rel) = path::validate_rel_path(p) {
                            files.insert(rel);
                        }
                    }
                }
            }
            for rel in files {
                if let Ok(full) = path::resolve_safe_dir_file(root, &rel) {
                    record_meta(&mut acc, &rel, &full);
                }
            }
        }
    }
    hash::sha256_bytes(acc.as_bytes())
}

fn issues_stamp(root: &Path) -> String {
    let mut acc = String::new();
    let issues_dir = root.join(".vibec").join("issues");
    if let Ok(rd) = fs::read_dir(&issues_dir) {
        let mut names = BTreeSet::new();
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".json") {
                names.insert(name);
            }
        }
        for name in names {
            record_meta(&mut acc, &name, &issues_dir.join(&name));
        }
    }
    hash::sha256_bytes(acc.as_bytes())
}

fn git_stamp(git_dirs: Option<&(PathBuf, PathBuf)>) -> String {
    let mut acc = String::new();
    let Some((git_dir, common_dir)) = git_dirs else {
        return hash::sha256_bytes(b"no-git");
    };
    record_meta(&mut acc, "HEAD", &git_dir.join("HEAD"));
    record_meta(&mut acc, "index", &git_dir.join("index"));
    record_meta(&mut acc, "logs/HEAD", &git_dir.join("logs").join("HEAD"));

    // 额外记录当前分支 ref 与 packed-refs 的元信息，确保无 index/logs 变化时提交或切分支也能感知。
    if let Ok(head_text) = fs::read_to_string(git_dir.join("HEAD")) {
        if let Some(ref_name) = head_text.trim().strip_prefix("ref: ") {
            let ref_rel = ref_name.trim();
            if let Ok(safe_ref) = path::validate_rel_path(ref_rel) {
                let common_ref = path::join_rel(common_dir, &safe_ref);
                record_meta(&mut acc, &safe_ref, &common_ref);
                if git_dir != common_dir {
                    let local_ref = path::join_rel(git_dir, &safe_ref);
                    record_meta(&mut acc, &format!("local:{safe_ref}"), &local_ref);
                }
            }
            record_meta(&mut acc, "packed-refs", &common_dir.join("packed-refs"));
        }
    }
    hash::sha256_bytes(acc.as_bytes())
}

fn refs_stamp(git_dirs: Option<&(PathBuf, PathBuf)>) -> String {
    let Some((_, common_dir)) = git_dirs else {
        return hash::sha256_bytes(b"no-git");
    };
    let mut entries = BTreeMap::new();
    for sub in ["refs/heads", "refs/remotes", "refs/tags"] {
        collect_ref_files(&path::join_rel(common_dir, sub), sub, &mut entries);
    }
    let mut acc = String::new();
    for (label, path) in entries {
        record_meta(&mut acc, &label, &path);
    }
    record_meta(&mut acc, "packed-refs", &common_dir.join("packed-refs"));
    hash::sha256_bytes(acc.as_bytes())
}

fn collect_ref_files(dir: &Path, prefix: &str, out: &mut BTreeMap<String, PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        // 用 file_type 不跟随符号链接，避免目录环。
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let label = format!("{prefix}/{name}");
        let p = entry.path();
        if ft.is_dir() {
            collect_ref_files(&p, &label, out);
        } else {
            out.insert(label, p);
        }
    }
}

fn find_git_dirs_no_spawn(start: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut cur = start;
    loop {
        let dot_git = cur.join(".git");
        if let Ok(meta) = fs::metadata(&dot_git) {
            let git_dir = if meta.is_dir() {
                dot_git
            } else {
                let text = fs::read_to_string(&dot_git).ok()?;
                let raw = text.lines().next()?.strip_prefix("gitdir:")?.trim();
                let pb = PathBuf::from(raw);
                if pb.is_absolute() {
                    pb
                } else {
                    cur.join(pb)
                }
            };
            let common_dir = match fs::read_to_string(git_dir.join("commondir")) {
                Ok(c) if !c.trim().is_empty() => {
                    let pb = PathBuf::from(c.trim());
                    if pb.is_absolute() {
                        pb
                    } else {
                        git_dir.join(pb)
                    }
                }
                _ => git_dir.clone(),
            };
            return Some((git_dir, common_dir));
        }
        cur = cur.parent()?;
    }
}

fn record_meta(acc: &mut String, label: &str, p: &Path) {
    match fs::metadata(p) {
        Ok(m) => {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0u128, |d| d.as_nanos());
            let _ = writeln!(acc, "{label}|1|{}|{mtime}", m.len());
        }
        Err(_) => {
            let _ = writeln!(acc, "{label}|0|0|0");
        }
    }
}
