use std::fs;
use std::process::Command;

#[test]
fn cli_check_outputs_chinese_summary_and_json() {
    let root = std::env::temp_dir().join(format!(
        "vibec-cli-checks-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("User")).unwrap();

    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_vibec"))
            .arg("-C")
            .arg(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };

    // 干净工程
    fs::write(
        root.join("User/main.c"),
        r#"
        #include "FreeRTOS.h"
        QueueHandle_t q;
        void USART1_IRQHandler(void) {
            BaseType_t woken = 0;
            uint8_t b = 1;
            xQueueSendFromISR(q, &b, &woken);
            portYIELD_FROM_ISR(woken);
        }
        void t(void *p) { for (;;) { vTaskDelay(10); } }
        int main(void) {
            xTaskCreate(t, "t", 128, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )
    .unwrap();
    assert!(run(&["check"]).contains("确定性检查通过"));
    assert_eq!(run(&["check", "--json"]).trim(), "[]");

    // 注入错误与警告
    fs::write(
        root.join("User/main.c"),
        r#"
        #include "FreeRTOS.h"
        QueueHandle_t q;
        int g_flag = 0;
        void USART1_IRQHandler(void) {
            uint8_t b = 1;
            xQueueSend(q, &b, 0);
            g_flag = 1;
        }
        void t(void *p) { for (;;) { g_flag++; vTaskDelay(10); } }
        int main(void) {
            xTaskCreate(t, "t", 32, 0, 1, 0);
            vTaskStartScheduler();
        }
        "#,
    )
    .unwrap();
    let text = run(&["check"]);
    assert!(text.contains("【错误】"), "{text}");
    assert!(text.contains("【警告】"), "{text}");
    assert!(text.contains("【提示】"), "{text}");
    assert!(text.contains("freertos/isr-non-isr-api"), "{text}");
    assert!(text.contains("User/main.c#USART1_IRQHandler"), "{text}");

    let json: serde_json::Value = serde_json::from_str(&run(&["check", "--json"])).unwrap();
    let arr = json.as_array().unwrap();
    assert!(arr.iter().any(|item| item["severity"] == "error" && item["rule"] == "freertos/isr-non-isr-api"));
    assert!(arr.iter().any(|item| item["severity"] == "warn" && item["rule"] == "freertos/missing-volatile"));
    assert!(arr.iter().any(|item| item["severity"] == "info" && item["rule"] == "freertos/small-task-stack"));

    let _ = fs::remove_dir_all(&root);
}
