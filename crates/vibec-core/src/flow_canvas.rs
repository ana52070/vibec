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
            ]
            .contains(&d.kind.as_str())
        {
            bail!("草稿 ID 重复、为空或类型无效");
        }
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
            ]
            .contains(&n.kind.as_str())
        {
            bail!("需求 ID/文本不能为空且 ID 不可重复");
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
pub fn build_prompt_with_annotate(
    root: &Path,
    issues: Vec<u32>,
    comments: Vec<String>,
    extra: String,
    annotate: Option<AnnotateTask>,
) -> Result<String> {
    let Some(task) = annotate else {
        return build_prompt(root, issues, comments, extra);
    };
    crate::store::ensure_skill(root)?;
    let project = crate::dunce(root.canonicalize()?);
    let storage = data_dir(root)?;
    let mut out = if issues.is_empty() && comments.is_empty() {
        format!(
            "请先阅读工作规则 `{}`。\n",
            storage.join("SKILL.md").display()
        )
    } else {
        build_prompt(root, issues.clone(), comments.clone(), extra.clone())?
    };
    out.push_str(&format!("\n## 补写白话说明（annot）\n范围：选中的函数 {:?}；整个工程缺说明的函数={}；过期的函数={}。\n先用 `vibec -C \"{}\" stale --json`、show 与 blocks 读取真实源码与函数首行。按 skill 用 annotate -f 写入 .vibec/annotations.json（由 CLI 计算哈希与依赖指纹），不走 PR。逐个函数补 summary、steps、note 和逐块 blocks。annotate 输入的 blocks 键为绝对行号，持久化 annotations.json 的 blocks 键为块相对函数首行的行偏移，必须与框架图映射一致。不要手算/伪造哈希，不修改业务代码；只处理指定范围。\n",task.fn_ids,task.all_missing,task.stale,project.display()));
    if issues.is_empty() && comments.is_empty() && !extra.trim().is_empty() {
        out.push_str(&format!("\n## 附加要求\n{extra}\n"));
    }
    Ok(out)
}
