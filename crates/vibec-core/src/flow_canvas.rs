//! 画布意图、需求与事实对账，复用协作存储锁。
use super::*;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub fn_id: Option<String>,
    #[serde(default)]
    pub step_key: Option<String>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub index: Option<usize>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub meta: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_side: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Need {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub fn_id: Option<String>,
    #[serde(default)]
    pub step_key: Option<String>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<Draft>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileItem {
    pub need_id: String,
    pub status: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reconcile {
    pub items: Vec<ReconcileItem>,
    pub extra: Vec<String>,
}
pub fn reconcile_needs(
    needs: &[Need],
    fulfills: &[String],
    touched: &[String],
) -> Option<Reconcile> {
    if needs.is_empty() {
        return None;
    }
    let items = needs
        .iter()
        .map(|n| ReconcileItem {
            need_id: n.id.clone(),
            status: if !fulfills.contains(&n.id) {
                "missing"
            } else if n.fn_id.as_ref().is_some_and(|id| touched.contains(id)) {
                "ok"
            } else {
                "claimed_unverified"
            }
            .into(),
        })
        .collect();
    let mut extra: Vec<String> = touched
        .iter()
        .filter(|id| {
            !id.replace('\\', "/").starts_with(".vibec/")
                && !needs.iter().any(|n| n.fn_id.as_ref() == Some(id))
        })
        .cloned()
        .collect();
    extra.sort();
    extra.dedup();
    Some(Reconcile { items, extra })
}
pub(super) fn cached_reconcile(
    root: &Path,
    pr: &SmallPr,
    issues: &[Issue],
) -> Result<Option<Reconcile>> {
    use sha2::{Digest, Sha256};
    let needs = issues
        .iter()
        .find(|i| i.id == pr.issue_id)
        .map(|i| i.needs.as_slice())
        .unwrap_or_default();
    let key = Sha256::digest(serde_json::to_vec(&(needs, &pr.fulfills))?)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let cache = data_dir(root)?.join("cache").join(format!(
        "reconcile-v1-{}-{}-{key}.json",
        pr.base_commit, pr.head
    ));
    if cache.exists() {
        if let Ok(r) = read_json(&cache) {
            return Ok(r);
        }
    }
    let result = reconcile_needs(needs, &pr.fulfills, &pr.touched_functions);
    write_json(&cache, &result)?;
    Ok(result)
}
pub(super) fn load_drafts(root: &Path) -> Result<Vec<Draft>> {
    read_json(&data_dir(root)?.join("drafts.json"))
}
pub(super) fn write_drafts(root: &Path, drafts: &[Draft]) -> Result<()> {
    let mut ids = std::collections::HashSet::new();
    for d in drafts {
        if d.id.trim().is_empty()
            || !ids.insert(&d.id)
            || ![
                "modify",
                "add",
                "delete",
                "move",
                "new_fn",
                "new_thread",
                "new_var",
                "del_var",
                "add_call",
                "free_card",
                "free_link",
            ]
            .contains(&d.kind.as_str())
        {
            bail!("草稿 ID 重复、为空或类型无效");
        }
        validate_free_draft(d)?;
    }
    write_json(&data_dir(root)?.join("drafts.json"), &drafts)
}
pub fn read_drafts(root: &Path) -> Result<Vec<Draft>> {
    let _lock = StoreLock::acquire(root)?;
    load_drafts(root)
}
pub fn save_drafts(root: &Path, drafts: Vec<Draft>) -> Result<()> {
    let _lock = StoreLock::acquire(root)?;
    write_drafts(root, &drafts)
}
pub(super) fn parse_needs(action: &Value) -> Result<Vec<Need>> {
    let needs: Vec<Need> = serde_json::from_value(
        action
            .get("needs")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
    )?;
    let mut ids = std::collections::HashSet::new();
    for n in &needs {
        if n.id.trim().is_empty()
            || n.text.trim().is_empty()
            || !ids.insert(&n.id)
            || ![
                "modify",
                "add",
                "delete",
                "move",
                "new_fn",
                "new_thread",
                "new_var",
                "del_var",
                "add_call",
                "free_card",
                "free_link",
            ]
            .contains(&n.kind.as_str())
        {
            bail!("需求 ID/文本不能为空且 ID 不可重复");
        }
        if n.kind == "free_card" || n.kind == "free_link" {
            let d = n.canvas.as_ref().context("自由卡片需求缺少画布数据")?;
            if d.id != n.id || d.kind != n.kind { bail!("画布数据与需求标识不一致"); }
            validate_free_draft(d)?;
        }
    }
    Ok(needs)
}
pub(super) fn clear_submitted(root: &Path, needs: &[Need]) -> Result<()> {
    let drafts = load_drafts(root)?
        .into_iter()
        .filter(|d| !needs.iter().any(|n| n.id == d.id))
        .collect::<Vec<_>>();
    write_drafts(root, &drafts)
}

fn validate_free_draft(d: &Draft) -> Result<()> {
    if d.kind == "free_card" {
        if d.text.is_none() || ![d.x, d.y, d.w, d.h].iter().all(|v| v.is_some_and(f64::is_finite))
            || d.w.unwrap_or(0.0) < 120.0 || d.h.unwrap_or(0.0) < 80.0 {
            bail!("自由卡片需要文字、有限坐标和有效尺寸（至少 120×80）");
        }
    } else if d.kind == "free_link" {
        if d.from.as_ref().is_none_or(|s| s.trim().is_empty())
            || d.to.as_ref().is_none_or(|s| s.trim().is_empty()) || d.from == d.to {
            bail!("自由连线需要两个不同的有效端点");
        }
    }
    Ok(())
}

pub(super) fn free_cards_prompt(needs: &[Need]) -> String {
    let cards: Vec<_> = needs.iter().filter(|n| n.kind == "free_card").collect();
    if cards.is_empty() { return String::new(); }
    let mut out = String::from("\n### 用户在画布上的自由卡片\n以下是用户的语义需求。结合卡片文字、连接的函数/步骤（文件:行）与附近函数理解意图，再修改真实代码；不要把卡片坐标当成代码执行顺序。\n");
    for n in cards { out.push_str(&format!("- [{}] {}\n", n.id, n.text)); }
    out
}

pub fn render_unsubmitted_drafts_prompt(drafts: &[Draft]) -> String {
    if drafts.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n## 未提交的画布草稿与自由卡片\n以下是用户在画布上记录、尚未单独转为 issue 的语义需求草稿，请结合关联的函数/步骤源码位置理解意图并纳入本轮实现或拆分 PR：\n",
    );
    for d in drafts {
        match d.kind.as_str() {
            "free_card" => {
                let text = d
                    .text
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("空白自由卡片");
                let mut links = Vec::new();
                for link in drafts.iter().filter(|l| l.kind == "free_link") {
                    let peer_id = if link.from.as_deref() == Some(d.id.as_str()) {
                        link.to.as_deref()
                    } else if link.to.as_deref() == Some(d.id.as_str()) {
                        link.from.as_deref()
                    } else {
                        None
                    };
                    if let Some(peer) = peer_id.map(str::trim).filter(|s| !s.is_empty()) {
                        let desc = if let Some(card) =
                            drafts.iter().find(|c| c.kind == "free_card" && c.id == peer)
                        {
                            let peer_text = card
                                .text
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("空白自由卡片");
                            format!("自由卡片 {peer}：{peer_text}")
                        } else {
                            peer.to_string()
                        };
                        links.push(desc);
                    }
                }
                if links.is_empty() {
                    out.push_str(&format!("- [自由卡片 {}] {text}\n", d.id));
                } else {
                    out.push_str(&format!(
                        "- [自由卡片 {}] {text}（连接：{}）\n",
                        d.id,
                        links.join("、")
                    ));
                }
            }
            "free_link" => {
                let from = d.from.as_deref().unwrap_or("");
                let to = d.to.as_deref().unwrap_or("");
                if let Some(text) = d.text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    out.push_str(&format!("- [自由连线 {}] {from} → {to}（{text}）\n", d.id));
                } else {
                    out.push_str(&format!("- [自由连线 {}] {from} → {to}\n", d.id));
                }
            }
            kind => {
                let label = match kind {
                    "modify" => "修改步骤",
                    "add" => "新增步骤",
                    "delete" => "删除步骤",
                    "move" => "移动步骤",
                    "new_fn" => "新建函数",
                    "new_thread" => "新建线程",
                    "new_var" => "新建变量",
                    "del_var" => "删除变量",
                    "add_call" => "新增调用",
                    other => other,
                };
                let mut parts = vec![format!("类型：{kind}")];
                if let Some(name) = d.name.as_deref().filter(|s| !s.trim().is_empty()) {
                    parts.push(format!("名称：{name}"));
                }
                if let Some(fn_id) = d.fn_id.as_deref().filter(|s| !s.trim().is_empty()) {
                    parts.push(format!("函数：{fn_id}"));
                }
                if let Some(step_key) = d.step_key.as_deref().filter(|s| !s.trim().is_empty()) {
                    parts.push(format!("步骤：{step_key}"));
                }
                match (
                    d.before.as_deref().filter(|s| !s.trim().is_empty()),
                    d.after.as_deref().filter(|s| !s.trim().is_empty()),
                ) {
                    (Some(before), Some(after)) => {
                        parts.push(format!("原：{before} → 新：{after}"))
                    }
                    (Some(before), None) => parts.push(format!("原：{before}")),
                    (None, Some(after)) => parts.push(format!("新：{after}")),
                    (None, None) => {}
                }
                if let Some(idx) = d.index {
                    parts.push(format!("位置：{idx}"));
                }
                if let Some(text) = d.text.as_deref().filter(|s| !s.trim().is_empty()) {
                    parts.push(format!("说明：{}", text.trim()));
                }
                out.push_str(&format!("- [{}] {label}（{}）\n", d.id, parts.join("；")));
            }
        }
    }
    out
}

