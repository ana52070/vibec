use std::process::Command;
use vibec_core::{Project, AnnotateInput};
use vibec_core::store::{self, Answer};

#[test]
fn cli_lists_only_pending_answers_and_show_explains_state() {
    let root = std::env::temp_dir().join(format!("vibec-cli-answers-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.c"), "void main(void) {}\n").unwrap();
    let mut p = Project::open(&root).unwrap();
    let input: AnnotateInput = serde_json::from_value(serde_json::json!({"functions":[{"id":"main", "summary":"入口", "note":"确认？", "choices":["保持","修复"]}]})).unwrap();
    p.annotate(input).unwrap();
    let f = p.find("main").unwrap();
    let mut layout = store::Layout::default();
    layout.notes.insert(f.id.clone(), "现场信息".into());
    layout.answers.insert(f.id.clone(), Answer { hash:f.hash.clone(), question:"确认？".into(), choice:"保持".into(), custom:false, ignored:false, at:1 });
    store::save_layout(&root, &layout).unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_vibec")).arg("-C").arg(&root).args(args).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap()
    };
    let items: serde_json::Value = serde_json::from_str(&run(&["answers", "--json"])).unwrap();
    assert_eq!(items.as_array().unwrap().len(), 1);
    assert_eq!(items[0]["qual"], "main");
    assert_eq!(items[0]["question"], "确认？");
    assert_eq!(items[0]["choice"], "保持");
    assert!(run(&["answers"]).contains("main（main.c:1）"));
    assert!(run(&["show", "main", "--no-code"]).contains("保持 · 待 AI 处理"));
    layout.answers.get_mut(&f.id).unwrap().ignored = true;
    store::save_layout(&root, &layout).unwrap();
    assert_eq!(run(&["answers"]).trim(), "没有待处理的回答");
    assert!(run(&["show", "main", "--no-code"]).contains("已忽略"));
    layout.answers.get_mut(&f.id).unwrap().ignored = false;
    store::save_layout(&root, &layout).unwrap();
    let input = serde_json::from_value(serde_json::json!({"functions":[{"id":"main", "summary":"已确认的入口"}]})).unwrap();
    p.annotate(input).unwrap();
    assert_eq!(run(&["answers", "--json"]).trim(), "[]");
    let shown = run(&["show", "main", "--no-code"]);
    assert!(shown.contains("已处理"));
    assert!(shown.contains("现场信息"));
    std::fs::remove_dir_all(root).unwrap();
}
