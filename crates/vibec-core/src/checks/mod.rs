//! 确定性静态检查引擎：语言无关的规则包抽象与公共上下文。
//!
//! 通用层只依赖 `Graph` / `ThreadMap` 等跨语言结构，不写死 C/C++ 假设；
//! 具体语言或框架规则（如 FreeRTOS）以 `RulePack` 插件形式挂载。

pub mod concurrency;
pub mod freertos;

use crate::cpp;
use crate::model::{CallSite, EdgeKind, Function, Global, Graph};
use crate::threads::ThreadMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warn,
    Info,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "错误",
            Severity::Warn => "警告",
            Severity::Info => "提示",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub rule: String,
    pub severity: Severity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    pub file: String,
    pub line: u32,
    pub message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<String>,
}

/// 可插拔检查规则包接口（与语言无关）
pub trait RulePack: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn applies(&self, ctx: &CheckContext<'_>) -> bool;
    fn run(&self, ctx: &CheckContext<'_>) -> Vec<Finding>;
}

/// 按线程/执行上下文汇总的非 const 共享变量读写视图
#[derive(Debug, Clone)]
pub struct SharedGlobal<'a> {
    pub global: &'a Global,
    pub writer_threads: Vec<String>,
    pub reader_threads: Vec<String>,
    pub all_threads: Vec<String>,
    pub writer_fns: Vec<String>,
    pub reader_fns: Vec<String>,
    pub writers_by_thread: BTreeMap<String, Vec<String>>,
}

/// 规则包共享的只读分析上下文
pub struct CheckContext<'a> {
    pub graph: &'a Graph,
    pub thread_map: &'a ThreadMap,
    pub all_files: &'a [String],
    pub includes: &'a [String],
    pub fn_by_id: HashMap<&'a str, &'a Function>,
    pub calls: HashMap<&'a str, Vec<&'a str>>,
    pub callers: HashMap<&'a str, Vec<&'a str>>,
    pub shared_globals: Vec<SharedGlobal<'a>>,
}

impl<'a> CheckContext<'a> {
    pub fn new(
        graph: &'a Graph,
        thread_map: &'a ThreadMap,
        all_files: &'a [String],
        includes: &'a [String],
    ) -> Self {
        let fn_by_id: HashMap<&'a str, &'a Function> =
            graph.functions.iter().map(|f| (f.id.as_str(), f)).collect();
        let mut calls: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
        let mut callers: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
        for e in &graph.edges {
            if e.kind == EdgeKind::Call {
                calls.entry(e.from.as_str()).or_default().push(e.to.as_str());
                callers.entry(e.to.as_str()).or_default().push(e.from.as_str());
            }
        }
        let mut ctx = Self {
            graph,
            thread_map,
            all_files,
            includes,
            fn_by_id,
            calls,
            callers,
            shared_globals: vec![],
        };
        ctx.shared_globals = ctx.compute_shared_globals();
        ctx
    }

    fn compute_shared_globals(&self) -> Vec<SharedGlobal<'a>> {
        let mut out = vec![];
        let mut fn_threads: HashMap<&str, Vec<&str>> = HashMap::new();
        for (root, members) in &self.thread_map.groups {
            if self.is_boot_only_main(root) {
                continue;
            }
            for m in members {
                fn_threads.entry(m.as_str()).or_default().push(root.as_str());
            }
        }

        for g in &self.graph.globals {
            if g.is_const || is_sync_handle_type(&g.ty) {
                continue;
            }
            let mut writer_threads = BTreeSet::new();
            let mut reader_threads = BTreeSet::new();
            let mut all_threads = BTreeSet::new();
            let mut writer_fns = BTreeSet::new();
            let mut reader_fns = BTreeSet::new();
            let mut writers_by_thread: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

            for f in &self.graph.functions {
                if !f.globals.contains(&g.name) {
                    continue;
                }
                let is_write = f.writes.contains(&g.name);
                let threads = fn_threads.get(f.id.as_str());
                if let Some(roots) = threads {
                    for &r in roots {
                        all_threads.insert(r.to_string());
                        if is_write {
                            writer_threads.insert(r.to_string());
                            writers_by_thread
                                .entry(r.to_string())
                                .or_default()
                                .insert(f.id.clone());
                        } else {
                            reader_threads.insert(r.to_string());
                        }
                    }
                }
                if is_write {
                    writer_fns.insert(f.id.clone());
                } else {
                    reader_fns.insert(f.id.clone());
                }
            }

            if all_threads.is_empty() {
                continue;
            }
            out.push(SharedGlobal {
                global: g,
                writer_threads: writer_threads.into_iter().collect(),
                reader_threads: reader_threads.into_iter().collect(),
                all_threads: all_threads.into_iter().collect(),
                writer_fns: writer_fns.into_iter().collect(),
                reader_fns: reader_fns.into_iter().collect(),
                writers_by_thread: writers_by_thread
                    .into_iter()
                    .map(|(k, v)| (k, v.into_iter().collect()))
                    .collect(),
            });
        }
        out
    }

    /// 调度器启动后不再返回的 main 仅负责启动前初始化，不与运行中的任务并发
    pub fn is_boot_only_main(&self, root_id: &str) -> bool {
        let Some(f) = self.fn_by_id.get(root_id) else {
            return false;
        };
        f.name == "main"
            && self.has_api_call_matching(f, |name| {
                matches!(
                    name,
                    "vTaskStartScheduler"
                        | "osKernelStart"
                        | "rt_system_scheduler_start"
                        | "tx_kernel_enter"
                        | "BIOS_start"
                )
            })
    }

    /// 调用点是否指向分析图之外的外部/库 API
    pub fn is_external_api_call(&self, cs: &CallSite) -> bool {
        !cs.is_method
            && !self
                .fn_by_id
                .values()
                .any(|f| f.class.is_none() && f.name == cs.name)
    }

    pub fn external_calls_of(&self, f: &'a Function) -> Vec<&'a CallSite> {
        f.call_sites
            .iter()
            .filter(|cs| self.is_external_api_call(cs))
            .collect()
    }

    pub fn has_api_call_matching(&self, f: &Function, pred: impl Fn(&str) -> bool) -> bool {
        f.call_sites.iter().any(|cs| pred(&cs.name))
            || f.extern_calls.iter().any(|name| pred(name))
    }

    /// 判断函数本身或其所在线程内的上游调用链上是否调用了满足条件的 API（覆盖加锁后调辅助函数）
    pub fn same_thread_has_call(
        &self,
        fn_id: &str,
        thread_root: &str,
        pred: impl Fn(&str) -> bool,
    ) -> bool {
        let Some(members) = self.thread_map.groups.get(thread_root) else {
            return self
                .fn_by_id
                .get(fn_id)
                .is_some_and(|f| self.has_api_call_matching(f, &pred));
        };
        let member_set: HashSet<&str> = members.iter().map(String::as_str).collect();
        let mut seen = HashSet::from([fn_id]);
        let mut q = VecDeque::from([fn_id]);
        while let Some(cur) = q.pop_front() {
            if let Some(f) = self.fn_by_id.get(cur) {
                if self.has_api_call_matching(f, &pred) {
                    return true;
                }
            }
            for &caller in self.callers.get(cur).map(Vec::as_slice).unwrap_or(&[]) {
                if member_set.contains(caller) && seen.insert(caller) {
                    q.push_back(caller);
                }
            }
        }
        false
    }

    pub fn fn_label(&self, id: &str) -> String {
        self.fn_by_id
            .get(id)
            .map(|f| f.qual.clone())
            .unwrap_or_else(|| id.to_string())
    }
}

