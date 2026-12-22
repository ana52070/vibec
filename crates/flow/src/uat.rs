use crate::{ensure_not_closed, git, store, Desc, Issue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use vibec_lang::tr;

const MAX_UAT_PIC_BYTES: usize = 20 * 1024 * 1024;
const ALLOWED_PIC_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UatStep {
    #[serde(default, rename = "do")]
    pub action: String,
    #[serde(default)]
    pub see: String,
    #[serde(default)]
    pub fail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Uat {
    #[serde(default)]
    pub steps: Vec<UatItem>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub head: String,
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub say: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UatItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub pr: u32,
    #[serde(default, rename = "do")]
    pub action: String,
    #[serde(default)]
    pub see: String,
    #[serde(default)]
    pub fail: String,
    #[serde(default)]
    pub mine: bool,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub pics: Vec<String>,
}

/// 校验说明文件里的 uat 与 no_uat：至少填一项；每一步的 do/see/fail 都不能为空白。
pub(crate) fn validate_desc_uat(desc: &Desc) -> Result<(), String> {
    if desc.uat.is_empty() && desc.no_uat.trim().is_empty() {
        return Err(tr!(
            "说明文件缺少人工验收步骤：请填写 uat（每步包含 do / see / fail），或在确实没有可实测内容时填写 no_uat 说明理由。\n示例：\n  \"uat\": [{{\"do\": \"打开设置页点保存\", \"see\": \"弹出已保存提示\", \"fail\": \"没提示或报错\"}}]\n或：\n  \"no_uat\": \"纯重构搬动函数，行为不变\"",
            "Description is missing acceptance check steps: add uat (each step with do / see / fail), or set no_uat explaining why nothing needs a manual check.\nExample:\n  \"uat\": [{{\"do\": \"Open Settings and click Save\", \"see\": \"A saved confirmation appears\", \"fail\": \"No confirmation or an error appears\"}}]\nor:\n  \"no_uat\": \"Pure refactor moving functions with no behavior change\""
        ));
    }

    for (i, step) in desc.uat.iter().enumerate() {
        let mut missing = Vec::new();
        if step.action.trim().is_empty() {
            missing.push("do");
        }
        if step.see.trim().is_empty() {
            missing.push("see");
        }
        if step.fail.trim().is_empty() {
            missing.push("fail");
        }
        if !missing.is_empty() {
            let fields = missing.join(&tr!("、", ", "));
            return Err(tr!(
                "说明文件 uat[{i}] 缺少必填字段：{fields}。每一步都要写清 do（做什么）、see（应该看到什么）、fail（什么样算失败），例如：{{\"do\": \"点击提交按钮\", \"see\": \"列表出现新条目\", \"fail\": \"按钮无反应或列表没更新\"}}；若没有可实测的内容，请删掉 uat 并改填 no_uat 说明理由。",
                "Description uat[{i}] is missing required fields: {fields}. Every step needs do, see, and fail, e.g. {{\"do\": \"Click Submit\", \"see\": \"New item appears in the list\", \"fail\": \"Nothing happens or the list does not update\"}}. If nothing can be tested manually, remove uat and set no_uat instead."
            ));
        }
    }
    Ok(())
}

/// 取步骤列表中形如 u<数字> 的最大编号，用于保证 id 不重复、不复用。
fn max_uat_num(steps: &[UatItem]) -> u32 {
    steps
        .iter()
        .filter_map(|s| s.id.trim().strip_prefix('u')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
}

/// 合入 PR 时，把该 PR 的验收步骤追加到需求上；已有验收结论，或草稿里已经勾过对错时，标为 stale 并保留旧结果供参考。
pub(crate) fn append_pr_steps(uat: &mut Uat, pr_n: u32, pr_steps: &[UatStep]) {
    let judged = uat.steps.iter().any(|s| !s.result.is_empty());
    let mut next_num = max_uat_num(&uat.steps);
    for step in pr_steps {
        next_num += 1;
        uat.steps.push(UatItem {
            id: format!("u{next_num}"),
            pr: pr_n,
            action: step.action.trim().to_string(),
            see: step.see.trim().to_string(),
            fail: step.fail.trim().to_string(),
            mine: false,
            result: String::new(),
            note: String::new(),
            pics: Vec::new(),
        });
    }
    if judged || !uat.status.is_empty() {
        uat.status = "stale".to_string();
    }
}

/// 校验验收图片相对路径，防止越界访问到 `.vibec/issues/<id>.uat/` 之外。
fn validate_pic_path(id: u64, pic: &str) -> Result<(), String> {
    let prefix = format!(".vibec/issues/{id}.uat/");
    if pic.contains('\\') || pic.contains('\0') || pic.contains("..") {
        return Err(tr!(
            "验收图片路径非法（不允许反斜杠、空字符或 ..）：{pic}",
            "Invalid acceptance check image path (no backslashes, nulls, or ..): {pic}"
        ));
    }
    let Some(rest) = pic.strip_prefix(&prefix) else {
        return Err(tr!(
            "验收图片路径必须位于 {prefix} 下：{pic}",
            "Acceptance check image path must be under {prefix}: {pic}"
        ));
    };
    if rest.is_empty() {
        return Err(tr!(
            "验收图片路径缺少文件名：{pic}",
            "Acceptance check image path is missing a file name: {pic}"
        ));
    }
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(tr!(
                "验收图片路径非法：{pic}",
                "Invalid acceptance check image path: {pic}"
            ));
        }
    }
    Ok(())
}

/// 规范并校验前端提交的验收步骤列表：补空 id、拦重复 id、校验 result/do/pics。
fn prepare_uat_steps(
    id: u64,
    existing: &[UatItem],
    incoming: Vec<UatItem>,
) -> Result<Vec<UatItem>, String> {
    let mut next_num = max_uat_num(existing).max(max_uat_num(&incoming));
    let mut seen_ids = BTreeSet::new();
    let mut out = Vec::with_capacity(incoming.len());

    for (idx, mut item) in incoming.into_iter().enumerate() {
        let step_no = idx + 1;
        if item.action.trim().is_empty() {
            return Err(tr!(
                "第 {step_no} 步的 do（做什么）不能为空",
                "Step {step_no} action (do) cannot be empty"
            ));
        }
        if !matches!(item.result.as_str(), "" | "ok" | "bad") {
            let res = &item.result;
            return Err(tr!(
                "第 {step_no} 步的 result「{res}」无效，只能是空串、\"ok\" 或 \"bad\"",
                "Invalid result \"{res}\" on step {step_no}; expected \"\", \"ok\", or \"bad\""
            ));
        }
        for pic in &item.pics {
            validate_pic_path(id, pic)?;
        }

        let trimmed = item.id.trim().to_string();
        if trimmed.is_empty() {
            next_num += 1;
            item.id = format!("u{next_num}");
            if item.pr == 0 {
                item.mine = true;
            }
            seen_ids.insert(item.id.clone());
        } else {
            if !seen_ids.insert(trimmed.clone()) {
                return Err(tr!(
                    "验收步骤 id 重复：{trimmed}",
                    "Duplicate acceptance check step id: {trimmed}"
                ));
            }
            item.id = trimmed;
        }
        out.push(item);
    }
    Ok(out)
}

/// 校验 finish 前的验收状态与分支提交是否一致，并返回合并提交说明要追加的验收行。
pub(crate) fn check_finish_uat(uat: &Uat, branch_head: &str) -> Result<String, String> {
    match uat.status.as_str() {
        "pass" => {
            if uat.head != branch_head {
                return Err(tr!(
                    "验收后又合入了新东西，要重测后再合入主分支",
                    "New changes were merged after the acceptance check. Run the check again before merging into the main branch."
                ));
            }
            if uat.steps.is_empty() {
                Ok(tr!(
                    "验收：没有可实测的内容",
                    "Acceptance check: nothing to test manually"
                ))
            } else {
                let count = uat.steps.len();
                Ok(tr!(
                    "验收：通过（{count} 步）",
                    "Acceptance check: passed ({count} steps)"
                ))
            }
        }
        "skip" => {
            if uat.head != branch_head {
                return Err(tr!(
                    "验收后又合入了新东西，要重测后再合入主分支",
                    "New changes were merged after the acceptance check. Run the check again before merging into the main branch."
                ));
            }
            let reason = uat.say.split_whitespace().collect::<Vec<_>>().join(" ");
            Ok(tr!(
                "验收：跳过，理由：{reason}",
                "Acceptance check: skipped (reason: {reason})"
            ))
        }
        "fail" => Err(tr!(
            "验收没过，请先修复问题并重新验收后再合入主分支",
            "Acceptance check failed. Fix the issues and re-run the check before merging into the main branch."
        )),
        "stale" => Err(tr!(
            "验收后又合入了新东西，要重测后再合入主分支",
            "New changes were merged after the acceptance check. Run the check again before merging into the main branch."
        )),
        "" => Err(tr!(
            "还没验收，请先完成人工验收（或填写理由跳过）后再合入主分支",
            "Acceptance check is not done yet. Complete the check (or skip with a reason) before merging into the main branch."
        )),
        other => Err(tr!(
            "验收状态「{other}」无效，请重新验收后再合入主分支",
            "Invalid acceptance check status \"{other}\". Run the check again before merging into the main branch."
        )),
    }
}

/// 生成发给 AI 的验收未通过报告。
pub(crate) fn format_uat_report(main: &Path, uat: &Uat) -> Result<String, String> {
    let mut bad_blocks = Vec::new();
    let mut ok_count = 0usize;

    for (idx, step) in uat.steps.iter().enumerate() {
        match step.result.as_str() {
            "ok" => ok_count += 1,
            "bad" => {
                let mut lines = Vec::new();
                let step_no = idx + 1;
                let action = &step.action;
                lines.push(tr!("第 {step_no} 步", "Step {step_no}"));
                lines.push(tr!("- 做什么：{action}", "- Do: {action}"));
                if !step.see.trim().is_empty() {
                    let see = &step.see;
                    lines.push(tr!("- 应该看到：{see}", "- Expected: {see}"));
                }
                if !step.fail.trim().is_empty() {
                    let fail = &step.fail;
                    lines.push(tr!("- 什么算失败：{fail}", "- Failure sign: {fail}"));
                }
                if !step.note.trim().is_empty() {
                    let note = &step.note;
                    lines.push(tr!("- 实际现象：{note}", "- What happened: {note}"));
                }
                if !step.pics.is_empty() {
                    lines.push(tr!("- 图片：", "- Images:"));
                    for pic in &step.pics {
                        lines.push(format!("  {}", git::norm_slash(&main.join(pic))));
                    }
                }
                bad_blocks.push(lines.join("\n"));
            }
            _ => {}
        }
    }

    let say = uat.say.trim();
    if bad_blocks.is_empty() && say.is_empty() {
        return Err(tr!(
            "没有不对的验收步骤，也没有填写整体说明，无法生成验收反馈提示词",
            "No failed steps or overall notes were recorded, so an acceptance check prompt cannot be generated"
        ));
    }

    let mut blocks = bad_blocks;
    if !say.is_empty() {
        blocks.push(tr!("整体说明：{say}", "Overall notes: {say}"));
    }
    if ok_count > 0 {
        blocks.push(tr!(
            "其余 {ok_count} 步是对的",
            "The other {ok_count} steps passed"
        ));
    }
    Ok(blocks.join("\n\n"))
}

/// 保存验收草稿，整份替换 steps 与 say；状态一律回到未验收（stale 时调用就是开始重测）。
pub fn uat_save(root: &Path, id: u64, steps: Vec<UatItem>, say: &str) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    if issue.status == "done" {
        return Err(tr!(
            "需求 #{id} 已经完成，不能再修改验收内容",
            "Issue #{id} is already done; acceptance check cannot be edited"
        ));
    }

    let steps = prepare_uat_steps(id, &issue.uat.steps, steps)?;
    issue.uat.steps = steps;
    issue.uat.say = say.to_string();
    issue.uat.status.clear();
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

/// 正式提交验收结论（pass / fail / skip），绑定需求分支当前提交。
pub fn uat_submit(
    root: &Path,
    id: u64,
    steps: Vec<UatItem>,
    say: &str,
    status: &str,
    head: &str,
) -> Result<Issue, String> {
    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let mut issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    if issue.status == "done" {
        return Err(tr!(
            "需求 #{id} 已经完成，不能再提交验收",
            "Issue #{id} is already done; acceptance check cannot be submitted"
        ));
    }
    if issue.prs.is_empty() {
        return Err(tr!(
            "这个需求还没有任何 PR，不能提交验收",
            "This issue has no PRs yet, so an acceptance check cannot be submitted"
        ));
    }
    if issue.prs.iter().any(|p| p.status != "merged") {
        return Err(tr!(
            "还有未合入的 PR，请全部合入后再提交验收",
            "Some PRs are not merged yet. Merge all PRs before submitting the acceptance check."
        ));
    }

    let branch_head = git::rev_parse(&main, &format!("refs/heads/{}", git::issue_branch(id)))?;
    if head != branch_head {
        return Err(tr!(
            "需求分支又变了，刷新后再看",
            "The issue branch changed. Refresh and try again."
        ));
    }

    let steps = prepare_uat_steps(id, &issue.uat.steps, steps)?;
    match status {
        "pass" => {
            if steps.is_empty() {
                if !issue.prs.iter().all(|p| p.desc.uat.is_empty()) {
                    return Err(tr!(
                        "这个需求的 PR 带有验收步骤，不能以空步骤提交通过",
                        "This issue's PRs include acceptance check steps; it cannot pass with an empty list"
                    ));
                }
            } else if !steps.iter().all(|s| s.result == "ok") {
                return Err(tr!(
                    "还有没确认或没通过的验收步骤，全部标为 ok 后才能提交通过",
                    "Some acceptance check steps are unchecked or failed. Mark every step ok to pass."
                ));
            }
        }
        "fail" => {
            if !steps.iter().any(|s| s.result == "bad") && say.trim().is_empty() {
                return Err(tr!(
                    "提交验收未通过时，至少要有一条标为 bad 的步骤或填写整体说明",
                    "To fail the acceptance check, mark at least one step bad or add an overall note"
                ));
            }
        }
        "skip" => {
            if say.trim().is_empty() {
                return Err(tr!(
                    "跳过验收必须填写理由",
                    "A reason is required to skip the acceptance check"
                ));
            }
        }
        other => {
            return Err(tr!(
                "验收状态「{other}」无效，只支持 pass / fail / skip",
                "Invalid acceptance check status \"{other}\"; expected pass, fail, or skip"
            ));
        }
    }

    issue.uat.steps = steps;
    issue.uat.say = say.to_string();
    issue.uat.status = status.to_string();
    issue.uat.head = branch_head;
    issue.uat.at = store::now_ms();
    store::save_issue(&main, &issue)?;
    Ok(issue)
}

/// 读取需求分支当前提交哈希，供前端传给 uat_submit。
pub fn uat_head(root: &Path, id: u64) -> Result<String, String> {
    let main = git::main_root(root)?;
    let _issue = store::load_issue(&main, id)?;
    git::rev_parse(&main, &format!("refs/heads/{}", git::issue_branch(id)))
}

/// 保存一张验收截图/照片到 `.vibec/issues/<id>.uat/<序号>.<ext>`，返回相对路径。
pub fn uat_pic(root: &Path, id: u64, ext: &str, bytes: &[u8]) -> Result<String, String> {
    let ext = ext.trim().to_ascii_lowercase();
    if !ALLOWED_PIC_EXTS.contains(&ext.as_str()) {
        return Err(tr!(
            "不支持的图片格式「{ext}」，只允许 png / jpg / jpeg / webp / gif / bmp",
            "Unsupported image format \"{ext}\". Allowed formats: png, jpg, jpeg, webp, gif, bmp."
        ));
    }
    if bytes.is_empty() {
        return Err(tr!("图片内容不能为空", "Image data cannot be empty"));
    }
    if bytes.len() > MAX_UAT_PIC_BYTES {
        return Err(tr!(
            "图片超过 20 MB，拒绝保存",
            "Image exceeds 20 MB and cannot be saved"
        ));
    }

    let main = git::main_root(root)?;
    let _lock = store::acquire_lock(&main, &id.to_string())?;
    let issue = store::load_issue(&main, id)?;
    ensure_not_closed(&issue)?;
    if issue.status == "done" {
        return Err(tr!(
            "需求 #{id} 已经完成，不能再上传验收图片",
            "Issue #{id} is already done; acceptance check images cannot be uploaded"
        ));
    }

    let dir = store::uat_dir(&main, id);
    let mut max_seq = 0u64;
    if dir.exists() {
        let entries = fs::read_dir(&dir).map_err(|e| {
            tr!(
                "无法读取验收图片目录：{e}",
                "Could not read acceptance check image folder: {e}"
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                tr!(
                    "无法读取验收图片目录项：{e}",
                    "Could not read acceptance check image entry: {e}"
                )
            })?;
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if name_str.starts_with('.') {
                continue;
            }
            if let Some(stem) = name_str.split('.').next() {
                if let Ok(num) = stem.parse::<u64>() {
                    max_seq = max_seq.max(num);
                }
            }
        }
    }

    let next_seq = max_seq + 1;
    let file_name = format!("{next_seq}.{ext}");
    let full_path = dir.join(&file_name);
    if full_path.exists() {
        return Err(tr!(
            "验收图片目标文件已存在，拒绝覆盖：{file_name}",
            "Acceptance check image already exists; refused to overwrite: {file_name}"
        ));
    }
    store::write_atomic(&full_path, bytes)?;
    Ok(format!(".vibec/issues/{id}.uat/{file_name}"))
}
