//! FreeRTOS / 嵌入式 C 确定性检查规则包。

use super::{CheckContext, Finding, RulePack, Severity};
use crate::cpp;
use crate::model::Function;
use std::collections::{HashMap, HashSet, VecDeque};

pub struct FreeRtosPack;

const MAX_ISR_DEPTH: usize = 8;

const FREERTOS_HINT_APIS: &[&str] = &[
    "xTaskCreate",
    "xTaskCreateStatic",
    "xTaskCreatePinnedToCore",
    "vTaskStartScheduler",
    "vTaskDelay",
    "vTaskDelayUntil",
    "xTaskDelayUntil",
    "xQueueCreate",
    "xQueueSend",
    "xQueueSendFromISR",
    "xQueueReceive",
    "xQueueReceiveFromISR",
    "xSemaphoreCreateMutex",
    "xSemaphoreCreateBinary",
    "xSemaphoreCreateCounting",
    "xSemaphoreTake",
    "xSemaphoreGive",
    "xSemaphoreGiveFromISR",
    "xTaskNotify",
    "xTaskNotifyFromISR",
    "xTaskNotifyWait",
    "xEventGroupSetBits",
    "xEventGroupWaitBits",
    "xTimerStart",
    "taskENTER_CRITICAL",
    "portYIELD_FROM_ISR",
    "pvPortMalloc",
];

const FREERTOS_HANDLE_TYPES: &[&str] = &[
    "QueueHandle_t",
    "SemaphoreHandle_t",
    "TaskHandle_t",
    "EventGroupHandle_t",
    "TimerHandle_t",
    "StreamBufferHandle_t",
    "MessageBufferHandle_t",
];

/// 存在对应 FromISR 版本的非 ISR API：(调用名, 推荐替代)
const NON_ISR_APIS: &[(&str, &str)] = &[
    ("xQueueSend", "xQueueSendFromISR"),
    ("xQueueSendToBack", "xQueueSendToBackFromISR"),
    ("xQueueSendToFront", "xQueueSendToFrontFromISR"),
    ("xQueueOverwrite", "xQueueOverwriteFromISR"),
    ("xQueueReceive", "xQueueReceiveFromISR"),
    ("xQueuePeek", "xQueuePeekFromISR"),
    ("xSemaphoreGive", "xSemaphoreGiveFromISR"),
    ("xSemaphoreTake", "xSemaphoreTakeFromISR"),
    ("xTaskNotify", "xTaskNotifyFromISR"),
    ("xTaskNotifyAndQuery", "xTaskNotifyAndQueryFromISR"),
    ("xTaskNotifyGive", "vTaskNotifyGiveFromISR"),
    ("xTaskNotifyIndexed", "xTaskNotifyIndexedFromISR"),
    ("xTaskNotifyAndQueryIndexed", "xTaskNotifyAndQueryIndexedFromISR"),
    ("xTaskNotifyGiveIndexed", "vTaskNotifyGiveIndexedFromISR"),
    ("xEventGroupSetBits", "xEventGroupSetBitsFromISR"),
    ("xEventGroupClearBits", "xEventGroupClearBitsFromISR"),
    ("xEventGroupGetBits", "xEventGroupGetBitsFromISR"),
    ("xTimerStart", "xTimerStartFromISR"),
    ("xTimerStop", "xTimerStopFromISR"),
    ("xTimerReset", "xTimerResetFromISR"),
    ("xTimerChangePeriod", "xTimerChangePeriodFromISR"),
    ("xStreamBufferSend", "xStreamBufferSendFromISR"),
    ("xStreamBufferReceive", "xStreamBufferReceiveFromISR"),
    ("xMessageBufferSend", "xMessageBufferSendFromISR"),
    ("xMessageBufferReceive", "xMessageBufferReceiveFromISR"),
    ("vTaskResume", "xTaskResumeFromISR"),
    ("taskENTER_CRITICAL", "taskENTER_CRITICAL_FROM_ISR"),
    ("taskEXIT_CRITICAL", "taskEXIT_CRITICAL_FROM_ISR"),
];

