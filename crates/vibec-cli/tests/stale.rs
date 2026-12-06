use std::{fs, path::PathBuf, process::Command};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "vibec-cli-stale-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn stale_cli_reports_suspect_section_and_json() {
    let root = temp_dir("report");
    let src = root.join("User/main.c");
    fs::create_dir_all(src.parent().unwrap()).unwrap();
    fs::write(
        &src,
        r#"
volatile int g_alarm = 0;
int helper(void) { return 1; }
void run_loop(void (*cb)(int)) {
    int v = helper();
    g_alarm = v;
    cb(v);
}
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_vibec");
    let ann_path = root.join("ann.json");
    fs::write(
        &ann_path,
        r#"{"functions":[
          {"id":"User/main.c#helper","summary":"返回固定采样值","steps":[]},
          {"id":"User/main.c#run_loop","summary":"读取并回调通知","steps":[]}
        ]}"#,
    )
    .unwrap();

    let status = Command::new(bin)
        .args(["-C", root.to_str().unwrap(), "annotate", "-f", ann_path.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(status.success());

    // 全部最新且无 suspect
    let out0 = Command::new(bin)
        .args(["-C", root.to_str().unwrap(), "stale"])
        .output()
        .unwrap();
    assert!(out0.status.success());
    let text0 = String::from_utf8_lossy(&out0.stdout);
    assert!(text0.contains("全部说明都是最新的"), "stdout: {text0}");

    // 改动 helper 函数体 + g_alarm 类型，使 run_loop 成为可能过期
    fs::write(
        &src,
        r#"
volatile short g_alarm = 0;
int helper(void) { return 2; }
void run_loop(void (*cb)(int)) {
    int v = helper();
    g_alarm = v;
    cb(v);
}
"#,
    )
    .unwrap();

    let out1 = Command::new(bin)
        .args(["-C", root.to_str().unwrap(), "stale"])
        .output()
        .unwrap();
    assert!(out1.status.success());
    let text1 = String::from_utf8_lossy(&out1.stdout);
    assert!(text1.contains("可能过期"), "应包含可能过期一节：{text1}");
    assert!(text1.contains("调用的 helper 改过"), "应列出被调函数原因：{text1}");
    assert!(text1.contains("全局变量 g_alarm 的声明变了"), "应列出全局变量原因：{text1}");

    let out_json = Command::new(bin)
        .args(["-C", root.to_str().unwrap(), "stale", "--json"])
        .output()
        .unwrap();
    assert!(out_json.status.success());
    let val: serde_json::Value = serde_json::from_slice(&out_json.stdout).unwrap();
    assert_eq!(val["suspectTotal"], 1);
    assert_eq!(val["suspect"][0]["id"], "User/main.c#run_loop");
    let reasons = val["suspect"][0]["reasons"].as_array().unwrap();
    assert!(reasons.iter().any(|r| r.as_str().unwrap_or("").contains("helper")));
    assert!(reasons.iter().any(|r| r.as_str().unwrap_or("").contains("g_alarm")));

    // show 也输出可能过期和间接调用
    let out_show = Command::new(bin)
        .args(["-C", root.to_str().unwrap(), "show", "User/main.c#run_loop"])
        .output()
        .unwrap();
    assert!(out_show.status.success());
    let show_text = String::from_utf8_lossy(&out_show.stdout);
    assert!(show_text.contains("可能过期"), "show 应显示可能过期：{show_text}");
    assert!(show_text.contains("间接调用") && show_text.contains("cb(v)"), "show 应显示间接调用：{show_text}");

    let _ = fs::remove_dir_all(&root);
}
