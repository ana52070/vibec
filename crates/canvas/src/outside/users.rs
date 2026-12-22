use super::hunks::{find_best_item, split_diff_lines};
use super::{
    is_code_file, CanvasMap, FileWork, FnTarget, OutFn, OutHunk, OutUser, COMMON_NAME_THRESHOLD,
    MAX_SCAN_FILE_BYTES, MAX_USERS,
};
use crate::{git, path, scan};
use similar::TextDiff;
use std::collections::{HashMap, HashSet};
use std::path::Path;

// ---------- fns 与 users ----------

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_out_fns(
    status: char,
    old_path: &str,
    new_path: &str,
    real_old_text: &str,
    new_text: &str,
    hunks: &[OutHunk],
    old_items: &[scan::CodeItem],
    new_items: &[scan::CodeItem],
    base_all_canvas: &CanvasMap,
    head_canvas: &CanvasMap,
) -> (Vec<OutFn>, Vec<FnTarget>) {
    // 计算变动行集合；改名文件基于真实旧文件对比，避免把未改函数全算成 new。
    let (added_lines, deleted_lines, del_anchors): (Vec<usize>, Vec<usize>, Vec<usize>) =
        if status == 'R' {
            let ol = split_diff_lines(real_old_text);
            let nl = split_diff_lines(new_text);
            let diff = TextDiff::from_slices(&ol, &nl);
            let mut adds = Vec::new();
            let mut dels = Vec::new();
            let mut anchors = Vec::new();
            for op in diff.ops() {
                if matches!(op, similar::DiffOp::Equal { .. }) {
                    continue;
                }
                let or = op.old_range();
                let nr = op.new_range();
                if !or.is_empty() {
                    for i in or.clone() {
                        dels.push(i + 1);
                    }
                    if nr.is_empty() {
                        anchors.push(nr.start);
                    }
                }
                if !nr.is_empty() {
                    for j in nr {
                        adds.push(j + 1);
                    }
                }
            }
            (adds, dels, anchors)
        } else {
            let mut adds = Vec::new();
            let mut dels = Vec::new();
            let mut anchors = Vec::new();
            for h in hunks {
                if h.new[1] > 0 {
                    for ln in h.new[0]..h.new[0] + h.new[1] {
                        adds.push(ln);
                    }
                }
                if h.old[1] > 0 {
                    for ln in h.old[0]..h.old[0] + h.old[1] {
                        dels.push(ln);
                    }
                    if h.new[1] == 0 {
                        anchors.push(h.new[0]);
                    }
                }
            }
            (adds, dels, anchors)
        };

    let on_canvas = |map: &CanvasMap, file: &str, it: &scan::CodeItem| -> bool {
        map.get(file).is_some_and(|list| {
            list.iter().any(|cf| {
                // 画布函数范围与扫描函数范围重叠且起始行一致或大部包含。
                cf.start_line == it.start_line
                    || (it.start_line >= cf.start_line && it.end_line < cf.end_line_excl)
                    || (cf.start_line >= it.start_line && cf.end_line_excl <= it.end_line + 1)
            })
        })
    };

    let old_fn_names: HashSet<&str> = old_items
        .iter()
        .filter(|it| it.kind == scan::ItemKind::Func)
        .map(|it| it.name.as_str())
        .collect();
    let new_fn_names: HashSet<&str> = new_items
        .iter()
        .filter(|it| it.kind == scan::ItemKind::Func)
        .map(|it| it.name.as_str())
        .collect();

    let mut out_fns = Vec::new();
    let mut targets = Vec::new();

    for it in new_items
        .iter()
        .filter(|it| it.kind == scan::ItemKind::Func)
    {
        if on_canvas(head_canvas, new_path, it) {
            continue;
        }
        let touched = added_lines
            .iter()
            .any(|&ln| ln >= it.start_line && ln <= it.end_line)
            || del_anchors
                .iter()
                .any(|&ln| ln >= it.start_line && ln < it.end_line);
        if !touched {
            continue;
        }
        let mark = if old_fn_names.contains(it.name.as_str()) {
            "chg"
        } else {
            "new"
        };
        let owner_class = it
            .name
            .rsplit_once("::")
            .map(|(c, _)| c.to_string())
            .or_else(|| it.name.rsplit_once('.').map(|(c, _)| c.to_string()));
        let idx = out_fns.len();
        out_fns.push(OutFn {
            name: it.name.clone(),
            line: it.start_line,
            mark: mark.to_string(),
            users: Vec::new(),
            more: 0,
        });
        targets.push(FnTarget {
            fn_idx: idx,
            short_name: it.short_name.clone(),
            owner_class,
            is_gone: false,
            def_start_byte: it.start_byte,
            def_sig_end_byte: it.sig_end_byte,
        });
    }

    for it in old_items
        .iter()
        .filter(|it| it.kind == scan::ItemKind::Func)
    {
        if new_fn_names.contains(it.name.as_str()) {
            continue;
        }
        if on_canvas(base_all_canvas, old_path, it) {
            continue;
        }
        let touched = deleted_lines
            .iter()
            .any(|&ln| ln >= it.start_line && ln <= it.end_line);
        if !touched {
            continue;
        }
        let owner_class = it
            .name
            .rsplit_once("::")
            .map(|(c, _)| c.to_string())
            .or_else(|| it.name.rsplit_once('.').map(|(c, _)| c.to_string()));
        let idx = out_fns.len();
        out_fns.push(OutFn {
            name: it.name.clone(),
            line: it.start_line,
            mark: "gone".to_string(),
            users: Vec::new(),
            more: 0,
        });
        targets.push(FnTarget {
            fn_idx: idx,
            short_name: it.short_name.clone(),
            owner_class,
            is_gone: true,
            def_start_byte: 0,
            def_sig_end_byte: 0,
        });
    }

    let mut order: Vec<usize> = (0..out_fns.len()).collect();
    order.sort_by_key(|&i| (out_fns[i].line, out_fns[i].name.clone(), i));
    let mut old_to_new = vec![0usize; out_fns.len()];
    let mut sorted_fns = Vec::with_capacity(out_fns.len());
    for (new_i, old_i) in order.into_iter().enumerate() {
        old_to_new[old_i] = new_i;
        sorted_fns.push(out_fns[old_i].clone());
    }
    for t in &mut targets {
        t.fn_idx = old_to_new[t.fn_idx];
    }

    (sorted_fns, targets)
}

