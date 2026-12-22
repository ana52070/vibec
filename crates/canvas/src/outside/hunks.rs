use super::{CanvasFunc, CanvasMap, HunkMeta, OutHunk, OutsideNote, CONTEXT_LINES, MAX_DIFF_ROWS};
use crate::scan;
use similar::{ChangeTag, TextDiff};

// ---------- 与 vibec_files::diff 100% 对齐的解码和切段 ----------

pub(super) fn decode_for_diff(bytes: &[u8]) -> String {
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = match std::str::from_utf8(body) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (cow, had_errors) = encoding_rs::GBK.decode_without_bom_handling(body);
            if !had_errors {
                cow.into_owned()
            } else {
                String::from_utf8_lossy(body).into_owned()
            }
        }
    };
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    }
}

pub(super) fn split_diff_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    let trimmed = s.strip_suffix('\n').unwrap_or(s);
    if trimmed.is_empty() {
        return vec![""];
    }
    trimmed.split('\n').collect()
}

pub(super) fn build_hunks_matching_files_diff(
    old_lines: &[&str],
    new_lines: &[&str],
) -> (Vec<OutHunk>, Vec<HunkMeta>) {
    let diff = TextDiff::from_slices(old_lines, new_lines);
    let mut hunks = Vec::new();
    let mut metas = Vec::new();
    let mut row_count = 0usize;
    let mut prev_old_end = 0usize;
    let mut prev_new_end = 0usize;

    let mut cur_old_start: Option<usize> = None;
    let mut cur_old_anchor = 0usize;
    let mut cur_old_count = 0usize;
    let mut cur_new_start: Option<usize> = None;
    let mut cur_new_anchor = 0usize;
    let mut cur_new_count = 0usize;
    let mut cur_old_idx = 0usize;
    let mut cur_new_idx = 0usize;

    let flush = |hunks: &mut Vec<OutHunk>,
                 metas: &mut Vec<HunkMeta>,
                 old_start: &mut Option<usize>,
                 old_anchor: usize,
                 old_count: &mut usize,
                 new_start: &mut Option<usize>,
                 new_anchor: usize,
                 new_count: &mut usize,
                 old_idx: usize,
                 new_idx: usize| {
        if *old_count == 0 && *new_count == 0 {
            return;
        }
        let os = old_start.take().unwrap_or(old_anchor);
        let ns = new_start.take().unwrap_or(new_anchor);
        hunks.push(OutHunk {
            old: [os, *old_count],
            new: [ns, *new_count],
            inside: String::new(),
            func: String::new(),
            skip: String::new(),
            from: 0,
            say: Vec::new(),
        });
        metas.push(HunkMeta {
            old_start_idx: old_idx,
            old_len: *old_count,
            new_start_idx: new_idx,
            new_len: *new_count,
        });
        *old_count = 0;
        *new_count = 0;
    };

    'outer: for group in diff.grouped_ops(CONTEXT_LINES) {
        let Some(first) = group.first() else {
            continue;
        };
        let old_start = first.old_range().start;
        let new_start = first.new_range().start;
        if old_start > prev_old_end || new_start > prev_new_end {
            flush(
                &mut hunks,
                &mut metas,
                &mut cur_old_start,
                cur_old_anchor,
                &mut cur_old_count,
                &mut cur_new_start,
                cur_new_anchor,
                &mut cur_new_count,
                cur_old_idx,
                cur_new_idx,
            );
            row_count += 1;
            if row_count >= MAX_DIFF_ROWS {
                break 'outer;
            }
        }

        let mut old_no = old_start + 1;
        let mut new_no = new_start + 1;
        let mut last_old = old_start;
        let mut last_new = new_start;

        for op in &group {
            for change in diff.iter_changes(op) {
                match change.tag() {
                    ChangeTag::Equal => {
                        flush(
                            &mut hunks,
                            &mut metas,
                            &mut cur_old_start,
                            cur_old_anchor,
                            &mut cur_old_count,
                            &mut cur_new_start,
                            cur_new_anchor,
                            &mut cur_new_count,
                            cur_old_idx,
                            cur_new_idx,
                        );
                        last_old = old_no;
                        last_new = new_no;
                        old_no += 1;
                        new_no += 1;
                    }
                    ChangeTag::Delete => {
                        if cur_old_count == 0 && cur_new_count == 0 {
                            cur_old_anchor = last_old;
                            cur_new_anchor = last_new;
                            cur_old_idx = old_no - 1;
                            cur_new_idx = new_no - 1;
                        }
                        if cur_old_start.is_none() {
                            cur_old_start = Some(old_no);
                            cur_old_idx = old_no - 1;
                        }
                        cur_old_count += 1;
                        last_old = old_no;
                        old_no += 1;
                    }
                    ChangeTag::Insert => {
                        if cur_old_count == 0 && cur_new_count == 0 {
                            cur_old_anchor = last_old;
                            cur_new_anchor = last_new;
                            cur_old_idx = old_no - 1;
                            cur_new_idx = new_no - 1;
                        }
                        if cur_new_start.is_none() {
                            cur_new_start = Some(new_no);
                            cur_new_idx = new_no - 1;
                        }
                        cur_new_count += 1;
                        last_new = new_no;
                        new_no += 1;
                    }
                }
                row_count += 1;
                if row_count >= MAX_DIFF_ROWS {
                    break 'outer;
                }
            }
            prev_old_end = op.old_range().end;
            prev_new_end = op.new_range().end;
        }
    }

    flush(
        &mut hunks,
        &mut metas,
        &mut cur_old_start,
        cur_old_anchor,
        &mut cur_old_count,
        &mut cur_new_start,
        cur_new_anchor,
        &mut cur_new_count,
        cur_old_idx,
        cur_new_idx,
    );
    (hunks, metas)
}

