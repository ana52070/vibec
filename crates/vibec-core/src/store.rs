//! `.vibec/` 目录：语义层（AI 白话说明）+ 布局层 + 配置。结构层不落盘。

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DIR: &str = ".vibec";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// 只扫描这些相对路径前缀（空 = 全部）
    #[serde(default)]
    pub include: Vec<String>,
    /// 跳过这些目录名（任意层级）
    #[serde(default = "default_exclude")]
    pub exclude: Vec<String>,
    /// 库代码路径前缀：解析但不进入分析视图
    #[serde(default)]
    pub library: Vec<String>,
    #[serde(default = "enabled")]
    pub library_auto: bool,
    /// 手动纳入工程分析的路径前缀
    #[serde(default)]
    pub not_library: Vec<String>,
}

fn enabled() -> bool { true }

pub fn default_exclude() -> Vec<String> {
    [
        ".git", ".vibec", ".vscode", ".idea", "build", "cmake-build-debug", "cmake-build-release", "out", "target",
        "node_modules",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

impl Default for Config {
    fn default() -> Self {
        Self { include: vec![], exclude: default_exclude(), library: vec![], library_auto: true, not_library: vec![] }
    }
}

/// 一个函数的白话说明
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// 写说明时函数体的哈希；与当前不一致 = 过期
    pub hash: String,
    /// 一句话：这个函数干嘛的
    pub summary: String,
    /// 3~6 行白话步骤
    #[serde(default)]
    pub steps: Vec<String>,
    /// 需要注意的地方（坑、风险、物理单位）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// 历史问答选项，仅兼容读取；界面不再展示，也不要求生成
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// 历史审阅说明，兼容既有数据；不再要求生成问答
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub review: Vec<String>,
    /// unix 秒
    #[serde(default)]
    pub updated: u64,
    /// 积木块的白话标签：相对函数首行的行偏移 → 标签
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<u32, String>,
    /// 写说明时的依赖指纹（直接调用的工程函数与读写全局符号 → 指纹）
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub deps: BTreeMap<String, String>,
}

/// AI 推断的跨函数数据流（解析拿不到的：队列、回调、共享缓存…）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    pub from: String,
    pub to: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Annotations {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub functions: BTreeMap<String, Annotation>,
    #[serde(default)]
    pub flows: Vec<Flow>,
}

fn one() -> u32 {
    1
}

/// 用户层：画布布局（视图 key → 节点 id → [x, y]）+ 用户自己的备注。AI 不写这个文件。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Layout {
    #[serde(default)]
    pub views: BTreeMap<String, serde_json::Value>,
    /// 函数 ID → 用户备注
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, String>,
    /// 画布上的自由便签
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stickies: Vec<Sticky>,
    /// git 审阅：函数 ID → 审过时的函数体哈希（函数再被改就自动变回“未审”）
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reviewed: BTreeMap<String, String>,
    /// 函数 ID → 用户对提醒问题的回答
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub answers: BTreeMap<String, Answer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Answer {
    pub hash: String,
    pub question: String,
    pub choice: String,
    pub custom: bool,
    pub ignored: bool,
    pub at: u64,
}

impl Answer {
    pub fn status(&self, hash: &str, question: &str) -> &'static str {
        if self.ignored {
            "已忽略"
        } else if hash != self.hash || question != self.question {
            "已处理"
        } else {
            "待 AI 处理"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Sticky {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub text: String,
}

pub fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(p: &Path) -> Result<T> {
    if !p.exists() {
        return Ok(T::default());
    }
    let s = std::fs::read_to_string(p).with_context(|| format!("读取 {}", p.display()))?;
    let s = s.trim_start_matches('\u{feff}');
    serde_json::from_str(s).with_context(|| format!("解析 {}", p.display()))
}

fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let s = serde_json::to_string_pretty(v)?;
    // 先写临时文件再改名，避免写一半被 UI 读到
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, s + "\n")?;
    std::fs::rename(&tmp, p)?;
    Ok(())
}

pub fn load_config(root: &Path) -> Result<Config> {
    read_json(&dir(root).join("config.json"))
}
pub fn save_config(root: &Path, c: &Config) -> Result<()> {
    write_json(&dir(root).join("config.json"), c)
}
pub fn load_annotations(root: &Path) -> Result<Annotations> {
    read_json(&dir(root).join("annotations.json"))
}
pub fn save_annotations(root: &Path, a: &Annotations) -> Result<()> {
    write_json(&dir(root).join("annotations.json"), a)
}
pub fn load_layout(root: &Path) -> Result<Layout> {
    read_json(&dir(root).join("layout.json"))
}
pub fn save_layout(root: &Path, l: &Layout) -> Result<()> {
    write_json(&dir(root).join("layout.json"), l)
}

/// 随 vibec 发布的 skill：git 仓库放进 `<git-common-dir>/vibec/SKILL.md`，非 git 仓库退回 `.vibec/SKILL.md`
pub const SKILL_MD: &str = include_str!("../../../skills/vibec/SKILL.md");

/// SKILL.md 存放路径：git 仓库放在 `<git-common-dir>/vibec/SKILL.md`（与循环数据同目录，不污染工作区）；
/// 非 git 仓库退回 `.vibec/SKILL.md`。
pub fn skill_path(root: &Path) -> PathBuf {
    crate::flow::data_dir(root)
        .map(|d| d.join("SKILL.md"))
        .unwrap_or_else(|_| dir(root).join("SKILL.md"))
}

/// 确保 SKILL.md 是当前版本。返回 "created" / "updated" / "same"
pub fn ensure_skill(root: &Path) -> Result<&'static str> {
    let p = skill_path(root);
    let want = SKILL_MD.replace("\r\n", "\n");
    let status = match std::fs::read_to_string(&p) {
        Ok(cur) if cur.replace("\r\n", "\n") == want => return Ok("same"),
        Ok(_) => "updated",
        Err(_) => "created",
    };
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&p, want)?;
    Ok(status)
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn store_layout_round_trips_nested_pages_alongside_legacy_views() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "vibec-store-layout-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
        ));
        let fixture = json!({
            "views": {
                "legacy": { "function-a": [12.5, -8.0] },
                "framework.v3": {
                    "project": {
                        "positions": { "module-a": [100.0, 200.5] },
                        "expanded": ["module-a"],
                        "expandedTools": ["tool-a"],
                        "viewport": { "x": -30.5, "y": 40.0, "zoom": 0.75 }
                    },
                    "module:src/main.rs": {
                        "positions": {}, "expanded": [], "expandedTools": []
                    }
                }
            },
            "notes": { "function-a": "保留备注" }
        });
        std::fs::create_dir_all(dir(&root))?;
        std::fs::write(dir(&root).join("layout.json"), serde_json::to_string(&fixture)?)?;
        let result = (|| -> Result<()> {
            let mut layout = load_layout(&root)?;
            layout.notes.insert("function-b".into(), "新增备注".into());
            save_layout(&root, &layout)?;
            let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir(&root).join("layout.json"))?)?;
            assert_eq!(saved["views"], fixture["views"]);
            assert_eq!(saved["notes"]["function-a"], "保留备注");
            assert_eq!(saved["notes"]["function-b"], "新增备注");
            assert_eq!(serde_json::to_value(load_layout(&root)?)?["views"], fixture["views"]);
            Ok(())
        })();
        std::fs::remove_dir_all(&root)?;
        result
    }

    #[test]
    fn store_layout_round_trips_framework_v4_edge_sides_and_legacy_views() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "vibec-store-layout-v4-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
        ));
        let fixture = json!({
            "views": {
                "legacy": { "function-a": [12.5, -8.0] },
                "framework": { "function-b": [0.0, 15.0] },
                "framework.v4": {
                    "project": {
                        "positions": { "module-a": [100.0, 200.5], "free-card-1": [-40.0, 60.25] },
                        "expanded": ["module-a"],
                        "expandedTools": ["tool-a", "tool-b"],
                        "viewport": { "x": -30.5, "y": 40.0, "zoom": 0.75 }
                    },
                    "module:src/main.rs": {
                        "positions": { "src/main.rs#main": [320.0, 140.0] },
                        "expanded": [],
                        "expandedTools": [],
                        "viewport": { "x": 10.0, "y": -20.0, "zoom": 1.25 }
                    }
                },
                "framework.v4.edgeSides": {
                    "project": {
                        "edge-1": { "fromSide": "bottom", "toSide": "top" },
                        "edge-2": { "fromSide": "right", "toSide": "left" }
                    },
                    "module:src/main.rs": {
                        "free-link-1": { "fromSide": "right", "toSide": "left" }
                    }
                }
            },
            "notes": { "function-a": "保留备注" }
        });
        std::fs::create_dir_all(dir(&root))?;
        std::fs::write(dir(&root).join("layout.json"), serde_json::to_string(&fixture)?)?;
        let result = (|| -> Result<()> {
            let mut layout = load_layout(&root)?;
            layout.notes.insert("function-b".into(), "v4 备注".into());
            save_layout(&root, &layout)?;
            let saved: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(dir(&root).join("layout.json"))?)?;
            assert_eq!(saved["views"], fixture["views"]);
            assert_eq!(saved["views"]["framework.v4"], fixture["views"]["framework.v4"]);
            assert_eq!(
                saved["views"]["framework.v4.edgeSides"],
                fixture["views"]["framework.v4.edgeSides"]
            );
            assert_eq!(saved["views"]["legacy"], fixture["views"]["legacy"]);
            assert_eq!(saved["views"]["framework"], fixture["views"]["framework"]);
            assert_eq!(serde_json::to_value(load_layout(&root)?)?["views"], fixture["views"]);
            Ok(())
        })();
        std::fs::remove_dir_all(&root)?;
        result
    }

    #[test]
    fn store_layout_preserves_legacy_flat_positions() -> Result<()> {
        let fixture = json!({ "views": { "framework": { "function-a": [12.5, -8.0] }, "empty": {} } });
        let layout: Layout = serde_json::from_value(fixture.clone())?;
        assert_eq!(serde_json::to_value(layout)?["views"], fixture["views"]);
        Ok(())
    }
}
