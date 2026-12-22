use crate::{git, path, scan, Loaded, Problem, Tree};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use vibec_lang::tr;

pub fn load(tree: &Tree) -> Result<Loaded, String> {
    let Some(canvas_text) = tree.read(".vibec/canvas.json")? else {
        return Ok(Loaded {
            graph: json!({ "functions": [] }),
            problems: Vec::new(),
        });
    };
    let mut root = parse_canvas_json(&canvas_text)?;
    let files = collect_source_files(tree, &root);
    Ok(resolve_graph(root_take(&mut root), &files))
}

/// 供 `review` 和 `outside` 复用：收集画布 JSON 中引用到的有效文件路径查询 `<rev>:<rel>`。
pub(crate) fn collect_canvas_file_queries(rev: &str, canvas_text: &str, out: &mut Vec<String>) {
    let clean = canvas_text.strip_prefix('\u{feff}').unwrap_or(canvas_text);
    let Ok(val) = serde_json::from_str::<Value>(clean) else {
        return;
    };
    let Some(arr) = val.get("functions").and_then(Value::as_array) else {
        return;
    };
    for f in arr {
        if let Some(raw) = f.get("file").and_then(Value::as_str) {
            if let Ok(rel) = path::validate_rel_path(raw) {
                out.push(format!("{rev}:{rel}"));
            }
        }
    }
}

/// 供 `review` 复用：使用已批量读取的文件映射加载某个版本的画布。
pub fn load_with_reader<F>(canvas_text: Option<&str>, mut read_file: F) -> Result<Loaded, String>
where
    F: FnMut(&str) -> Result<Option<String>, String>,
{
    let Some(text) = canvas_text else {
        return Ok(Loaded {
            graph: json!({ "functions": [] }),
            problems: Vec::new(),
        });
    };
    let root = parse_canvas_json(text)?;
    let mut files: HashMap<String, Result<Option<String>, String>> = HashMap::new();
    if let Some(arr) = root.get("functions").and_then(Value::as_array) {
        for f in arr {
            let Some(raw) = f.get("file").and_then(Value::as_str) else {
                continue;
            };
            if raw.is_empty() || files.contains_key(raw) {
                continue;
            }
            let res = path::validate_rel_path(raw).and_then(|rel| read_file(&rel));
            files.insert(raw.to_string(), res);
        }
    }
    Ok(resolve_graph(root, &files))
}

fn root_take(v: &mut Value) -> Value {
    std::mem::replace(v, Value::Null)
}

fn parse_canvas_json(raw: &str) -> Result<Value, String> {
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let val: Value = serde_json::from_str(clean).map_err(|e| {
        tr!(
            "canvas.json 语法有误：{e}",
            "canvas.json has invalid JSON: {e}"
        )
    })?;
    let obj = val.as_object().ok_or_else(|| {
        tr!(
            "canvas.json 顶层必须是对象",
            "canvas.json must be a JSON object"
        )
    })?;
    match obj.get("functions") {
        Some(Value::Array(_)) => Ok(val),
        _ => Err(tr!(
            "canvas.json 缺少 functions 数组",
            "canvas.json is missing a functions array"
        )),
    }
}

fn collect_source_files(
    tree: &Tree,
    root: &Value,
) -> HashMap<String, Result<Option<String>, String>> {
    let mut files: HashMap<String, Result<Option<String>, String>> = HashMap::new();
    let Some(arr) = root.get("functions").and_then(Value::as_array) else {
        return files;
    };

    let mut valid_rels = Vec::new();
    let mut queued = HashSet::new();
    for f in arr {
        let Some(raw) = f.get("file").and_then(Value::as_str) else {
            continue;
        };
        if raw.is_empty() || files.contains_key(raw) || !queued.insert(raw.to_string()) {
            continue;
        }
        match path::validate_rel_path(raw) {
            Ok(rel) => valid_rels.push((raw.to_string(), rel)),
            Err(e) => {
                files.insert(raw.to_string(), Err(e));
            }
        }
    }

    match tree {
        Tree::Dir(_) => {
            for (raw, rel) in valid_rels {
                files.insert(raw, tree.read(&rel));
            }
        }
        Tree::Rev { repo, rev } => {
            if rev.is_empty() || rev.starts_with('-') {
                let err = tr!("无效的版本标识：{rev}", "Invalid revision: {rev}");
                for (raw, _) in valid_rels {
                    files.insert(raw, Err(err.clone()));
                }
                return files;
            }
            let queries: Vec<String> = valid_rels
                .iter()
                .map(|(_, rel)| format!("{rev}:{rel}"))
                .collect();
            match git::cat_file_batch(repo, &queries) {
                Ok(map) => {
                    for (raw, rel) in valid_rels {
                        let key = format!("{rev}:{rel}");
                        let content = map
                            .get(&key)
                            .and_then(|o| o.as_ref())
                            .map(|b| scan::decode_text(b));
                        files.insert(raw, Ok(content));
                    }
                }
                Err(e) => {
                    for (raw, _) in valid_rels {
                        files.insert(raw, Err(e.clone()));
                    }
                }
            }
        }
    }
    files
}

