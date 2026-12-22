use super::hunks::split_diff_lines;
use super::{has_any_ext, slice_items, slice_lines, FileWork, HunkMeta};
use crate::scan;
use std::collections::HashMap;

// ---------- skip 判断：space / comment / include / moved ----------

pub(super) fn is_indent_sensitive(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    has_any_ext(
        &lower,
        &[".py", ".pyw", ".pyi", ".yaml", ".yml", ".mk", ".mak"],
    ) || matches!(base, "makefile" | "gnumakefile")
}

pub(super) fn is_strict_indent_text(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    has_any_ext(&lower, &[".yaml", ".yml", ".mk", ".mak"])
        || matches!(base, "makefile" | "gnumakefile")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn is_skip_space(
    file: &str,
    old_lines: &[&str],
    new_lines: &[&str],
    meta: &HunkMeta,
    old_non_code: &[(usize, usize)],
    new_non_code: &[(usize, usize)],
    old_starts: &[usize],
    new_starts: &[usize],
) -> bool {
    let old_slice = slice_lines(old_lines, meta.old_start_idx, meta.old_len);
    let new_slice = slice_lines(new_lines, meta.new_start_idx, meta.new_len);

    // 若增删段落在多行字符串内部，绝不判为空白。
    if overlaps_multiline_string(
        old_slice,
        old_lines,
        meta.old_start_idx,
        old_non_code,
        old_starts,
    ) || overlaps_multiline_string(
        new_slice,
        new_lines,
        meta.new_start_idx,
        new_non_code,
        new_starts,
    ) {
        return false;
    }

    if is_indent_sensitive(file) {
        let old_nb: Vec<&str> = old_slice
            .iter()
            .copied()
            .filter(|l| !l.trim().is_empty())
            .collect();
        let new_nb: Vec<&str> = new_slice
            .iter()
            .copied()
            .filter(|l| !l.trim().is_empty())
            .collect();
        if old_nb.len() != new_nb.len() {
            return false;
        }
        let strict = is_strict_indent_text(file);
        for (o, n) in old_nb.iter().zip(new_nb.iter()) {
            if leading_ws(o) != leading_ws(n) {
                return false;
            }
            if strict {
                if o.trim_end() != n.trim_end() {
                    return false;
                }
            } else if ws_insensitive_tokens(o, file) != ws_insensitive_tokens(n, file) {
                return false;
            }
        }
        return true;
    }

    let old_toks = ws_insensitive_tokens(&old_slice.join("\n"), file);
    let new_toks = ws_insensitive_tokens(&new_slice.join("\n"), file);
    old_toks == new_toks
}

pub(super) fn overlaps_multiline_string(
    slice: &[&str],
    all_lines: &[&str],
    start_idx: usize,
    non_code: &[(usize, usize)],
    starts: &[usize],
) -> bool {
    if slice.is_empty() || non_code.is_empty() {
        return false;
    }
    let Some(&range_start) = starts.get(start_idx) else {
        return false;
    };
    let end_idx = start_idx + slice.len();
    let range_end = starts.get(end_idx).copied().unwrap_or_else(|| {
        all_lines.last().map_or(range_start, |l| {
            starts.last().copied().unwrap_or(0) + l.len()
        })
    });
    // 跳过仅位于单行内的注释，若存在跨行非代码区间覆盖了该行且不是注释行则保守拒绝。
    let sp = non_code.partition_point(|&(_, e)| e <= range_start);
    for &(s, e) in &non_code[sp..] {
        if s >= range_end {
            break;
        }
        // 只检查真正跨行的区间（例如三引号字符串、raw string、模板字符串）。
        if scan::line_of_offset(starts, s) < scan::line_of_offset(starts, e.saturating_sub(1)) {
            return true;
        }
    }
    false
}

pub(super) fn leading_ws(s: &str) -> &str {
    let idx = s
        .bytes()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(s.len());
    &s[..idx]
}

pub(super) fn is_op_char(b: u8) -> bool {
    matches!(
        b,
        b'=' | b'!'
            | b'<'
            | b'>'
            | b'&'
            | b'|'
            | b':'
            | b'-'
            | b'+'
            | b'*'
            | b'/'
            | b'%'
            | b'^'
            | b'~'
    )
}

/// 忽略字符串外的空白，同时保留标识符边界、字符串原样和相邻运算符边界。
pub(super) fn ws_insensitive_tokens(text: &str, file: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let lower = file.to_ascii_lowercase();
    let is_py = has_any_ext(&lower, &[".py", ".pyw", ".pyi"]);
    let mut toks = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let st = i;
            if is_py
                && (b == b'"' || b == b'\'')
                && bytes.get(i + 1) == Some(&b)
                && bytes.get(i + 2) == Some(&b)
            {
                i += 3;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                    } else if bytes[i] == b
                        && bytes.get(i + 1) == Some(&b)
                        && bytes.get(i + 2) == Some(&b)
                    {
                        i += 3;
                        break;
                    } else {
                        i += 1;
                    }
                }
                toks.push(text[st..i].to_string());
                continue;
            }
            // C++14 数字分隔符如 `1'000`
            if b == b'\'' && i > 0 && scan::is_ident_cont(bytes[i - 1]) {
                toks.push("'".to_string());
                i += 1;
                continue;
            }
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            toks.push(text[st..i].to_string());
            continue;
        }
        if scan::is_ident_cont(b) || b >= 0x80 {
            let st = i;
            i += 1;
            while i < bytes.len() && (scan::is_ident_cont(bytes[i]) || bytes[i] >= 0x80) {
                i += 1;
            }
            toks.push(text[st..i].to_string());
            continue;
        }
        if is_op_char(b) {
            let st = i;
            i += 1;
            while i < bytes.len() && is_op_char(bytes[i]) {
                i += 1;
            }
            toks.push(text[st..i].to_string());
            continue;
        }
        toks.push(text[i..i + 1].to_string());
        i += 1;
    }
    toks
}

