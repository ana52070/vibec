use std::fs;
use std::path::PathBuf;
use vibec_core::checks::{self, CheckContext, Finding, Severity};
use vibec_core::{cpp, threads, Project};

fn check_sources(files: &[(&str, &str)]) -> Vec<Finding> {
    let paths: Vec<String> = files.iter().map(|(p, _)| (*p).to_string()).collect();
    let raws: Vec<_> = files
        .iter()
        .filter_map(|(p, src)| cpp::parse_file(p, src))
        .collect();
    let g = cpp::link("/test", paths, raws);
    let tm = threads::thread_map(&g);
    let ctx = CheckContext::new(&g, &tm, &g.files, &g.includes);
    checks::run(&ctx)
}

fn check_sources_with_packs(files: &[(&str, &str)]) -> (Vec<String>, Vec<Finding>) {
    let paths: Vec<String> = files.iter().map(|(p, _)| (*p).to_string()).collect();
    let raws: Vec<_> = files
        .iter()
        .filter_map(|(p, src)| cpp::parse_file(p, src))
        .collect();
    let g = cpp::link("/test", paths, raws);
    let tm = threads::thread_map(&g);
    let ctx = CheckContext::new(&g, &tm, &g.files, &g.includes);
    let applied: Vec<String> = checks::default_packs()
        .into_iter()
        .filter(|p| p.applies(&ctx))
        .map(|p| p.id().to_string())
        .collect();
    let findings = checks::run(&ctx);
    (applied, findings)
}

#[test]
fn pack_applies_only_when_freertos_or_concurrency_present() {
    let (applied, findings) = check_sources_with_packs(&[(
        "main.cpp",
        "int helper(int x) { return x + 1; }\nint main(void) { return helper(1); }\n",
    )]);
    assert!(applied.is_empty(), "单线程纯 C++ 不应启用规则包: {applied:?}");
    assert!(findings.is_empty());

    let (applied_rtos, _) = check_sources_with_packs(&[(
        "main.c",
        "#include \"FreeRTOS.h\"\nvoid t(void *p) { for (;;) { vTaskDelay(10); } }\n",
    )]);
    assert!(applied_rtos.contains(&"freertos".to_string()));
}