pub(super) struct Occ {
    file_idx: usize,
    start: usize,
    end: usize,
    line: usize,
}

pub(super) struct HeadFileData {
    path: String,
    text: String,
    starts: Vec<usize>,
    items: Option<Vec<scan::CodeItem>>,
}

pub(super) fn populate_users(
    root: &Path,
    head_hash: &str,
    cached_blobs: &HashMap<String, Option<Vec<u8>>>,
    head_canvas: &CanvasMap,
    works: &mut [FileWork],
) -> Result<(), String> {
    let mut target_names: HashSet<String> = HashSet::new();
    for w in works.iter() {
        for t in &w.fn_targets {
            if !t.short_name.is_empty() && is_searchable_ident(&t.short_name) {
                target_names.insert(t.short_name.clone());
            }
        }
    }
    if target_names.is_empty() {
        return Ok(());
    }

    let tree_blobs = git::ls_tree_blobs(root, head_hash)?;
    let code_blobs: Vec<git::TreeBlob> = tree_blobs
        .into_iter()
        .filter(|b| is_code_file(&b.path.to_ascii_lowercase()))
        .collect();

    let mut missing_oids = Vec::new();
    for b in &code_blobs {
        if !cached_blobs.contains_key(&b.oid) {
            missing_oids.push(b.oid.clone());
        }
    }
    let extra_blobs = git::cat_file_batch(root, &missing_oids)?;

    let mut head_files: Vec<HeadFileData> = Vec::with_capacity(code_blobs.len());
    let mut occs_by_name: HashMap<String, Vec<Occ>> = HashMap::new();
    // 已在 works 里扫描过 items 的文件可以直接复用。
    let mut work_items_by_path: HashMap<&str, usize> = HashMap::new();
    for (wi, w) in works.iter().enumerate() {
        if !w.new_items.is_empty() {
            work_items_by_path.insert(&w.display_path, wi);
        }
    }

    for b in code_blobs {
        let bytes = cached_blobs
            .get(&b.oid)
            .or_else(|| extra_blobs.get(&b.oid))
            .and_then(|o| o.as_deref());
        let Some(bytes) = bytes else {
            continue;
        };
        if bytes.len() > MAX_SCAN_FILE_BYTES || bytes.contains(&0) {
            continue;
        }
        let text = scan::decode_text(bytes);
        // 大项目里绝大多数文件根本没提到这些名字，先用最便宜的办法筛掉。
        if !target_names.iter().any(|n| text.contains(n.as_str())) {
            continue;
        }
        let tbytes = text.as_bytes();
        let non_code = scan::non_code_spans(tbytes, &b.path);
        let starts = scan::line_starts(tbytes);

        let fi = head_files.len();
        let mut i = 0usize;
        let mut sp = 0usize;
        while i < tbytes.len() {
            while sp < non_code.len() && non_code[sp].1 <= i {
                sp += 1;
            }
            if sp < non_code.len() && non_code[sp].0 <= i && i < non_code[sp].1 {
                i = non_code[sp].1;
                continue;
            }
            if scan::is_ident_start(tbytes[i]) {
                let st = i;
                i += 1;
                while i < tbytes.len() && scan::is_ident_cont(tbytes[i]) {
                    i += 1;
                }
                let ident = &text[st..i];
                if target_names.contains(ident) {
                    occs_by_name
                        .entry(ident.to_string())
                        .or_default()
                        .push(Occ {
                            file_idx: fi,
                            start: st,
                            end: i,
                            line: scan::line_of_offset(&starts, st),
                        });
                }
                continue;
            }
            i += 1;
        }

        let reused_items = work_items_by_path
            .get(b.path.as_str())
            .map(|&wi| works[wi].new_items.clone());
        head_files.push(HeadFileData {
            path: b.path,
            text,
            starts,
            items: reused_items,
        });
    }

    for w in works.iter_mut() {
        for t in &w.fn_targets {
            if !is_searchable_ident(&t.short_name) {
                continue;
            }
            let Some(occs) = occs_by_name.get(&t.short_name) else {
                continue;
            };
            let mut valid: Vec<(bool, &Occ)> = Vec::new();
            for occ in occs {
                let hf = &head_files[occ.file_idx];
                // 跳过自身定义签名区间。
                if !t.is_gone
                    && hf.path == w.display_path
                    && occ.start >= t.def_start_byte
                    && occ.end <= t.def_sig_end_byte
                {
                    continue;
                }
                let Some(certain) = classify_call_occurrence(hf, occ, t) else {
                    continue;
                };
                valid.push((certain, occ));
            }

            let total_valid = valid.len();
            let chosen: Vec<&Occ> = if total_valid > COMMON_NAME_THRESHOLD {
                valid
                    .into_iter()
                    .filter(|(certain, _)| *certain)
                    .map(|(_, occ)| occ)
                    .collect()
            } else {
                valid.into_iter().map(|(_, occ)| occ).collect()
            };

            let mut resolved = Vec::with_capacity(chosen.len());
            for occ in chosen {
                let hf = &mut head_files[occ.file_idx];
                if hf.items.is_none() {
                    hf.items = Some(scan::scan_items(&hf.text, &hf.path));
                }
                let caller_name = hf
                    .items
                    .as_deref()
                    .and_then(|items| find_best_item(items, occ.line, occ.line))
                    .map(|it| it.name.clone())
                    .unwrap_or_default();
                let (func, step) = map_to_canvas_step(head_canvas, &hf.path, occ.line);
                resolved.push(OutUser {
                    func,
                    step,
                    path: hf.path.clone(),
                    line: occ.line,
                    name: caller_name,
                });
            }

            // 去重（同一文件同一行同一调用者只记一次）。
            let mut seen = HashSet::new();
            resolved.retain(|u| seen.insert((u.path.clone(), u.line)));
            // 按是否在画布上优先，第三方库垫后，然后按路径和行号排序。
            resolved.sort_by_key(|u| {
                (
                    u.func.is_empty(),
                    path::is_vendor_path(&u.path),
                    u.path.clone(),
                    u.line,
                )
            });

            let effective_total = if total_valid > COMMON_NAME_THRESHOLD {
                total_valid
            } else {
                resolved.len()
            };
            let keep = resolved.len().min(MAX_USERS);
            resolved.truncate(keep);
            let more = effective_total.saturating_sub(keep);
            w.fns[t.fn_idx].users = resolved;
            w.fns[t.fn_idx].more = more;
        }
    }

    Ok(())
}