fn resolve_graph(
    mut root: Value,
    files: &HashMap<String, Result<Option<String>, String>>,
) -> Loaded {
    let mut problems = Vec::new();
    let raw_funcs = root
        .as_object_mut()
        .and_then(|o| o.get_mut("functions"))
        .and_then(Value::as_array_mut)
        .map(std::mem::take)
        .unwrap_or_default();

    // 第一遍：函数 id 去重，后出现的重复 id 丢弃。
    let mut seen_fn_ids = HashSet::new();
    let mut kept_funcs: Vec<Map<String, Value>> = Vec::new();
    for item in raw_funcs {
        let Some(obj) = item.as_object() else {
            problems.push(Problem {
                func: String::new(),
                step: String::new(),
                text: tr!(
                    "functions 里存在非对象项，已忽略",
                    "Ignored a non-object entry in functions"
                ),
            });
            continue;
        };
        let fid = obj
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if fid.is_empty() {
            problems.push(Problem {
                func: String::new(),
                step: String::new(),
                text: tr!("有函数缺少 id", "A function is missing an id"),
            });
        } else if !seen_fn_ids.insert(fid.clone()) {
            problems.push(Problem {
                func: fid.clone(),
                step: String::new(),
                text: tr!(
                    "函数 id 重复：{fid}，已丢弃后一个",
                    "Duplicate function id: {fid} (later copy ignored)"
                ),
            });
            continue;
        }
        kept_funcs.push(obj.clone());
    }

    // 校验 root。
    if !kept_funcs.is_empty() {
        match root.get("root").and_then(Value::as_str) {
            Some(r) if !r.trim().is_empty() && seen_fn_ids.contains(r) => {}
            Some(r) if !r.trim().is_empty() => problems.push(Problem {
                func: String::new(),
                step: String::new(),
                text: tr!(
                    "root 指向不存在的函数：{r}",
                    "root points to a missing function: {r}"
                ),
            }),
            _ => problems.push(Problem {
                func: String::new(),
                step: String::new(),
                text: tr!(
                    "缺少有效的 root 函数 id",
                    "Missing a valid root function id"
                ),
            }),
        }
    } else if let Some(r) = root.get("root").and_then(Value::as_str) {
        if !r.trim().is_empty() {
            problems.push(Problem {
                func: String::new(),
                step: String::new(),
                text: tr!(
                    "root 指向不存在的函数：{r}",
                    "root points to a missing function: {r}"
                ),
            });
        }
    }

    // 第二遍：定位函数体与步骤锚点，同时检查步骤字段。
    let mut seen_step_ids = HashSet::new();
    let mut out_funcs = Vec::with_capacity(kept_funcs.len());
    for mut f in kept_funcs {
        let fid = f
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let file = f
            .get("file")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let sig = f
            .remove("sig")
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();

        let span = resolve_func_span(&fid, &file, &sig, files, &mut problems);
        let raw_steps = match f.remove("steps") {
            Some(Value::Array(arr)) => arr,
            Some(_) => {
                problems.push(Problem {
                    func: fid.clone(),
                    step: String::new(),
                    text: tr!(
                        "函数的 steps 不是数组，已按空数组处理",
                        "Function steps is not an array; treated as empty"
                    ),
                });
                Vec::new()
            }
            None => Vec::new(),
        };

        let anchor_slice = match (&span, files.get(&file)) {
            (Some(sp), Some(Ok(Some(text)))) => {
                Some((text.as_str(), sp.start_byte, sp.anchor_end_byte))
            }
            _ => None,
        };

        let clean_steps = resolve_steps(
            &fid,
            raw_steps,
            anchor_slice,
            &seen_fn_ids,
            &mut seen_step_ids,
            &mut problems,
        );

        match span {
            Some(sp) => {
                f.insert("line".to_string(), json!(sp.line));
                f.insert("code".to_string(), json!(sp.code));
                f.remove("bad");
            }
            None => {
                f.insert("bad".to_string(), json!(true));
                f.insert("line".to_string(), json!(0));
                f.insert("code".to_string(), json!([]));
            }
        }
        f.insert("steps".to_string(), Value::Array(clean_steps));
        out_funcs.push(Value::Object(f));
    }

    if let Some(obj) = root.as_object_mut() {
        obj.insert("functions".to_string(), Value::Array(out_funcs));
    }
    Loaded {
        graph: root,
        problems,
    }
}

