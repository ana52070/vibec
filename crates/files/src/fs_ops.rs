use crate::{git, path};
use std::collections::{HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use vibec_lang::tr;

const MAX_EMPTY_SCAN_DIRS: usize = 20_000;
const MAX_COPY_NAME_TRIES: usize = 10_000;
static REN_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn make(root: &Path, rel_raw: &str, dir: bool) -> Result<(), String> {
    ensure_root_dir(root)?;
    let rel = path::validate_mutable_path(rel_raw)?;
    let full = path::resolve_safe_dir_file(root, &rel)?;

    match fs::symlink_metadata(&full) {
        Ok(_) => return Err(tr!("目标已存在：{rel}", "Already exists: {rel}")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(tr!(
                "检查目标失败（{rel}）：{e}",
                "Could not inspect {rel}: {e}"
            ));
        }
    }

    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            let target = tr!(
                "创建上级目录失败（{rel}）",
                "Could not create parent folder for {rel}"
            );
            path::io_write_err(&e, &target)
        })?;
    }

    if dir {
        fs::create_dir(&full).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                tr!("目标已存在：{rel}", "Already exists: {rel}")
            } else {
                let target = tr!("创建文件夹失败（{rel}）", "Could not create folder {rel}");
                path::io_write_err(&e, &target)
            }
        })?;
    } else {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&full)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    tr!("目标已存在：{rel}", "Already exists: {rel}")
                } else {
                    let target = tr!("创建文件失败（{rel}）", "Could not create file {rel}");
                    path::io_write_err(&e, &target)
                }
            })?;
    }
    Ok(())
}

pub fn rename(root: &Path, from_raw: &str, to_raw: &str) -> Result<(), String> {
    ensure_root_dir(root)?;
    let from_rel = path::validate_mutable_path(from_raw)?;
    let to_rel = path::validate_mutable_path(to_raw)?;
    let from_full = path::resolve_safe_dir_file(root, &from_rel)?;
    let to_full = path::resolve_safe_dir_file(root, &to_rel)?;

    let from_meta = fs::symlink_metadata(&from_full).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            tr!(
                "源路径不存在：{from_rel}",
                "Source does not exist: {from_rel}"
            )
        } else {
            tr!(
                "读取源路径信息失败（{from_rel}）：{e}",
                "Could not read source info for {from_rel}: {e}"
            )
        }
    })?;

    if from_rel == to_rel {
        return Err(tr!("目标已存在：{to_rel}", "Already exists: {to_rel}"));
    }

    if from_meta.is_dir() {
        let fl = from_rel.to_lowercase();
        let tl = to_rel.to_lowercase();
        if tl.starts_with(&format!("{fl}/")) {
            return Err(tr!(
                "不能把文件夹移进自己里面：{from_rel} -> {to_rel}",
                "Cannot move a folder into itself: {from_rel} -> {to_rel}"
            ));
        }
    }

    match fs::symlink_metadata(&to_full) {
        Ok(_) => {
            let is_case_only = from_rel.eq_ignore_ascii_case(&to_rel)
                && match (fs::canonicalize(&from_full), fs::canonicalize(&to_full)) {
                    (Ok(cf), Ok(ct)) => cf == ct,
                    _ => false,
                };
            if !is_case_only {
                return Err(tr!("目标已存在：{to_rel}", "Already exists: {to_rel}"));
            }
            two_step_case_rename(&from_full, &to_full, &from_rel, &to_rel)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = to_full.parent() {
                fs::create_dir_all(parent).map_err(|err| {
                    let target = tr!(
                        "创建目标上级目录失败（{to_rel}）",
                        "Could not create parent folder for {to_rel}"
                    );
                    path::io_write_err(&err, &target)
                })?;
            }
            match fs::symlink_metadata(&to_full) {
                Ok(_) => return Err(tr!("目标已存在：{to_rel}", "Already exists: {to_rel}")),
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(tr!(
                        "检查目标路径失败（{to_rel}）：{err}",
                        "Could not inspect destination {to_rel}: {err}"
                    ));
                }
            }
            fs::rename(&from_full, &to_full).map_err(|err| {
                let target = tr!(
                    "重命名或移动失败（{from_rel} -> {to_rel}）",
                    "Could not rename or move {from_rel} to {to_rel}"
                );
                path::io_write_err(&err, &target)
            })?;
        }
        Err(e) => {
            return Err(tr!(
                "检查目标路径失败（{to_rel}）：{e}",
                "Could not inspect destination {to_rel}: {e}"
            ));
        }
    }

    Ok(())
}

