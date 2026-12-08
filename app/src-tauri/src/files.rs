use std::path::Path;
use tauri::{State, WebviewWindow};

use super::{AppState, R, root_of};

fn protected(rel: &Path) -> bool {
    rel.components().any(|c| [".git", ".vibec"].iter().any(|s| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(s)))
}

// 同时校验词法路径和真实路径，阻止链接到工程外或内部目录。
fn checked(root: &Path, rel: &str, creating: bool) -> R<std::path::PathBuf> {
    let base = root.canonicalize().map_err(super::err)?;
    if rel.is_empty() || rel.contains('\\') || rel.split('/').any(|s| {
        s.is_empty() || s == "." || s == ".." || s.ends_with([' ', '.']) || s.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)) || {
            let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
            ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        }
    }) || Path::new(rel).is_absolute() || protected(Path::new(rel)) { return Err("路径或名称无效，禁止操作 .git 和 .vibec".into()); }
    let target = base.join(rel);
    let actual = if creating {
        if target.try_exists().map_err(super::err)? { return Err("目标已存在".into()); }
        target.parent().ok_or("路径无效")?.canonicalize().map_err(super::err)?.join(target.file_name().ok_or("名称无效")?)
    } else { target.canonicalize().map_err(super::err)? };
    let relative = actual.strip_prefix(&base).map_err(|_| "路径越界")?;
    if relative.as_os_str().is_empty() || protected(relative) { return Err("路径越界或目标为内部目录".into()); }
    // 不允许通过目录链接间接删除、改名链接目标。
    let mut part = base;
    for component in Path::new(rel).components() {
        part.push(component);
        if std::fs::symlink_metadata(&part).is_ok_and(|m| m.file_type().is_symlink()) { return Err("不允许操作符号链接".into()); }
    }
    Ok(actual)
}

#[tauri::command]
pub(super) async fn create_file(window: WebviewWindow, st: State<'_, AppState>, rel: String) -> R<()> {
    let p = checked(&root_of(&st, &window)?, &rel, true)?;
    std::fs::OpenOptions::new().write(true).create_new(true).open(p).map(|_| ()).map_err(super::err)
}
#[tauri::command]
pub(super) async fn create_dir(window: WebviewWindow, st: State<'_, AppState>, rel: String) -> R<()> {
    std::fs::create_dir(checked(&root_of(&st, &window)?, &rel, true)?).map_err(super::err)
}
#[tauri::command]
pub(super) async fn rename_path(window: WebviewWindow, st: State<'_, AppState>, from: String, to: String) -> R<()> {
    let root = root_of(&st, &window)?;
    let source = checked(&root, &from, false)?;
    let target = checked(&root, &to, true)?;
    std::fs::rename(source, target).map_err(super::err)
}
#[tauri::command]
pub(super) async fn delete_path(window: WebviewWindow, st: State<'_, AppState>, rel: String) -> R<()> {
    let p = checked(&root_of(&st, &window)?, &rel, false)?;
    tauri::async_runtime::spawn_blocking(move || trash::delete(p).map_err(super::err)).await.map_err(super::err)?
}
#[tauri::command]
pub(super) async fn reveal_path(window: WebviewWindow, st: State<'_, AppState>, rel: String) -> R<()> {
    let root = root_of(&st, &window)?;
    let p = if rel.is_empty() { root.canonicalize().map_err(super::err)? } else { checked(&root, &rel, false)? };
    #[cfg(windows)]
    { let mut cmd = std::process::Command::new("explorer.exe");
      if p.is_file() { cmd.arg(format!("/select,{}", p.display())); } else { cmd.arg(p); }
      cmd.spawn().map_err(super::err)?;
    }
    #[cfg(not(windows))]
    { std::process::Command::new("xdg-open").arg(if p.is_dir() { p.as_path() } else { p.parent().unwrap() }).spawn().map_err(super::err)?; }
    Ok(())
}

#[tauri::command]
pub(super) async fn list_dirs(window: WebviewWindow, st: State<'_, AppState>) -> R<Vec<String>> {
    let root = root_of(&st, &window)?;
    tauri::async_runtime::spawn_blocking(move || {
        fn visit(base: &Path, dir: &Path, out: &mut Vec<String>) -> R<()> {
            for entry in std::fs::read_dir(dir).map_err(super::err)?.filter_map(Result::ok) {
                if out.len() >= 20_000 { break; }
                let p = entry.path();
                if [".git", ".vibec", "node_modules", "target"].iter().any(|s| entry.file_name().to_string_lossy().eq_ignore_ascii_case(s)) { continue; }
                if entry.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) {
                    out.push(format!("{}/", p.strip_prefix(base).map_err(super::err)?.to_string_lossy().replace('\\', "/")));
                    let _ = visit(base, &p, out);
                }
            }
            Ok(())
        }
        let mut out = Vec::new(); visit(&root, &root, &mut out)?; out.sort(); Ok(out)
    }).await.map_err(super::err)?
}