fn resolve_func_span(
    fid: &str,
    file: &str,
    sig: &str,
    files: &HashMap<String, Result<Option<String>, String>>,
    problems: &mut Vec<Problem>,
) -> Option<scan::FnSpan> {
    if file.is_empty() {
        problems.push(Problem {
            func: fid.to_string(),
            step: String::new(),
            text: tr!("函数缺少 file 字段", "Function is missing the file field"),
        });
        return None;
    }
    if sig.is_empty() {
        problems.push(Problem {
            func: fid.to_string(),
            step: String::new(),
            text: tr!("函数缺少 sig 字段", "Function is missing the sig field"),
        });
        return None;
    }
    let text = match files.get(file) {
        Some(Ok(Some(t))) => t,
        Some(Ok(None)) | None => {
            problems.push(Problem {
                func: fid.to_string(),
                step: String::new(),
                text: tr!("找不到源码文件：{file}", "Source file not found: {file}"),
            });
            return None;
        }
        Some(Err(e)) => {
            problems.push(Problem {
                func: fid.to_string(),
                step: String::new(),
                text: tr!(
                    "源码文件不可读（{file}）：{e}",
                    "Could not read source file ({file}): {e}"
                ),
            });
            return None;
        }
    };
    let span = scan::find_function(text, file, sig);
    if span.is_none() {
        problems.push(Problem {
            func: fid.to_string(),
            step: String::new(),
            text: tr!(
                "在 {file} 里找不到函数定义或函数体未闭合：{sig}",
                "Could not find function definition or closing brace in {file}: {sig}"
            ),
        });
    }
    span
}