fn two_step_case_rename(
    from_full: &Path,
    to_full: &Path,
    from_rel: &str,
    to_rel: &str,
) -> Result<(), String> {
    let parent = from_full.parent().ok_or_else(|| {
        tr!(
            "无法确定源路径所在目录：{from_rel}",
            "Could not determine parent folder for {from_rel}"
        )
    })?;
    let mut tmp = None;
    for _ in 0..100 {
        let seq = REN_SEQ.fetch_add(1, Ordering::Relaxed);
        let cand = parent.join(format!(".vibec_ren_{}_{}", std::process::id(), seq));
        if matches!(
            fs::symlink_metadata(&cand),
            Err(e) if e.kind() == io::ErrorKind::NotFound
        ) {
            tmp = Some(cand);
            break;
        }
    }
    let tmp_path = tmp.ok_or_else(|| {
        tr!(
            "无法生成临时名称以修改大小写：{from_rel}",
            "Could not allocate a temporary name to change casing of {from_rel}"
        )
    })?;
    fs::rename(from_full, &tmp_path).map_err(|e| {
        let target = tr!(
            "修改大小写失败（{from_rel} -> {to_rel}）",
            "Could not change casing ({from_rel} -> {to_rel})"
        );
        path::io_write_err(&e, &target)
    })?;
    if let Err(e) = fs::rename(&tmp_path, to_full) {
        let _ = fs::rename(&tmp_path, from_full);
        let target = tr!(
            "修改大小写失败（{from_rel} -> {to_rel}）",
            "Could not change casing ({from_rel} -> {to_rel})"
        );
        return Err(path::io_write_err(&e, &target));
    }
    Ok(())
}

pub fn copy(root: &Path, from_raw: &str, to_dir_raw: &str) -> Result<String, String> {
    ensure_root_dir(root)?;
    let from_rel = path::validate_mutable_path(from_raw)?;
    let from_full = path::resolve_safe_dir_file(root, &from_rel)?;

    let from_meta = fs::symlink_metadata(&from_full).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            tr!(
                "源路径不存在：{from_rel}",
                "Source does not exist: {from_rel}"
            )
        } else {
            tr!(
                "读取源路径信息失败（{from_rel}）：{e}",
                "Could not read source info for {from_rel}: {e}"
            )
        }
    })?;
    if path::is_symlink_or_junction(&from_meta) {
        return Err(tr!(
            "不支持复制符号链接或目录联接：{from_rel}",
            "Copying symlinks or junctions is not supported: {from_rel}"
        ));
    }

    let (dest_dir_rel, dest_dir_full) = if to_dir_raw.is_empty() {
        (String::new(), root.to_path_buf())
    } else {
        let d_rel = path::validate_mutable_path(to_dir_raw)?;
        let d_full = path::resolve_safe_dir_file(root, &d_rel)?;
        let d_meta = fs::symlink_metadata(&d_full).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                tr!(
                    "目标文件夹不存在：{d_rel}",
                    "Destination folder does not exist: {d_rel}"
                )
            } else {
                tr!(
                    "检查目标文件夹失败（{d_rel}）：{e}",
                    "Could not inspect destination folder {d_rel}: {e}"
                )
            }
        })?;
        if !d_meta.is_dir() {
            return Err(tr!(
                "目标路径不是文件夹：{d_rel}",
                "Destination is not a folder: {d_rel}"
            ));
        }
        (d_rel, d_full)
    };

    if from_meta.is_dir() && !dest_dir_rel.is_empty() {
        let fl = from_rel.to_lowercase();
        let dl = dest_dir_rel.to_lowercase();
        if dl == fl || dl.starts_with(&format!("{fl}/")) {
            return Err(tr!(
                "不能把文件夹复制进自己里面：{from_rel} -> {dest_dir_rel}",
                "Cannot copy a folder into itself: {from_rel} -> {dest_dir_rel}"
            ));
        }
    }

    let base_name = from_rel.rsplit('/').next().unwrap_or(&from_rel);
    let is_dir = from_meta.is_dir();
    let (stem, ext) = split_copy_name(base_name, is_dir);

    for n in 0..MAX_COPY_NAME_TRIES {
        let cand_name = if n == 0 {
            base_name.to_string()
        } else if n == 1 {
            tr!("{stem} - 副本{ext}", "{stem} - Copy{ext}")
        } else {
            tr!("{stem} - 副本 ({n}){ext}", "{stem} - Copy ({n}){ext}")
        };
        let dest_full = dest_dir_full.join(&cand_name);
        match fs::symlink_metadata(&dest_full) {
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(tr!(
                    "检查目标路径失败（{cand_name}）：{e}",
                    "Could not inspect destination {cand_name}: {e}"
                ));
            }
        }

        let cand_rel = if dest_dir_rel.is_empty() {
            cand_name
        } else {
            format!("{dest_dir_rel}/{cand_name}")
        };

        if !is_dir {
            let mut dst = match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dest_full)
            {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    let target = tr!(
                        "创建目标文件失败（{cand_rel}）",
                        "Could not create {cand_rel}"
                    );
                    return Err(path::io_write_err(&e, &target));
                }
            };
            let copy_res = (|| -> Result<(), String> {
                let mut src = File::open(&from_full).map_err(|e| {
                    tr!(
                        "打开源文件失败（{from_rel}）：{e}",
                        "Could not open {from_rel}: {e}"
                    )
                })?;
                io::copy(&mut src, &mut dst).map_err(|e| {
                    tr!(
                        "复制文件内容失败（{from_rel} -> {cand_rel}）：{e}",
                        "Could not copy {from_rel} to {cand_rel}: {e}"
                    )
                })?;
                dst.flush().map_err(|e| {
                    tr!(
                        "写入目标文件失败（{cand_rel}）：{e}",
                        "Could not write {cand_rel}: {e}"
                    )
                })?;
                Ok(())
            })();
            drop(dst);
            if let Err(e) = copy_res {
                let _ = fs::remove_file(&dest_full);
                return Err(e);
            }
            return Ok(cand_rel);
        }

        match fs::create_dir(&dest_full) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                let target = tr!(
                    "创建目标文件夹失败（{cand_rel}）",
                    "Could not create folder {cand_rel}"
                );
                return Err(path::io_write_err(&e, &target));
            }
        }
        if let Err(e) = copy_dir_recursive(&from_full, &dest_full) {
            // 只删除本次刚用 create_dir 建出来的新目录，绝不碰目标里原有的东西。
            let _ = fs::remove_dir_all(&dest_full);
            return Err(e);
        }
        return Ok(cand_rel);
    }

    Err(tr!(
        "尝试了 {MAX_COPY_NAME_TRIES} 次仍无法为副本找到可用名称：{base_name}",
        "Could not find an available copy name after {MAX_COPY_NAME_TRIES} tries: {base_name}"
    ))
}

