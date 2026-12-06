//! 语言无关通用并发检查规则包。
//!
//! 仅依赖 `CheckContext` 中跨语言的线程分组、全局变量与成员写入关系，不假设 C/C++。

use super::{is_mutex_or_lock_type, CheckContext, Finding, RulePack, Severity};
use std::collections::{BTreeMap, BTreeSet};

pub struct ConcurrencyPack;

const GENERIC_PROTECT_APIS: &[&str] = &[
    "lock",
    "try_lock",
    "lock_shared",
    "try_lock_shared",
    "pthread_mutex_lock",
    "pthread_rwlock_wrlock",
    "pthread_spin_lock",
    "mtx_lock",
    "EnterCriticalSection",
    "AcquireSRWLockExclusive",
    "taskENTER_CRITICAL",
    "taskENTER_CRITICAL_FROM_ISR",
    "portENTER_CRITICAL",
    "portENTER_CRITICAL_FROM_ISR",
    "portENTER_CRITICAL_ISR",
    "portDISABLE_INTERRUPTS",
    "taskDISABLE_INTERRUPTS",
    "__disable_irq",
    "vTaskSuspendAll",
    "xSemaphoreTake",
    "xSemaphoreTakeRecursive",
    "osMutexAcquire",
    "osKernelLock",
    "rt_mutex_take",
    "rt_sem_take",
    "rt_enter_critical",
    "spin_lock",
    "spin_lock_irqsave",
    "mutex_lock",
];

fn is_protect_api(name: &str) -> bool {
    GENERIC_PROTECT_APIS.contains(&name)
}

fn has_lock_protection(ctx: &CheckContext<'_>, fn_id: &str, thread_root: &str, class_name: Option<&str>) -> bool {
    if ctx.same_thread_has_call(fn_id, thread_root, is_protect_api) {
        return true;
    }
    let Some(f) = ctx.fn_by_id.get(fn_id) else {
        return false;
    };
    if let Some(cls) = class_name {
        if let Some(c) = ctx.graph.classes.iter().find(|c| c.name == cls) {
            if c.fields
                .iter()
                .any(|fld| fld.sync && f.fields.contains(&fld.name))
            {
                return true;
            }
        }
    }
    ctx.graph
        .globals
        .iter()
        .any(|g| is_mutex_or_lock_type(&g.ty) && f.globals.contains(&g.name))
}

impl RulePack for ConcurrencyPack {
    fn id(&self) -> &'static str {
        "concurrency"
    }

    fn name(&self) -> &'static str {
        "通用并发"
    }

    fn applies(&self, ctx: &CheckContext<'_>) -> bool {
        ctx.thread_map.roots.len() >= 2
    }

    fn run(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let mut out = vec![];
        check_shared_global_writes(ctx, &mut out);
        check_shared_field_writes(ctx, &mut out);
        out
    }
}

fn check_shared_global_writes(ctx: &CheckContext<'_>, out: &mut Vec<Finding>) {
    let freertos_active = super::freertos::FreeRtosPack.applies(ctx);
    for sg in &ctx.shared_globals {
        if sg.writer_threads.len() < 2 {
            continue;
        }
        if freertos_active
            && sg
                .writer_threads
                .iter()
                .any(|r| ctx.fn_by_id.get(r.as_str()).is_some_and(|f| super::freertos::is_isr_fn(f)))
        {
            // 中断参与的全局变量竞争由 FreeRTOS 规则包给出更精确的临界区检查与建议
            continue;
        }
        let g = sg.global;
        for (thread_root, fn_ids) in &sg.writers_by_thread {
            for fn_id in fn_ids {
                if has_lock_protection(ctx, fn_id, thread_root, None) {
                    continue;
                }
                let Some(wf) = ctx.fn_by_id.get(fn_id.as_str()) else {
                    continue;
                };
                let mut others = vec![];
                for (other_root, other_fns) in &sg.writers_by_thread {
                    if other_root != thread_root {
                        for oid in other_fns {
                            let label_id = if oid == fn_id { other_root } else { oid };
                            if !others.contains(label_id) {
                                others.push(label_id.clone());
                            }
                        }
                    }
                }
                let other_labels = others
                    .iter()
                    .map(|id| ctx.fn_label(id))
                    .collect::<Vec<_>>()
                    .join("、");
                let mut related = vec![g.name.clone()];
                related.extend(others.iter().cloned());
                out.push(Finding {
                    rule: "concurrency/shared-global-race".into(),
                    severity: Severity::Warn,
                    function: Some(wf.id.clone()),
                    file: wf.file.clone(),
                    line: wf.line,
                    message: format!(
                        "函数 {} 与其他执行流（{}）共同写入共享变量 {}，但调用链上未见互斥锁、临界区或同步对象保护，存在数据竞争风险。请为共享写入加上互斥锁/临界区保护，或改用队列与原子变量传递。",
                        wf.qual, other_labels, g.name
                    ),
                    related,
                });
            }
        }
    }
}