fn resolve_steps(
    fid: &str,
    raw_steps: Vec<Value>,
    anchor_ctx: Option<(&str, usize, usize)>,
    fn_ids: &HashSet<String>,
    seen_step_ids: &mut HashSet<String>,
    problems: &mut Vec<Problem>,
) -> Vec<Value> {
    let mut out = Vec::with_capacity(raw_steps.len());
    for item in raw_steps {
        let Some(mut obj) = item.as_object().cloned() else {
            problems.push(Problem {
                func: fid.to_string(),
                step: String::new(),
                text: tr!(
                    "steps 里存在非对象项，已忽略",
                    "Ignored a non-object entry in steps"
                ),
            });
            continue;
        };

        let sid = obj
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if sid.is_empty() {
            problems.push(Problem {
                func: fid.to_string(),
                step: String::new(),
                text: tr!("有步骤缺少 id", "A step is missing an id"),
            });
        } else if !seen_step_ids.insert(sid.clone()) {
            problems.push(Problem {
                func: fid.to_string(),
                step: sid.clone(),
                text: tr!(
                    "步骤 id 重复：{sid}，已丢弃后一个",
                    "Duplicate step id: {sid} (later copy ignored)"
                ),
            });
            continue;
        }

        let t_ok = obj
            .get("t")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !t_ok {
            problems.push(Problem {
                func: fid.to_string(),
                step: sid.clone(),
                text: tr!("步骤缺少说明文字 t", "Step is missing its text field t"),
            });
        }

        let m_val = obj.remove("m");
        let occ_val = obj.remove("occ");
        let anchor = m_val
            .as_ref()
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        if anchor.is_none() {
            problems.push(Problem {
                func: fid.to_string(),
                step: sid.clone(),
                text: tr!("步骤缺少源码锚点 m", "Step is missing its source anchor m"),
            });
        }
        let occ = parse_occ(&occ_val, fid, &sid, problems);

        // 校验 call 是否指向存在的函数。
        if let Some(call_val) = obj.get("call") {
            match call_val.as_str() {
                Some("") => {
                    obj.remove("call");
                }
                Some(target) if !fn_ids.contains(target) => {
                    problems.push(Problem {
                        func: fid.to_string(),
                        step: sid.clone(),
                        text: tr!(
                            "call 指向不存在的函数：{target}，已去掉",
                            "call points to a missing function ({target}); removed"
                        ),
                    });
                    obj.remove("call");
                }
                Some(_) => {}
                None => {
                    problems.push(Problem {
                        func: fid.to_string(),
                        step: sid.clone(),
                        text: tr!(
                            "call 字段不是字符串，已去掉",
                            "call must be a string; removed"
                        ),
                    });
                    obj.remove("call");
                }
            }
        }

        // 锚点定位（函数本身找不到时，其所有步骤标 bad 且不给 line）。
        obj.remove("line");
        match (anchor_ctx, anchor) {
            (Some((text, start, end)), Some(m)) => {
                if let Some(line) = find_anchor_line(text, start, end, m, occ) {
                    obj.insert("line".to_string(), json!(line));
                    obj.remove("bad");
                } else {
                    obj.insert("bad".to_string(), json!(true));
                    problems.push(Problem {
                        func: fid.to_string(),
                        step: sid.clone(),
                        text: tr!(
                            "在函数内找不到第 {occ} 次出现的锚点：{m}",
                            "Could not find occurrence #{occ} of anchor in function: {m}"
                        ),
                    });
                }
            }
            _ => {
                obj.insert("bad".to_string(), json!(true));
            }
        }

        // 校验 kind 与 yes/no/body 的配合关系。
        let kind = match obj.get("kind") {
            None => None,
            Some(Value::String(k)) if matches!(k.as_str(), "guard" | "if" | "loop") => {
                Some(k.clone())
            }
            Some(other) => {
                problems.push(Problem {
                    func: fid.to_string(),
                    step: sid.clone(),
                    text: tr!(
                        "未知的 kind：{other}，已按普通步骤处理",
                        "Unknown kind {other}; treated as a plain step"
                    ),
                });
                obj.remove("kind");
                None
            }
        };

        match kind.as_deref() {
            Some("guard") => {
                drop_unexpected_field(&mut obj, "yes", Some("guard"), fid, &sid, problems);
                drop_unexpected_field(&mut obj, "body", Some("guard"), fid, &sid, problems);
                match obj.get("no") {
                    Some(Value::String(_)) => {}
                    Some(_) => {
                        problems.push(Problem {
                            func: fid.to_string(),
                            step: sid.clone(),
                            text: tr!(
                                "guard 步骤的 no 应为字符串，已补成空串",
                                "guard step field no should be a string; set to empty"
                            ),
                        });
                        obj.insert("no".to_string(), json!(""));
                    }
                    None => {
                        problems.push(Problem {
                            func: fid.to_string(),
                            step: sid.clone(),
                            text: tr!(
                                "guard 步骤缺少 no 文本，已补成空串",
                                "guard step is missing no text; set to empty"
                            ),
                        });
                        obj.insert("no".to_string(), json!(""));
                    }
                }
            }
            Some("if") => {
                drop_unexpected_field(&mut obj, "body", Some("if"), fid, &sid, problems);
                for key in ["yes", "no"] {
                    let branch = match obj.remove(key) {
                        Some(Value::Array(arr)) => arr,
                        Some(_) => {
                            problems.push(Problem {
                                func: fid.to_string(),
                                step: sid.clone(),
                                text: tr!(
                                    "if 步骤的 {key} 应为数组，已补成空数组",
                                    "if step field {key} should be an array; set to empty"
                                ),
                            });
                            Vec::new()
                        }
                        None => {
                            problems.push(Problem {
                                func: fid.to_string(),
                                step: sid.clone(),
                                text: tr!(
                                    "if 步骤缺少 {key} 数组，已补成空数组",
                                    "if step is missing {key} array; set to empty"
                                ),
                            });
                            Vec::new()
                        }
                    };
                    let clean =
                        resolve_steps(fid, branch, anchor_ctx, fn_ids, seen_step_ids, problems);
                    obj.insert(key.to_string(), Value::Array(clean));
                }
            }
            Some("loop") => {
                drop_unexpected_field(&mut obj, "yes", Some("loop"), fid, &sid, problems);
                drop_unexpected_field(&mut obj, "no", Some("loop"), fid, &sid, problems);
                let branch = match obj.remove("body") {
                    Some(Value::Array(arr)) => arr,
                    Some(_) => {
                        problems.push(Problem {
                            func: fid.to_string(),
                            step: sid.clone(),
                            text: tr!(
                                "loop 步骤的 body 应为数组，已补成空数组",
                                "loop step field body should be an array; set to empty"
                            ),
                        });
                        Vec::new()
                    }
                    None => {
                        problems.push(Problem {
                            func: fid.to_string(),
                            step: sid.clone(),
                            text: tr!(
                                "loop 步骤缺少 body 数组，已补成空数组",
                                "loop step is missing body array; set to empty"
                            ),
                        });
                        Vec::new()
                    }
                };
                let clean = resolve_steps(fid, branch, anchor_ctx, fn_ids, seen_step_ids, problems);
                obj.insert("body".to_string(), Value::Array(clean));
            }
            _ => {
                drop_unexpected_field(&mut obj, "yes", None, fid, &sid, problems);
                drop_unexpected_field(&mut obj, "no", None, fid, &sid, problems);
                drop_unexpected_field(&mut obj, "body", None, fid, &sid, problems);
            }
        }

        out.push(Value::Object(obj));
    }
    out
}

