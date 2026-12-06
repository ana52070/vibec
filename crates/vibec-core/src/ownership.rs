//! 函数负责清单（长期台账）：读懂 / 审过 / 实机验证，与函数体哈希绑定并在代码改动后自动失效。
//!
//! 通用数据模型与语言无关；入口分类通过 [`EntryClassifier`] 插件化扩展。

use crate::model::Function;
use crate::Project;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

pub const VERSION: u32 = 1;
pub const FILE_NAME: &str = "ownership.json";
pub const LOCK_NAME: &str = "ownership.lock";
pub const MAX_HISTORY: usize = 20;

pub const LEVEL_NONE: u8 = 0;
pub const LEVEL_UNDERSTOOD: u8 = 1;
pub const LEVEL_REVIEWED: u8 = 2;
pub const LEVEL_VERIFIED: u8 = 3;

pub fn level_label(level: u8) -> &'static str {
    match level {
        LEVEL_NONE => "未确认",
        LEVEL_UNDERSTOOD => "读懂",
        LEVEL_REVIEWED => "审过",
        LEVEL_VERIFIED => "实机验证",
        _ => "未知",
    }
}

pub fn parse_level(raw: &str) -> Result<u8> {
    let s = raw.trim().to_ascii_lowercase();
    match s.as_str() {
        "0" | "none" | "unconfirmed" | "未确认" => Ok(LEVEL_NONE),
        "1" | "read" | "understood" | "读懂" => Ok(LEVEL_UNDERSTOOD),
        "2" | "reviewed" | "review" | "审过" => Ok(LEVEL_REVIEWED),
        "3" | "verified" | "verify" | "实机验证" => Ok(LEVEL_VERIFIED),
        _ => bail!("无效负责等级：{raw}（可用：0 未确认 / 1 读懂 / 2 审过 / 3 实机验证）"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipHistory {
    pub level: u8,
    pub hash: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipEntry {
    pub fn_id: String,
    pub level: u8,
    pub hash: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub at: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<OwnershipHistory>,
}

fn default_version() -> u32 {
    VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipStore {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub entries: BTreeMap<String, OwnershipEntry>,
}

impl Default for OwnershipStore {
    fn default() -> Self {
        Self { version: VERSION, entries: BTreeMap::new() }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetOwnershipInput {
    pub fn_id: String,
    pub level: u8,
    pub hash: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub command: Option<String>,
}

pub fn file_path(root: &Path) -> PathBuf {
    crate::store::dir(root).join(FILE_NAME)
}

fn lock(root: &Path) -> Result<File> {
    std::fs::create_dir_all(crate::store::dir(root))?;
    let f = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(crate::store::dir(root).join(LOCK_NAME))?;
    f.lock()?;
    Ok(f)
}

pub fn load(root: &Path) -> Result<OwnershipStore> {
    let p = file_path(root);
    if !p.exists() {
        return Ok(OwnershipStore::default());
    }
    let s = std::fs::read_to_string(&p).with_context(|| format!("读取 {}", p.display()))?;
    let data: OwnershipStore = serde_json::from_str(s.trim_start_matches('\u{feff}')).context("解析负责清单")?;
    ensure!(data.version == VERSION, "不支持的负责清单版本：{}", data.version);
    Ok(data)
}

fn write_atomic(root: &Path, store: &OwnershipStore) -> Result<()> {
    let p = file_path(root);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(store)? + "\n")?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

pub fn is_stale(entry: &OwnershipEntry, current_hash: &str) -> bool {
    entry.level > LEVEL_NONE && entry.hash != current_hash
}

pub fn effective_level(entry: Option<&OwnershipEntry>, current_hash: &str) -> u8 {
    match entry {
        Some(e) if e.level > LEVEL_NONE && !is_stale(e, current_hash) => e.level,
        _ => LEVEL_NONE,
    }
}

pub fn set_entry(root: &Path, input: SetOwnershipInput) -> Result<OwnershipStore> {
    let fn_id = input.fn_id.trim().to_string();
    let hash = input.hash.trim().to_string();
    ensure!(!fn_id.is_empty(), "函数 ID 不能为空");
    ensure!(input.level <= LEVEL_VERIFIED, "无效负责等级：{}", input.level);
    ensure!(!hash.is_empty(), "函数哈希不能为空");
    let note = input.note.trim().to_string();
    if input.level == LEVEL_VERIFIED {
        ensure!(!note.is_empty(), "实机验证必须填写验证记录");
    }
    let command = input.command.and_then(|c| {
        let t = c.trim();
        (!t.is_empty()).then(|| t.to_string())
    });

    let _lock = lock(root)?;
    let mut store = load(root)?;
    let now = crate::store::now();

    let mut history = store.entries.get(&fn_id).map(|old| old.history.clone()).unwrap_or_default();
    if let Some(old) = store.entries.get(&fn_id) {
        if old.level > LEVEL_NONE && (old.level != input.level || old.hash != hash || old.note != note || old.command != command) {
            history.push(OwnershipHistory {
                level: old.level,
                hash: old.hash.clone(),
                note: old.note.clone(),
                command: old.command.clone(),
                at: old.at,
            });
            if history.len() > MAX_HISTORY {
                let excess = history.len() - MAX_HISTORY;
                history.drain(..excess);
            }
        }
    }

    if input.level == LEVEL_NONE && history.is_empty() {
        store.entries.remove(&fn_id);
    } else {
        store.entries.insert(
            fn_id.clone(),
            OwnershipEntry {
                fn_id,
                level: input.level,
                hash,
                note: if input.level == LEVEL_NONE { String::new() } else { note },
                command: if input.level == LEVEL_NONE { None } else { command },
                at: now,
                history,
            },
        );
    }
    write_atomic(root, &store)?;
    Ok(store)
}

pub fn set_for_project(project: &Project, id_or_name: &str, level: u8, note: String, command: Option<String>) -> Result<(OwnershipEntry, OwnershipStore)> {
    let f = project.find(id_or_name)?;
    let store = set_entry(
        &project.root,
        SetOwnershipInput { fn_id: f.id.clone(), level, hash: f.hash.clone(), note, command },
    )?;
    let entry = store.entries.get(&f.id).cloned().unwrap_or_else(|| OwnershipEntry {
        fn_id: f.id.clone(),
        level: LEVEL_NONE,
        hash: f.hash.clone(),
        note: String::new(),
        command: None,
        at: crate::store::now(),
        history: vec![],
    });
    Ok((entry, store))
}

// ---------- 入口分类插件点与总览报告 ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    Interrupt,
    Thread,
    Normal,
}

/// 入口分类规则抽象：通用模型不写死特定语言，可按语言/框架替换实现。
pub trait EntryClassifier {
    fn classify(&self, f: &Function) -> EntryKind;
}

pub struct DefaultEntryClassifier;

impl EntryClassifier for DefaultEntryClassifier {
    fn classify(&self, f: &Function) -> EntryKind {
        if f.class.is_none() && crate::cpp::is_isr_name(&f.name) {
            EntryKind::Interrupt
        } else if f.thread_entry || f.name == "main" {
            EntryKind::Thread
        } else {
            EntryKind::Normal
        }
    }
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipCounts {
    pub unconfirmed: usize,
    pub understood: usize,
    pub reviewed: usize,
    pub verified: usize,
    pub stale: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntryCoverageItem {
    pub fn_id: String,
    pub qual: String,
    pub file: String,
    pub line: u32,
    pub effective_level: u8,
    pub recorded_level: u8,
    pub stale: bool,
    pub at: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntryCoverage {
    pub total: usize,
    pub verified: usize,
    pub reviewed: usize,
    pub understood: usize,
    pub stale: usize,
    pub unconfirmed: usize,
    pub items: Vec<EntryCoverageItem>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StaleItem {
    pub fn_id: String,
    pub qual: String,
    pub file: String,
    pub line: u32,
    pub level: u8,
    pub at: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub recorded_hash: String,
    pub current_hash: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RiskItem {
    pub fn_id: String,
    pub qual: String,
    pub file: String,
    pub line: u32,
    pub reasons: Vec<String>,
    pub priority: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipReport {
    pub version: u32,
    pub score: u32,
    pub total: usize,
    pub counts: OwnershipCounts,
    pub thread_entries: EntryCoverage,
    pub interrupt_entries: EntryCoverage,
    pub stale: Vec<StaleItem>,
    pub high_risk_unconfirmed: Vec<RiskItem>,
    pub entries: BTreeMap<String, OwnershipEntry>,
}

fn push_coverage(cov: &mut EntryCoverage, f: &Function, entry: Option<&OwnershipEntry>) {
    let recorded_level = entry.map(|e| e.level).unwrap_or(LEVEL_NONE);
    let stale = entry.is_some_and(|e| is_stale(e, &f.hash));
    let eff = effective_level(entry, &f.hash);
    cov.total += 1;
    if stale {
        cov.stale += 1;
    } else {
        match eff {
            LEVEL_VERIFIED => cov.verified += 1,
            LEVEL_REVIEWED => cov.reviewed += 1,
            LEVEL_UNDERSTOOD => cov.understood += 1,
            _ => cov.unconfirmed += 1,
        }
    }
    cov.items.push(EntryCoverageItem {
        fn_id: f.id.clone(),
        qual: f.qual.clone(),
        file: f.file.clone(),
        line: f.line,
        effective_level: eff,
        recorded_level,
        stale,
        at: entry.map(|e| e.at),
    });
}

pub fn shared_writes_of<'a>(f: &'a Function, mutable_globals: &HashSet<&str>, sync_fields: &HashSet<(&str, &str)>) -> Vec<&'a str> {
    f.writes
        .iter()
        .filter(|w| {
            let ws = w.as_str();
            (f.globals.iter().any(|g| g == ws) && mutable_globals.contains(ws))
                || f.class.as_deref().is_some_and(|cls| f.fields.iter().any(|fd| fd == ws) && sync_fields.contains(&(cls, ws)))
        })
        .map(String::as_str)
        .collect()
}

pub fn report(project: &Project, store: &OwnershipStore) -> OwnershipReport {
    report_with(project, store, &DefaultEntryClassifier)
}

pub fn report_with(project: &Project, store: &OwnershipStore, classifier: &dyn EntryClassifier) -> OwnershipReport {
    let mutable_globals: HashSet<&str> = project.graph.globals.iter().filter(|g| !g.is_const).map(|g| g.name.as_str()).collect();
    let sync_fields: HashSet<(&str, &str)> = project
        .graph
        .classes
        .iter()
        .flat_map(|c| c.fields.iter().filter(|fd| fd.sync).map(move |fd| (c.name.as_str(), fd.name.as_str())))
        .collect();

    let mut counts = OwnershipCounts::default();
    let mut thread_entries = EntryCoverage::default();
    let mut interrupt_entries = EntryCoverage::default();
    let mut stale = vec![];
    let mut high_risk_unconfirmed = vec![];
    let mut total = 0usize;

    for f in project.graph.functions.iter().filter(|f| !project.scope.is_library(&f.file)) {
        total += 1;
        let entry = store.entries.get(&f.id);
        let stale_now = entry.is_some_and(|e| is_stale(e, &f.hash));
        let eff = effective_level(entry, &f.hash);

        if stale_now {
            counts.stale += 1;
            if let Some(e) = entry {
                stale.push(StaleItem {
                    fn_id: f.id.clone(),
                    qual: f.qual.clone(),
                    file: f.file.clone(),
                    line: f.line,
                    level: e.level,
                    at: e.at,
                    note: e.note.clone(),
                    command: e.command.clone(),
                    recorded_hash: e.hash.clone(),
                    current_hash: f.hash.clone(),
                });
            }
        } else {
            match eff {
                LEVEL_VERIFIED => counts.verified += 1,
                LEVEL_REVIEWED => counts.reviewed += 1,
                LEVEL_UNDERSTOOD => counts.understood += 1,
                _ => counts.unconfirmed += 1,
            }
        }

        let kind = classifier.classify(f);
        match kind {
            EntryKind::Interrupt => push_coverage(&mut interrupt_entries, f, entry),
            EntryKind::Thread => push_coverage(&mut thread_entries, f, entry),
            EntryKind::Normal => {}
        }

        if !stale_now && eff == LEVEL_NONE {
            let shared = shared_writes_of(f, &mutable_globals, &sync_fields);
            let mut reasons = vec![];
            let mut priority: i64 = (f.end_line.saturating_sub(f.line) + 1).min(100) as i64;
            if kind == EntryKind::Interrupt {
                reasons.push("中断入口".to_string());
                priority += 400;
            } else if kind == EntryKind::Thread {
                reasons.push("线程入口".to_string());
                priority += 300;
            }
            if !shared.is_empty() {
                reasons.push(format!("写共享变量（{}）", shared.join(", ")));
                priority += 200 + 20 * shared.len().min(5) as i64;
            }
            if f.is_loop {
                reasons.push("常驻循环".to_string());
                priority += 50;
            }
            high_risk_unconfirmed.push(RiskItem {
                fn_id: f.id.clone(),
                qual: f.qual.clone(),
                file: f.file.clone(),
                line: f.line,
                reasons,
                priority,
            });
        }
    }

    high_risk_unconfirmed.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.fn_id.cmp(&b.fn_id)));
    stale.sort_by(|a, b| a.fn_id.cmp(&b.fn_id));

    let weighted = counts.understood as f64 / 3.0 + (counts.reviewed as f64 * 2.0) / 3.0 + counts.verified as f64;
    let score = if total == 0 { 0 } else { ((weighted / total as f64) * 100.0).round() as u32 };

    OwnershipReport {
        version: store.version,
        score,
        total,
        counts,
        thread_entries,
        interrupt_entries,
        stale,
        high_risk_unconfirmed,
        entries: store.entries.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Config, save_config};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("vibec-owner-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn roundtrip_validation_and_history() {
        let root = temp_dir("roundtrip");
        assert_eq!(load(&root).unwrap().version, VERSION);

        // 实机验证缺记录应被拒绝
        let err = set_entry(&root, SetOwnershipInput {
            fn_id: "src/main.c#main".into(),
            level: LEVEL_VERIFIED,
            hash: "h1".into(),
            note: "   ".into(),
            command: None,
        }).unwrap_err();
        assert!(err.to_string().contains("实机验证必须填写验证记录"));

        // 无效等级被拒绝
        assert!(set_entry(&root, SetOwnershipInput {
            fn_id: "src/main.c#main".into(),
            level: 4,
            hash: "h1".into(),
            note: "ok".into(),
            command: None,
        }).is_err());

        // 读懂 -> 审过 -> 实机验证，保留历史记录
        set_entry(&root, SetOwnershipInput {
            fn_id: "src/main.c#main".into(),
            level: LEVEL_UNDERSTOOD,
            hash: "h1".into(),
            note: "".into(),
            command: None,
        }).unwrap();
        set_entry(&root, SetOwnershipInput {
            fn_id: "src/main.c#main".into(),
            level: LEVEL_REVIEWED,
            hash: "h1".into(),
            note: "".into(),
            command: None,
        }).unwrap();
        let s = set_entry(&root, SetOwnershipInput {
            fn_id: "src/main.c#main".into(),
            level: LEVEL_VERIFIED,
            hash: "h1".into(),
            note: "板子实测串口上报正常".into(),
            command: Some("ctest -R uart".into()),
        }).unwrap();

        let entry = &s.entries["src/main.c#main"];
        assert_eq!(entry.level, LEVEL_VERIFIED);
        assert_eq!(entry.note, "板子实测串口上报正常");
        assert_eq!(entry.command.as_deref(), Some("ctest -R uart"));
        assert_eq!(entry.history.len(), 2);
        assert_eq!(entry.history[0].level, LEVEL_UNDERSTOOD);
        assert_eq!(entry.history[1].level, LEVEL_REVIEWED);

        // 归零且保留历史
        let s2 = set_entry(&root, SetOwnershipInput {
            fn_id: "src/main.c#main".into(),
            level: LEVEL_NONE,
            hash: "h1".into(),
            note: "".into(),
            command: None,
        }).unwrap();
        assert_eq!(s2.entries["src/main.c#main"].level, LEVEL_NONE);
        assert_eq!(s2.entries["src/main.c#main"].history.len(), 3);

        // 并发写入不丢条目
        let handles: Vec<_> = (0..6)
            .map(|i| {
                let r = root.clone();
                std::thread::spawn(move || {
                    set_entry(&r, SetOwnershipInput {
                        fn_id: format!("src/f{i}.c#fn{i}"),
                        level: LEVEL_UNDERSTOOD,
                        hash: format!("h{i}"),
                        note: String::new(),
                        command: None,
                    }).unwrap();
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(load(&root).unwrap().entries.len(), 7);

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn hash_stale_detection_and_report_scoring() {
        let root = temp_dir("report");
        let main_c = r#"
volatile int g_shared = 0;

void USART1_IRQHandler(void) {
    g_shared = 1;
}

void helper(void) {
    g_shared = 2;
}

void worker_task(void *arg) {
    while (1) {
        helper();
    }
}

int main(void) {
    worker_task(0);
    return 0;
}
"#;
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("Library")).unwrap();
        std::fs::write(root.join("src/main.c"), main_c).unwrap();
        std::fs::write(root.join("Library/vendor.c"), "void vendor_fn(void) {}\n").unwrap();
        save_config(&root, &Config { library: vec!["Library".into()], ..Default::default() }).unwrap();

        let p = Project::open(&root).unwrap();
        let main_fn = p.find("main").unwrap().clone();
        let isr_fn = p.find("USART1_IRQHandler").unwrap().clone();
        let helper_fn = p.find("helper").unwrap().clone();
        let worker_fn = p.find("worker_task").unwrap().clone();

        // 设为实机验证 / 审过 / 读懂，并模拟一个旧哈希失效项
        set_for_project(&p, &main_fn.id, LEVEL_VERIFIED, "上电验证通过".into(), None).unwrap();
        set_for_project(&p, &helper_fn.id, LEVEL_REVIEWED, String::new(), None).unwrap();
        set_entry(&root, SetOwnershipInput {
            fn_id: worker_fn.id.clone(),
            level: LEVEL_UNDERSTOOD,
            hash: "outdated_hash".into(),
            note: String::new(),
            command: None,
        }).unwrap();

        let store = load(&root).unwrap();
        assert!(is_stale(&store.entries[&worker_fn.id], &worker_fn.hash));
        assert_eq!(effective_level(store.entries.get(&worker_fn.id), &worker_fn.hash), LEVEL_NONE);

        let rpt = report(&p, &store);
        // 非库函数共 4 个：main(3)、helper(2)、worker(stale->0)、USART1_IRQHandler(0)
        assert_eq!(rpt.total, 4);
        assert_eq!(rpt.counts.verified, 1);
        assert_eq!(rpt.counts.reviewed, 1);
        assert_eq!(rpt.counts.stale, 1);
        assert_eq!(rpt.counts.unconfirmed, 1);
        // 加权负责度：(0/3 + 2/3 + 1) / 4 = 1.6667 / 4 = 41.66% -> 42%
        assert_eq!(rpt.score, 42);
        assert_eq!(rpt.stale.len(), 1);
        assert_eq!(rpt.stale[0].fn_id, worker_fn.id);
        assert_eq!(rpt.interrupt_entries.total, 1);
        assert_eq!(rpt.interrupt_entries.verified, 0);
        assert_eq!(rpt.thread_entries.total, 1); // main
        assert_eq!(rpt.thread_entries.verified, 1);
        assert_eq!(rpt.high_risk_unconfirmed.len(), 1);
        assert_eq!(rpt.high_risk_unconfirmed[0].fn_id, isr_fn.id);
        assert!(rpt.high_risk_unconfirmed[0].reasons.iter().any(|r| r == "中断入口"));
        assert!(rpt.high_risk_unconfirmed[0].reasons.iter().any(|r| r.contains("g_shared")));

        // 重新确认 worker_task 后不再失效
        set_for_project(&p, &worker_fn.id, LEVEL_UNDERSTOOD, String::new(), None).unwrap();
        let rpt2 = report(&p, &load(&root).unwrap());
        assert_eq!(rpt2.counts.stale, 0);
        assert_eq!(rpt2.counts.understood, 1);
        assert_eq!(rpt2.score, 50); // (1/3 + 2/3 + 1) / 4 = 2 / 4 = 50%

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn parse_level_supports_digits_and_names() {
        assert_eq!(parse_level("0").unwrap(), 0);
        assert_eq!(parse_level("未确认").unwrap(), 0);
        assert_eq!(parse_level("1").unwrap(), 1);
        assert_eq!(parse_level("读懂").unwrap(), 1);
        assert_eq!(parse_level("2").unwrap(), 2);
        assert_eq!(parse_level("审过").unwrap(), 2);
        assert_eq!(parse_level("3").unwrap(), 3);
        assert_eq!(parse_level("实机验证").unwrap(), 3);
        assert!(parse_level("9").is_err());
    }
}
