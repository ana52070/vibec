mod config;
mod hunks;
mod skip;
mod users;

use config::diff_config_values;
use hunks::{
    build_hunks_matching_files_diff, decode_for_diff, detect_hunk_func, detect_inside,
    match_notes_to_hunks, split_diff_lines,
};
use skip::{detect_moved_hunks, is_skip_comment, is_skip_include, is_skip_space};
use users::{collect_out_fns, populate_users};

use crate::{git, load, path, scan, Loaded};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::path::Path;

const CONTEXT_LINES: usize = 4;
const MAX_DIFF_ROWS: usize = 4000;
const MAX_USERS: usize = 12;
const COMMON_NAME_THRESHOLD: usize = 200;
const MAX_VALUE_CHARS: usize = 200;
const MAX_SCAN_FILE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct OutsideNote {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub m: String,
    #[serde(default)]
    pub say: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Outside {
    pub files: Vec<OutFile>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct OutFile {
    pub path: String,
    pub kind: String,
    pub hunks: Vec<OutHunk>,
    pub fns: Vec<OutFn>,
    pub values: Vec<OutValue>,
    pub notes: Vec<OutsideNote>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct OutHunk {
    pub old: [usize; 2],
    pub new: [usize; 2],
    pub inside: String,
    pub func: String,
    pub skip: String,
    pub from: usize,
    pub say: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct OutFn {
    pub name: String,
    pub line: usize,
    pub mark: String,
    pub users: Vec<OutUser>,
    pub more: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct OutUser {
    pub func: String,
    pub step: String,
    pub path: String,
    pub line: usize,
    pub name: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct OutValue {
    pub key: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub line: usize,
}

pub(super) struct CanvasFunc {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) start_line: usize,
    pub(super) end_line_excl: usize,
    pub(super) steps: Vec<(usize, String)>,
}

pub(super) type CanvasMap = HashMap<String, Vec<CanvasFunc>>;

pub(super) struct HunkMeta {
    pub(super) old_start_idx: usize,
    pub(super) old_len: usize,
    pub(super) new_start_idx: usize,
    pub(super) new_len: usize,
}

pub(super) struct FileWork {
    pub(super) display_path: String,
    pub(super) kind: String,
    pub(super) is_binary_or_sub: bool,
    pub(super) old_text: String,
    pub(super) new_text: String,
    pub(super) hunks: Vec<OutHunk>,
    pub(super) hunk_metas: Vec<HunkMeta>,
    pub(super) fns: Vec<OutFn>,
    pub(super) fn_targets: Vec<FnTarget>,
    pub(super) values: Vec<OutValue>,
    pub(super) notes: Vec<OutsideNote>,
    pub(super) new_items: Vec<scan::CodeItem>,
}

pub(super) struct FnTarget {
    pub(super) fn_idx: usize,
    pub(super) short_name: String,
    pub(super) owner_class: Option<String>,
    pub(super) is_gone: bool,
    pub(super) def_start_byte: usize,
    pub(super) def_sig_end_byte: usize,
}

pub fn outside(
    root: &Path,
    base: &str,
    head: &str,
    notes: &[OutsideNote],
) -> Result<Outside, String> {
    let base_hash = git::rev_parse_commit(root, base)?;
    let head_hash = git::rev_parse_commit(root, head)?;

    // 1. 批量读取改动清单与两个版本的画布。
    let entries = git::diff_raw(root, &base_hash, &head_hash)?;
    let filtered: Vec<git::DiffEntry> = entries
        .into_iter()
        .filter(|e| !(path::is_vibec_path(&e.old_path) && path::is_vibec_path(&e.new_path)))
        .collect();

    let base_canvas_key = format!("{base_hash}:.vibec/canvas.json");
    let head_canvas_key = format!("{head_hash}:.vibec/canvas.json");
    let canvas_blobs =
        git::cat_file_batch(root, &[base_canvas_key.clone(), head_canvas_key.clone()])?;
    let base_canvas_text = canvas_blobs
        .get(&base_canvas_key)
        .and_then(|o| o.as_ref())
        .map(|b| scan::decode_text(b));
    let head_canvas_text = canvas_blobs
        .get(&head_canvas_key)
        .and_then(|o| o.as_ref())
        .map(|b| scan::decode_text(b));

    // 2. 一次性批量读取画布引用文件与所有改动文件 blob（含改名文件在 base 下的新路径查询以对齐 vibec_files::diff）。
    let mut queries = Vec::with_capacity(filtered.len() * 2 + 16);
    for (hash, maybe_text) in [
        (&base_hash, base_canvas_text.as_deref()),
        (&head_hash, head_canvas_text.as_deref()),
    ] {
        if let Some(text) = maybe_text {
            load::collect_canvas_file_queries(hash, text, &mut queries);
        }
    }
    for e in &filtered {
        if e.old_mode != "160000" && !git::is_zero_oid(&e.old_oid) {
            queries.push(e.old_oid.clone());
        }
        if e.new_mode != "160000" && !git::is_zero_oid(&e.new_oid) {
            queries.push(e.new_oid.clone());
        }
        if e.status == 'R' || e.status == 'C' {
            queries.push(format!("{base_hash}:{}", e.new_path));
        }
    }
    let blobs = git::cat_file_batch(root, &queries)?;

    let old_loaded = load::load_with_reader(base_canvas_text.as_deref(), |rel| {
        let key = format!("{base_hash}:{rel}");
        Ok(blobs
            .get(&key)
            .and_then(|o| o.as_ref())
            .map(|b| scan::decode_text(b)))
    })?;
    let new_loaded = load::load_with_reader(head_canvas_text.as_deref(), |rel| {
        let key = format!("{head_hash}:{rel}");
        Ok(blobs
            .get(&key)
            .and_then(|o| o.as_ref())
            .map(|b| scan::decode_text(b)))
    })?;

    let head_canvas = build_canvas_map(&new_loaded);
    let old_alive_canvas = build_old_alive_canvas_map(&old_loaded, &new_loaded);
    let base_all_canvas = build_canvas_map(&old_loaded);

    // 3. 按文件分组批注。
    let mut notes_by_file: HashMap<String, Vec<OutsideNote>> = HashMap::new();
    for n in notes {
        let key = path::validate_rel_path(&n.file).unwrap_or_else(|_| n.file.replace('\\', "/"));
        notes_by_file.entry(key).or_default().push(n.clone());
    }

    // 4. 逐文件切段并做基础分析（inside / func / space / comment / include / values / fns）。
    let mut works = Vec::with_capacity(filtered.len());
    for e in &filtered {
        let display_path = if e.status == 'D' {
            e.old_path.clone()
        } else {
            e.new_path.clone()
        };
        let is_sub = e.old_mode == "160000" || e.new_mode == "160000";

        let real_old_bytes = if e.old_mode == "160000" || git::is_zero_oid(&e.old_oid) {
            None
        } else {
            blobs.get(&e.old_oid).and_then(|o| o.as_deref())
        };
        let new_bytes = if e.new_mode == "160000" || git::is_zero_oid(&e.new_oid) {
            None
        } else {
            blobs.get(&e.new_oid).and_then(|o| o.as_deref())
        };
        // 对齐 vibec_files::diff(root, display_path, Some(base), Some(head))。
        let diff_old_bytes = if e.status == 'R' || e.status == 'C' {
            let key = format!("{base_hash}:{display_path}");
            blobs.get(&key).and_then(|o| o.as_deref())
        } else {
            real_old_bytes
        };

        let is_bin = is_sub
            || diff_old_bytes.is_some_and(|b| b.contains(&0))
            || new_bytes.is_some_and(|b| b.contains(&0))
            || real_old_bytes.is_some_and(|b| b.contains(&0));

        if is_bin {
            let file_notes = notes_by_file.remove(&display_path).unwrap_or_default();
            works.push(FileWork {
                display_path,
                kind: "other".to_string(),
                is_binary_or_sub: true,
                old_text: String::new(),
                new_text: String::new(),
                hunks: Vec::new(),
                hunk_metas: Vec::new(),
                fns: Vec::new(),
                fn_targets: Vec::new(),
                values: Vec::new(),
                notes: file_notes,
                new_items: Vec::new(),
            });
            continue;
        }

        let kind = classify_file(&display_path).to_string();
        let old_text = diff_old_bytes.map(decode_for_diff).unwrap_or_default();
        let new_text = new_bytes.map(decode_for_diff).unwrap_or_default();
        let real_old_text = if e.status == 'R' || e.status == 'C' {
            real_old_bytes.map(decode_for_diff).unwrap_or_default()
        } else {
            old_text.clone()
        };

        let old_lines = split_diff_lines(&old_text);
        let new_lines = split_diff_lines(&new_text);

        let (mut hunks, hunk_metas) = if diff_old_bytes.unwrap_or(&[]) == new_bytes.unwrap_or(&[]) {
            (Vec::new(), Vec::new())
        } else {
            build_hunks_matching_files_diff(&old_lines, &new_lines)
        };

        // 扫描函数/类条目（仅 code 文件）。
        let (old_items, new_items) = if kind == "code" {
            let oi = if e.status == 'A' || e.status == 'C' {
                Vec::new()
            } else if e.status == 'R' {
                scan::scan_items(&real_old_text, &e.old_path)
            } else {
                scan::scan_items(&old_text, &e.old_path)
            };
            let ni = if e.status == 'D' {
                Vec::new()
            } else {
                scan::scan_items(&new_text, &display_path)
            };
            (oi, ni)
        } else {
            (Vec::new(), Vec::new())
        };

        // 计算注释行信息（仅当存在 hunk 时才需要）。
        let old_comments = if !hunks.is_empty() {
            scan::scan_line_comments(&old_lines, &e.old_path)
        } else {
            None
        };
        let new_comments = if !hunks.is_empty() {
            scan::scan_line_comments(&new_lines, &display_path)
        } else {
            None
        };
        let new_non_code = if kind == "code" && !hunks.is_empty() {
            scan::non_code_spans(new_text.as_bytes(), &display_path)
        } else {
            Vec::new()
        };
        let old_non_code = if kind == "code" && !hunks.is_empty() {
            scan::non_code_spans(old_text.as_bytes(), &e.old_path)
        } else {
            Vec::new()
        };
        let new_starts = scan::line_starts(new_text.as_bytes());
        let old_starts = scan::line_starts(old_text.as_bytes());

        for (h, m) in hunks.iter_mut().zip(hunk_metas.iter()) {
            h.inside = detect_inside(
                h,
                &e.old_path,
                &display_path,
                &old_alive_canvas,
                &head_canvas,
            );
            if kind == "code" {
                h.func = detect_hunk_func(h, &old_items, &new_items, e.status == 'R');
            }
            if h.func.is_empty() && !h.inside.is_empty() {
                if let Some(cf) = head_canvas
                    .get(&display_path)
                    .and_then(|list| list.iter().find(|f| f.id == h.inside))
                {
                    h.func = cf.title.clone();
                }
            }

            if is_skip_space(
                &display_path,
                &old_lines,
                &new_lines,
                m,
                &old_non_code,
                &new_non_code,
                &old_starts,
                &new_starts,
            ) {
                h.skip = "space".to_string();
            } else if is_skip_comment(old_comments.as_deref(), new_comments.as_deref(), m) {
                h.skip = "comment".to_string();
            } else if kind == "code"
                && is_skip_include(
                    &display_path,
                    &old_lines,
                    &new_lines,
                    m,
                    old_comments.as_deref(),
                    new_comments.as_deref(),
                )
            {
                h.skip = "include".to_string();
            }
        }

        // 计算 fns（不在画布上的变动函数）。
        let (fns, fn_targets) = if kind == "code" {
            collect_out_fns(
                e.status,
                &e.old_path,
                &display_path,
                &real_old_text,
                &new_text,
                &hunks,
                &old_items,
                &new_items,
                &base_all_canvas,
                &head_canvas,
            )
        } else {
            (Vec::new(), Vec::new())
        };

        // 计算 config 文件的 values 差异。
        let values = if kind == "config" && is_value_config_file(&display_path) {
            diff_config_values(&display_path, &real_old_text, &new_text, e.status)
        } else {
            Vec::new()
        };

        // 批注落点。
        let mut unmatched = Vec::new();
        if let Some(fnotes) = notes_by_file.remove(&display_path) {
            match_notes_to_hunks(
                &fnotes,
                &old_text,
                &new_text,
                &old_lines,
                &new_lines,
                &mut hunks,
                &mut unmatched,
            );
        }

        works.push(FileWork {
            display_path,
            kind,
            is_binary_or_sub: false,
            old_text,
            new_text,
            hunks,
            hunk_metas,
            fns,
            fn_targets,
            values,
            notes: unmatched,
            new_items,
        });
    }

    // 5. 全局 moved 检测（先同文件、再跨文件）。
    detect_moved_hunks(&mut works);

    // 6. 全仓单趟查找 OutFn 的调用处 users。
    let has_fn_targets = works.iter().any(|w| !w.fn_targets.is_empty());
    if has_fn_targets {
        populate_users(root, &head_hash, &blobs, &head_canvas, &mut works)?;
    }

    let files = works
        .into_iter()
        .map(|w| OutFile {
            path: w.display_path,
            kind: w.kind,
            hunks: w.hunks,
            fns: w.fns,
            values: w.values,
            notes: w.notes,
        })
        .collect();
    Ok(Outside { files })
}

// ---------- 画布与文件分类 ----------
pub(super) fn flatten_step_lines(arr: &[JsonValue], out: &mut Vec<(usize, String)>) {
    for s in arr {
        let id = s.get("id").and_then(JsonValue::as_str).unwrap_or("");
        let line = s.get("line").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
        if !id.is_empty() && line > 0 && s.get("bad").and_then(JsonValue::as_bool) != Some(true) {
            out.push((line, id.to_string()));
        }
        for key in ["body", "yes", "no"] {
            if let Some(sub) = s.get(key).and_then(JsonValue::as_array) {
                flatten_step_lines(sub, out);
            }
        }
    }
}

pub(super) fn build_canvas_map(loaded: &Loaded) -> CanvasMap {
    let mut map: CanvasMap = HashMap::new();
    let Some(arr) = loaded.graph.get("functions").and_then(JsonValue::as_array) else {
        return map;
    };
    for f in arr {
        if f.get("bad").and_then(JsonValue::as_bool) == Some(true) {
            continue;
        }
        let line = f.get("line").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
        let len = f
            .get("code")
            .and_then(JsonValue::as_array)
            .map_or(0, Vec::len);
        if line == 0 || len == 0 {
            continue;
        }
        let Some(id) = f
            .get("id")
            .and_then(JsonValue::as_str)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let title = f
            .get("title")
            .and_then(JsonValue::as_str)
            .unwrap_or(id)
            .to_string();
        let Some(raw_file) = f.get("file").and_then(JsonValue::as_str) else {
            continue;
        };
        let file = path::validate_rel_path(raw_file).unwrap_or_else(|_| raw_file.to_string());
        let mut steps = Vec::new();
        if let Some(sarr) = f.get("steps").and_then(JsonValue::as_array) {
            flatten_step_lines(sarr, &mut steps);
        }
        steps.sort_by_key(|(ln, _)| *ln);
        map.entry(file).or_default().push(CanvasFunc {
            id: id.to_string(),
            title,
            start_line: line,
            end_line_excl: line + len,
            steps,
        });
    }
    map
}

pub(super) fn build_old_alive_canvas_map(old: &Loaded, new: &Loaded) -> CanvasMap {
    let mut alive: HashMap<&str, String> = HashMap::new();
    if let Some(arr) = new.graph.get("functions").and_then(JsonValue::as_array) {
        for f in arr {
            if f.get("bad").and_then(JsonValue::as_bool) == Some(true) {
                continue;
            }
            let line = f.get("line").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
            let len = f
                .get("code")
                .and_then(JsonValue::as_array)
                .map_or(0, Vec::len);
            if line == 0 || len == 0 {
                continue;
            }
            if let (Some(id), Some(raw_file)) = (
                f.get("id")
                    .and_then(JsonValue::as_str)
                    .filter(|s| !s.is_empty()),
                f.get("file").and_then(JsonValue::as_str),
            ) {
                let file =
                    path::validate_rel_path(raw_file).unwrap_or_else(|_| raw_file.to_string());
                alive.insert(id, file);
            }
        }
    }
    let mut out = CanvasMap::new();
    for (file, fns) in build_canvas_map(old) {
        for f in fns {
            if alive.get(f.id.as_str()) == Some(&file) {
                out.entry(file.clone()).or_default().push(f);
            }
        }
    }
    out
}

pub(super) fn classify_file(rel: &str) -> &'static str {
    let lower = rel.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    if is_value_config_file(&lower)
        || matches!(
            base,
            "makefile"
                | "gnumakefile"
                | "dockerfile"
                | "cmakelists.txt"
                | ".gitignore"
                | ".gitattributes"
                | ".editorconfig"
        )
        || has_any_ext(&lower, &[".xml", ".cmake", ".mk", ".mak"])
    {
        return "config";
    }
    if base.starts_with("license")
        || base.starts_with("licence")
        || base.starts_with("copying")
        || base.starts_with("notice")
        || base.starts_with("readme")
        || base.starts_with("changelog")
        || base.starts_with("authors")
        || has_any_ext(
            &lower,
            &[
                ".md",
                ".markdown",
                ".txt",
                ".rst",
                ".adoc",
                ".org",
                ".log",
                ".csv",
                ".tsv",
                ".mit",
            ],
        )
    {
        return "doc";
    }
    if is_code_file(&lower) {
        return "code";
    }
    "other"
}

pub(super) fn is_code_file(rel_lower: &str) -> bool {
    has_any_ext(
        rel_lower,
        &[
            ".c", ".h", ".cc", ".hh", ".cpp", ".hpp", ".cxx", ".hxx", ".inl", ".ipp", ".m", ".mm",
            ".tpp", ".cu", ".cuh", ".rs", ".go", ".py", ".pyw", ".pyi", ".js", ".jsx", ".ts",
            ".tsx", ".mjs", ".cjs", ".mts", ".cts", ".java", ".cs", ".kt", ".kts", ".swift",
            ".dart", ".php", ".scala", ".groovy", ".rb", ".pl", ".pm", ".sh", ".bash", ".zsh",
            ".fish", ".ps1", ".sql", ".lua", ".html", ".htm", ".css", ".scss", ".less", ".vue",
            ".svelte", ".proto", ".zig", ".v", ".sv", ".r",
        ],
    )
}

pub(super) fn is_value_config_file(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    base == ".env"
        || base.starts_with(".env.")
        || has_any_ext(
            &lower,
            &[
                ".yaml",
                ".yml",
                ".json",
                ".jsonc",
                ".toml",
                ".ini",
                ".cfg",
                ".conf",
                ".env",
                ".properties",
            ],
        )
}

pub(super) fn has_any_ext(lower: &str, exts: &[&str]) -> bool {
    exts.iter().any(|ext| lower.ends_with(ext))
}

// ---------- 小工具 ----------

pub(super) fn slice_lines<'a>(lines: &'a [&'a str], start: usize, len: usize) -> &'a [&'a str] {
    if len == 0 || start >= lines.len() {
        return &[];
    }
    let end = (start + len).min(lines.len());
    &lines[start..end]
}

pub(super) fn slice_items<T>(items: &[T], start: usize, len: usize) -> &[T] {
    if len == 0 || start >= items.len() {
        return &[];
    }
    let end = (start + len).min(items.len());
    &items[start..end]
}

pub(super) fn utf8_len(first_byte: u8) -> usize {
    if first_byte < 0x80 {
        1
    } else if first_byte & 0xE0 == 0xC0 {
        2
    } else if first_byte & 0xF0 == 0xE0 {
        3
    } else if first_byte & 0xF8 == 0xF0 {
        4
    } else {
        1
    }
}