pub(super) fn is_skip_comment(
    old_comments: Option<&[scan::LineCommentInfo]>,
    new_comments: Option<&[scan::LineCommentInfo]>,
    meta: &HunkMeta,
) -> bool {
    let (Some(oc), Some(nc)) = (old_comments, new_comments) else {
        return false;
    };

    let old_slice = slice_items(oc, meta.old_start_idx, meta.old_len);
    let new_slice = slice_items(nc, meta.new_start_idx, meta.new_len);

    // 块注释退出状态必须一致，避免改动 `/*` 或 `<!--` 影响后续代码。
    let old_exit = if !old_slice.is_empty() {
        old_slice.last().unwrap().exit_block_comment
    } else if meta.old_start_idx > 0 {
        oc.get(meta.old_start_idx - 1)
            .is_some_and(|l| l.exit_block_comment)
    } else {
        false
    };
    let new_exit = if !new_slice.is_empty() {
        new_slice.last().unwrap().exit_block_comment
    } else if meta.new_start_idx > 0 {
        nc.get(meta.new_start_idx - 1)
            .is_some_and(|l| l.exit_block_comment)
    } else {
        false
    };
    if old_exit != new_exit {
        return false;
    }

    let mut any_comment = false;
    for info in old_slice.iter().chain(new_slice.iter()) {
        if info.has_comment {
            any_comment = true;
            for c in &info.comments {
                if is_directive_comment(c) {
                    return false;
                }
            }
        }
    }
    if !any_comment {
        return false;
    }

    // 情况 1：增删每一行都是注释或空行。
    if old_slice.iter().all(|l| !l.has_code) && new_slice.iter().all(|l| !l.has_code) {
        return true;
    }

    // 情况 2：去掉纯注释/空行后，每行代码（去注释并 trim_end）完全一致。
    let old_code: Vec<&str> = old_slice
        .iter()
        .filter(|l| l.has_code)
        .map(|l| l.code.trim_end())
        .collect();
    let new_code: Vec<&str> = new_slice
        .iter()
        .filter(|l| l.has_code)
        .map(|l| l.code.trim_end())
        .collect();
    !old_code.is_empty() && old_code == new_code
}