#[test]
fn rule_isr_non_isr_api_positive_and_negative() {
    // 正例：ISR 直接调用 xQueueSend，以及经 helper 间接调用 xSemaphoreGive
    let bad = check_sources(&[(
        "main.c",
        r#"
        #include "FreeRTOS.h"
        QueueHandle_t q;
        SemaphoreHandle_t sem;
        static void notify_helper(void) {
            xSemaphoreGive(sem);
        }
        void USART1_IRQHandler(void) {
            uint8_t b = 1;
            xQueueSend(q, &b, 0);
            notify_helper();
        }
        "#,
    )]);
    let hits: Vec<_> = bad
        .iter()
        .filter(|f| f.rule == "freertos/isr-non-isr-api")
        .collect();
    assert_eq!(hits.len(), 2, "{bad:?}");
    assert!(hits.iter().all(|f| f.severity == Severity::Error));
    assert!(hits
        .iter()
        .any(|f| f.function.as_deref() == Some("main.c#USART1_IRQHandler")
            && f.message.contains("xQueueSendFromISR")
            && f.message.contains("portYIELD_FROM_ISR")));
    assert!(hits
        .iter()
        .any(|f| f.function.as_deref() == Some("main.c#notify_helper")
            && f.message.contains("xSemaphoreGiveFromISR")
            && f.related.iter().any(|r| r == "main.c#USART1_IRQHandler")));

    // 反例：ISR 使用 FromISR + portYIELD_FROM_ISR，普通任务使用普通 API
    let good = check_sources(&[(
        "main.c",
        r#"
        #include "FreeRTOS.h"
        QueueHandle_t q;
        void USART1_IRQHandler(void) {
            BaseType_t woken = 0;
            uint8_t b = 1;
            xQueueSendFromISR(q, &b, &woken);
            portYIELD_FROM_ISR(woken);
        }
        void worker_task(void *arg) {
            uint8_t b = 0;
            for (;;) { xQueueReceive(q, &b, 10); }
        }
        int main(void) {
            xTaskCreate(worker_task, "w", 128, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )]);
    assert!(
        !good.iter().any(|f| f.rule == "freertos/isr-non-isr-api"),
        "正确使用 FromISR 不应误报: {good:?}"
    );
}

#[test]
fn rule_isr_blocking_and_nonreentrant_positive_and_negative() {
    // 正例：ISR 及可达函数调用 vTaskDelay、printf、malloc、pvPortMalloc
    let bad = check_sources(&[(
        "isr.c",
        r#"
        #include "FreeRTOS.h"
        static void bad_helper(void) {
            vTaskDelay(10);
            printf("in isr\n");
            void *p = pvPortMalloc(16);
            free(p);
        }
        void EXTI0_IRQHandler(void) {
            bad_helper();
        }
        "#,
    )]);
    assert!(bad
        .iter()
        .any(|f| f.rule == "freertos/isr-blocking-call" && f.severity == Severity::Error));
    let nonreentrant: Vec<_> = bad
        .iter()
        .filter(|f| f.rule == "freertos/isr-nonreentrant-call")
        .collect();
    assert_eq!(nonreentrant.len(), 3, "{bad:?}");
    assert!(nonreentrant.iter().all(|f| f.severity == Severity::Warn));

    // 反例：普通任务中调用 vTaskDelay / printf / malloc 不触发 ISR 规则
    let good = check_sources(&[(
        "task.c",
        r#"
        #include "FreeRTOS.h"
        void app_task(void *arg) {
            void *p = malloc(32);
            printf("ok\n");
            vTaskDelay(100);
            free(p);
        }
        int main(void) {
            xTaskCreate(app_task, "app", 128, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )]);
    assert!(good.is_empty(), "普通任务调用不应触发 ISR 规则: {good:?}");
}

#[test]
fn rule_missing_volatile_and_isr_shared_var_race() {
    // 正例：ISR 与任务共写无 volatile 且无临界区的全局变量
    let bad = check_sources(&[(
        "main.c",
        r#"
        #include "FreeRTOS.h"
        uint32_t g_counter = 0;
        void TIM2_IRQHandler(void) {
            g_counter++;
        }
        void calc_task(void *arg) {
            for (;;) {
                g_counter++;
                vTaskDelay(10);
            }
        }
        int main(void) {
            xTaskCreate(calc_task, "calc", 128, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )]);
    assert!(
        bad.iter().any(|f| f.rule == "freertos/missing-volatile"
            && f.severity == Severity::Warn
            && f.function.is_none()
            && f.related.first().map(String::as_str) == Some("g_counter")),
        "应提示缺少 volatile: {bad:?}"
    );
    assert!(
        bad.iter().any(|f| f.rule == "freertos/isr-shared-var-race"
            && f.severity == Severity::Warn
            && f.function.as_deref() == Some("main.c#calc_task")),
        "应提示中断数据竞争: {bad:?}"
    );
    assert!(
        !bad.iter().any(|f| f.rule == "concurrency/shared-global-race"),
        "同一(函数,变量)不应被通用规则重复报出: {bad:?}"
    );

    // 正例：任务侧仅用 xSemaphoreTake（互斥量无法阻止中断），仍应提示
    let mutex_only = check_sources(&[(
        "main.c",
        r#"
        #include "FreeRTOS.h"
        SemaphoreHandle_t mtx;
        volatile uint32_t g_counter = 0;
        void TIM2_IRQHandler(void) { g_counter++; }
        void calc_task(void *arg) {
            xSemaphoreTake(mtx, 10);
            g_counter++;
        }
        int main(void) {
            xTaskCreate(calc_task, "calc", 128, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )]);
    let race = mutex_only
        .iter()
        .find(|f| f.rule == "freertos/isr-shared-var-race")
        .expect("仅用信号量不能阻止中断打断");
    assert!(race.message.contains("无法阻止硬件中断"));

    // 反例：volatile + taskENTER_CRITICAL 临界区保护 + const/QueueHandle 豁免
    let good = check_sources(&[(
        "main.c",
        r#"
        #include "FreeRTOS.h"
        volatile uint32_t g_counter = 0;
        const uint32_t g_cfg = 42;
        QueueHandle_t g_q;
        void TIM2_IRQHandler(void) {
            g_counter++;
            xQueueSendFromISR(g_q, &g_cfg, 0);
        }
        void calc_task(void *arg) {
            for (;;) {
                taskENTER_CRITICAL();
                g_counter++;
                taskEXIT_CRITICAL();
                vTaskDelay(10);
            }
        }
        int main(void) {
            xTaskCreate(calc_task, "calc", 128, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )]);
    assert!(good.is_empty(), "已声明 volatile 且临界区保护不应误报: {good:?}");
}

#[test]
fn rule_small_task_stack_positive_and_negative() {
    let bad = check_sources(&[(
        "main.c",
        r#"
        #include "FreeRTOS.h"
        void t1(void *p) {}
        int main(void) {
            xTaskCreate(t1, "t1", 32, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )]);
    let hits: Vec<_> = bad
        .iter()
        .filter(|f| f.rule == "freertos/small-task-stack")
        .collect();
    assert_eq!(hits.len(), 1, "{bad:?}");
    assert_eq!(hits[0].severity, Severity::Info);

    let good = check_sources(&[(
        "main.c",
        r#"
        #include "FreeRTOS.h"
        void t1(void *p) {}
        void t2(void *p) {}
        int main(void) {
            xTaskCreate(t1, "t1", 128, 0, 1, 0);
            xTaskCreate(t2, "t2", configMINIMAL_STACK_SIZE, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )]);
    assert!(good.is_empty(), "正常栈深度不应误报: {good:?}");
}

#[test]
fn rule_generic_concurrency_positive_and_negative() {
    // 非 FreeRTOS 工程：通用并发规则包启用，freertos 包不启用
    let (applied, bad) = check_sources_with_packs(&[(
        "app.cpp",
        r#"
        #include <pthread.h>
        int g_shared = 0;
        class State {
        public:
            int count = 0;
            void inc_a() { count++; }
            void inc_b() { count++; }
        };
        State g_state;
        void *worker_a(void *arg) {
            g_shared++;
            g_state.inc_a();
            return 0;
        }
        void *worker_b(void *arg) {
            g_shared++;
            g_state.inc_b();
            return 0;
        }
        int main() {
            pthread_t a, b;
            pthread_create(&a, 0, worker_a, 0);
            pthread_create(&b, 0, worker_b, 0);
            pthread_join(a, 0);
            pthread_join(b, 0);
        }
        "#,
    )]);
    assert!(!applied.contains(&"freertos".to_string()));
    assert!(applied.contains(&"concurrency".to_string()), "applied={applied:?}");
    assert_eq!(
        bad.iter()
            .filter(|f| f.rule == "concurrency/shared-global-race")
            .count(),
        2,
        "{bad:?}"
    );
    assert_eq!(
        bad.iter()
            .filter(|f| f.rule == "concurrency/shared-field-race")
            .count(),
        2,
        "{bad:?}"
    );

    // 反例：带 std::mutex / lock 保护不误报
    let good = check_sources(&[(
        "safe.cpp",
        r#"
        #include <pthread.h>
        #include <mutex>
        std::mutex g_mtx;
        int g_shared = 0;
        class SafeState {
            std::mutex mtx_;
            int count = 0;
        public:
            void inc_ok() {
                std::lock_guard<std::mutex> lk(mtx_);
                count++;
            }
        };
        SafeState g_state;
        void *worker_a(void *arg) {
            g_mtx.lock();
            g_shared++;
            g_mtx.unlock();
            g_state.inc_ok();
            return 0;
        }
        void *worker_b(void *arg) {
            std::lock_guard<std::mutex> lk(g_mtx);
            g_shared++;
            g_state.inc_ok();
            return 0;
        }
        int main() {
            pthread_t a, b;
            pthread_create(&a, 0, worker_a, 0);
            pthread_create(&b, 0, worker_b, 0);
            pthread_join(a, 0);
            pthread_join(b, 0);
        }
        "#,
    )]);
    assert!(good.is_empty(), "已有互斥锁保护不应误报: {good:?}");
}

#[test]
fn clean_demo_has_zero_findings_and_library_freertos_calls_are_checked() {
    let root: PathBuf = std::env::temp_dir().join(format!(
        "vibec-checks-core-demo-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&root);
    for (rel, content) in [
        ("FreeRTOS/include/FreeRTOS.h", "typedef void* QueueHandle_t;"),
        ("FreeRTOS/tasks.c", "void vTaskDelay(int t) {}\nvoid vTaskStartScheduler(void) {}"),
        ("FreeRTOS/queue.c", "int xQueueSend(void* q, const void* item, int w) { return 1; }\nint xQueueSendFromISR(void* q, const void* item, int* w) { return 1; }"),
        ("FreeRTOS/list.c", "void vListInitialise(void) {}"),
        (
            "User/main.c",
            r#"
            #include "FreeRTOS.h"
            QueueHandle_t rxQueue;
            volatile int g_temp = 0;
            void USART1_IRQHandler(void) {
                int b = 1, woken = 0;
                xQueueSendFromISR(rxQueue, &b, &woken);
            }
            void sensor_task(void *arg) {
                for (;;) { g_temp = 25; vTaskDelay(500); }
            }
            void uart_task(void *arg) {
                int x = 0;
                for (;;) { x = g_temp; vTaskDelay(20); }
            }
            int main(void) {
                xTaskCreate(sensor_task, "s", 128, 0, 1, 0);
                xTaskCreate(uart_task, "u", 128, 0, 1, 0);
                vTaskStartScheduler();
            }
            "#,
        ),
    ] {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    let clean = Project::open(&root).unwrap();
    assert!(clean.check().is_empty(), "规范工程不应有误报: {:?}", clean.check());

    // 在 ISR 中注入库级 FreeRTOS API xQueueSend 与阻塞 vTaskDelay
    fs::write(
        root.join("User/main.c"),
        r#"
        #include "FreeRTOS.h"
        QueueHandle_t rxQueue;
        int g_temp = 0;
        void USART1_IRQHandler(void) {
            int b = 1;
            xQueueSend(rxQueue, &b, 0);
            vTaskDelay(10);
            g_temp++;
        }
        void sensor_task(void *arg) {
            for (;;) { g_temp++; vTaskDelay(500); }
        }
        int main(void) {
            xTaskCreate(sensor_task, "s", 32, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )
    .unwrap();

    let buggy = Project::open(&root).unwrap();
    let view = buggy.view();
    assert!(!view.findings.is_empty());
    assert!(view.findings.iter().any(|f| f.rule == "freertos/isr-non-isr-api"));
    assert!(view.findings.iter().any(|f| f.rule == "freertos/isr-blocking-call"));
    assert!(view.findings.iter().any(|f| f.rule == "freertos/missing-volatile"));
    assert!(view.findings.iter().any(|f| f.rule == "freertos/isr-shared-var-race"));
    assert!(view.findings.iter().any(|f| f.rule == "freertos/small-task-stack"));

    let _ = fs::remove_dir_all(&root);
}