// ---------- inside / func 判定 ----------

pub(super) fn detect_inside(
    h: &OutHunk,
    old_path: &str,
    new_path: &str,
    old_alive: &CanvasMap,
    head_canvas: &CanvasMap,
) -> String {
    let contains = |f: &CanvasFunc, range: [usize; 2]| -> bool {
        let start = range[0];
        let end = range[0] + range[1] - 1;
        start >= f.start_line && end < f.end_line_excl
    };

    if h.new[1] > 0 {
        let Some(new_fns) = head_canvas.get(new_path) else {
            return String::new();
        };
        for nf in new_fns {
            if !contains(nf, h.new) {
                continue;
            }
            if h.old[1] > 0 {
                let ok_old = old_alive.get(old_path).is_some_and(|list| {
                    list.iter().any(|of| of.id == nf.id && contains(of, h.old))
                });
                if !ok_old {
                    continue;
                }
            }
            return nf.id.clone();
        }
        String::new()
    } else if h.old[1] > 0 {
        let Some(old_fns) = old_alive.get(old_path) else {
            return String::new();
        };
        for of in old_fns {
            if contains(of, h.old) {
                return of.id.clone();
            }
        }
        String::new()
    } else {
        String::new()
    }
}

pub(super) fn find_best_item(
    items: &[scan::CodeItem],
    start: usize,
    end: usize,
) -> Option<&scan::CodeItem> {
    // 1. 优先完全包含，选最内层（跨度最小，同跨度 Func 优先）。
    let contained = items
        .iter()
        .filter(|it| it.start_line <= start && end <= it.end_line)
        .min_by_key(|it| {
            (
                it.end_line.saturating_sub(it.start_line),
                if it.kind == scan::ItemKind::Func {
                    0
                } else {
                    1
                },
                std::cmp::Reverse(it.start_line),
            )
        });
    if contained.is_some() {
        return contained;
    }
    // 2. 退回首个有交集的条目（Func 优先）。
    items
        .iter()
        .filter(|it| it.start_line <= end && start <= it.end_line)
        .min_by_key(|it| {
            (
                if it.kind == scan::ItemKind::Func {
                    0
                } else {
                    1
                },
                it.end_line.saturating_sub(it.start_line),
                it.start_line,
            )
        })
}