pub(super) fn is_directive_comment(comment: &str) -> bool {
    let trimmed = comment.trim_start();
    if trimmed.starts_with("//go:") || trimmed.starts_with("#!/") {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const DIRECTIVES: &[&str] = &[
        "nolint",
        "nolintnextline",
        "nolintbegin",
        "nolintend",
        "#pragma",
        "pragma:",
        "fallthrough",
        "clang-format",
        "clang-tidy",
        "cppcheck-suppress",
        "iwyu",
        "type:",
        "noqa",
        "pylint:",
        "mypy:",
        "pyright:",
        "flake8:",
        "fmt:",
        "coding:",
        "coding=",
        "-*-",
        "+build",
        "@ts-ignore",
        "@ts-expect-error",
        "@ts-nocheck",
        "@ts-check",
        "eslint-disable",
        "eslint-enable",
        "prettier-ignore",
        "istanbul ignore",
        "v8 ignore",
        "c8 ignore",
        "#__pure__",
        "@__pure__",
    ];
    DIRECTIVES.iter().any(|d| lower.contains(d))
}

pub(super) fn is_skip_include(
    file: &str,
    old_lines: &[&str],
    new_lines: &[&str],
    meta: &HunkMeta,
    old_comments: Option<&[scan::LineCommentInfo]>,
    new_comments: Option<&[scan::LineCommentInfo]>,
) -> bool {
    let old_slice = slice_lines(old_lines, meta.old_start_idx, meta.old_len);
    let new_slice = slice_lines(new_lines, meta.new_start_idx, meta.new_len);
    let lower = file.to_ascii_lowercase();

    let clean_side = |slice: &[&str],
                      comments: Option<&[scan::LineCommentInfo]>,
                      start_idx: usize|
     -> Option<Vec<String>> {
        let mut out = Vec::new();
        for (k, raw) in slice.iter().enumerate() {
            if let Some(cs) = comments {
                if let Some(info) = cs.get(start_idx + k) {
                    if info.comments.iter().any(|c| is_directive_comment(c)) {
                        return None;
                    }
                    let t = info.code.trim();
                    if !t.is_empty() {
                        out.push(t.to_string());
                    } else if raw.trim().is_empty() {
                        continue;
                    }
                    continue;
                }
            }
            let t = raw.trim();
            if !t.is_empty() {
                out.push(t.to_string());
            }
        }
        Some(out)
    };

    let (Some(old_clean), Some(new_clean)) = (
        clean_side(old_slice, old_comments, meta.old_start_idx),
        clean_side(new_slice, new_comments, meta.new_start_idx),
    ) else {
        return false;
    };

    if old_clean.is_empty() && new_clean.is_empty() {
        return false;
    }

    let check_side = |lines: &[String], full_lines: &[&str], start_idx: usize| -> bool {
        if lines.is_empty() {
            return true;
        }
        if has_any_ext(
            &lower,
            &[
                ".c", ".h", ".cc", ".hh", ".cpp", ".hpp", ".cxx", ".hxx", ".inl", ".ipp", ".m",
                ".mm",
            ],
        ) {
            lines.iter().all(|l| is_cpp_include_line(l))
        } else if has_any_ext(&lower, &[".py", ".pyw", ".pyi"]) {
            // 需确认无前导缩进，排除局部 import。
            let side_slice = slice_lines(
                full_lines,
                start_idx,
                if std::ptr::eq(full_lines, old_lines) {
                    meta.old_len
                } else {
                    meta.new_len
                },
            );
            if side_slice.iter().any(|raw| {
                !raw.trim().is_empty()
                    && !raw.trim_start().starts_with('#')
                    && !leading_ws(raw).is_empty()
            }) {
                return false;
            }
            is_python_import_lines(lines)
        } else if has_any_ext(
            &lower,
            &[".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".mts", ".cts"],
        ) {
            is_js_import_lines(lines)
        } else if lower.ends_with(".rs") {
            lines.iter().all(|l| is_rust_use_line(l))
        } else if lower.ends_with(".go") {
            is_go_import_lines(lines, full_lines, start_idx)
        } else if has_any_ext(&lower, &[".java", ".kt", ".kts", ".swift", ".dart"]) {
            lines.iter().all(|l| is_simple_import_line(l))
        } else {
            false
        }
    };

    check_side(&old_clean, old_lines, meta.old_start_idx)
        && check_side(&new_clean, new_lines, meta.new_start_idx)
}

pub(super) fn is_cpp_include_line(line: &str) -> bool {
    if line.ends_with('\\') {
        return false;
    }
    let Some(rest) = line.strip_prefix('#') else {
        return false;
    };
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix("include") else {
        return false;
    };
    if !rest.starts_with(|c: char| c.is_ascii_whitespace() || c == '<' || c == '"') {
        return false;
    }
    let arg = rest.trim();
    if let Some(inner) = arg.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
        return !inner.is_empty() && !inner.contains('<') && !inner.contains('>');
    }
    if let Some(inner) = arg.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return !inner.is_empty() && !inner.contains('"');
    }
    false
}

