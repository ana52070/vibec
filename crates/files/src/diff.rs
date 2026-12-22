use crate::{git, path, text, Row};
use similar::{ChangeTag, TextDiff};
use std::fs;
use std::path::Path;
use vibec_lang::tr;

const CONTEXT_LINES: usize = 4;
const MAX_DIFF_ROWS: usize = 4000;

pub fn diff(
    root: &Path,
    rel_raw: &str,
    base: Option<&str>,
    head: Option<&str>,
) -> Result<Vec<Row>, String> {
    let rel = path::validate_rel_path(rel_raw)?;
    let (old_bytes, new_bytes) = match (base, head) {
        (None, None) => {
            let old = if git::has_head(root) {
                git::git_show_blob(root, "HEAD", &rel)?
            } else {
                None
            };
            let new = read_worktree_bytes(root, &rel)?;
            (old, new)
        }
        (Some(b), Some(h)) => {
            if !b.is_empty() {
                git::validate_hash(b)?;
            }
            git::validate_hash(h)?;
            let old = if b.is_empty() {
                None
            } else {
                git::git_show_blob(root, b, &rel)?
            };
            let new = git::git_show_blob(root, h, &rel)?;
            (old, new)
        }
        (Some(b), None) => {
            if !b.is_empty() {
                git::validate_hash(b)?;
            }
            let old = if b.is_empty() {
                None
            } else {
                git::git_show_blob(root, b, &rel)?
            };
            let new = read_worktree_bytes(root, &rel)?;
            (old, new)
        }
        (None, Some(_)) => {
            return Err(tr!(
                "只传了 head 没有传 base，无法比较差异",
                "Cannot diff: head was given without base"
            ));
        }
    };

    let old_b = old_bytes.as_deref().unwrap_or(&[]);
    let new_b = new_bytes.as_deref().unwrap_or(&[]);
    if old_b == new_b {
        return Ok(Vec::new());
    }
    if old_b.contains(&0) || new_b.contains(&0) {
        return Ok(vec![Row(
            "@".to_string(),
            None,
            tr!("二进制文件有改动", "Binary file changed"),
        )]);
    }

    let old_text = text::decode_for_diff(old_b);
    let new_text = text::decode_for_diff(new_b);
    let old_lines = split_lines(&old_text);
    let new_lines = split_lines(&new_text);

    let diff = TextDiff::from_slices(&old_lines, &new_lines);
    let mut rows = Vec::new();
    let mut prev_new_end = 0usize;
    let mut prev_old_end = 0usize;

    for group in diff.grouped_ops(CONTEXT_LINES) {
        let Some(first) = group.first() else {
            continue;
        };
        let old_start = first.old_range().start;
        let new_start = first.new_range().start;
        if old_start > prev_old_end || new_start > prev_new_end {
            let skipped = (new_start.saturating_sub(prev_new_end))
                .max(old_start.saturating_sub(prev_old_end));
            rows.push(Row(
                "@".to_string(),
                None,
                tr!("… 跳过 {skipped} 行 …", "… {skipped} lines skipped …"),
            ));
        }

        let mut new_no = new_start + 1;
        for op in &group {
            for change in diff.iter_changes(op) {
                let line_text = change.value().to_string();
                match change.tag() {
                    ChangeTag::Equal => {
                        rows.push(Row(" ".to_string(), Some(new_no), line_text));
                        new_no += 1;
                    }
                    ChangeTag::Insert => {
                        rows.push(Row("+".to_string(), Some(new_no), line_text));
                        new_no += 1;
                    }
                    ChangeTag::Delete => {
                        rows.push(Row("-".to_string(), None, line_text));
                    }
                }
            }
            prev_old_end = op.old_range().end;
            prev_new_end = op.new_range().end;
        }
    }

    if rows.len() > MAX_DIFF_ROWS {
        let total = rows.len();
        rows.truncate(MAX_DIFF_ROWS);
        rows.push(Row(
            "@".to_string(),
            None,
            tr!(
                "差异超过 {MAX_DIFF_ROWS} 行，已截断（共 {total} 行）",
                "Diff exceeded {MAX_DIFF_ROWS} lines and was truncated ({total} total)"
            ),
        ));
    }

    Ok(rows)
}

fn read_worktree_bytes(root: &Path, rel: &str) -> Result<Option<Vec<u8>>, String> {
    let full = path::resolve_safe_dir_file(root, rel)?;
    match fs::symlink_metadata(&full) {
        Ok(m) if m.is_dir() => Ok(None),
        Ok(_) => fs::read(&full)
            .map(Some)
            .map_err(|e| tr!("读取文件失败（{rel}）：{e}", "Could not read {rel}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(tr!(
            "检查文件失败（{rel}）：{e}",
            "Could not inspect {rel}: {e}"
        )),
    }
}

fn split_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    let trimmed = s.strip_suffix('\n').unwrap_or(s);
    if trimmed.is_empty() {
        return vec![""];
    }
    trimmed.split('\n').collect()
}
