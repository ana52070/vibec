use vibec_core::{Project, AnnotateInput};
use vibec_core::store::{Answer, Annotation, Layout};

#[test]
fn answer_state_tracks_code_question_and_ignore_priority() {
    let mut a: Answer = serde_json::from_value(serde_json::json!({"hash":"h", "question":"确认？", "choice":"保持", "custom":false, "ignored":false, "at":1})).unwrap();
    assert_eq!(a.status("h", "确认？"), "待 AI 处理");
    assert_eq!(a.status("changed", "确认？"), "已处理");
    assert_eq!(a.status("h", "新问题？"), "已处理");
    assert_eq!(a.status("h", ""), "已处理");
    a.ignored = true;
    assert_eq!(a.status("changed", ""), "已忽略");
}

#[test]
fn old_json_defaults_and_choices_roundtrip() {
    let l: Layout = serde_json::from_str("{}").unwrap();
    assert!(l.answers.is_empty());
    let a: Annotation = serde_json::from_str(r#"{"hash":"h","summary":"说明"}"#).unwrap();
    assert!(a.choices.is_empty());
    assert!(serde_json::to_value(a).unwrap().get("choices").is_none());
}

#[test]
fn annotate_persists_question_choices() {
    let root = std::env::temp_dir().join(format!("vibec-answers-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.c"), "void main(void) {}\n").unwrap();
    let mut p = Project::open(&root).unwrap();
    let input: AnnotateInput = serde_json::from_value(serde_json::json!({"functions":[{"id":"main", "summary":"入口", "note":"确认？", "choices":["保持","修复"]}]})).unwrap();
    assert_eq!(p.annotate(input).unwrap().0, 1);
    let p = Project::open(&root).unwrap();
    assert_eq!(p.ann.functions.values().next().unwrap().choices, ["保持", "修复"]);
    std::fs::remove_dir_all(root).unwrap();
}