const BLOCKING_APIS: &[&str] = &[
    "vTaskDelay",
    "vTaskDelayUntil",
    "xTaskDelayUntil",
    "vTaskSuspend",
    "xTaskNotifyWait",
    "ulTaskNotifyTake",
    "xEventGroupWaitBits",
    "xEventGroupSync",
    "HAL_Delay",
    "osDelay",
    "osDelayUntil",
    "sleep",
    "usleep",
    "msleep",
];

const HEAP_APIS: &[&str] = &[
    "malloc",
    "calloc",
    "realloc",
    "free",
    "pvPortMalloc",
    "vPortFree",
    "pvPortCalloc",
    "pvPortRealloc",
];

const FORMAT_IO_APIS: &[&str] = &[
    "printf",
    "fprintf",
    "sprintf",
    "snprintf",
    "vprintf",
    "vfprintf",
    "vsprintf",
    "vsnprintf",
    "puts",
    "putchar",
    "scanf",
    "sscanf",
];

const TASK_CRITICAL_APIS: &[&str] = &[
    "taskENTER_CRITICAL",
    "portENTER_CRITICAL",
    "portDISABLE_INTERRUPTS",
    "taskDISABLE_INTERRUPTS",
    "__disable_irq",
];

const ISR_CRITICAL_APIS: &[&str] = &[
    "taskENTER_CRITICAL_FROM_ISR",
    "portENTER_CRITICAL_FROM_ISR",
    "portENTER_CRITICAL_ISR",
    "portDISABLE_INTERRUPTS",
    "taskDISABLE_INTERRUPTS",
    "__disable_irq",
];

const TASK_CREATE_APIS: &[&str] = &[
    "xTaskCreate",
    "xTaskCreateStatic",
    "xTaskCreatePinnedToCore",
];

pub fn is_isr_fn(f: &Function) -> bool {
    if f.class.is_some() {
        return false;
    }
    cpp::is_isr_name(&f.name)
        || f.name.ends_with("_ISR")
        || matches!(
            f.name.as_str(),
            "NMI_Handler"
                | "MemManage_Handler"
                | "BusFault_Handler"
                | "UsageFault_Handler"
                | "SVC_Handler"
                | "DebugMon_Handler"
        )
}

fn has_volatile(ty: &str) -> bool {
    ty.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w == "volatile")
}

fn parse_u64_const(raw: &str) -> Option<u64> {
    let mut s = raw.trim();
    loop {
        let trimmed = s.trim();
        if let Some(inner) = trimmed.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
            s = inner;
        } else {
            s = trimmed;
            break;
        }
    }
    let s = s.trim_end_matches(['u', 'U', 'l', 'L']);
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<u64>().ok()
    }
}

fn is_task_critical_api(name: &str) -> bool {
    TASK_CRITICAL_APIS.contains(&name)
}

fn is_isr_critical_api(name: &str) -> bool {
    ISR_CRITICAL_APIS.contains(&name)
}

fn is_mutex_only_api(name: &str) -> bool {
    matches!(
        name,
        "xSemaphoreTake" | "xSemaphoreTakeRecursive" | "osMutexAcquire"
    )
}

impl RulePack for FreeRtosPack {
    fn id(&self) -> &'static str {
        "freertos"
    }

    fn name(&self) -> &'static str {
        "FreeRTOS / 嵌入式"
    }

    fn applies(&self, ctx: &CheckContext<'_>) -> bool {
        let has_freertos_file = ctx.all_files.iter().any(|path| {
            let lower = path.to_ascii_lowercase();
            lower.split('/').any(|seg| {
                seg == "freertos"
                    || seg == "freertos-kernel"
                    || seg == "freertos.h"
                    || seg == "freertosconfig.h"
            })
        });
        if has_freertos_file {
            return true;
        }
        let has_freertos_include = ctx.includes.iter().any(|inc| {
            let lower = inc.to_ascii_lowercase();
            let base = lower.rsplit('/').next().unwrap_or(&lower);
            base == "freertos.h"
                || base == "freertosconfig.h"
                || lower.starts_with("freertos/")
        });
        if has_freertos_include {
            return true;
        }
        if ctx
            .graph
            .globals
            .iter()
            .any(|g| FREERTOS_HANDLE_TYPES.iter().any(|h| g.ty.contains(h)))
        {
            return true;
        }
        ctx.graph
            .functions
            .iter()
            .any(|f| ctx.has_api_call_matching(f, |name| FREERTOS_HINT_APIS.contains(&name)))
    }

    fn run(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        let mut out = vec![];
        check_isr_calls(ctx, &mut out);
        check_shared_globals(ctx, &mut out);
        check_task_stack_size(ctx, &mut out);
        out
    }
}