fn split_copy_name(base_name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (base_name, "");
    }
    match base_name.rfind('.') {
        Some(idx) if idx > 0 => (&base_name[..idx], &base_name[idx..]),
        _ => (base_name, ""),
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    let rd = fs::read_dir(src).map_err(|e| {
        let p = src.display();
        tr!(
            "读取源目录失败（{p}）：{e}",
            "Could not read folder {p}: {e}"
        )
    })?;
    for entry in rd {
        let entry = entry.map_err(|e| {
            let p = src.display();
            tr!(
                "读取目录项失败（{p}）：{e}",
                "Could not read directory entry in {p}: {e}"
            )
        })?;
        let src_child = entry.path();
        let meta = fs::symlink_metadata(&src_child).map_err(|e| {
            let p = src_child.display();
            tr!(
                "读取文件信息失败（{p}）：{e}",
                "Could not read file info for {p}: {e}"
            )
        })?;
        if path::is_symlink_or_junction(&meta) {
            continue;
        }
        let dst_child = dst.join(entry.file_name());
        if meta.is_dir() {
            fs::create_dir(&dst_child).map_err(|e| {
                let p = dst_child.display();
                let target = tr!("创建子目录失败（{p}）", "Could not create subfolder {p}");
                path::io_write_err(&e, &target)
            })?;
            copy_dir_recursive(&src_child, &dst_child)?;
        } else {
            let mut src_f = File::open(&src_child).map_err(|e| {
                let p = src_child.display();
                tr!("打开源文件失败（{p}）：{e}", "Could not open {p}: {e}")
            })?;
            let mut dst_f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dst_child)
                .map_err(|e| {
                    let p = dst_child.display();
                    let target = tr!("创建目标文件失败（{p}）", "Could not create {p}");
                    path::io_write_err(&e, &target)
                })?;
            io::copy(&mut src_f, &mut dst_f).map_err(|e| {
                let p = src_child.display();
                tr!("复制文件失败（{p}）：{e}", "Could not copy {p}: {e}")
            })?;
            dst_f.flush().map_err(|e| {
                let p = dst_child.display();
                tr!("写入目标文件失败（{p}）：{e}", "Could not write {p}: {e}")
            })?;
        }
    }
    Ok(())
}

pub fn trash(root: &Path, rel_raw: &str) -> Result<(), String> {
    ensure_root_dir(root)?;
    let rel = path::validate_mutable_path(rel_raw)?;
    let full = path::resolve_safe_dir_file(root, &rel)?;

    fs::symlink_metadata(&full).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            tr!("目标不存在：{rel}", "Target does not exist: {rel}")
        } else {
            tr!("检查目标失败（{rel}）：{e}", "Could not inspect {rel}: {e}")
        }
    })?;

    trash::delete(&full).map_err(|e| {
        tr!(
            "移入回收站失败（{rel}）：{e}",
            "Could not move {rel} to Trash: {e}"
        )
    })
}