fn check_shared_field_writes(ctx: &CheckContext<'_>, out: &mut Vec<Finding>) {
    let sync_fields: BTreeSet<(String, String)> = ctx
        .graph
        .classes
        .iter()
        .flat_map(|c| {
            c.fields
                .iter()
                .filter(|fld| fld.sync || is_mutex_or_lock_type(&fld.ty))
                .map(move |fld| (c.name.clone(), fld.name.clone()))
        })
        .collect();

    let mut fn_threads: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (root, members) in &ctx.thread_map.groups {
        if ctx.is_boot_only_main(root) {
            continue;
        }
        for m in members {
            fn_threads.entry(m.as_str()).or_default().push(root.as_str());
        }
    }

    // (Class, field) -> thread_root -> [fn_id]
    let mut writes_by_field: BTreeMap<(String, String), BTreeMap<String, BTreeSet<String>>> =
        BTreeMap::new();
    for f in &ctx.graph.functions {
        let Some(cls) = &f.class else {
            continue;
        };
        let Some(roots) = fn_threads.get(f.id.as_str()) else {
            continue;
        };
        for w in &f.writes {
            if !f.fields.contains(w) || sync_fields.contains(&(cls.clone(), w.clone())) {
                continue;
            }
            let by_thread = writes_by_field
                .entry((cls.clone(), w.clone()))
                .or_default();
            for &r in roots {
                by_thread
                    .entry(r.to_string())
                    .or_default()
                    .insert(f.id.clone());
            }
        }
    }

    for ((cls, field), by_thread) in writes_by_field {
        if by_thread.len() < 2 {
            continue;
        }
        let field_qual = format!("{cls}::{field}");
        for (thread_root, fn_ids) in &by_thread {
            for fn_id in fn_ids {
                if has_lock_protection(ctx, fn_id, thread_root, Some(&cls)) {
                    continue;
                }
                let Some(wf) = ctx.fn_by_id.get(fn_id.as_str()) else {
                    continue;
                };
                let mut others = vec![];
                for (other_root, other_fns) in &by_thread {
                    if other_root != thread_root {
                        for oid in other_fns {
                            let label_id = if oid == fn_id { other_root } else { oid };
                            if !others.contains(label_id) {
                                others.push(label_id.clone());
                            }
                        }
                    }
                }
                let other_labels = others
                    .iter()
                    .map(|id| ctx.fn_label(id))
                    .collect::<Vec<_>>()
                    .join("、");
                let mut related = vec![field_qual.clone()];
                related.extend(others.iter().cloned());
                out.push(Finding {
                    rule: "concurrency/shared-field-race".into(),
                    severity: Severity::Warn,
                    function: Some(wf.id.clone()),
                    file: wf.file.clone(),
                    line: wf.line,
                    message: format!(
                        "成员函数 {} 与其他执行流（{}）共同修改成员变量 {}，但未见所属类的互斥锁或临界区保护，存在数据竞争风险。请使用互斥锁保护该成员，或将其改为原子/消息队列。",
                        wf.qual, other_labels, field_qual
                    ),
                    related,
                });
            }
        }
    }
}