/// 收集所有 ISR 入口及其可达函数（附带一条触发链，如 `USART1_IRQHandler -> helper`）
fn isr_reachability<'a>(ctx: &CheckContext<'a>) -> HashMap<&'a str, Vec<Vec<String>>> {
    let mut reach: HashMap<&'a str, Vec<Vec<String>>> = HashMap::new();
    for f in &ctx.graph.functions {
        if !is_isr_fn(f) {
            continue;
        }
        let root = f.id.as_str();
        let mut seen = HashSet::from([root]);
        let mut q = VecDeque::from([(root, vec![f.id.clone()], 0usize)]);
        while let Some((cur, path, depth)) = q.pop_front() {
            reach.entry(cur).or_default().push(path.clone());
            if depth >= MAX_ISR_DEPTH {
                continue;
            }
            for &next in ctx.calls.get(cur).map(Vec::as_slice).unwrap_or(&[]) {
                let Some(nf) = ctx.fn_by_id.get(next) else {
                    continue;
                };
                if nf.thread_entry && !is_isr_fn(nf) {
                    continue;
                }
                if seen.insert(next) {
                    let mut next_path = path.clone();
                    next_path.push(next.to_string());
                    q.push_back((next, next_path, depth + 1));
                }
            }
        }
    }
    reach
}

fn isr_context_hint(ctx: &CheckContext<'_>, fn_id: &str, paths: &[Vec<String>]) -> String {
    if paths.iter().any(|p| p.len() == 1 && p[0] == fn_id) {
        format!("中断函数 {}", ctx.fn_label(fn_id))
    } else if let Some(first) = paths.first() {
        let isr_name = ctx.fn_label(&first[0]);
        format!("可被中断 {isr_name} 调用的函数 {}", ctx.fn_label(fn_id))
    } else {
        format!("中断可达函数 {}", ctx.fn_label(fn_id))
    }
}

fn collect_isr_related(fn_id: &str, paths: &[Vec<String>]) -> Vec<String> {
    let mut rel = vec![];
    for p in paths {
        for id in p {
            if id != fn_id && !rel.contains(id) {
                rel.push(id.clone());
            }
        }
    }
    rel
}

/// 规则 1 & 2：ISR（及可达函数）调用非 FromISR API、阻塞 API 或不可重入函数
fn check_isr_calls(ctx: &CheckContext<'_>, out: &mut Vec<Finding>) {
    let reach = isr_reachability(ctx);
    for (fn_id, paths) in reach {
        let Some(f) = ctx.fn_by_id.get(fn_id) else {
            continue;
        };
        let where_desc = isr_context_hint(ctx, fn_id, &paths);
        let related = collect_isr_related(fn_id, &paths);
        for cs in ctx.external_calls_of(f) {
            let api = cs.name.as_str();
            if let Some((_, isr_alt)) = NON_ISR_APIS.iter().find(|&&(k, _)| k == api) {
                let advice = if api.starts_with("task") {
                    format!("在中断上下文不能直接调用任务级临界区 {api}()，可能导致中断屏蔽状态损坏或断言失败；请改用 {isr_alt}()。")
                } else {
                    format!("请改用中断安全版本 {isr_alt}()，并在退出中断前配合 portYIELD_FROM_ISR() 触发上下文切换。")
                };
                out.push(Finding {
                    rule: "freertos/isr-non-isr-api".into(),
                    severity: Severity::Error,
                    function: Some(f.id.clone()),
                    file: f.file.clone(),
                    line: cs.line,
                    message: format!(
                        "{where_desc} 中调用了非中断安全 API {api}()：中断里不能阻塞或操作任务调度状态，易触发 configASSERT 死机或内存损坏。{advice}"
                    ),
                    related: related.clone(),
                });
                continue;
            }
            if BLOCKING_APIS.contains(&api) {
                out.push(Finding {
                    rule: "freertos/isr-blocking-call".into(),
                    severity: Severity::Error,
                    function: Some(f.id.clone()),
                    file: f.file.clone(),
                    line: cs.line,
                    message: format!(
                        "{where_desc} 中调用了阻塞/延时函数 {api}()：中断上下文没有任务控制块，无法挂起等待或休眠，会造成系统卡死或触发内核断言。请删除中断内延时，改为置标志位或通过 *FromISR 队列/通知交由普通任务处理。"
                    ),
                    related: related.clone(),
                });
                continue;
            }
            if HEAP_APIS.contains(&api) {
                out.push(Finding {
                    rule: "freertos/isr-nonreentrant-call".into(),
                    severity: Severity::Warn,
                    function: Some(f.id.clone()),
                    file: f.file.clone(),
                    line: cs.line,
                    message: format!(
                        "{where_desc} 中调用了动态内存函数 {api}()：堆分配/释放通常不可重入且可能使用任务级互斥或挂起调度器，在中断中调用易破坏堆链表或引起耗时抖动。建议在初始化或任务中预分配静态缓冲区/内存池，中断里只读写固定缓冲。"
                    ),
                    related: related.clone(),
                });
                continue;
            }
            if FORMAT_IO_APIS.contains(&api) {
                out.push(Finding {
                    rule: "freertos/isr-nonreentrant-call".into(),
                    severity: Severity::Warn,
                    function: Some(f.id.clone()),
                    file: f.file.clone(),
                    line: cs.line,
                    message: format!(
                        "{where_desc} 中调用了不可重入或高耗时函数 {api}()：标准库格式化/IO 内部通常持有全局缓冲或锁且栈开销极大，在中断中调用会导致数据错乱、栈溢出或丢失其他中断。建议在中断中只入队原始数据，交由后台任务格式化输出。"
                    ),
                    related: related.clone(),
                });
            }
        }
    }
}