/// 类型文本是否为同步原语或 RTOS/系统句柄（本身即跨线程通道，不当作普通竞争变量）
pub fn is_sync_handle_type(ty: &str) -> bool {
    let lower = ty.to_ascii_lowercase();
    if cpp::is_sync_type(&lower) || lower.contains("atomic") {
        return true;
    }
    const HANDLE_TYPES: &[&str] = &[
        "QueueHandle_t",
        "SemaphoreHandle_t",
        "TaskHandle_t",
        "EventGroupHandle_t",
        "TimerHandle_t",
        "StreamBufferHandle_t",
        "MessageBufferHandle_t",
        "StaticQueue_t",
        "StaticSemaphore_t",
        "StaticTask_t",
        "StaticEventGroup_t",
        "StaticTimer_t",
        "pthread_mutex_t",
        "pthread_cond_t",
        "pthread_rwlock_t",
        "pthread_spinlock_t",
        "sem_t",
        "mtx_t",
        "cnd_t",
        "osMutexId_t",
        "osSemaphoreId_t",
        "osMessageQueueId_t",
        "osEventFlagsId_t",
        "CRITICAL_SECTION",
        "SRWLOCK",
    ];
    HANDLE_TYPES.iter().any(|h| ty.contains(h))
}

/// 类型文本是否为互斥锁 / 临界区保护对象（不含队列等单纯消息通道）
pub fn is_mutex_or_lock_type(ty: &str) -> bool {
    let lower = ty.to_ascii_lowercase();
    [
        "mutex",
        "spinlock",
        "rwlock",
        "semaphore",
        "critical_section",
        "srwlock",
        "mtx_t",
        "sem_t",
    ]
    .iter()
    .any(|k| lower.contains(k))
}

/// 默认启用的内置规则包列表
pub fn default_packs() -> Vec<Box<dyn RulePack>> {
    vec![
        Box::new(freertos::FreeRtosPack),
        Box::new(concurrency::ConcurrencyPack),
    ]
}

/// 使用默认规则包运行检查
pub fn run(ctx: &CheckContext<'_>) -> Vec<Finding> {
    run_with_packs(ctx, &default_packs())
}

/// 使用指定规则包运行检查，并统一合并去重、按严重度与位置排序
pub fn run_with_packs(ctx: &CheckContext<'_>, packs: &[Box<dyn RulePack>]) -> Vec<Finding> {
    let mut findings = vec![];
    for pack in packs {
        if pack.applies(ctx) {
            findings.extend(pack.run(ctx));
        }
    }
    // 当领域规则已针对同一(函数, 全局变量)报出中断竞争时，抑制通用并发包的重复告警
    let specific_races: HashSet<(String, String)> = findings
        .iter()
        .filter(|f| f.rule == "freertos/isr-shared-var-race")
        .filter_map(|f| Some((f.function.clone()?, f.related.first()?.clone())))
        .collect();
    if !specific_races.is_empty() {
        findings.retain(|f| {
            if f.rule != "concurrency/shared-global-race" {
                return true;
            }
            let Some(fn_id) = &f.function else { return true };
            let Some(var) = f.related.first() else { return true };
            !specific_races.contains(&(fn_id.clone(), var.clone()))
        });
    }

    findings.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.rule.cmp(&b.rule))
            .then_with(|| a.function.cmp(&b.function))
            .then_with(|| a.message.cmp(&b.message))
    });
    findings.dedup_by(|a, b| {
        a.rule == b.rule
            && a.function == b.function
            && a.file == b.file
            && a.line == b.line
            && a.related.first() == b.related.first()
    });
    findings
}
