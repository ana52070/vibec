//! 画布变更单：跨 CLI 与桌面进程加锁，按 ID 和字段合并写入。
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs::{File, OpenOptions}, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Specification { pub summary: String, pub steps: Vec<String> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: String,
    pub kind: String,
    pub target: Option<String>,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub line: Option<[u32; 2]>,
    pub to: Option<String>,
    pub link_kind: Option<String>,
    pub text: String,
    pub name: Option<String>,
    pub lane: Option<String>,
    pub parent: Option<String>,
    pub old: Option<Specification>,
    pub new: Option<Specification>,
    pub hash: Option<String>,
    pub status: String,
    pub created: u64,
    pub sent_at: Option<u64>,
    pub done_note: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Requests { pub version: u32, pub requests: Vec<Request> }
impl Default for Requests {
    fn default() -> Self { Self { version: 1, requests: vec![] } }
}

pub fn load(root: &Path) -> Result<Requests> {
    let p = crate::store::dir(root).join("requests.json");
    if !p.exists() { return Ok(Requests::default()); }
    let s = std::fs::read_to_string(&p)?;
    let data: Requests = serde_json::from_str(s.trim_start_matches('\u{feff}')).context("解析变更单")?;
    ensure!(data.version == 1, "不支持的变更单版本：{}", data.version);
    Ok(data)
}

fn lock(root: &Path) -> Result<File> {
    std::fs::create_dir_all(crate::store::dir(root))?;
    let f = OpenOptions::new().create(true).truncate(false).read(true).write(true)
        .open(crate::store::dir(root).join("requests.lock"))?;
    f.lock()?;
    Ok(f)
}

fn validate(r: &Request) -> Result<()> {
    ensure!(!r.id.trim().is_empty(), "变更单 ID 不能为空");
    ensure!(["modify", "new_fn", "new_thread", "link", "spec", "question"].contains(&r.kind.as_str()), "变更单类型无效");
    ensure!(["draft", "sent", "done", "dropped"].contains(&r.status.as_str()), "变更单状态无效");
    ensure!(r.x.is_none_or(f64::is_finite) && r.y.is_none_or(f64::is_finite), "草稿位置无效");
    if r.status == "dropped" { return Ok(()); }
    if ["modify", "new_fn", "new_thread", "question"].contains(&r.kind.as_str()) { ensure!(!r.text.trim().is_empty(), "请填写要做什么"); }
    ensure!(r.line.is_none_or(|[start, end]| start > 0 && end >= start), "源码行号范围无效");
    if ["modify", "spec", "link"].contains(&r.kind.as_str()) { ensure!(r.target.as_ref().is_some_and(|s| !s.is_empty()), "缺少目标函数"); }
    if r.kind == "new_thread" { ensure!(r.name.as_ref().is_some_and(|s| !s.trim().is_empty()), "请填写线程名"); }
    if r.kind == "link" { ensure!(r.to.as_ref().is_some_and(|s| !s.is_empty()) && matches!(r.link_kind.as_deref(), Some("call" | "notify")), "关系端点或类型无效"); }
    if r.kind == "spec" { ensure!(r.old.is_some() && r.new.as_ref().is_some_and(|s| !s.summary.trim().is_empty()), "规格需要原说明和新说明"); }
    Ok(())
}

/// 补丁只发送实际变化的字段；终态不会被旧窗口的发送操作覆盖。
pub fn merge(root: &Path, patches: Vec<Value>) -> Result<Requests> {
    let _lock = lock(root)?;
    let mut data = load(root)?;
    let mut items: BTreeMap<String, Request> = data.requests.into_iter().map(|r| (r.id.clone(), r)).collect();
    for patch in patches {
        let id = patch.get("id").and_then(Value::as_str).context("补丁缺少 ID")?.to_owned();
        let previous = items.get(&id);
        if patch.get("requireExisting").and_then(Value::as_bool) == Some(true) {
            ensure!(previous.is_some_and(|r| r.status != "dropped"), "找不到变更单：{id}");
        }
        let status = patch.get("status").and_then(Value::as_str);
        if let Some(r) = previous {
            if r.status == "dropped" {
                ensure!(status == Some("dropped"), "变更单已删除，请刷新：{id}");
                continue;
            }
            if r.status == "done" && status == Some("draft") { anyhow::bail!("变更单已完成，请新建需求：{id}"); }
            if status == Some("sent") && patch.get("expected").is_some_and(|v| serde_json::from_value::<Request>(v.clone()).ok().as_ref() != Some(r)) { continue; }
        }
        let mut value = previous.map(serde_json::to_value).transpose()?.unwrap_or(serde_json::json!({}));
        let fields = patch.as_object().context("补丁必须是对象")?;
        for (key, v) in fields {
            if key == "status" && previous.is_some_and(|r| r.status == "done" || r.status == "dropped") && v == "sent" { continue; }
            value.as_object_mut().unwrap().insert(key.clone(), v.clone());
        }
        let request: Request = serde_json::from_value(value).context("变更单格式无效")?;
        validate(&request)?;
        items.insert(id, request);
    }
    data.requests = items.into_values().collect();
    data.requests.sort_by_key(|r| (r.created, r.id.clone()));
    let p = crate::store::dir(root).join("requests.json");
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&data)? + "\n")?;
    std::fs::rename(tmp, p)?;
    Ok(data)
}