/// 规则 3：中断与任务（或多任务）共享非 const 全局变量：缺 volatile 与中断数据竞争
fn check_shared_globals(ctx: &CheckContext<'_>, out: &mut Vec<Finding>) {
    let isr_roots: HashSet<&str> = ctx
        .graph
        .functions
        .iter()
        .filter(|f| is_isr_fn(f))
        .map(|f| f.id.as_str())
        .collect();

    for sg in &ctx.shared_globals {
        let g = sg.global;
        let has_isr_access = sg
            .all_threads
            .iter()
            .any(|t| isr_roots.contains(t.as_str()));
        let has_isr_writer = sg
            .writer_threads
            .iter()
            .any(|t| isr_roots.contains(t.as_str()));
        let multi_writer = sg.writer_threads.len() >= 2;
        let cross_isr_rw = has_isr_access && sg.all_threads.len() >= 2 && !sg.writer_threads.is_empty();

        if (multi_writer || cross_isr_rw) && !has_volatile(&g.ty) {
            let writers_desc = sg
                .writer_fns
                .iter()
                .map(|id| ctx.fn_label(id))
                .collect::<Vec<_>>();
            let readers_desc = sg
                .reader_fns
                .iter()
                .map(|id| ctx.fn_label(id))
                .collect::<Vec<_>>();
            let mut related = vec![g.name.clone()];
            related.extend(sg.writer_fns.iter().cloned());
            related.extend(
                sg.reader_fns
                    .iter()
                    .filter(|id| !sg.writer_fns.contains(id))
                    .cloned(),
            );
            let ctx_kind = if has_isr_access {
                "中断与任务"
            } else {
                "多个任务"
            };
            out.push(Finding {
                rule: "freertos/missing-volatile".into(),
                severity: Severity::Warn,
                function: None,
                file: g.file.clone(),
                line: g.line,
                message: format!(
                    "全局变量 {}（类型 `{}`）被{ctx_kind}共同访问（写：{}；读：{}），但声明未带 volatile：编译器优化可能将变量缓存到寄存器而读不到最新值。请在声明类型前加上 `volatile`。",
                    g.name,
                    if g.ty.is_empty() { "未知" } else { g.ty.as_str() },
                    if writers_desc.is_empty() { "无".into() } else { writers_desc.join("、") },
                    if readers_desc.is_empty() { "无".into() } else { readers_desc.join("、") },
                ),
                related,
            });
        }

        // 中断与任务（或多个中断）共同写同一非 const 全局变量
        if multi_writer && has_isr_writer {
            let isr_writer_count = sg
                .writer_threads
                .iter()
                .filter(|t| isr_roots.contains(t.as_str()))
                .count();
            for (thread_root, fn_ids) in &sg.writers_by_thread {
                let thread_is_isr = isr_roots.contains(thread_root.as_str());
                if thread_is_isr && isr_writer_count < 2 {
                    // 只有单个 ISR 写时，高优先级 ISR 不会自我抢占，关键在于任务侧需关中断临界区
                    continue;
                }
                let mut others = vec![];
                for (other_root, other_fns) in &sg.writers_by_thread {
                    if other_root != thread_root {
                        for oid in other_fns {
                            if !others.contains(oid) {
                                others.push(oid.clone());
                            }
                        }
                    }
                }
                let other_labels = others
                    .iter()
                    .map(|id| ctx.fn_label(id))
                    .collect::<Vec<_>>()
                    .join("、");

                for fn_id in fn_ids {
                    let Some(wf) = ctx.fn_by_id.get(fn_id.as_str()) else {
                        continue;
                    };
                    let has_crit = if thread_is_isr {
                        ctx.same_thread_has_call(fn_id, thread_root, is_isr_critical_api)
                    } else {
                        ctx.same_thread_has_call(fn_id, thread_root, is_task_critical_api)
                    };
                    if has_crit {
                        continue;
                    }
                    let only_mutex = !thread_is_isr
                        && ctx.same_thread_has_call(fn_id, thread_root, is_mutex_only_api);
                    let extra = if only_mutex {
                        "当前仅见任务级信号量/互斥量，它无法阻止硬件中断打断写操作；"
                    } else {
                        "函数内及调用链上未见临界区或关中断保护；"
                    };
                    let fix = if thread_is_isr {
                        "请使用 taskENTER_CRITICAL_FROM_ISR() / taskEXIT_CRITICAL_FROM_ISR() 保护写操作，或统一通过队列传递修改。"
                    } else {
                        "请用 taskENTER_CRITICAL() / taskEXIT_CRITICAL() 包裹对它的读写改操作，或改为通过 *FromISR 队列/任务通知单向传递数据。"
                    };
                    let mut related = vec![g.name.clone()];
                    related.extend(others.iter().cloned());
                    out.push(Finding {
                        rule: "freertos/isr-shared-var-race".into(),
                        severity: Severity::Warn,
                        function: Some(wf.id.clone()),
                        file: wf.file.clone(),
                        line: wf.line,
                        message: format!(
                            "函数 {} 与{}（{}）同时写入全局变量 {}，存在中断打断导致的读-改-写竞争风险：{extra}{fix}",
                            wf.qual,
                            if thread_is_isr { "其他中断" } else { "中断/其他线程" },
                            other_labels,
                            g.name,
                        ),
                        related,
                    });
                }
            }
        }
    }
}