pub(super) fn detect_hunk_func(
    h: &OutHunk,
    old_items: &[scan::CodeItem],
    new_items: &[scan::CodeItem],
    is_renamed: bool,
) -> String {
    if h.new[1] > 0 {
        let s = h.new[0];
        let e = s + h.new[1] - 1;
        if let Some(it) = find_best_item(new_items, s, e) {
            return it.name.clone();
        }
    }
    if h.old[1] > 0 && !is_renamed {
        let s = h.old[0];
        let e = s + h.old[1] - 1;
        if let Some(it) = find_best_item(old_items, s, e) {
            return it.name.clone();
        }
    }
    if h.new[0] > 0 {
        if let Some(it) = find_best_item(new_items, h.new[0], h.new[0]) {
            return it.name.clone();
        }
    }
    String::new()
}

// ---------- 批注锚点落点 ----------

pub(super) fn match_notes_to_hunks(
    notes: &[OutsideNote],
    old_text: &str,
    new_text: &str,
    old_lines: &[&str],
    new_lines: &[&str],
    hunks: &mut [OutHunk],
    unmatched: &mut Vec<OutsideNote>,
) {
    let new_starts = scan::line_starts(new_text.as_bytes());
    let old_starts = scan::line_starts(old_text.as_bytes());

    for note in notes {
        let m_norm = if note.m.contains('\r') {
            note.m.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            note.m.clone()
        };
        let needle = m_norm.trim();
        if needle.is_empty() {
            unmatched.push(note.clone());
            continue;
        }

        if let Some(hi) = find_hunk_for_needle(new_text, &new_starts, needle, hunks, true)
            .or_else(|| find_hunk_for_needle(old_text, &old_starts, needle, hunks, false))
            .or_else(|| {
                if needle.contains('\n') {
                    find_hunk_multiline_trimmed(new_lines, needle, hunks, true)
                        .or_else(|| find_hunk_multiline_trimmed(old_lines, needle, hunks, false))
                } else {
                    None
                }
            })
        {
            hunks[hi].say.push(note.say.clone());
        } else {
            unmatched.push(note.clone());
        }
    }
}

pub(super) fn find_hunk_for_needle(
    text: &str,
    starts: &[usize],
    needle: &str,
    hunks: &[OutHunk],
    is_new: bool,
) -> Option<usize> {
    if text.is_empty() {
        return None;
    }
    let mut from = 0usize;
    while from <= text.len() {
        let rel = text[from..].find(needle)?;
        let pos = from + rel;
        let end_pos = pos + needle.len();
        let s_line = scan::line_of_offset(starts, pos);
        let e_line = scan::line_of_offset(starts, end_pos.saturating_sub(1).max(pos));
        for (hi, h) in hunks.iter().enumerate() {
            let range = if is_new { h.new } else { h.old };
            if range[1] == 0 {
                continue;
            }
            let hs = range[0];
            let he = range[0] + range[1] - 1;
            if s_line <= he && e_line >= hs {
                return Some(hi);
            }
        }
        let step = text[pos..].chars().next().map_or(1, char::len_utf8);
        from = pos + step;
    }
    None
}

pub(super) fn find_hunk_multiline_trimmed(
    lines: &[&str],
    needle: &str,
    hunks: &[OutHunk],
    is_new: bool,
) -> Option<usize> {
    let want: Vec<&str> = needle.split('\n').map(str::trim).collect();
    if want.is_empty() || lines.len() < want.len() {
        return None;
    }
    for i in 0..=lines.len() - want.len() {
        if (0..want.len()).all(|k| lines[i + k].trim() == want[k]) {
            let s_line = i + 1;
            let e_line = i + want.len();
            for (hi, h) in hunks.iter().enumerate() {
                let range = if is_new { h.new } else { h.old };
                if range[1] == 0 {
                    continue;
                }
                let hs = range[0];
                let he = range[0] + range[1] - 1;
                if s_line <= he && e_line >= hs {
                    return Some(hi);
                }
            }
        }
    }
    None
}
