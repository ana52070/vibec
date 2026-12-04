use std::path::Path;
use tauri::{State, WebviewWindow};

use super::{AppState, R, root_of};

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

#[tauri::command]
pub(super) async fn excluded_dirs() -> Vec<String> {
    vibec_core::store::default_exclude()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