struct DirNode {
    rel: String,
    parent: Option<usize>,
    has_file: bool,
    expanded: bool,
}

pub fn empty_dirs(root: &Path) -> Result<Vec<String>, String> {
    ensure_root_dir(root)?;

    let mut nodes: Vec<DirNode> = vec![DirNode {
        rel: String::new(),
        parent: None,
        has_file: false,
        expanded: false,
    }];
    let mut queue = VecDeque::new();
    queue.push_back((0usize, root.to_path_buf()));

    while let Some((idx, cur_path)) = queue.pop_front() {
        let rd = match fs::read_dir(&cur_path) {
            Ok(r) => r,
            Err(_) => {
                // 读取失败的目录保守视作非空，避免误报。
                nodes[idx].has_file = true;
                nodes[idx].expanded = true;
                continue;
            }
        };
        let mut hit_cap = false;
        for entry_res in rd {
            let Ok(entry) = entry_res else {
                nodes[idx].has_file = true;
                continue;
            };
            let entry_path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&entry_path) else {
                nodes[idx].has_file = true;
                continue;
            };
            if path::is_symlink_or_junction(&meta) {
                nodes[idx].has_file = true;
                continue;
            }
            if meta.is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case(".vibec") {
                    continue;
                }
                if nodes.len() > MAX_EMPTY_SCAN_DIRS {
                    hit_cap = true;
                    continue;
                }
                let child_rel = if nodes[idx].rel.is_empty() {
                    name
                } else {
                    format!("{}/{name}", nodes[idx].rel)
                };
                let child_idx = nodes.len();
                nodes.push(DirNode {
                    rel: child_rel,
                    parent: Some(idx),
                    has_file: false,
                    expanded: false,
                });
                queue.push_back((child_idx, entry_path));
            } else {
                nodes[idx].has_file = true;
            }
        }
        if hit_cap {
            nodes[idx].has_file = true;
        }
        nodes[idx].expanded = true;
    }

    for i in (0..nodes.len()).rev() {
        if !nodes[i].expanded {
            nodes[i].has_file = true;
        }
        if nodes[i].has_file {
            if let Some(p) = nodes[i].parent {
                nodes[p].has_file = true;
            }
        }
    }

    let mut candidates: Vec<String> = nodes
        .into_iter()
        .skip(1)
        .filter(|n| !n.has_file)
        .map(|n| n.rel)
        .collect();
    candidates.sort();

    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    if git::rev_parse_git_dirs(root)?.is_some() {
        let ignored = check_ignored_dirs_batch(root, &candidates)?;
        candidates.retain(|rel| !ignored.contains(rel));
    }

    Ok(candidates)
}

fn check_ignored_dirs_batch(root: &Path, dirs: &[String]) -> Result<HashSet<String>, String> {
    let mut child = git::git_cmd(root)
        // git check-ignore 不支持 GIT_LITERAL_PATHSPECS=1。
        .env_remove("GIT_LITERAL_PATHSPECS")
        .args(["check-ignore", "--stdin", "-z"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| git::map_spawn_err(e, "git check-ignore"))?;

    let mut stdin = child.stdin.take().ok_or_else(|| {
        tr!(
            "无法打开 git check-ignore 标准输入",
            "Could not open git check-ignore stdin"
        )
    })?;

    let out = std::thread::scope(|s| {
        let writer = s.spawn(move || -> io::Result<()> {
            for rel in dirs {
                stdin.write_all(rel.as_bytes())?;
                stdin.write_all(b"/\0")?;
            }
            stdin.flush()?;
            Ok(())
        });
        let wait_res = child.wait_with_output();
        let _ = writer.join();
        wait_res
    })
    .map_err(|e| {
        tr!(
            "等待 git check-ignore 失败：{e}",
            "Failed waiting for git check-ignore: {e}"
        )
    })?;

    match out.status.code() {
        Some(0) | Some(1) => {}
        _ => {
            let err = git::git_stderr(&out);
            return Err(tr!(
                "检查 .gitignore 忽略目录失败：{err}",
                "Could not check .gitignore rules: {err}"
            ));
        }
    }

    let mut ignored = HashSet::new();
    for raw in out.stdout.split(|&b| b == 0) {
        if raw.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(raw);
        let trimmed = s.trim_end_matches(['/', '\\']);
        if !trimmed.is_empty() {
            ignored.insert(trimmed.replace('\\', "/"));
        }
    }
    Ok(ignored)
}

fn ensure_root_dir(root: &Path) -> Result<(), String> {
    path::ensure_dir(root)
}
