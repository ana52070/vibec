//! 插件状态（plugins.json）、小存储（plugin-data/<id>.json）与设置持久化。

use crate::manifest::{validate_manifest_dir, validate_plugin_id, validate_setting_value};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 单个插件的持久化小存储上限：1 MB。
pub const MAX_STORAGE_BYTES: usize = 1024 * 1024;

/// 单个插件在 plugins.json 中的启用与授权记录。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginRecord {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub granted_permissions: Vec<String>,
}

/// 全部插件状态文件。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginsState {
    #[serde(default)]
    pub plugins: BTreeMap<String, PluginRecord>,
}

pub fn plugins_dir() -> PathBuf {
    plugins_dir_in(&vibec_lang::data_dir())
}

pub fn plugins_dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("plugins")
}

pub(crate) fn state_path_in(data_dir: &Path) -> PathBuf {
    data_dir.join("plugins.json")
}

pub(crate) fn plugin_data_dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("plugin-data")
}

pub(crate) fn storage_path_in(data_dir: &Path, id: &str) -> PathBuf {
    plugin_data_dir_in(data_dir).join(format!("{id}.json"))
}

pub(crate) fn settings_path_in(data_dir: &Path, id: &str) -> PathBuf {
    plugin_data_dir_in(data_dir).join(format!("{id}.settings.json"))
}

/// 读取 plugins.json；若文件损坏则备份为 `plugins.json.broken.<ts>` 后从空状态重新开始。
pub(crate) fn load_state_in(data_dir: &Path) -> PluginsState {
    let path = state_path_in(data_dir);
    let Ok(bytes) = fs::read(&path) else {
        return PluginsState::default();
    };
    if let Ok(state) = serde_json::from_slice::<PluginsState>(&bytes) {
        return state;
    }
    // 坏文件先改名留档，绝不拖垮启动
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut backup = data_dir.join(format!("plugins.json.broken.{ts}"));
    let mut seq = 1u32;
    while backup.exists() {
        backup = data_dir.join(format!("plugins.json.broken.{ts}.{seq}"));
        seq += 1;
    }
    let _ = fs::rename(&path, &backup);
    PluginsState::default()
}

pub(crate) fn save_state_in(data_dir: &Path, state: &PluginsState) -> Result<(), String> {
    write_json_atomic(&state_path_in(data_dir), state)
}

pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| {
        vibec_lang::tr!(
            "序列化插件数据失败：{e}",
            "Failed to serialize plugin data: {e}"
        )
    })?;
    write_bytes_atomic(path, &bytes)
}

pub(crate) fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| vibec_lang::tr!("创建目录失败：{e}", "Failed to create directory: {e}"))?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(".{file_name}.tmp.{}.{}", std::process::id(), ts));
    fs::write(&tmp, bytes).map_err(|e| {
        vibec_lang::tr!(
            "写入临时文件失败：{e}",
            "Failed to write temporary file: {e}"
        )
    })?;

    if path.exists() {
        let backup = path.with_file_name(format!(".{file_name}.bak.{}", std::process::id()));
        let _ = fs::remove_file(&backup);
        fs::rename(path, &backup).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            vibec_lang::tr!("替换配置文件失败：{e}", "Failed to replace state file: {e}")
        })?;
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::rename(&backup, path);
            let _ = fs::remove_file(&tmp);
            return Err(vibec_lang::tr!(
                "替换配置文件失败：{e}",
                "Failed to replace state file: {e}"
            ));
        }
        let _ = fs::remove_file(&backup);
    } else {
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            vibec_lang::tr!("保存配置文件失败：{e}", "Failed to save state file: {e}")
        })?;
    }
    Ok(())
}

/// 读取插件存储中的某个键；不存在则返回 null。
pub fn storage_get(id: &str, key: &str) -> Result<Value, String> {
    storage_get_in(&vibec_lang::data_dir(), id, key)
}

pub fn storage_get_in(data_dir: &Path, id: &str, key: &str) -> Result<Value, String> {
    validate_plugin_id(id)?;
    let map = load_json_map(&storage_path_in(data_dir, id));
    Ok(map.get(key).cloned().unwrap_or(Value::Null))
}

