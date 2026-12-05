//! 分析范围：库文件继续解析，展示与待说明入口按路径规则过滤。
use crate::store::{self, Config};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

pub const THIRD_PARTY: &[&str] = &[
    "3rdpart",
    "3rdparty",
    "3rd",
    "third_party",
    "thirdparty",
    "external",
    "vendor",
    "deps",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub path: String,
    pub library: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub rules: Vec<Rule>,
    pub library_auto: bool,
}

pub fn within(path: &str, prefix: &str) -> bool {
    path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|s| s.starts_with('/'))
}

impl Scope {
    pub fn decision(&self, path: &str) -> Option<&Rule> {
        self.rules
            .iter()
            .filter(|r| within(path, &r.path))
            .max_by_key(|r| (r.reason.starts_with("手动"), r.path.len(), !r.library))
    }
    pub fn is_library(&self, path: &str) -> bool {
        if let Some(rule) = self.decision(path) {
            return rule.library;
        }
        // Git 的删除路径已不在磁盘上，目录名及文件名规则仍有效。
        self.library_auto
            && (path
                .split('/')
                .any(|part| directory_rule(part, &[]).is_some())
                || file_rule(path.rsplit('/').next().unwrap_or(path)).is_some())
    }
}

fn file_rule(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    if n.starts_with("stm32f10x_") && (n.ends_with(".c") || n.ends_with(".h")) {
        Some("STM32 标准外设库")
    } else if n == "os_core.c" {
        Some("uC/OS 内核")
    } else if n == "cjson.c" || n == "cjson.h" {
        Some("cJSON 库")
    } else if n.starts_with("segger_rtt") || n.starts_with("segger_sysview") {
        Some("SEGGER 调试库")
    } else {
        None
    }
}

fn directory_rule(name: &str, files: &[String]) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    if THIRD_PARTY.contains(&n.as_str()) {
        return Some("第三方库目录");
    }
    if ["freertos", "freertos-kernel"].contains(&n.as_str())
        || ["tasks.c", "queue.c", "list.c"]
            .iter()
            .all(|x| files.iter().any(|f| f == x))
    {
        return Some("FreeRTOS 内核");
    }
    if ["rt-thread", "rtthread", "rt-thread-kernel"].contains(&n.as_str()) {
        return Some("RT-Thread 内核");
    }
    if ["ucos-ii", "ucos-iii", "ucosii", "ucosiii"].contains(&n.as_str())
        || files.iter().any(|f| f == "os_core.c")
    {
        return Some("uC/OS 内核");
    }
    if n == "cmsis" {
        return Some("CMSIS 芯片支持库");
    }
    if n.starts_with("stm32") && n.ends_with("_stdperiph_driver") {
        return Some("STM32 标准外设库");
    }
    if n == "drivers"
        || n.starts_with("stm32") && (n.ends_with("_hal_driver") || n.ends_with("_ll_driver"))
    {
        return Some("HAL/LL 芯片驱动");
    }
    for (names, reason) in [
        (&["lwip"][..], "lwIP 网络库"),
        (&["fatfs", "fat_fs"][..], "FatFs 文件系统"),
        (&["lvgl"][..], "LVGL 图形库"),
        (&["mbedtls", "mbed-tls"][..], "mbedTLS 加密库"),
        (&["cjson"][..], "cJSON 库"),
        (
            &[
                "segger",
                "rtt",
                "systemview",
                "segger_rtt",
                "segger_systemview",
            ][..],
            "SEGGER 调试库",
        ),
        (
            &["arduino", "arduino-core", "arduino_core"][..],
            "Arduino core",
        ),
    ] {
        if names.contains(&n.as_str()) {
            return Some(reason);
        }
    }
    if files
        .iter()
        .any(|f| f.starts_with("startup_") && f.ends_with(".s"))
        && files.iter().all(|f| {
            (f.starts_with("startup_") && f.ends_with(".s"))
                || (f.starts_with("system_") && f.ends_with(".c"))
        })
    {
        return Some("芯片启动与系统初始化");
    }
    None
}