pub fn done(root: &Path, id: &str, note: Option<String>) -> Result<Requests> {
    merge(root, vec![serde_json::json!({"id": id, "status": "done", "doneNote": note, "requireExisting": true})])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(id: &str) -> Value { serde_json::json!({"id":id,"kind":"modify","target":"main.c#main","text":"改为 50ms","status":"draft","created":1}) }
    #[test]
    fn question_context_roundtrips_and_empty_question_is_rejected() {
        let root = std::env::temp_dir().join(format!("vibec-question-{}", std::process::id()));
        let q = serde_json::json!({"id":"q","kind":"question","text":"为何等待？","file":"main.c","line":[4,6],"quote":"wait();","status":"draft","created":1});
        merge(&root, vec![q.clone()]).unwrap();
        let loaded = serde_json::to_value(&load(&root).unwrap().requests[0]).unwrap();
        assert_eq!(loaded["quote"], "wait();");
        assert_eq!(loaded["line"], serde_json::json!([4,6]));
        assert!(merge(&root, vec![serde_json::json!({"id":"q","text":" "})]).is_err());
        assert!(merge(&root, vec![serde_json::json!({"id":"q","line":[6,4]})]).is_err());
        done(&root, "q", Some("等待中断".into())).unwrap();
        assert_eq!(load(&root).unwrap().requests[0].done_note.as_deref(), Some("等待中断"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn roundtrip_done_and_merge() {
        let root = std::env::temp_dir().join(format!("vibec-requests-{}-{}", std::process::id(), crate::store::now()));
        assert_eq!(load(&root).unwrap().version, 1);
        merge(&root, vec![request("a"), request("b")]).unwrap();
        done(&root, "a", Some("完成".into())).unwrap();
        merge(&root, vec![serde_json::json!({"id":"b","text":"新说明"}), serde_json::json!({"id":"a","status":"sent"})]).unwrap();
        let r = load(&root).unwrap();
        assert_eq!(r.requests[0].status, "done");
        assert_eq!(r.requests[0].done_note.as_deref(), Some("完成"));
        assert_eq!(r.requests[1].text, "新说明");
        assert!(done(&root, "missing", None).is_err());
        let handles: Vec<_> = (0..8).map(|i| { let root = root.clone(); std::thread::spawn(move || merge(&root, vec![request(&format!("t{i}"))]).unwrap()) }).collect();
        for h in handles { h.join().unwrap(); }
        assert_eq!(load(&root).unwrap().requests.len(), 10);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn invalid_request_does_not_overwrite_file() {
        let root = std::env::temp_dir().join(format!("vibec-requests-invalid-{}", std::process::id()));
        merge(&root, vec![request("a")]).unwrap();
        assert!(merge(&root, vec![serde_json::json!({"id":"a","status":"bogus"})]).is_err());
        assert_eq!(load(&root).unwrap().requests[0].status, "draft");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn stale_copy_does_not_send_new_text_or_revive_deleted_request() {
        let root = std::env::temp_dir().join(format!("vibec-requests-stale-{}", std::process::id()));
        let original = merge(&root, vec![request("a")]).unwrap().requests.remove(0);
        merge(&root, vec![serde_json::json!({"id":"a","text":"新需求"})]).unwrap();
        merge(&root, vec![serde_json::json!({"id":"a","status":"sent","expected":original})]).unwrap();
        assert_eq!(load(&root).unwrap().requests[0].status, "draft");
        merge(&root, vec![serde_json::json!({"id":"a","status":"dropped"})]).unwrap();
        assert!(done(&root, "a", None).is_err());
        assert!(merge(&root, vec![serde_json::json!({"id":"a","status":"draft","text":"旧窗口编辑"})]).is_err());
        assert_eq!(load(&root).unwrap().requests[0].status, "dropped");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn browser_integer_coordinates_match_rust_float_snapshot() {
        let root = std::env::temp_dir().join(format!("vibec-requests-coordinates-{}", std::process::id()));
        let original = merge(&root, vec![serde_json::json!({"id":"a","kind":"new_fn","text":"新增函数","created":1,"status":"draft","x":871,"y":570})]).unwrap().requests.remove(0);
        let mut expected = serde_json::to_value(original).unwrap();
        expected["x"] = serde_json::json!(871);
        expected["y"] = serde_json::json!(570);
        merge(&root, vec![serde_json::json!({"id":"a","status":"sent","expected":expected})]).unwrap();
        assert_eq!(load(&root).unwrap().requests[0].status, "sent");
        std::fs::remove_dir_all(root).unwrap();
    }
}
