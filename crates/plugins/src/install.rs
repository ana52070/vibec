//! 插件列表、检查、安装（目录 / .zip，防 zip-slip 与压缩炸弹）、更新、卸载与权限判定。

use crate::manifest::{
    is_symlink_or_reparse, sanitize_zip_rel_path, validate_manifest_dir, validate_plugin_id,
    Manifest, ResolvedManifest,
};
use crate::state::{
    load_state_in, plugins_dir_in, save_state_in, settings_path_in, storage_path_in, PluginRecord,
};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

/// 压缩包解压总量上限：50 MB。
pub const MAX_ZIP_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
/// 压缩包文件数上限：2000 个。
pub const MAX_ZIP_FILES: usize = 2000;
/// 压缩包单文件解压上限：20 MB。
pub const MAX_ZIP_FILE_BYTES: u64 = 20 * 1024 * 1024;

/// 返回给前端的插件视图。
#[derive(Debug, Clone, Serialize)]
pub struct Plugin {
    pub id: String,
    pub manifest: Option<ResolvedManifest>,
    pub dir: String,
    pub enabled: bool,
    pub problem: String,
    pub new_permissions: Vec<String>,
}

/// 列出全部已安装插件（坏插件也会列出并给出原因，不影响其他插件）。
pub fn list() -> Vec<Plugin> {
    list_in(&vibec_lang::data_dir())
}