fn parse_occ(val: &Option<Value>, fid: &str, sid: &str, problems: &mut Vec<Problem>) -> usize {
    match val {
        None => 1,
        Some(v) => match v.as_u64() {
            Some(n) if n >= 1 => n as usize,
            _ => {
                problems.push(Problem {
                    func: fid.to_string(),
                    step: sid.to_string(),
                    text: tr!(
                        "occ 应为正整数，收到 {v}，已按 1 处理",
                        "occ should be a positive integer (got {v}); treated as 1"
                    ),
                });
                1
            }
        },
    }
}

fn drop_unexpected_field(
    obj: &mut Map<String, Value>,
    field: &str,
    kind_label: Option<&str>,
    fid: &str,
    sid: &str,
    problems: &mut Vec<Problem>,
) {
    if obj.remove(field).is_some() {
        let text = match kind_label {
            Some(kind) => tr!(
                "{kind} 步骤不应包含 {field} 字段，已移除",
                "Removed unexpected {field} field from {kind} step"
            ),
            None => tr!(
                "普通 步骤不应包含 {field} 字段，已移除",
                "Removed unexpected {field} field from plain step"
            ),
        };
        problems.push(Problem {
            func: fid.to_string(),
            step: sid.to_string(),
            text,
        });
    }
}

fn find_anchor_line(
    text: &str,
    start: usize,
    end: usize,
    anchor: &str,
    occ: usize,
) -> Option<usize> {
    if start >= end || end > text.len() || occ == 0 {
        return None;
    }
    let slice = &text[start..end];
    let mut from = 0usize;
    let mut found = None;
    for _ in 0..occ {
        if from > slice.len() {
            return None;
        }
        let rel = slice[from..].find(anchor)?;
        let abs_in_slice = from + rel;
        found = Some(start + abs_in_slice);
        let step = slice[abs_in_slice..]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        from = abs_in_slice + step;
    }
    let pos = found?;
    Some(scan::count_lines_before(text.as_bytes(), pos) + 1)
}