pub fn detect(root: &Path, cfg: &Config) -> Scope {
    let mut scope = Scope {
        library_auto: cfg.library_auto,
        ..Default::default()
    };
    if cfg.library_auto {
        let walker = walkdir::WalkDir::new(root).into_iter().filter_entry(|e| {
            e.depth() == 0
                || !e.file_type().is_dir()
                || !cfg
                    .exclude
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&e.file_name().to_string_lossy()))
        });
        for e in walker.flatten().filter(|e| e.file_type().is_dir()) {
            let rel = e
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let entries: Vec<_> = std::fs::read_dir(e.path())
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            let files: Vec<_> = entries
                .iter()
                .filter(|x| x.file_type().is_ok_and(|t| t.is_file()))
                .map(|x| x.file_name().to_string_lossy().to_ascii_lowercase())
                .collect();
            let name = e.file_name().to_string_lossy();
            if !rel.is_empty() {
                if let Some(reason) = directory_rule(&name, &files) {
                    if reason != "芯片启动与系统初始化" || entries.len() == files.len() {
                        scope.rules.push(Rule {
                            path: rel.clone(),
                            library: true,
                            reason: reason.into(),
                        });
                    }
                }
                // Library 下只把具有 STM32 厂商命名的文件纳入，避免吞掉用户代码。
                let stm = files
                    .iter()
                    .filter(|f| f.starts_with("stm32f") && (f.ends_with(".c") || f.ends_with(".h")))
                    .count();
                let sources = files
                    .iter()
                    .filter(|f| f.ends_with(".c") || f.ends_with(".h"))
                    .count();
                if name.eq_ignore_ascii_case("Library") && (stm >= 3 || stm > 0 && stm == sources) {
                    scope.rules.push(Rule {
                        path: rel.clone(),
                        library: true,
                        reason: "STM32 标准外设库文件集".into(),
                    });
                }
            }
            for entry in entries
                .iter()
                .filter(|x| x.file_type().is_ok_and(|t| t.is_file()))
            {
                let n = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if let Some(reason) = file_rule(&n) {
                    let path = entry
                        .path()
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    scope.rules.push(Rule {
                        path,
                        library: true,
                        reason: reason.into(),
                    });
                }
            }
        }
    }
    for (prefixes, library) in [(&cfg.library, true), (&cfg.not_library, false)] {
        for path in prefixes {
            scope.rules.push(Rule {
                path: path.replace('\\', "/").trim_end_matches('/').into(),
                library,
                reason: "手动设置".into(),
            });
        }
    }
    scope
}

