use std::{fs, path::PathBuf};
use vibec_core::{Project, store};

fn fixture() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "vibec-scope-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    for (path, source) in [
        (
            "User/main.c",
            "void TaskA(void *p) { for (;;) {} }\nvoid TaskB(void *p) { for (;;) {} }\nint main(void) { xTaskCreate(TaskA,\"A\",128,0,1,0); xTaskCreate(TaskB,\"B\",128,0,1,0); }",
        ),
        ("FreeRTOS/tasks.c", "void scheduler(void) {}"),
        ("FreeRTOS/queue.c", "void queue(void) {}"),
        ("FreeRTOS/list.c", "void list(void) {}"),
        (
            "FreeRTOS/timers.c",
            "void prvTimerTask(void *p) { for (;;) {} }\nvoid timerStart(void) { xTaskCreate(prvTimerTask,\"T\",128,0,1,0); }",
        ),
        ("Library/stm32f10x_gpio.c", "void GPIO_Init(void) {}"),
        ("Start/startup_stm32f10x_md.s", "; 启动"),
        ("Start/system_stm32f10x.c", "void SystemInit(void) {}"),
        ("3rdpart/json.c", "void json_parse(void) {}"),
    ] {
        let p = root.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, source).unwrap();
    }
    root
}

#[test]
fn keil_keeps_library_resolvable_but_hides_it_from_analysis() {
    let root = fixture();
    let p = Project::open(&root).unwrap();
    assert!(p.find("json_parse").is_ok(), "第三方目录仍应扫描");
    assert!(p.find("prvTimerTask").is_ok());
    assert_eq!(p.view().stats.total, 3);
    let roots = p.view().thread_map.roots;
    assert!(roots.iter().any(|id| id.ends_with("#TaskA")));
    assert!(roots.iter().any(|id| id.ends_with("#TaskB")));
    assert!(!roots.iter().any(|id| id.ends_with("#prvTimerTask")));
    assert!(p.todo(0).iter().all(|(f, _)| f.file.starts_with("User/")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn old_config_defaults_and_manual_nested_overrides() {
    let root = fixture();
    let cfg =
        serde_json::from_str(r#"{"library":["User"],"notLibrary":["FreeRTOS","User/main.c"]}"#)
            .unwrap();
    store::save_config(&root, &cfg).unwrap();
    let p = Project::open(&root).unwrap();
    assert_eq!(p.view().stats.total, 8);
    fs::remove_dir_all(root).unwrap();
}
