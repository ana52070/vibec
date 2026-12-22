use crate::{git, load, path, scan, Loaded};
use serde_json::{json, Map, Value};
use similar::{ChangeTag, DiffOp, TextDiff};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use vibec_lang::tr;

pub fn review(repo: &Path, base: &str, head: &str) -> Result<Value, String> {
    let base_hash = git::rev_parse_commit(repo, base)?;
    let head_hash = git::rev_parse_commit(repo, head)?;

    // 批量读两个版本的 canvas.json。
    let base_canvas_key = format!("{base_hash}:.vibec/canvas.json");
    let head_canvas_key = format!("{head_hash}:.vibec/canvas.json");
    let canvas_blobs =
        git::cat_file_batch(repo, &[base_canvas_key.clone(), head_canvas_key.clone()])?;
    let base_canvas_text = canvas_blobs
        .get(&base_canvas_key)
        .and_then(|o| o.as_ref())
        .map(|b| scan::decode_text(b));
    let head_canvas_text = canvas_blobs
        .get(&head_canvas_key)
        .and_then(|o| o.as_ref())
        .map(|b| scan::decode_text(b));

    // 一次性收集两个版本画布引用的所有源码文件并批量读取。
    let mut src_queries = Vec::new();
    for (hash, maybe_text) in [
        (&base_hash, base_canvas_text.as_deref()),
        (&head_hash, head_canvas_text.as_deref()),
    ] {
        if let Some(text) = maybe_text {
            load::collect_canvas_file_queries(hash, text, &mut src_queries);
        }
    }
    let src_blobs = git::cat_file_batch(repo, &src_queries)?;

    let old = load::load_with_reader(base_canvas_text.as_deref(), |rel| {
        let key = format!("{base_hash}:{rel}");
        Ok(src_blobs
            .get(&key)
            .and_then(|o| o.as_ref())
            .map(|b| scan::decode_text(b)))
    })?;
    let mut new = load::load_with_reader(head_canvas_text.as_deref(), |rel| {
        let key = format!("{head_hash}:{rel}");
        Ok(src_blobs
            .get(&key)
            .and_then(|o| o.as_ref())
            .map(|b| scan::decode_text(b)))
    })?;

    let (fns, new_fns, gone_fns, steps, gone, quiet) = compare_graphs(&old, &mut new);
    let (files, outside, add_total, cut_total) =
        compare_files(repo, &base_hash, &head_hash, &old, &new)?;

    let size = json!({
        "steps": steps.len() + gone.len(),
        "fns": fns.len(),
        "files": files.len(),
        "add": add_total,
        "cut": cut_total,
    });
    new.graph["review"] = json!({
        "base": base_hash,
        "head": head_hash,
        "before": old.graph,
        "fns": fns,
        "new_fns": new_fns,
        "gone_fns": gone_fns,
        "steps": steps,
        "gone": gone,
        "quiet": quiet,
        "files": files,
        "outside": outside,
        "size": size,
        "problems": new.problems,
    });
    Ok(new.graph)
}