fn collect_files(root: &Path, limit: usize) -> R<Vec<String>> {
    fn visit(root: &Path, dir: &Path, files: &mut Vec<String>, limit: usize, top: bool) -> R<()> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) if top => return Err(super::err(error)),
            Err(_) => return Ok(()), // 子目录不可读时保留其他可见文件。
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if files.len() >= limit { break; }
            if [".git", "node_modules", "target", ".vibec"].iter().any(|name| entry.file_name() == *name) { continue; }
            let Ok(kind) = entry.file_type() else { continue; };
            // 不跟随符号链接，避免走出工程或遇到目录循环。
            if kind.is_symlink() { continue; }
            let path = entry.path();
            if kind.is_dir() {
                visit(root, &path, files, limit, false)?;
            } else if kind.is_file() {
                files.push(path.strip_prefix(root).map_err(super::err)?.to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    visit(root, root, &mut files, limit, true)?;
    files.sort();
    Ok(files)
}

#[tauri::command]
pub(super) async fn list_files(window: WebviewWindow, st: State<'_, AppState>) -> R<Vec<String>> {
    let root = root_of(&st, &window)?;
    tauri::async_runtime::spawn_blocking(move || collect_files(&root, 20_000)).await.map_err(super::err)?
}

/// 资源管理器要跳过的目录名：已打开工程时跟随该工程的 `.vibec/config.json`，
/// 与 Vite 预览端 `/__vibec/excluded` 语义一致；读不到配置或没有工程时用内置默认值。
#[tauri::command]
pub(super) async fn excluded_dirs(window: WebviewWindow, st: State<'_, AppState>) -> R<Vec<String>> {
    let root = root_of(&st, &window).ok();
    tauri::async_runtime::spawn_blocking(move || excluded_for(root.as_deref())).await.map_err(super::err)
}

fn excluded_for(root: Option<&Path>) -> Vec<String> {
    root.and_then(|root| vibec_core::store::load_config(root).ok())
        .map(|c| c.exclude)
        .unwrap_or_else(vibec_core::store::default_exclude)
}

#[cfg(test)]
mod excluded_tests {
    use super::excluded_for;
    use std::fs;

    #[test]
    fn excluded_dirs_follow_project_config_and_fall_back() {
        let root = std::env::temp_dir().join(format!("vibec-excluded-{}", std::process::id()));
        fs::create_dir_all(root.join(".vibec")).unwrap();
        // 没有工程 / 没有配置：内置默认值（与 Vite 预览一致）
        assert_eq!(excluded_for(None), vibec_core::store::default_exclude());
        assert_eq!(excluded_for(Some(&root)), vibec_core::store::default_exclude());
        // 有配置：按工程自己的 exclude，忽略第一行 BOM 也要能读
        fs::write(root.join(".vibec/config.json"), "\u{feff}{\"exclude\":[\"build\",\"vendor\"]}").unwrap();
        assert_eq!(excluded_for(Some(&root)), vec!["build".to_string(), "vendor".to_string()]);
        // 配置损坏：回退默认值而不是报错
        fs::write(root.join(".vibec/config.json"), "不是 JSON").unwrap();
        assert_eq!(excluded_for(Some(&root)), vibec_core::store::default_exclude());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn rejects_unsafe_paths_and_existing_targets() {
        let root = std::env::temp_dir().join(format!("vibec-paths-{}", std::process::id()));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/a.c"), "内容").unwrap();
        for rel in ["", "..", "../outside", ".git/config", ".vibec/layout.json", "src/../a", "src\\a", "CON", "LPT1.txt", "bad.", "bad ", "a:b", "/absolute"] {
            assert!(checked(&root, rel, true).is_err(), "应拒绝：{rel}");
        }
        assert_eq!(checked(&root, "src/a.c", true).unwrap_err(), "目标已存在");
        assert!(checked(&root, "src/b.c", true).unwrap().starts_with(root.canonicalize().unwrap()));
        assert_eq!(fs::read_to_string(checked(&root, "src/a.c", false).unwrap()).unwrap(), "内容");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lists_all_types_keeps_vendor_skips_internal_and_caps() {
        let root = std::env::temp_dir().join(format!("vibec-files-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        for name in ["src/a.cpp", "README.md", "3rdpart/vendor.h", "build/log.txt", ".git/config", "node_modules/pkg/a.js", "target/a.exe", ".vibec/layout.json"] {
            let file = root.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let result = collect_files(&root, 20_000).unwrap();
        let capped = collect_files(&root, 2).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(result, vec!["3rdpart/vendor.h", "README.md", "build/log.txt", "src/a.cpp"]);
        assert_eq!(capped, result[..2]);
    }

    #[test]
    fn missing_root_returns_error() {
        assert!(collect_files(&std::env::temp_dir().join("vibec-files-nonexistent-root"), 20_000).is_err());
    }
}