pub fn list_in(data_dir: &Path) -> Vec<Plugin> {
    let dir = plugins_dir_in(data_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let state = load_state_in(data_dir);
    let mut out = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        // 跳过安装/替换过程中使用的隐藏临时目录
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir() && !is_symlink_or_reparse(&meta) {
            continue;
        }
        out.push(inspect_installed_entry(
            &name,
            &path,
            &meta,
            &state.plugins.get(&name).cloned(),
        ));
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn inspect_installed_entry(
    folder_name: &str,
    path: &Path,
    meta: &fs::Metadata,
    record: &Option<PluginRecord>,
) -> Plugin {
    let dir_str = path.to_string_lossy().into_owned();
    if is_symlink_or_reparse(meta) {
        return Plugin {
            id: folder_name.to_string(),
            manifest: None,
            dir: dir_str,
            enabled: false,
            problem: vibec_lang::tr!(
                "插件目录不能是符号链接或目录联接",
                "Plugin directory must not be a symlink or junction"
            ),
            new_permissions: Vec::new(),
        };
    }

    let manifest = match validate_manifest_dir(path) {
        Ok(m) => m,
        Err(err) => {
            return Plugin {
                id: folder_name.to_string(),
                manifest: None,
                dir: dir_str,
                enabled: false,
                problem: err,
                new_permissions: Vec::new(),
            };
        }
    };

    if manifest.id != folder_name {
        return Plugin {
            id: folder_name.to_string(),
            manifest: Some(manifest.resolve()),
            dir: dir_str,
            enabled: false,
            problem: vibec_lang::tr!(
                "文件夹名（{folder_name}）与 plugin.json 中的 id（{mid}）不一致",
                "Folder name ({folder_name}) does not match id in plugin.json ({mid})",
                mid = manifest.id
            ),
            new_permissions: Vec::new(),
        };
    }

    let compat_problem = manifest.compatibility_problem();
    let granted: HashSet<&str> = record
        .as_ref()
        .map(|r| r.granted_permissions.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let new_permissions = missing_permissions(&manifest.permissions, &granted);

    let (enabled, problem) = if let Some(p) = compat_problem {
        (false, p)
    } else if !new_permissions.is_empty() {
        (
            false,
            vibec_lang::tr!(
                "插件请求了尚未同意的新权限：{perms}",
                "Plugin requests new permissions that have not been approved: {perms}",
                perms = new_permissions.join(", ")
            ),
        )
    } else {
        (record.as_ref().is_some_and(|r| r.enabled), String::new())
    };

    Plugin {
        id: manifest.id.clone(),
        manifest: Some(manifest.resolve()),
        dir: dir_str,
        enabled,
        problem,
        new_permissions,
    }
}

/// 预览插件清单（安装前给用户看权限），不向 plugins 目录落盘。
pub fn inspect(path: &Path) -> Result<ResolvedManifest, String> {
    inspect_in(path)
}

pub fn inspect_in(path: &Path) -> Result<ResolvedManifest, String> {
    if !path.exists() {
        return Err(vibec_lang::tr!(
            "找不到插件路径：{p}",
            "Plugin path not found: {p}",
            p = path.display()
        ));
    }
    if path.is_dir() {
        let root = resolve_plugin_root_dir(path)?;
        let m = validate_manifest_dir(&root)?;
        return Ok(m.resolve());
    }
    if is_zip_path(path) {
        let tmp = make_temp_dir(&std::env::temp_dir(), "vibec-plugin-inspect")?;
        let _guard = TempDirGuard(tmp.clone());
        extract_zip_safe(path, &tmp)?;
        let root = resolve_plugin_root_dir(&tmp)?;
        let m = validate_manifest_dir(&root)?;
        return Ok(m.resolve());
    }
    Err(vibec_lang::tr!(
        "插件必须是文件夹或 .zip 压缩包",
        "Plugin must be a folder or a .zip archive"
    ))
}

/// 安装或更新插件；同 id 时若清单包含未在 granted_permissions 中同意的新权限则拒绝。
pub fn install(path: &Path, granted_permissions: &[String]) -> Result<Plugin, String> {
    install_in(&vibec_lang::data_dir(), path, granted_permissions)
}

pub fn install_in(
    data_dir: &Path,
    path: &Path,
    granted_permissions: &[String],
) -> Result<Plugin, String> {
    if !path.exists() {
        return Err(vibec_lang::tr!(
            "找不到插件路径：{p}",
            "Plugin path not found: {p}",
            p = path.display()
        ));
    }

    let plugins_dir = plugins_dir_in(data_dir);
    fs::create_dir_all(&plugins_dir).map_err(|e| {
        vibec_lang::tr!(
            "无法创建插件目录：{e}",
            "Failed to create plugins directory: {e}"
        )
    })?;

    // 在 plugins 目录内创建临时目录，确保最终 rename 同卷原子替换
    let stage = make_temp_dir(&plugins_dir, ".stage")?;
    let stage_guard = TempDirGuard(stage.clone());

    let src_root = if path.is_dir() {
        copy_dir_safe(path, &stage)?;
        resolve_plugin_root_dir(&stage)?
    } else if is_zip_path(path) {
        extract_zip_safe(path, &stage)?;
        resolve_plugin_root_dir(&stage)?
    } else {
        return Err(vibec_lang::tr!(
            "插件必须是文件夹或 .zip 压缩包",
            "Plugin must be a folder or a .zip archive"
        ));
    };

    let manifest = validate_manifest_dir(&src_root)?;
    if let Some(problem) = manifest.compatibility_problem() {
        return Err(problem);
    }

    let approved_set: HashSet<&str> = granted_permissions.iter().map(String::as_str).collect();
    let missing = missing_permissions(&manifest.permissions, &approved_set);
    if !missing.is_empty() {
        return Err(vibec_lang::tr!(
            "安装被拒绝：以下权限尚未获得用户同意：{perms}",
            "Installation rejected: the following permissions were not approved: {perms}",
            perms = missing.join(", ")
        ));
    }

    // 把有效根目录单独移到 plugins/.ready-<...> 准备原子换入
    let ready = if src_root == stage {
        stage_guard.defuse()
    } else {
        let ready_dir = make_temp_dir(&plugins_dir, ".ready")?;
        let _ = fs::remove_dir_all(&ready_dir);
        fs::rename(&src_root, &ready_dir).map_err(|e| {
            vibec_lang::tr!(
                "准备插件目录失败：{e}",
                "Failed to stage plugin directory: {e}"
            )
        })?;
        drop(stage_guard);
        ready_dir
    };
    let ready_guard = TempDirGuard(ready.clone());

    let target = plugins_dir.join(&manifest.id);
    let mut backup: Option<PathBuf> = None;

    if target.exists() || fs::symlink_metadata(&target).is_ok() {
        let meta = fs::symlink_metadata(&target).map_err(|e| {
            vibec_lang::tr!(
                "无法检查旧版本插件目录：{e}",
                "Failed to inspect existing plugin directory: {e}"
            )
        })?;
        if is_symlink_or_reparse(&meta) {
            return Err(vibec_lang::tr!(
                "目标插件目录是符号链接或联接，拒绝覆盖",
                "Target plugin directory is a symlink or junction; refusing to overwrite"
            ));
        }
        let bak_dir = make_temp_dir(&plugins_dir, ".backup")?;
        let _ = fs::remove_dir_all(&bak_dir);
        fs::rename(&target, &bak_dir).map_err(|e| {
            vibec_lang::tr!(
                "备份旧版本插件失败：{e}",
                "Failed to back up previous plugin version: {e}"
            )
        })?;
        backup = Some(bak_dir);
    }

    if let Err(e) = fs::rename(&ready, &target) {
        if let Some(bak) = backup {
            let _ = fs::rename(&bak, &target);
        }
        return Err(vibec_lang::tr!(
            "安装插件失败，已恢复旧版本：{e}",
            "Failed to install plugin; previous version restored: {e}"
        ));
    }
    // 已成功换入，不再删除 ready
    let _ = ready_guard.defuse();

    // 写入状态文件；失败则回滚目录
    let mut state = load_state_in(data_dir);
    let mut perms_sorted = manifest.permissions.clone();
    perms_sorted.sort();
    perms_sorted.dedup();
    state.plugins.insert(
        manifest.id.clone(),
        PluginRecord {
            enabled: true,
            granted_permissions: perms_sorted,
        },
    );
    if let Err(e) = save_state_in(data_dir, &state) {
        let _ = fs::remove_dir_all(&target);
        if let Some(bak) = backup {
            let _ = fs::rename(&bak, &target);
        }
        return Err(e);
    }

    if let Some(bak) = backup {
        let _ = fs::remove_dir_all(&bak);
    }

    let dir_str = target.to_string_lossy().into_owned();
    Ok(Plugin {
        id: manifest.id.clone(),
        manifest: Some(manifest.resolve()),
        dir: dir_str,
        enabled: true,
        problem: String::new(),
        new_permissions: Vec::new(),
    })
}

/// 卸载插件：严格确认目标在 plugins 目录下且非符号链接/联接后删除其目录与数据。
pub fn uninstall(id: &str) -> Result<(), String> {
    uninstall_in(&vibec_lang::data_dir(), id)
}

pub fn uninstall_in(data_dir: &Path, id: &str) -> Result<(), String> {
    validate_plugin_id(id)?;
    let plugins_dir = plugins_dir_in(data_dir);
    if plugins_dir.exists() {
        let root_meta = fs::symlink_metadata(&plugins_dir).map_err(|e| {
            vibec_lang::tr!(
                "无法检查插件根目录：{e}",
                "Failed to inspect plugins root directory: {e}"
            )
        })?;
        if is_symlink_or_reparse(&root_meta) {
            return Err(vibec_lang::tr!(
                "插件根目录是符号链接，拒绝卸载操作",
                "Plugins root directory is a symlink; refusing uninstall"
            ));
        }

        let target = plugins_dir.join(id);
        if let Ok(meta) = fs::symlink_metadata(&target) {
            if is_symlink_or_reparse(&meta) {
                return Err(vibec_lang::tr!(
                    "插件目标目录是符号链接或联接，拒绝删除：{id}",
                    "Plugin target directory is a symlink or junction; refusing to delete: {id}"
                ));
            }
            let canon_root = fs::canonicalize(&plugins_dir).map_err(|e| {
                vibec_lang::tr!(
                    "无法解析插件根目录：{e}",
                    "Failed to canonicalize plugins root directory: {e}"
                )
            })?;
            let canon_target = fs::canonicalize(&target).map_err(|e| {
                vibec_lang::tr!(
                    "无法解析插件目录：{e}",
                    "Failed to canonicalize plugin directory: {e}"
                )
            })?;
            if canon_target.parent() != Some(canon_root.as_path()) {
                return Err(vibec_lang::tr!(
                    "目标路径不在插件目录内，拒绝删除：{id}",
                    "Target path is outside the plugins directory; refusing to delete: {id}"
                ));
            }
            fs::remove_dir_all(&target).map_err(|e| {
                vibec_lang::tr!(
                    "删除插件目录失败：{e}",
                    "Failed to delete plugin directory: {e}"
                )
            })?;
        }
    }

    // 删除该插件的独立存储与设置文件
    let _ = fs::remove_file(storage_path_in(data_dir, id));
    let _ = fs::remove_file(settings_path_in(data_dir, id));

    let mut state = load_state_in(data_dir);
    state.plugins.remove(id);
    save_state_in(data_dir, &state)
}

/// 启用或禁用插件。存在兼容性问题或未同意新权限时拒绝启用。
pub fn set_enabled(id: &str, on: bool) -> Result<(), String> {
    set_enabled_in(&vibec_lang::data_dir(), id, on)
}

pub fn set_enabled_in(data_dir: &Path, id: &str, on: bool) -> Result<(), String> {
    validate_plugin_id(id)?;
    let mut state = load_state_in(data_dir);

    if on {
        let dir = plugins_dir_in(data_dir).join(id);
        let manifest = validate_manifest_dir(&dir)?;
        if manifest.id != id {
            return Err(vibec_lang::tr!(
                "插件文件夹名与清单 id 不一致：{id}",
                "Plugin folder name does not match manifest id: {id}"
            ));
        }
        if let Some(problem) = manifest.compatibility_problem() {
            return Err(problem);
        }
        let granted: HashSet<&str> = state
            .plugins
            .get(id)
            .map(|r| r.granted_permissions.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let missing = missing_permissions(&manifest.permissions, &granted);
        if !missing.is_empty() {
            return Err(vibec_lang::tr!(
                "无法启用：以下新权限尚未获得用户同意：{perms}",
                "Cannot enable: new permissions have not been approved: {perms}",
                perms = missing.join(", ")
            ));
        }
    }

    let entry = state.plugins.entry(id.to_string()).or_default();
    entry.enabled = on;
    save_state_in(data_dir, &state)
}

/// 判断插件是否拥有某项权限：必须已启用、清单合法兼容、且用户已同意该权限。
pub fn allowed(id: &str, permission: &str) -> bool {
    allowed_in(&vibec_lang::data_dir(), id, permission)
}

pub fn allowed_in(data_dir: &Path, id: &str, permission: &str) -> bool {
    let Ok((manifest, record)) = load_enabled_plugin_in(data_dir, id) else {
        return false;
    };
    manifest.permissions.iter().any(|p| p == permission)
        && record.granted_permissions.iter().any(|p| p == permission)
}

/// 内部共用：加载已启用、无问题、全部权限已授权的插件清单与记录。
pub(crate) fn load_enabled_plugin_in(
    data_dir: &Path,
    id: &str,
) -> Result<(Manifest, PluginRecord), String> {
    validate_plugin_id(id)?;
    let state = load_state_in(data_dir);
    let record = state
        .plugins
        .get(id)
        .cloned()
        .ok_or_else(|| vibec_lang::tr!("插件未安装：{id}", "Plugin not installed: {id}"))?;
    if !record.enabled {
        return Err(vibec_lang::tr!(
            "插件未启用：{id}",
            "Plugin is disabled: {id}"
        ));
    }
    let dir = plugins_dir_in(data_dir).join(id);
    let manifest = validate_manifest_dir(&dir)?;
    if manifest.id != id {
        return Err(vibec_lang::tr!(
            "插件 id 不匹配：{id}",
            "Plugin id mismatch: {id}"
        ));
    }
    if let Some(problem) = manifest.compatibility_problem() {
        return Err(problem);
    }
    let granted: HashSet<&str> = record
        .granted_permissions
        .iter()
        .map(String::as_str)
        .collect();
    if !missing_permissions(&manifest.permissions, &granted).is_empty() {
        return Err(vibec_lang::tr!(
            "插件包含未授权的新权限：{id}",
            "Plugin has unapproved permissions: {id}"
        ));
    }
    Ok((manifest, record))
}

fn missing_permissions(required: &[String], granted: &HashSet<&str>) -> Vec<String> {
    let mut out = Vec::new();
    for p in required {
        if !granted.contains(p.as_str()) && !out.contains(p) {
            out.push(p.clone());
        }
    }
    out
}

fn is_zip_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// 若根目录没有 plugin.json 但恰好只有一个子目录包含 plugin.json，则允许该外层包裹目录。
fn resolve_plugin_root_dir(dir: &Path) -> Result<PathBuf, String> {
    if dir.join("plugin.json").is_file() {
        return Ok(dir.to_path_buf());
    }
    let entries = fs::read_dir(dir).map_err(|e| {
        vibec_lang::tr!(
            "读取插件目录失败：{e}",
            "Failed to read plugin directory: {e}"
        )
    })?;
    let mut subdirs = Vec::new();
    let mut has_files = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "__MACOSX" {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() && !is_symlink_or_reparse(&meta) {
            subdirs.push(path);
        } else {
            has_files = true;
        }
    }
    if !has_files && subdirs.len() == 1 && subdirs[0].join("plugin.json").is_file() {
        return Ok(subdirs.remove(0));
    }
    Err(vibec_lang::tr!(
        "插件根目录找不到 plugin.json",
        "plugin.json not found in plugin root directory"
    ))
}

/// 安全解压 zip：防 zip-slip、拒绝符号链接、限制文件数（<=2000）、单文件（<=20MB）和总量（<=50MB）。
fn extract_zip_safe(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| {
        vibec_lang::tr!(
            "无法打开插件压缩包：{e}",
            "Failed to open plugin archive: {e}"
        )
    })?;
    let mut archive = ZipArchive::new(file).map_err(|e| {
        vibec_lang::tr!(
            "插件压缩包已损坏或格式无效：{e}",
            "Plugin archive is corrupted or invalid: {e}"
        )
    })?;

    if archive.len() > MAX_ZIP_FILES {
        return Err(vibec_lang::tr!(
            "压缩包文件数量超过上限（最多 {max} 个）",
            "Archive contains too many entries (max {max})",
            max = MAX_ZIP_FILES
        ));
    }

    let mut total_written: u64 = 0;
    let mut file_count: usize = 0;

    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| {
            vibec_lang::tr!(
                "读取压缩包条目失败：{e}",
                "Failed to read archive entry: {e}"
            )
        })?;

        // 拒绝 Unix 符号链接条目（mode & 0o170000 == 0o120000）
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170_000) == 0o120_000 {
                return Err(vibec_lang::tr!(
                    "压缩包不允许包含符号链接：{name}",
                    "Archive must not contain symlinks: {name}",
                    name = entry.name()
                ));
            }
        }

        let Some(rel) = sanitize_zip_rel_path(entry.name())? else {
            continue;
        };
        let out_path = dest.join(&rel);

        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| {
                vibec_lang::tr!(
                    "解压目录失败：{e}",
                    "Failed to create extracted directory: {e}"
                )
            })?;
            continue;
        }

        file_count += 1;
        if file_count > MAX_ZIP_FILES {
            return Err(vibec_lang::tr!(
                "压缩包文件数量超过上限（最多 {max} 个）",
                "Archive contains too many files (max {max})",
                max = MAX_ZIP_FILES
            ));
        }

        // 先按声明大小快速拦截
        if entry.size() > MAX_ZIP_FILE_BYTES {
            return Err(vibec_lang::tr!(
                "压缩包单文件超过 20 MB 上限：{name}",
                "Archive entry exceeds 20 MB limit: {name}",
                name = entry.name()
            ));
        }
        if total_written.saturating_add(entry.size()) > MAX_ZIP_TOTAL_BYTES {
            return Err(vibec_lang::tr!(
                "压缩包解压后总大小超过 50 MB 上限",
                "Archive extracted size exceeds 50 MB limit"
            ));
        }

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                vibec_lang::tr!(
                    "创建解压目录失败：{e}",
                    "Failed to create extraction parent directory: {e}"
                )
            })?;
        }

        // 按真实解压流字节数兜底（防伪造 header size 的压缩炸弹）
        let mut out_file = File::create(&out_path).map_err(|e| {
            vibec_lang::tr!(
                "写入解压文件失败：{e}",
                "Failed to create extracted file: {e}"
            )
        })?;
        let mut limited = entry.take(MAX_ZIP_FILE_BYTES + 1);
        let written = std::io::copy(&mut limited, &mut out_file)
            .map_err(|e| vibec_lang::tr!("解压文件失败：{e}", "Failed to extract file: {e}"))?;
        if written > MAX_ZIP_FILE_BYTES {
            return Err(vibec_lang::tr!(
                "压缩包单文件实际解压大小超过 20 MB 上限",
                "Archive entry actual extracted size exceeds 20 MB limit"
            ));
        }
        total_written = total_written.saturating_add(written);
        if total_written > MAX_ZIP_TOTAL_BYTES {
            return Err(vibec_lang::tr!(
                "压缩包实际解压总大小超过 50 MB 上限",
                "Archive actual extracted size exceeds 50 MB limit"
            ));
        }
    }

    Ok(())
}