#[allow(clippy::type_complexity)]
fn compare_graphs(
    old: &Loaded,
    new: &mut Loaded,
) -> (
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Map<String, Value>,
    Vec<String>,
    Vec<String>,
) {
    let old_funcs = old.graph["functions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut old_by_id: HashMap<String, Value> = HashMap::new();
    for f in &old_funcs {
        if let Some(id) = f.get("id").and_then(Value::as_str) {
            if !id.is_empty() {
                old_by_id.insert(id.to_string(), f.clone());
            }
        }
    }

    let mut fns = Vec::new();
    let mut new_fns = Vec::new();
    let mut seen_new_ids = HashSet::new();

    if let Some(new_funcs) = new.graph.get_mut("functions").and_then(Value::as_array_mut) {
        for f in new_funcs {
            let id = f
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if !id.is_empty() {
                seen_new_ids.insert(id.clone());
            }
            let new_code = value_lines(f.get("code"));
            let new_line = f.get("line").and_then(Value::as_u64).unwrap_or(0) as usize;

            match old_by_id.get(&id) {
                None => {
                    let diff: Vec<Value> = new_code
                        .iter()
                        .enumerate()
                        .map(|(i, text)| json!(["+", new_line + i, text]))
                        .collect();
                    f["diff"] = Value::Array(diff);
                    fns.push(id.clone());
                    new_fns.push(id);
                }
                Some(old_f) => {
                    let old_code = value_lines(old_f.get("code"));
                    if old_code != new_code {
                        f["diff"] = Value::Array(build_fn_diff(&old_code, &new_code, new_line));
                        fns.push(id);
                    }
                }
            }
        }
    }

    let mut gone_fns = Vec::new();
    for f in &old_funcs {
        let id = f.get("id").and_then(Value::as_str).unwrap_or("");
        if !id.is_empty() && !seen_new_ids.contains(id) {
            let title = f.get("title").and_then(Value::as_str).unwrap_or(id);
            gone_fns.push(title.to_string());
        }
    }

    // 展平两棵步骤树进行逐字段比对。
    let mut old_steps = HashMap::new();
    for f in &old_funcs {
        let fid = f.get("id").and_then(Value::as_str).unwrap_or("");
        let ftitle = f.get("title").and_then(Value::as_str).unwrap_or(fid);
        if let Some(arr) = f.get("steps").and_then(Value::as_array) {
            flatten_steps(arr, fid, ftitle, &mut old_steps, None);
        }
    }
    let mut new_steps = HashMap::new();
    let mut new_step_order = Vec::new();
    if let Some(new_funcs) = new.graph.get("functions").and_then(Value::as_array) {
        for f in new_funcs {
            let fid = f.get("id").and_then(Value::as_str).unwrap_or("");
            let ftitle = f.get("title").and_then(Value::as_str).unwrap_or(fid);
            if let Some(arr) = f.get("steps").and_then(Value::as_array) {
                flatten_steps(arr, fid, ftitle, &mut new_steps, Some(&mut new_step_order));
            }
        }
    }

    let mut steps = Map::new();
    let mut fns_with_step_changes = HashSet::new();
    for sid in &new_step_order {
        let ns = &new_steps[sid];
        match old_steps.get(sid) {
            None => {
                steps.insert(sid.clone(), json!("new"));
                fns_with_step_changes.insert(ns.func_id.clone());
            }
            Some(os) => {
                if os.func_id != ns.func_id || step_fields_changed(&os.val, &ns.val) {
                    steps.insert(sid.clone(), json!("chg"));
                    fns_with_step_changes.insert(ns.func_id.clone());
                    if os.func_id != ns.func_id {
                        fns_with_step_changes.insert(os.func_id.clone());
                    }
                }
            }
        }
    }

    let mut gone = Vec::new();
    for (sid, os) in &old_steps {
        if !new_steps.contains_key(sid) {
            let label = os.val.get("t").and_then(Value::as_str).unwrap_or(sid);
            let func_title = &os.func_title;
            gone.push(tr!("{label}（{func_title}）", "{label} ({func_title})"));
            fns_with_step_changes.insert(os.func_id.clone());
        }
    }
    gone.sort();

    let quiet: Vec<String> = fns
        .iter()
        .filter(|fid| !fns_with_step_changes.contains(*fid))
        .cloned()
        .collect();

    (fns, new_fns, gone_fns, steps, gone, quiet)
}

struct FlatStep {
    func_id: String,
    func_title: String,
    val: Value,
}

fn flatten_steps(
    arr: &[Value],
    fid: &str,
    ftitle: &str,
    out: &mut HashMap<String, FlatStep>,
    mut order: Option<&mut Vec<String>>,
) {
    for s in arr {
        if let Some(sid) = s.get("id").and_then(Value::as_str) {
            if !sid.is_empty() {
                if let Some(ref mut ord) = order {
                    ord.push(sid.to_string());
                }
                out.insert(
                    sid.to_string(),
                    FlatStep {
                        func_id: fid.to_string(),
                        func_title: ftitle.to_string(),
                        val: s.clone(),
                    },
                );
            }
        }
        for key in ["body", "yes", "no"] {
            if let Some(sub) = s.get(key).and_then(Value::as_array) {
                flatten_steps(sub, fid, ftitle, out, order.as_deref_mut());
            }
        }
    }
}

fn step_fields_changed(old: &Value, new: &Value) -> bool {
    for key in ["t", "c", "kind", "call", "rel", "off", "shared"] {
        if old.get(key) != new.get(key) {
            return true;
        }
    }
    // `no` 在 guard 里是文本，在 if 里是子步骤数组，只比较文本型 `no`。
    let old_no = old.get("no").and_then(Value::as_str);
    let new_no = new.get("no").and_then(Value::as_str);
    old_no != new_no
}

fn value_lines(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|x| x.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn build_fn_diff(old_lines: &[String], new_lines: &[String], new_start_line: usize) -> Vec<Value> {
    let old_refs: Vec<&str> = old_lines.iter().map(String::as_str).collect();
    let new_refs: Vec<&str> = new_lines.iter().map(String::as_str).collect();
    let diff = TextDiff::from_slices(&old_refs, &new_refs);
    let mut rows = Vec::new();
    let mut cur = new_start_line;
    for change in diff.iter_all_changes() {
        let text = change.value();
        match change.tag() {
            ChangeTag::Equal => {
                rows.push(json!([" ", cur, text]));
                cur += 1;
            }
            ChangeTag::Insert => {
                rows.push(json!(["+", cur, text]));
                cur += 1;
            }
            ChangeTag::Delete => {
                rows.push(json!(["-", null, text]));
            }
        }
    }
    rows
}

type FileSpans = HashMap<String, Vec<(usize, usize)>>;

fn func_span_range(f: &Value) -> Option<(String, (usize, usize))> {
    if f.get("bad").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let line = f.get("line").and_then(Value::as_u64).unwrap_or(0) as usize;
    let len = f.get("code").and_then(Value::as_array).map_or(0, Vec::len);
    if line == 0 || len == 0 {
        return None;
    }
    let raw = f.get("file").and_then(Value::as_str)?;
    let key = path::validate_rel_path(raw).unwrap_or_else(|_| raw.to_string());
    Some((key, (line, line + len)))
}

fn build_file_spans(loaded: &Loaded) -> FileSpans {
    let mut spans: FileSpans = HashMap::new();
    let Some(arr) = loaded.graph.get("functions").and_then(Value::as_array) else {
        return spans;
    };
    for f in arr {
        if let Some((key, range)) = func_span_range(f) {
            spans.entry(key).or_default().push(range);
        }
    }
    spans
}

/// 旧侧范围只算 head 画布里仍然存在（同 id 且同文件）且未标 bad 的函数。
fn build_old_file_spans(old: &Loaded, new: &Loaded) -> FileSpans {
    let mut alive_in_head: HashMap<&str, String> = HashMap::new();
    if let Some(arr) = new.graph.get("functions").and_then(Value::as_array) {
        for f in arr {
            let Some(id) = f
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if let Some((file_key, _)) = func_span_range(f) {
                alive_in_head.insert(id, file_key);
            }
        }
    }
    let mut spans: FileSpans = HashMap::new();
    let Some(arr) = old.graph.get("functions").and_then(Value::as_array) else {
        return spans;
    };
    for f in arr {
        let Some(id) = f
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if let Some((old_file, range)) = func_span_range(f) {
            if alive_in_head.get(id) == Some(&old_file) {
                spans.entry(old_file).or_default().push(range);
            }
        }
    }
    spans
}

fn in_spans(spans: &FileSpans, file: &str, line: usize) -> bool {
    spans
        .get(file)
        .is_some_and(|list| list.iter().any(|&(s, e)| line >= s && line < e))
}

fn is_binary(bytes: &[u8]) -> bool {
    let end = bytes.len().min(8000);
    bytes[..end].contains(&0)
}

fn split_text_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let trimmed = text.strip_suffix('\n').unwrap_or(text);
    if trimmed.is_empty() {
        return vec![""];
    }
    trimmed.split('\n').collect()
}

fn normalize_raw_bytes(bytes: &[u8], strip_utf8_bom: bool) -> Vec<u8> {
    let src = if strip_utf8_bom {
        bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
    } else {
        bytes
    };
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        if src[i] == b'\r' && src.get(i + 1) == Some(&b'\n') {
            out.push(b'\n');
            i += 2;
        } else {
            out.push(src[i]);
            i += 1;
        }
    }
    out
}