pub(super) fn is_python_import_lines(lines: &[String]) -> bool {
    let mut in_paren = false;
    for l in lines {
        if in_paren {
            if l.contains('*') || l.contains(';') {
                return false;
            }
            if l.contains(')') {
                let Some(before_close) = l.split(')').next() else {
                    return false;
                };
                if !l[before_close.len() + 1..].trim().is_empty() {
                    return false;
                }
                in_paren = false;
            }
            continue;
        }
        if l.contains(';') {
            return false;
        }
        if let Some(rest) = l.strip_prefix("import ") {
            if rest.trim().is_empty() || rest.contains('*') || rest.contains('(') {
                return false;
            }
        } else if let Some(rest) = l.strip_prefix("from ") {
            let Some((_, after_import)) = rest.split_once(" import ") else {
                return false;
            };
            let target = after_import.trim();
            if target.is_empty() || target.contains('*') {
                return false;
            }
            if target.contains('(') {
                if !target.contains(')') {
                    in_paren = true;
                } else if !target.ends_with(')') {
                    return false;
                }
            }
        } else {
            return false;
        }
    }
    !in_paren
}

pub(super) fn is_js_import_lines(lines: &[String]) -> bool {
    for l in lines {
        if !l.starts_with("import ") && !l.starts_with("import{") && !l.starts_with("import*") {
            return false;
        }
        // 拒绝动态 import() 和无 from 的副作用导入。
        if l.starts_with("import(") || l.contains("import(") {
            return false;
        }
        let body = l.strip_suffix(';').unwrap_or(l).trim();
        let Some((_, source)) = body.rsplit_once(" from ") else {
            return false;
        };
        let src = source.trim();
        let valid_q = (src.starts_with('\'') && src.ends_with('\'') && src.len() >= 3)
            || (src.starts_with('"') && src.ends_with('"') && src.len() >= 3);
        if !valid_q {
            return false;
        }
    }
    true
}

pub(super) fn is_rust_use_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("use ") else {
        return false;
    };
    !rest.contains('*') && rest.ends_with(';') && !rest.trim().is_empty()
}

pub(super) fn is_go_import_lines(lines: &[String], full_lines: &[&str], start_idx: usize) -> bool {
    let in_import_block = {
        let mut inside = false;
        for &raw in &full_lines[..start_idx.min(full_lines.len())] {
            let t = raw.trim();
            if t.starts_with("import (") || t == "import(" {
                inside = true;
            } else if inside && t.starts_with(')') {
                inside = false;
            }
        }
        inside
    };

    let check_spec = |spec: &str| -> bool {
        let s = spec.trim();
        if s.is_empty() {
            return false;
        }
        if s.starts_with('"') && s.ends_with('"') && s.len() >= 3 {
            return !s[1..s.len() - 1].contains('"');
        }
        let mut parts = s.split_whitespace();
        let (Some(alias), Some(pkg), None) = (parts.next(), parts.next(), parts.next()) else {
            return false;
        };
        if alias == "_" || alias == "." {
            return false;
        }
        pkg.starts_with('"') && pkg.ends_with('"') && pkg.len() >= 3
    };

    let mut local_block = in_import_block;
    for l in lines {
        if local_block {
            if l == ")" {
                local_block = false;
                continue;
            }
            if !check_spec(l) {
                return false;
            }
            continue;
        }
        if l == "import (" || l == "import(" {
            local_block = true;
            continue;
        }
        if let Some(rest) = l.strip_prefix("import ") {
            if !check_spec(rest) {
                return false;
            }
        } else {
            return false;
        }
    }
    true
}

pub(super) fn is_simple_import_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("import ") else {
        return false;
    };
    let rest = rest.strip_suffix(';').unwrap_or(rest).trim();
    !rest.is_empty() && !rest.contains('*') && !rest.contains(';')
}

pub(super) fn moved_signature(lines: &[&str], indent_sensitive: bool) -> Option<String> {
    let mut non_empty = Vec::new();
    for &raw in lines {
        if !raw.trim().is_empty() {
            non_empty.push(raw);
        }
    }
    if non_empty.len() < 3 {
        return None;
    }
    let mut sig = String::new();
    let base_indent = indent_cols(leading_ws(non_empty[0]));
    for (idx, &raw) in non_empty.iter().enumerate() {
        if idx > 0 {
            sig.push('\n');
        }
        if indent_sensitive {
            let delta = indent_cols(leading_ws(raw)) as isize - base_indent as isize;
            sig.push_str(&format!("{delta}:"));
        }
        sig.push_str(raw.trim());
    }
    Some(sig)
}