/// 递归复制普通目录到暂存目录（拒绝符号链接/联接，并限制总大小与文件数）。
fn copy_dir_safe(src: &Path, dst: &Path) -> Result<(), String> {
    let mut total_bytes: u64 = 0;
    let mut files: usize = 0;
    copy_dir_inner(src, dst, &mut total_bytes, &mut files)
}

fn copy_dir_inner(
    src: &Path,
    dst: &Path,
    total_bytes: &mut u64,
    files: &mut usize,
) -> Result<(), String> {
    let src_meta = fs::symlink_metadata(src).map_err(|e| {
        vibec_lang::tr!(
            "读取源目录失败：{e}",
            "Failed to inspect source directory: {e}"
        )
    })?;
    if is_symlink_or_reparse(&src_meta) {
        return Err(vibec_lang::tr!(
            "插件源目录不允许包含符号链接或联接",
            "Plugin source directory must not contain symlinks or junctions"
        ));
    }
    fs::create_dir_all(dst).map_err(|e| {
        vibec_lang::tr!(
            "创建目标目录失败：{e}",
            "Failed to create destination directory: {e}"
        )
    })?;
    for entry in fs::read_dir(src).map_err(|e| {
        vibec_lang::tr!(
            "遍历插件源目录失败：{e}",
            "Failed to read plugin source directory: {e}"
        )
    })? {
        let entry = entry.map_err(|e| {
            vibec_lang::tr!("读取目录项失败：{e}", "Failed to read directory entry: {e}")
        })?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)
            .map_err(|e| vibec_lang::tr!("检查文件失败：{e}", "Failed to inspect file: {e}"))?;
        if is_symlink_or_reparse(&meta) {
            return Err(vibec_lang::tr!(
                "插件源目录不允许包含符号链接或联接：{name}",
                "Plugin source directory must not contain symlinks or junctions: {name}",
                name = entry.file_name().to_string_lossy()
            ));
        }
        let target = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_inner(&p, &target, total_bytes, files)?;
        } else if meta.is_file() {
            *files += 1;
            if *files > MAX_ZIP_FILES {
                return Err(vibec_lang::tr!(
                    "插件文件数量超过上限（最多 {max} 个）",
                    "Plugin contains too many files (max {max})",
                    max = MAX_ZIP_FILES
                ));
            }
            if meta.len() > MAX_ZIP_FILE_BYTES {
                return Err(vibec_lang::tr!(
                    "插件单文件超过 20 MB 上限",
                    "Plugin file exceeds 20 MB limit"
                ));
            }
            *total_bytes = total_bytes.saturating_add(meta.len());
            if *total_bytes > MAX_ZIP_TOTAL_BYTES {
                return Err(vibec_lang::tr!(
                    "插件总大小超过 50 MB 上限",
                    "Plugin total size exceeds 50 MB limit"
                ));
            }
            fs::copy(&p, &target).map_err(|e| {
                vibec_lang::tr!("复制插件文件失败：{e}", "Failed to copy plugin file: {e}")
            })?;
        }
    }
    Ok(())
}

fn make_temp_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(parent)
        .map_err(|e| vibec_lang::tr!("创建目录失败：{e}", "Failed to create directory: {e}"))?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..10u32 {
        let p = parent.join(format!("{prefix}-{}-{ts}-{attempt}", std::process::id()));
        if fs::create_dir(&p).is_ok() {
            return Ok(p);
        }
    }
    Err(vibec_lang::tr!(
        "无法创建临时目录",
        "Failed to create temporary directory"
    ))
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn defuse(self) -> PathBuf {
        let path = self.0.clone();
        std::mem::forget(self);
        path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