fn split_raw_lines(norm: &[u8]) -> Vec<&[u8]> {
    if norm.is_empty() {
        return Vec::new();
    }
    let trimmed = norm.strip_suffix(b"\n").unwrap_or(norm);
    if trimmed.is_empty() {
        return vec![b""];
    }
    trimmed.split(|&b| b == b'\n').collect()
}

fn compare_files(
    repo: &Path,
    base_hash: &str,
    head_hash: &str,
    old: &Loaded,
    new: &Loaded,
) -> Result<(Vec<Value>, Vec<Value>, usize, usize), String> {
    let old_spans = build_old_file_spans(old, new);
    let new_spans = build_file_spans(new);

    let entries = git::diff_raw(repo, base_hash, head_hash)?;
    let mut filtered = Vec::new();
    let mut oid_queries = Vec::new();

    for entry in entries {
        // 仅当新旧路径都位于 .vibec/ 下时排除（避免把文件移入/移出 .vibec/ 漏报）。
        if path::is_vibec_path(&entry.old_path) && path::is_vibec_path(&entry.new_path) {
            continue;
        }
        if entry.old_mode != "160000" && !git::is_zero_oid(&entry.old_oid) {
            oid_queries.push(entry.old_oid.clone());
        }
        if entry.new_mode != "160000" && !git::is_zero_oid(&entry.new_oid) {
            oid_queries.push(entry.new_oid.clone());
        }
        filtered.push(entry);
    }

    let blobs = git::cat_file_batch(repo, &oid_queries)?;
    let mut files = Vec::new();
    let mut outside = Vec::new();
    let mut add_total = 0usize;
    let mut cut_total = 0usize;

    for e in filtered {
        let display_path = if e.status == 'D' {
            e.old_path.clone()
        } else {
            e.new_path.clone()
        };
        let old_bytes = if e.old_mode == "160000" || git::is_zero_oid(&e.old_oid) {
            None
        } else {
            blobs.get(&e.old_oid).and_then(|o| o.as_deref())
        };
        let new_bytes = if e.new_mode == "160000" || git::is_zero_oid(&e.new_oid) {
            None
        } else {
            blobs.get(&e.new_oid).and_then(|o| o.as_deref())
        };

        let is_submodule = e.old_mode == "160000" || e.new_mode == "160000";
        let any_binary = old_bytes.is_some_and(is_binary) || new_bytes.is_some_and(is_binary);
        if is_submodule || any_binary {
            files.push(json!([display_path, 0, 0]));
            let line = if e.status == 'D' { 0 } else { 1 };
            outside.push(json!({
                "file": display_path,
                "line": line,
                "add": 0,
                "cut": 0,
            }));
            continue;
        }

        let (old_text, old_enc) = old_bytes
            .map(scan::decode_text_with_encoding)
            .unwrap_or_else(|| (String::new(), scan::TextEncoding::Utf8));
        let (new_text, new_enc) = new_bytes
            .map(scan::decode_text_with_encoding)
            .unwrap_or_else(|| (String::new(), scan::TextEncoding::Utf8));
        let renamed_or_mode = e.old_path != e.new_path || e.old_mode != e.new_mode;

        if e.status == 'D' {
            let cut = split_text_lines(&old_text).len();
            cut_total += cut;
            files.push(json!([display_path, 0, cut]));
            outside.push(json!({
                "file": display_path,
                "line": 0,
                "add": 0,
                "cut": cut,
            }));
            continue;
        }

        if e.status == 'A' {
            let new_lines = split_text_lines(&new_text);
            let add = new_lines.len();
            add_total += add;
            files.push(json!([display_path, add, 0]));
            if add == 0 {
                outside.push(json!({
                    "file": display_path,
                    "line": 1,
                    "add": 0,
                    "cut": 0,
                }));
            } else {
                let mut cur_start = None;
                let mut cur_count = 0usize;
                for idx in 0..add {
                    let ln = idx + 1;
                    if !in_spans(&new_spans, &e.new_path, ln) {
                        cur_start.get_or_insert(ln);
                        cur_count += 1;
                    } else if let Some(st) = cur_start.take() {
                        outside.push(json!({
                            "file": display_path,
                            "line": st,
                            "add": cur_count,
                            "cut": 0,
                        }));
                        cur_count = 0;
                    }
                }
                if let Some(st) = cur_start {
                    outside.push(json!({
                        "file": display_path,
                        "line": st,
                        "add": cur_count,
                        "cut": 0,
                    }));
                }
            }
            continue;
        }

        let old_lines = split_text_lines(&old_text);
        let new_lines = split_text_lines(&new_text);
        let diff = TextDiff::from_slices(&old_lines, &new_lines);
        let mut add = 0usize;
        let mut cut = 0usize;
        let before_outside_len = outside.len();

        for op in diff.ops() {
            if matches!(op, DiffOp::Equal { .. }) {
                continue;
            }
            let old_range = op.old_range();
            let new_range = op.new_range();
            cut += old_range.len();
            add += new_range.len();

            let lost_outside: Vec<usize> = old_range
                .map(|i| i + 1)
                .filter(|&ln| !in_spans(&old_spans, &e.old_path, ln))
                .collect();
            let gain_outside: Vec<usize> = new_range
                .clone()
                .map(|j| j + 1)
                .filter(|&ln| !in_spans(&new_spans, &e.new_path, ln))
                .collect();
            if !lost_outside.is_empty() || !gain_outside.is_empty() {
                let report_line = gain_outside.first().copied().unwrap_or_else(|| {
                    if new_lines.is_empty() {
                        0
                    } else {
                        (new_range.start + 1).min(new_lines.len())
                    }
                });
                outside.push(json!({
                    "file": display_path,
                    "line": report_line,
                    "add": gain_outside.len(),
                    "cut": lost_outside.len(),
                }));
            }
        }

        // 解码后文字相同但原始字节不同的行（如 lossy 折叠或 GBK 异常），即便在画布函数内也要落到 outside。
        let check_raw_equal = (add > 0 || cut > 0)
            && matches!(
                (old_enc, new_enc),
                (scan::TextEncoding::Lossy, _)
                    | (_, scan::TextEncoding::Lossy)
                    | (scan::TextEncoding::Gbk, scan::TextEncoding::Gbk)
            );
        if check_raw_equal {
            if let (Some(ob), Some(nb)) = (old_bytes, new_bytes) {
                let old_norm = normalize_raw_bytes(ob, old_enc != scan::TextEncoding::Gbk);
                let new_norm = normalize_raw_bytes(nb, new_enc != scan::TextEncoding::Gbk);
                let old_raw = split_raw_lines(&old_norm);
                let new_raw = split_raw_lines(&new_norm);
                for op in diff.ops() {
                    if let DiffOp::Equal {
                        old_index,
                        new_index,
                        len,
                    } = *op
                    {
                        let mut in_run = false;
                        for k in 0..len {
                            let same = old_raw.get(old_index + k) == new_raw.get(new_index + k);
                            if !same && !in_run {
                                outside.push(json!({
                                    "file": display_path,
                                    "line": new_index + k + 1,
                                    "add": 0,
                                    "cut": 0,
                                }));
                                in_run = true;
                            } else if same {
                                in_run = false;
                            }
                        }
                    }
                }
            }
        }

        add_total += add;
        cut_total += cut;
        files.push(json!([display_path, add, cut]));
        // 改名、权限/类型变更、或仅末尾换行变更，即使没有行段越界也必须报入 outside。
        if outside.len() == before_outside_len && (renamed_or_mode || (add == 0 && cut == 0)) {
            outside.push(json!({
                "file": display_path,
                "line": 1,
                "add": 0,
                "cut": 0,
            }));
        }
    }

    Ok((files, outside, add_total, cut_total))
}