pub(super) fn append_needs(root: &Path, action: &Value) -> Result<()> {
    let id = req_u32(action, "issueId")?;
    let needs = parse_needs(action)?;
    let mut issues = load_issues(root)?;
    ensure_open(&find_issue(&issues, id)?)?;
    let issue = issues
        .iter_mut()
        .find(|i| i.id == id)
        .context("找不到 issue")?;
    for n in &needs {
        if issue.needs.iter().any(|x| x.id == n.id) {
            bail!("需求 ID 已存在：{}", n.id);
        }
    }
    issue.needs.extend(needs.clone());
    let body = opt_str(action, "body");
    if !body.trim().is_empty() {
        issue.body.push_str(&format!("\n\n{body}"));
    }
    save_issues(root, &issues)?;
    clear_submitted(root, &needs)
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotateTask {
    #[serde(default)]
    pub fn_ids: Vec<String>,
    #[serde(default)]
    pub all_missing: bool,
    #[serde(default)]
    pub stale: bool,
}
pub fn build_prompt_full(
    root: &Path,
    issues: Vec<u32>,
    comments: Vec<String>,
    extra: String,
    annotate: Option<AnnotateTask>,
    include_drafts: bool,
) -> Result<String> {
    crate::store::ensure_skill(root)?;
    let drafts_section = if include_drafts {
        render_unsubmitted_drafts_prompt(&read_drafts(root)?)
    } else {
        String::new()
    };
    let mut out = if let Some(task) = annotate {
        let project = crate::dunce(root.canonicalize()?);
        let storage = data_dir(root)?;
        let mut s = if issues.is_empty() && comments.is_empty() {
            format!(
                "请先阅读工作规则 `{}`。\n",
                storage.join("SKILL.md").display()
            )
        } else {
            build_prompt(root, issues, comments, String::new())?
        };
        if !drafts_section.is_empty() {
            s.push_str(&drafts_section);
        }
        s.push_str(&format!(
            "\n## 补写白话说明（annot）\n范围：选中的函数 {:?}；整个工程缺说明的函数={}；过期的函数={}。\n先用 `vibec -C \"{}\" stale --json`、show 与 blocks 读取真实源码与函数首行。按 skill 用 annotate -f 写入 .vibec/annotations.json（由 CLI 计算哈希与依赖指纹），不走 PR。逐个函数补 summary、steps、note 和逐块 blocks。annotate 输入的 blocks 键为绝对行号，持久化 annotations.json 的 blocks 键为块相对函数首行的行偏移，必须与框架图映射一致。不要手算/伪造哈希，不修改业务代码；只处理指定范围。\n",
            task.fn_ids,
            task.all_missing,
            task.stale,
            project.display()
        ));
        s
    } else {
        let mut s = build_prompt(root, issues, comments, String::new())?;
        if !drafts_section.is_empty() {
            s.push_str(&drafts_section);
        }
        s
    };
    if !extra.trim().is_empty() {
        out.push_str(&format!("\n## 附加要求\n{}\n", extra.trim()));
    }
    Ok(out)
}
pub fn build_prompt_with_annotate(
    root: &Path,
    issues: Vec<u32>,
    comments: Vec<String>,
    extra: String,
    annotate: Option<AnnotateTask>,
) -> Result<String> {
    build_prompt_full(root, issues, comments, extra, annotate, false)
}