pub(super) fn is_searchable_ident(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && scan::is_ident_start(bytes[0])
        && bytes[1..].iter().all(|&b| scan::is_ident_cont(b))
}

/// 返回 `None` 表示定义/声明/非调用；`Some(true)` 为高确定调用处；`Some(false)` 为普通引用。
pub(super) fn classify_call_occurrence(
    hf: &HeadFileData,
    occ: &Occ,
    target: &FnTarget,
) -> Option<bool> {
    let bytes = hf.text.as_bytes();
    let line_start = hf
        .starts
        .get(occ.line.saturating_sub(1))
        .copied()
        .unwrap_or(0);
    let line_prefix = hf.text[line_start..occ.start].trim_start();
    if line_prefix.starts_with("#include")
        || line_prefix.starts_with("import ")
        || line_prefix.starts_with("from ")
    {
        return None;
    }

    // 检查前一个非空白字符和前一个词。
    let prev_pos = prev_non_ws(bytes, occ.start);
    let prev_word = prev_ident(bytes, &hf.text, occ.start);
    let is_member_access = match prev_pos {
        Some(p) if bytes[p] == b'.' => true,
        Some(p) if bytes[p] == b'>' && p > 0 && bytes[p - 1] == b'-' => true,
        Some(p) if bytes[p] == b':' && p > 0 && bytes[p - 1] == b':' => true,
        _ => false,
    };
    let is_double_colon =
        prev_pos.is_some_and(|p| bytes[p] == b':' && p > 0 && bytes[p - 1] == b':');
    let is_tilde = prev_pos.is_some_and(|p| bytes[p] == b'~');
    if is_tilde {
        return None;
    }

    if let Some(pw) = prev_word {
        if matches!(
            pw,
            "def" | "fn" | "function" | "class" | "struct" | "enum" | "namespace"
        ) {
            return None;
        }
        // `Foo::method` 在 `Foo` 是声明的返回类型或定义签名内。
        if matches!(pw, "using" | "typedef") {
            return None;
        }
    }

    // 检查后面紧跟的字符（跳过可选的泛型/模板 `<...>`）。
    let next_pos = next_non_ws(bytes, occ.end);
    let after_opt_angle = match next_pos {
        Some(p) if bytes[p] == b'<' => {
            skip_angle_in_bytes(bytes, p).and_then(|q| next_non_ws(bytes, q))
        }
        other => other,
    };
    let followed_by_paren = after_opt_angle.is_some_and(|p| bytes[p] == b'(');

    if followed_by_paren {
        let lparen = after_opt_angle.unwrap();
        // 排除其他函数定义或前向声明：`foo(int x) {` 或行首 `void foo(int x);`。
        if looks_like_func_decl_or_def(
            bytes,
            &hf.text,
            line_start,
            occ.start,
            lparen,
            is_member_access,
        ) {
            return None;
        }
        if target.owner_class.is_some() {
            if is_member_access {
                // 若前面是 `Owner::`，确定性高。
                let certain = if is_double_colon {
                    let owner_short = target
                        .owner_class
                        .as_deref()
                        .and_then(|c| c.rsplit("::").next())
                        .unwrap_or("");
                    prev_word_before_double_colon(bytes, &hf.text, occ.start) == Some(owner_short)
                } else {
                    true
                };
                return Some(certain);
            }
            // 同文件类内直接调用 `method()`。
            return Some(false);
        }
        // 自由函数：不是 `.` / `->` 成员调用时确定性高。
        return Some(!is_member_access);
    }

    // 支持函数指针/引用 `&foo` 或 `&Cls::method`。
    if is_double_colon {
        let owner_short = target
            .owner_class
            .as_deref()
            .and_then(|c| c.rsplit("::").next())
            .unwrap_or("");
        if prev_word_before_double_colon(bytes, &hf.text, occ.start) == Some(owner_short)
            && !is_type_decl_context(line_prefix)
        {
            return Some(true);
        }
    }
    None
}