pub fn set_library(root: &Path, path: &str, library: bool) -> Result<()> {
    let path = path.replace('\\', "/");
    let path = path.trim_end_matches('/');
    ensure!(
        !path.is_empty()
            && !path.split('/').any(|s| s.is_empty()
                || s == "."
                || s == ".."
                || s.contains(':')
                || s == ".git"
                || s == ".vibec"),
        "需要工程内的相对路径"
    );
    let base = root.canonicalize()?;
    ensure!(
        root.join(path).canonicalize()?.starts_with(&base),
        "路径超出工程"
    );
    let mut cfg = store::load_config(root)?;
    cfg.library.retain(|p| p != path);
    cfg.not_library.retain(|p| p != path);
    if library {
        cfg.library.push(path.into());
    } else {
        cfg.not_library.push(path.into());
    }
    store::save_config(root, &cfg)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Directory {
    pub path: String,
    pub library: bool,
    pub reason: String,
    pub files: usize,
    pub candidate: Option<String>,
}
#[derive(Serialize)]
pub struct Report {
    pub scope: Scope,
    pub directories: Vec<Directory>,
    pub warnings: Vec<String>,
}

pub fn report(root: &Path, cfg: &Config) -> Report {
    let scope = detect(root, cfg);
    let files = crate::scan_files(root, cfg);
    let mut dirs: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for f in &files {
        let parts: Vec<_> = f.split('/').collect();
        if parts.len() == 1 {
            dirs.entry(".".into()).or_default().push(f);
        }
        for depth in 1..=2.min(parts.len() - 1) {
            dirs.entry(parts[..depth].join("/")).or_default().push(f);
        }
    }
    let directories = dirs
        .into_iter()
        .map(|(path, files)| {
            let rule = scope.decision(&path);
            let library = rule
                .map(|r| r.library)
                .unwrap_or_else(|| !files.is_empty() && files.iter().all(|f| scope.is_library(f)));
            let reason = rule.map(|r| r.reason.clone()).unwrap_or_else(|| {
                if library {
                    "目录内文件均识别为库".into()
                } else {
                    "工程代码（无库规则命中）".into()
                }
            });
            let mut licensed = 0;
            let mut names = Vec::new();
            for f in files.iter().take(32) {
                if let Ok(bytes) = std::fs::read(root.join(f)) {
                    let (src, _) = crate::text::decode(&bytes);
                    let header = src
                        .chars()
                        .take(2048)
                        .collect::<String>()
                        .to_ascii_lowercase();
                    if header.contains("copyright")
                        || header.contains("spdx-license-identifier")
                        || header.contains("licensed under")
                    {
                        licensed += 1;
                    }
                    names.extend(crate::cpp::outline(f, &src).into_iter().map(|f| f.name));
                }
            }
            let mut prefixes: BTreeMap<String, usize> = BTreeMap::new();
            for n in &names {
                if let Some((prefix, _)) = n.split_once('_') {
                    if prefix.len() >= 2 {
                        *prefixes.entry(prefix.into()).or_default() += 1;
                    }
                }
            }
            let common = prefixes
                .into_iter()
                .find(|(_, count)| *count >= 5 && *count * 5 >= names.len() * 4);
            let candidate = if library {
                None
            } else if licensed >= 2 {
                Some(format!(
                    "抽样有 {licensed} 个文件头含版权/License 声明，请确认是否为厂商库"
                ))
            } else {
                common.map(|(p, n)| {
                    format!("{n}/{} 个函数使用统一前缀 {p}_，请确认来源", names.len())
                })
            };
            Directory {
                path,
                library,
                reason,
                files: files.len(),
                candidate,
            }
        })
        .collect();
    let warnings = cfg
        .exclude
        .iter()
        .filter(|s| THIRD_PARTY.contains(&s.to_ascii_lowercase().as_str()))
        .map(|s| {
            format!(
                "旧 exclude 项 {s} 仍完全跳过扫描；如需解析与跳转，请从 exclude 移除并标记为库代码"
            )
        })
        .collect();
    Report {
        scope,
        directories,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 删除的库路径仍能在审阅中识别且自动开关有效() {
        let root = std::env::temp_dir().join(format!("vibec-scope-deleted-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut cfg = Config::default();
        assert!(detect(&root, &cfg).is_library("FreeRTOS/timers.c"));
        assert!(detect(&root, &cfg).is_library("Library/stm32f10x_gpio.c"));
        cfg.library_auto = false;
        assert!(!detect(&root, &cfg).is_library("FreeRTOS/timers.c"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn 构造目录树识别常见库并保留手动覆盖() {
        let root = std::env::temp_dir().join(format!("vibec-scope-tree-{}", std::process::id()));
        for file in [
            "FreeRTOS-Kernel/a.c",
            "RT-Thread/a.c",
            "uCOS-III/a.c",
            "CMSIS/a.h",
            "STM32F10x_StdPeriph_Driver/a.c",
            "STM32F4xx_HAL_Driver/a.c",
            "Drivers/a.c",
            "lwIP/a.c",
            "FatFs/a.c",
            "LVGL/a.c",
            "mbedTLS/a.c",
            "cJSON/a.c",
            "SEGGER/a.c",
            "cores/arduino/a.c",
            "third_party/a.c",
            "Library/stm32f10x_gpio.c",
            "Start/startup_x.s",
            "Start/system_x.c",
            "User/main.c",
            "Unknown/tasks.c",
            "Unknown/queue.c",
            "Unknown/list.c",
        ] {
            let p = root.join(file);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "void test(void) {}").unwrap();
        }
        let mut cfg = Config::default();
        let scope = detect(&root, &cfg);
        for path in [
            "FreeRTOS-Kernel",
            "RT-Thread",
            "uCOS-III",
            "CMSIS",
            "STM32F10x_StdPeriph_Driver",
            "STM32F4xx_HAL_Driver",
            "Drivers",
            "lwIP",
            "FatFs",
            "LVGL",
            "mbedTLS",
            "cJSON",
            "SEGGER",
            "cores/arduino",
            "third_party",
            "Library",
            "Start",
            "Unknown",
        ] {
            assert!(scope.is_library(path), "{path}");
        }
        assert!(!scope.is_library("User/main.c"));
        cfg.library_auto = false;
        assert!(!detect(&root, &cfg).is_library("FreeRTOS-Kernel/a.c"));
        set_library(&root, "FreeRTOS-Kernel", false).unwrap();
        assert!(
            !detect(&root, &store::load_config(&root).unwrap()).is_library("FreeRTOS-Kernel/a.c")
        );
        assert!(set_library(&root, "../outside", true).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn 路径边界与嵌套覆盖() {
        let s = Scope {
            rules: vec![
                Rule {
                    path: "Lib".into(),
                    library: true,
                    reason: "内置".into(),
                },
                Rule {
                    path: "Lib/User".into(),
                    library: false,
                    reason: "手动设置".into(),
                },
                Rule {
                    path: "Lib/User/vendor".into(),
                    library: true,
                    reason: "手动设置".into(),
                },
            ],
            ..Default::default()
        };
        assert!(s.is_library("Lib/a.c"));
        assert!(!s.is_library("Library/a.c"));
        assert!(!s.is_library("Lib/User/a.c"));
        assert!(s.is_library("Lib/User/vendor/a.c"));
    }
    #[test]
    fn 内核特征和启动目录保持保守() {
        assert_eq!(
            directory_rule(
                "kernel",
                &["tasks.c".into(), "list.c".into(), "queue.c".into()]
            ),
            Some("FreeRTOS 内核")
        );
        assert!(directory_rule("Start", &["startup_x.s".into(), "system_x.c".into()]).is_some());
        assert!(directory_rule("Start", &["startup_x.s".into(), "main.c".into()]).is_none());
        assert!(directory_rule("User", &["main.c".into()]).is_none());
    }
}