/// 规则 4：xTaskCreate 栈深度字面常量明显过小
fn check_task_stack_size(ctx: &CheckContext<'_>, out: &mut Vec<Finding>) {
    for f in &ctx.graph.functions {
        for cs in &f.call_sites {
            if !TASK_CREATE_APIS.contains(&cs.name.as_str()) {
                continue;
            }
            let Some(stack_arg) = cs.args.get(2) else {
                continue;
            };
            let Some(depth) = parse_u64_const(stack_arg) else {
                continue;
            };
            if depth > 0 && depth < 64 {
                let target_fn = cs
                    .args
                    .first()
                    .and_then(|arg| {
                        let name = arg.trim().trim_start_matches('&');
                        ctx.graph.functions.iter().find(|x| x.name == name).map(|x| x.id.clone())
                    });
                let related = target_fn.into_iter().collect();
                out.push(Finding {
                    rule: "freertos/small-task-stack".into(),
                    severity: Severity::Info,
                    function: Some(f.id.clone()),
                    file: f.file.clone(),
                    line: cs.line,
                    message: format!(
                        "在 {} 中调用 {}() 指定的栈深度常量为 {}（小于 64 字），FreeRTOS 任务栈空间过小极易发生栈溢出踩坏相邻内存。建议至少设为 configMINIMAL_STACK_SIZE（通常 >= 128）。",
                        f.qual, cs.name, depth
                    ),
                    related,
                });
            }
        }
    }
}