pub(super) fn looks_like_func_decl_or_def(
    bytes: &[u8],
    text: &str,
    line_start: usize,
    ident_start: usize,
    lparen: usize,
    is_member_access: bool,
) -> bool {
    let mut depth = 0usize;
    let mut i = lparen;
    let mut rparen = None;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    rparen = Some(i);
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let Some(rp) = rparen else {
        return false;
    };
    let Some(after_p) = next_non_ws(bytes, rp + 1) else {
        return false;
    };
    let b = bytes[after_p];
    // 定义：`foo(...) {` 或 C++ 修饰符 `const`/`override`/`final`/`noexcept` / `= 0` / `= default` / `= delete`。
    if b == b'{' {
        if !is_member_access {
            // 排除 `if (foo()) {` / `while (foo()) {` / `for (...) {`
            let before = text[line_start..ident_start].trim_end();
            if before.ends_with('(') || before.ends_with('!') {
                return false;
            }
            return true;
        }
        return true;
    }
    let tail = &text[after_p..];
    if tail.starts_with("const ")
        || tail.starts_with("const\n")
        || tail.starts_with("const;")
        || tail.starts_with("const{")
        || tail.starts_with("override")
        || tail.starts_with("final")
        || tail.starts_with("noexcept")
        || tail.starts_with("= 0")
        || tail.starts_with("= default")
        || tail.starts_with("= delete")
    {
        return true;
    }
    // 排除前向声明：`void foo(int x);`（但不要误杀普通调用 `foo(x);`、`obj.foo(x);`、`return foo(x);`）。
    if b == b';' && !is_member_access {
        let before = text[line_start..ident_start].trim();
        if !before.is_empty()
            && !before.ends_with('=')
            && !before.ends_with('(')
            && !before.ends_with(',')
            && !before.ends_with('!')
            && !before.starts_with("return")
            && !before.starts_with("throw")
            && !before.starts_with("co_return")
            && !before.starts_with("co_await")
            && !before.starts_with("delete")
            && !before.starts_with("else")
            && !before.starts_with("case ")
        {
            // 若前面以标识符、`*`、`&`、`>` 结尾，且不是控制关键字，极可能是返回类型 `int foo(...);`。
            let last_b = before.as_bytes()[before.len() - 1];
            if scan::is_ident_cont(last_b) || matches!(last_b, b'*' | b'&' | b'>') {
                return true;
            }
        }
    }
    false
}