pub(super) fn indent_cols(ws: &str) -> usize {
    let mut cols = 0usize;
    for b in ws.bytes() {
        match b {
            b' ' => cols += 1,
            b'\t' => cols += 8 - (cols % 8),
            _ => break,
        }
    }
    cols
}

pub(super) fn detect_moved_hunks(works: &mut [FileWork]) {
    struct Cand {
        file_idx: usize,
        hunk_idx: usize,
        sig: String,
        from_line: usize,
    }
    let mut dels = Vec::new();
    let mut adds = Vec::new();

    for (fi, w) in works.iter().enumerate() {
        if w.is_binary_or_sub {
            continue;
        }
        let indent_sens = is_indent_sensitive(&w.display_path);
        let old_lines = split_diff_lines(&w.old_text);
        let new_lines = split_diff_lines(&w.new_text);
        for (hi, (h, m)) in w.hunks.iter().zip(w.hunk_metas.iter()).enumerate() {
            if !h.skip.is_empty() {
                continue;
            }
            if h.old[1] > 0 && h.new[1] == 0 {
                let slice = slice_lines(&old_lines, m.old_start_idx, m.old_len);
                if let Some(sig) = moved_signature(slice, indent_sens) {
                    dels.push(Cand {
                        file_idx: fi,
                        hunk_idx: hi,
                        sig,
                        from_line: h.old[0],
                    });
                }
            } else if h.old[1] == 0 && h.new[1] > 0 {
                let slice = slice_lines(&new_lines, m.new_start_idx, m.new_len);
                if let Some(sig) = moved_signature(slice, indent_sens) {
                    adds.push(Cand {
                        file_idx: fi,
                        hunk_idx: hi,
                        sig,
                        from_line: 0,
                    });
                }
            }
        }
    }

    if dels.is_empty() || adds.is_empty() {
        return;
    }

    let mut add_used = vec![false; adds.len()];
    let mut del_used = vec![false; dels.len()];

    // 先按 (file_idx, sig) 做同文件一对一配对。
    let mut same_map: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
    for (ai, a) in adds.iter().enumerate() {
        same_map
            .entry((a.file_idx, a.sig.as_str()))
            .or_default()
            .push(ai);
    }
    let mut same_cursor: HashMap<(usize, &str), usize> = HashMap::new();
    for (di, d) in dels.iter().enumerate() {
        let key = (d.file_idx, d.sig.as_str());
        if let Some(list) = same_map.get(&key) {
            let cur = same_cursor.entry(key).or_insert(0);
            if *cur < list.len() {
                let ai = list[*cur];
                *cur += 1;
                del_used[di] = true;
                add_used[ai] = true;
                let from = d.from_line;
                works[d.file_idx].hunks[d.hunk_idx].skip = "moved".to_string();
                works[d.file_idx].hunks[d.hunk_idx].from = from;
                works[adds[ai].file_idx].hunks[adds[ai].hunk_idx].skip = "moved".to_string();
                works[adds[ai].file_idx].hunks[adds[ai].hunk_idx].from = from;
            }
        }
    }

    // 再做跨文件一对一配对。
    let mut cross_map: HashMap<&str, Vec<usize>> = HashMap::new();
    for (ai, a) in adds.iter().enumerate() {
        if !add_used[ai] {
            cross_map.entry(a.sig.as_str()).or_default().push(ai);
        }
    }
    let mut cross_cursor: HashMap<&str, usize> = HashMap::new();
    for (di, d) in dels.iter().enumerate() {
        if del_used[di] {
            continue;
        }
        if let Some(list) = cross_map.get(d.sig.as_str()) {
            let cur = cross_cursor.entry(d.sig.as_str()).or_insert(0);
            if *cur < list.len() {
                let ai = list[*cur];
                *cur += 1;
                let from = d.from_line;
                works[d.file_idx].hunks[d.hunk_idx].skip = "moved".to_string();
                works[d.file_idx].hunks[d.hunk_idx].from = from;
                works[adds[ai].file_idx].hunks[adds[ai].hunk_idx].skip = "moved".to_string();
                works[adds[ai].file_idx].hunks[adds[ai].hunk_idx].from = from;
            }
        }
    }
}