/// 写入或删除插件存储中的某个键（value 为 null 表示删除），总大小不超过 1 MB。
pub fn storage_set(id: &str, key: &str, value: Value) -> Result<(), String> {
    storage_set_in(&vibec_lang::data_dir(), id, key, value)
}

pub fn storage_set_in(data_dir: &Path, id: &str, key: &str, value: Value) -> Result<(), String> {
    validate_plugin_id(id)?;
    if key.is_empty() || key.len() > 128 {
        return Err(vibec_lang::tr!(
            "存储键名长度必须在 1 到 128 之间",
            "Storage key length must be between 1 and 128"
        ));
    }
    let path = storage_path_in(data_dir, id);
    let mut map = load_json_map(&path);
    if value.is_null() {
        map.remove(key);
    } else {
        map.insert(key.to_string(), value);
    }
    let bytes = serde_json::to_vec(&map).map_err(|e| {
        vibec_lang::tr!(
            "序列化插件存储失败：{e}",
            "Failed to serialize plugin storage: {e}"
        )
    })?;
    if bytes.len() > MAX_STORAGE_BYTES {
        return Err(vibec_lang::tr!(
            "插件存储超过 1 MB 上限（当前 {size} 字节）",
            "Plugin storage exceeds 1 MB limit ({size} bytes)",
            size = bytes.len()
        ));
    }
    write_bytes_atomic(&path, &bytes)
}

/// 读取插件当前设置（已与清单默认值合并）。
pub fn settings_get(id: &str) -> Result<Value, String> {
    settings_get_in(&vibec_lang::data_dir(), id)
}

pub fn settings_get_in(data_dir: &Path, id: &str) -> Result<Value, String> {
    validate_plugin_id(id)?;
    let plugin_dir = plugins_dir_in(data_dir).join(id);
    let manifest = validate_manifest_dir(&plugin_dir)?.resolve();
    let saved = load_json_map(&settings_path_in(data_dir, id));

    let mut out = Map::new();
    for s in &manifest.contributes.settings {
        if let Some(val) = saved.get(&s.id) {
            if validate_setting_value(s, val).is_ok() {
                out.insert(s.id.clone(), val.clone());
                continue;
            }
        }
        if let Some(default) = &s.default {
            out.insert(s.id.clone(), default.clone());
        }
    }
    Ok(Value::Object(out))
}

/// 按清单校验类型与范围后保存单个插件设置。
pub fn settings_set(id: &str, key: &str, value: Value) -> Result<Value, String> {
    settings_set_in(&vibec_lang::data_dir(), id, key, value)
}

pub fn settings_set_in(
    data_dir: &Path,
    id: &str,
    key: &str,
    value: Value,
) -> Result<Value, String> {
    validate_plugin_id(id)?;
    let plugin_dir = plugins_dir_in(data_dir).join(id);
    let manifest = validate_manifest_dir(&plugin_dir)?.resolve();
    let def = manifest
        .contributes
        .settings
        .iter()
        .find(|s| s.id == key)
        .ok_or_else(|| {
            vibec_lang::tr!(
                "插件 {id} 没有声明设置项 {key}",
                "Plugin {id} does not declare setting {key}"
            )
        })?;
    validate_setting_value(def, &value)?;

    let path = settings_path_in(data_dir, id);
    let mut saved = load_json_map(&path);
    saved.insert(key.to_string(), value);
    let bytes = serde_json::to_vec_pretty(&saved).map_err(|e| {
        vibec_lang::tr!(
            "序列化插件设置失败：{e}",
            "Failed to serialize plugin settings: {e}"
        )
    })?;
    if bytes.len() > MAX_STORAGE_BYTES {
        return Err(vibec_lang::tr!(
            "插件设置文件超过 1 MB 上限",
            "Plugin settings exceed 1 MB limit"
        ));
    }
    write_bytes_atomic(&path, &bytes)?;
    settings_get_in(data_dir, id)
}

fn load_json_map(path: &Path) -> Map<String, Value> {
    let Ok(bytes) = fs::read(path) else {
        return Map::new();
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}