pub(super) fn is_type_decl_context(line_prefix: &str) -> bool {
    line_prefix.starts_with("class ")
        || line_prefix.starts_with("struct ")
        || line_prefix.starts_with("enum ")
        || line_prefix.starts_with("using ")
        || line_prefix.starts_with("typedef ")
}

pub(super) fn prev_non_ws(bytes: &[u8], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !bytes[i].is_ascii_whitespace() {
            return Some(i);
        }
    }
    None
}

pub(super) fn next_non_ws(bytes: &[u8], mut i: usize) -> Option<usize> {
    while i < bytes.len() {
        if !bytes[i].is_ascii_whitespace() {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(super) fn prev_ident<'a>(bytes: &[u8], text: &'a str, pos: usize) -> Option<&'a str> {
    let end = prev_non_ws(bytes, pos)?;
    if !scan::is_ident_cont(bytes[end]) {
        return None;
    }
    let mut start = end;
    while start > 0 && scan::is_ident_cont(bytes[start - 1]) {
        start -= 1;
    }
    Some(&text[start..=end])
}

pub(super) fn prev_word_before_double_colon<'a>(
    bytes: &[u8],
    text: &'a str,
    pos: usize,
) -> Option<&'a str> {
    let colon = prev_non_ws(bytes, pos)?;
    if bytes[colon] != b':' || colon == 0 || bytes[colon - 1] != b':' {
        return None;
    }
    prev_ident(bytes, text, colon - 1)
}

pub(super) fn skip_angle_in_bytes(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'<' => depth += 1,
            b'>' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            b'\n' | b';' | b'{' | b'}' => return None,
            _ => {}
        }
        i += 1;
    }
    None
}

pub(super) fn map_to_canvas_step(
    head_canvas: &CanvasMap,
    file: &str,
    call_line: usize,
) -> (String, String) {
    let Some(fns) = head_canvas.get(file) else {
        return (String::new(), String::new());
    };
    let Some(cf) = fns
        .iter()
        .find(|f| call_line >= f.start_line && call_line < f.end_line_excl)
    else {
        return (String::new(), String::new());
    };
    let mut step = String::new();
    for (ln, sid) in &cf.steps {
        if *ln <= call_line {
            step = sid.clone();
        } else {
            break;
        }
    }
    (cf.id.clone(), step)
}
