use std::{fs, path::PathBuf};
use vibec_core::{
    AnnotateInput, AnnotateItem, Project, Status,
    store::{self, Annotation, Annotations},
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "vibec-stale-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_src(root: &std::path::Path, rel: &str, content: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

#[test]
fn indirect_calls_detected_and_noise_ignored() {
    let root = temp_dir("indirect");
    write_src(
        &root,
        "User/driver.h",
        r#"
#pragma once
typedef void (*EventCb)(int code);
typedef int (*HandlerFn)(int msg);

struct DriverOps {
    void (*init)(void);
    int (*read)(int ch);
    void (*write)(int ch, int v);
};

typedef struct {
    void (*fire)(int level);
} AlarmHook;

struct Context {
    struct DriverOps *drv;
    AlarmHook hook;
};
"#,
    );
    write_src(
        &root,
        "User/main.c",
        r#"
#include "driver.h"

#define ASSERT(cond) do { if (!(cond)) {} } while (0)
#define LOG_ERR(msg) ((void)(msg))
#define ARRAY_SIZE(a) (sizeof(a) / sizeof((a)[0]))

void (*g_hook)(int) = 0;
HandlerFn g_handlers[4];
void (*g_raw_table[2])(int);

static int helper(int x) {
    return x + 1;
}

void run_indirect(void (*cb)(int), EventCb on_evt, struct DriverOps *drv, struct Context *ctx, int id) {
    void (*local_cb)(int) = cb;
    cb(1);
    (*cb)(2);
    on_evt(3);
    local_cb(4);
    g_hook(5);
    drv->init();
    drv->read(0);
    ctx->drv->write(1, 2);
    ctx->hook.fire(9);
    g_handlers[id](10);
    g_raw_table[0](11);

    // 以下都不应计为间接调用：普通项目调用、库 API、宏样式调用
    int n = helper(id);
    HAL_GPIO_WritePin(0, 1, n);
    xQueueSend(0, &n, 0);
    printf("n=%d\n", n);
    ASSERT(n > 0);
    LOG_ERR("done");
    (void)ARRAY_SIZE(g_handlers);
}
"#,
    );
    write_src(
        &root,
        "User/worker.cpp",
        r#"
#include <functional>

struct Svc {
    void (*on_tick)(int);
    void run(int v) { (void)v; }
};

struct Worker {
    void step() {}
    void dispatch(Svc *svc, std::function<void(int)> callback) {
        svc->run(1);
        this->step();
        svc->on_tick(2);
        callback(3);
    }
};
"#,
    );

    let p = Project::open(&root).unwrap();
    let f = p.find("run_indirect").unwrap();
    let texts: Vec<&str> = f.indirect.iter().map(|c| c.text.as_str()).collect();

    for expected in [
        "cb(1)",
        "(*cb)(2)",
        "on_evt(3)",
        "local_cb(4)",
        "g_hook(5)",
        "drv->init()",
        "drv->read(0)",
        "ctx->drv->write(1, 2)",
        "ctx->hook.fire(9)",
        "g_handlers[id](10)",
        "g_raw_table[0](11)",
    ] {
        assert!(
            texts.iter().any(|t| *t == expected),
            "应统计间接调用 {expected}，实际：{texts:?}"
        );
    }

    for forbidden in [
        "helper",
        "HAL_GPIO_WritePin",
        "xQueueSend",
        "printf",
        "ASSERT",
        "LOG_ERR",
        "ARRAY_SIZE",
    ] {
        assert!(
            !texts.iter().any(|t| t.contains(forbidden)),
            "不应将 {forbidden} 计为间接调用，实际：{texts:?}"
        );
    }
    assert_eq!(f.indirect.len(), 11, "实际间接调用列表：{:?}", f.indirect);

    let cpp_fn = p.find("Worker::dispatch").unwrap();
    let cpp_texts: Vec<&str> = cpp_fn.indirect.iter().map(|c| c.text.as_str()).collect();
    assert!(cpp_texts.contains(&"svc->on_tick(2)"), "C++ 结构体函数指针成员应统计：{cpp_texts:?}");
    assert!(cpp_texts.contains(&"callback(3)"), "C++ std::function 回调应统计：{cpp_texts:?}");
    assert!(!cpp_texts.iter().any(|t| t.contains("svc->run")), "普通 C++ 成员方法不应统计：{cpp_texts:?}");
    assert!(!cpp_texts.iter().any(|t| t.contains("step")), "this->step() 不应统计：{cpp_texts:?}");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn expiration_propagation_callee_global_and_legacy_compat() {
    let root = temp_dir("prop");
    write_src(
        &root,
        "3rdpart/hal.c",
        "void HAL_Delay(int ms) { (void)ms; }\n",
    );
    write_src(
        &root,
        "User/main.c",
        r#"
volatile int g_alarm = 0;

int read_sensor(void) {
    return 42;
}

void sensor_task(void) {
    int v = read_sensor();
    g_alarm = v > 30 ? 1 : 0;
    HAL_Delay(100);
}
"#,
    );

    // 1. 旧数据兼容：annotations.json 不含 deps 字段时，即使被调函数和全局变量变了也不误报 suspect
    let p0 = Project::open(&root).unwrap();
    let caller_hash = p0.find("sensor_task").unwrap().hash.clone();
    let caller_id = p0.find("sensor_task").unwrap().id.clone();
    let mut legacy = Annotations::default();
    legacy.functions.insert(
        caller_id.clone(),
        Annotation {
            agent: None,
            hash: caller_hash,
            summary: "旧版说明".into(),
            steps: vec![],
            note: String::new(),
            choices: vec![],
            review: vec![],
            updated: 1,
            blocks: Default::default(),
            deps: Default::default(),
        },
    );
    store::save_annotations(&root, &legacy).unwrap();

    // 修改被调函数体与全局变量类型
    write_src(
        &root,
        "User/main.c",
        r#"
volatile unsigned short g_alarm = 0;

int read_sensor(void) {
    return 55;
}

void sensor_task(void) {
    int v = read_sensor();
    g_alarm = v > 30 ? 1 : 0;
    HAL_Delay(100);
}
"#,
    );
    let p_legacy = Project::open(&root).unwrap();
    let f_legacy = p_legacy.find("sensor_task").unwrap();
    assert_eq!(p_legacy.status(f_legacy), Status::Fresh);
    assert!(p_legacy.suspect(f_legacy).is_empty(), "无 deps 的旧数据不应误报");

    // 2. 通过 annotate 写入说明，自动记录非库依赖指纹
    let mut p1 = Project::open(&root).unwrap();
    let (ok, errs) = p1
        .annotate(AnnotateInput {
            agent: None,
            functions: vec![AnnotateItem {
                agent: None,
                id: caller_id.clone(),
                summary: "采样并更新报警标志".into(),
                steps: vec!["读传感器".into(), "更新 g_alarm".into()],
                note: None,
                choices: None,
                review: vec![],
                blocks: Default::default(),
            }],
            flows: vec![],
        })
        .unwrap();
    assert_eq!(ok, 1);
    assert!(errs.is_empty());

    let saved_ann = p1.ann.functions.get(&caller_id).unwrap();
    assert!(saved_ann.deps.keys().any(|k| k.ends_with("#read_sensor")), "应记录直接调用的工程函数：{:?}", saved_ann.deps);
    assert!(saved_ann.deps.contains_key("global:g_alarm"), "应记录读写的全局变量：{:?}", saved_ann.deps);
    assert!(!saved_ann.deps.keys().any(|k| k.contains("HAL_Delay")), "库函数不应记入依赖指纹：{:?}", saved_ann.deps);
    assert!(p1.suspect(p1.find("sensor_task").unwrap()).is_empty());

    // 仅补块标签（summary 留空）不应清空已有 deps
    let mut blocks = std::collections::BTreeMap::new();
    blocks.insert(9u32, "读一次传感器".to_string());
    p1.annotate(AnnotateInput {
            agent: None,
        functions: vec![AnnotateItem {
                agent: None,
            id: caller_id.clone(),
            summary: String::new(),
            steps: vec![],
            note: None,
            choices: None,
            review: vec![],
            blocks,
        }],
        flows: vec![],
    })
    .unwrap();
    assert!(!p1.ann.functions.get(&caller_id).unwrap().deps.is_empty());

    // 3. 改被调函数体 → 调用方仍为 Fresh，但出现 suspect 原因
    write_src(
        &root,
        "User/main.c",
        r#"
volatile unsigned short g_alarm = 0;

int read_sensor(void) {
    return 99;
}

void sensor_task(void) {
    int v = read_sensor();
    g_alarm = v > 30 ? 1 : 0;
    HAL_Delay(100);
}
"#,
    );
    let p2 = Project::open(&root).unwrap();
    let f2 = p2.find("sensor_task").unwrap();
    assert_eq!(p2.status(f2), Status::Fresh, "不改变既有 Fresh 状态语义");
    let view2 = p2.view();
    assert_eq!(view2.stats.fresh, 1);
    let fv2 = view2.functions.iter().find(|x| x.func.id == caller_id).unwrap();
    assert!(
        fv2.suspect.iter().any(|r| r.contains("read_sensor") && r.contains("改过")),
        "应提示被调函数改过：{:?}",
        fv2.suspect
    );

    // 4. 改全局变量类型 → 出现全局变量声明变更原因
    write_src(
        &root,
        "User/main.c",
        r#"
volatile long g_alarm = 0;

int read_sensor(void) {
    return 99;
}

void sensor_task(void) {
    int v = read_sensor();
    g_alarm = v > 30 ? 1 : 0;
    HAL_Delay(100);
}
"#,
    );
    let p3 = Project::open(&root).unwrap();
    let reasons3 = p3.suspect(p3.find("sensor_task").unwrap());
    assert!(
        reasons3.iter().any(|r| r.contains("g_alarm") && r.contains("声明变了")),
        "应提示全局变量声明变了：{reasons3:?}"
    );
    assert_eq!(p3.suspect_list().len(), 1);

    // 5. 重新 annotate 刷新依赖指纹 → suspect 清零
    let mut p4 = Project::open(&root).unwrap();
    p4.annotate(AnnotateInput {
            agent: None,
        functions: vec![AnnotateItem {
                agent: None,
            id: caller_id.clone(),
            summary: "采样并更新报警标志（已复核）".into(),
            steps: vec![],
            note: None,
            choices: None,
            review: vec![],
            blocks: Default::default(),
        }],
        flows: vec![],
    })
    .unwrap();
    assert!(p4.suspect(p4.find("sensor_task").unwrap()).is_empty());

    // 6. 只改库函数或注释/空白 → 不触发 suspect
    write_src(
        &root,
        "3rdpart/hal.c",
        "void HAL_Delay(int ms) { int k = ms * 2; (void)k; }\n",
    );
    write_src(
        &root,
        "User/main.c",
        r#"
/* 仅新增注释 */
volatile long   g_alarm = 0;

int read_sensor(void) {
    // 注释变动
    return 99;
}

void sensor_task(void) {
    int v = read_sensor();
    g_alarm = v > 30 ? 1 : 0;
    HAL_Delay(100);
}
"#,
    );
    let p5 = Project::open(&root).unwrap();
    assert!(
        p5.suspect(p5.find("sensor_task").unwrap()).is_empty(),
        "仅改注释或库函数不应触发 suspect：{:?}",
        p5.suspect(p5.find("sensor_task").unwrap())
    );

    let _ = fs::remove_dir_all(&root);
}
