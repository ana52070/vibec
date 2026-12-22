mod cpp;
mod cpp_lex;
mod jsts;
mod python;

use cpp::parse_cpp;
use jsts::parse_jsts;
use python::parse_python;

use crate::path;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

pub(super) const MAX_FILE_BYTES: u64 = 1024 * 1024;
pub(super) const MAX_SYMBOLS: usize = 40_000;
pub(super) const MAX_SIG_CHARS: usize = 160;
pub(super) const MAX_CACHE_ROOTS: usize = 8;
pub(super) const MAX_TOTAL_CACHED_FILES: usize = 50_000;

pub(super) const IGNORED_DIRS: &[&str] = &[
    "3rdparty",
    "third_party",
    "node_modules",
    "build",
    "dist",
    "vendor",
    "external",
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]

pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub line: usize,
    pub sig: String,
    pub owner: String,
    pub def: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub(super) enum Lang {
    Cpp,
    Python,
    JsTs,
}

pub(super) struct CachedFile {
    pub(super) mtime_nanos: u128,
    pub(super) size: u64,
    pub(super) symbols: Arc<Vec<Symbol>>,
}

pub(super) struct RootCache {
    pub(super) last_used: u64,
    pub(super) files: HashMap<String, CachedFile>,
}

#[derive(Default)]
pub(super) struct SymbolCache {
    pub(super) tick: u64,
    pub(super) roots: HashMap<String, RootCache>,
}

impl SymbolCache {
    fn total_files(&self) -> usize {
        self.roots.values().map(|r| r.files.len()).sum()
    }

    fn evict_if_needed(&mut self, keep_key: &str) {
        while self.roots.len() > MAX_CACHE_ROOTS
            || (self.total_files() > MAX_TOTAL_CACHED_FILES && self.roots.len() > 1)
        {
            let victim = self
                .roots
                .iter()
                .filter(|(k, _)| k.as_str() != keep_key)
                .min_by_key(|(_, v)| v.last_used)
                .map(|(k, _)| k.clone());
            let Some(k) = victim else {
                break;
            };
            self.roots.remove(&k);
        }
    }
}

static SYMBOL_CACHE: OnceLock<Mutex<SymbolCache>> = OnceLock::new();

pub(super) fn cache() -> &'static Mutex<SymbolCache> {
    SYMBOL_CACHE.get_or_init(|| Mutex::new(SymbolCache::default()))
}

pub(super) struct FileMeta {
    pub(super) rel: String,
    pub(super) full: PathBuf,
    pub(super) lang: Lang,
    pub(super) mtime_nanos: u128,
    pub(super) size: u64,
}

pub fn symbols(root: &Path) -> Result<Vec<Symbol>, String> {
    path::ensure_dir(root)?;
    let canon_root = fs::canonicalize(root).map_err(|e| {
        let dir = root.display();
        vibec_lang::tr!(
            "无法解析目录 {dir}：{e}",
            "Could not resolve directory {dir}: {e}"
        )
    })?;
    let root_key = {
        let s = path::display_path(&canon_root);
        if cfg!(windows) {
            s.to_lowercase()
        } else {
            s
        }
    };

    let listed = crate::list(root)?;
    let mut candidates: Vec<(String, Lang)> = Vec::new();
    let mut safe_dirs_needed = HashSet::new();
    for rel in listed {
        if path::is_protected_path(&rel) || has_ignored_dir(&rel) {
            continue;
        }
        let Some(lang) = detect_lang(&rel) else {
            continue;
        };
        if let Some((parent, _)) = rel.rsplit_once('/') {
            let mut cur = parent;
            loop {
                if !safe_dirs_needed.insert(cur.to_string()) {
                    break;
                }
                if let Some((p, _)) = cur.rsplit_once('/') {
                    cur = p;
                } else {
                    break;
                }
            }
        }
        candidates.push((rel, lang));
    }

    // 去重检查每个父目录是否为逃逸的符号链接/junction，避免热缓存时对每个文件重复 canonicalize。
    let mut unsafe_dirs = HashSet::new();
    let mut sorted_dirs: Vec<String> = safe_dirs_needed.into_iter().collect();
    sorted_dirs.sort_by_key(|d| d.matches('/').count());
    for d in sorted_dirs {
        if d.rsplit_once('/')
            .is_some_and(|(p, _)| unsafe_dirs.contains(p))
        {
            unsafe_dirs.insert(d);
            continue;
        }
        let dp = path::join_rel(root, &d);
        if let Ok(m) = fs::symlink_metadata(&dp) {
            if path::is_symlink_or_junction(&m) && path::resolve_safe_dir_file(root, &d).is_err() {
                unsafe_dirs.insert(d);
            }
        }
    }

    candidates.retain(|(rel, _)| {
        !rel.rsplit_once('/')
            .is_some_and(|(p, _)| unsafe_dirs.contains(p))
    });

    let max_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);

    candidates.sort_by_cached_key(|(rel, _)| path::is_vendor_path(rel)); // 稳定排序，只把第三方库挪到后面
    let metas = stat_files_parallel(root, &candidates, max_threads);

    let mut per_file_syms: Vec<Option<Arc<Vec<Symbol>>>> = vec![None; metas.len()];
    let mut to_parse: Vec<usize> = Vec::new();
    {
        let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
        guard.tick = guard.tick.wrapping_add(1);
        let tick = guard.tick;
        let entry = guard
            .roots
            .entry(root_key.clone())
            .or_insert_with(|| RootCache {
                last_used: tick,
                files: HashMap::new(),
            });
        entry.last_used = tick;
        for (idx, m) in metas.iter().enumerate() {
            if let Some(cached) = entry.files.get(&m.rel) {
                if cached.mtime_nanos == m.mtime_nanos && cached.size == m.size {
                    per_file_syms[idx] = Some(Arc::clone(&cached.symbols));
                    continue;
                }
            }
            to_parse.push(idx);
        }
    }

    if !to_parse.is_empty() {
        let parsed = parse_files_parallel(&metas, &to_parse, max_threads);
        let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
        guard.tick = guard.tick.wrapping_add(1);
        let tick = guard.tick;
        let entry = guard
            .roots
            .entry(root_key.clone())
            .or_insert_with(|| RootCache {
                last_used: tick,
                files: HashMap::new(),
            });
        entry.last_used = tick;
        for (idx, syms_arc) in parsed {
            let m = &metas[idx];
            entry.files.insert(
                m.rel.clone(),
                CachedFile {
                    mtime_nanos: m.mtime_nanos,
                    size: m.size,
                    symbols: Arc::clone(&syms_arc),
                },
            );
            per_file_syms[idx] = Some(syms_arc);
        }
        let alive: HashSet<&str> = metas.iter().map(|m| m.rel.as_str()).collect();
        entry.files.retain(|k, _| alive.contains(k.as_str()));
        guard.evict_if_needed(&root_key);
    } else {
        let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.roots.get_mut(&root_key) {
            let alive: HashSet<&str> = metas.iter().map(|m| m.rel.as_str()).collect();
            if entry.files.len() != alive.len() {
                entry.files.retain(|k, _| alive.contains(k.as_str()));
            }
        }
    }

    let mut out = Vec::new();
    for syms_opt in per_file_syms {
        let Some(syms) = syms_opt else {
            continue;
        };
        for sym in syms.iter() {
            if out.len() >= MAX_SYMBOLS {
                return Ok(out);
            }
            out.push(sym.clone());
        }
    }
    Ok(out)
}

pub(super) fn stat_files_parallel(
    root: &Path,
    candidates: &[(String, Lang)],
    max_threads: usize,
) -> Vec<FileMeta> {
    let stat_one = |(rel, lang): &(String, Lang)| -> Option<FileMeta> {
        let full = path::join_rel(root, rel);
        let meta = fs::symlink_metadata(&full).ok()?;
        let real_meta = if path::is_symlink_or_junction(&meta) {
            let _ = path::resolve_safe_dir_file(root, rel).ok()?;
            fs::metadata(&full).ok()?
        } else {
            meta
        };
        if real_meta.is_dir() || real_meta.len() > MAX_FILE_BYTES {
            return None;
        }
        let mtime_nanos = real_meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        Some(FileMeta {
            rel: rel.clone(),
            full,
            lang: *lang,
            mtime_nanos,
            size: real_meta.len(),
        })
    };

    let workers = max_threads.min(candidates.len().max(1));
    if workers <= 1 || candidates.len() < 32 {
        return candidates.iter().filter_map(stat_one).collect();
    }

    let chunk_size = candidates.len().div_ceil(workers);
    let mut out = Vec::with_capacity(candidates.len());
    std::thread::scope(|s| {
        let handles: Vec<_> = candidates
            .chunks(chunk_size)
            .map(|chunk| s.spawn(move || chunk.iter().filter_map(stat_one).collect::<Vec<_>>()))
            .collect();
        for h in handles {
            if let Ok(mut part) = h.join() {
                out.append(&mut part);
            }
        }
    });
    out
}

pub(super) fn parse_files_parallel(
    metas: &[FileMeta],
    indices: &[usize],
    max_threads: usize,
) -> Vec<(usize, Arc<Vec<Symbol>>)> {
    let parse_one = |&idx: &usize| -> (usize, Arc<Vec<Symbol>>) {
        let m = &metas[idx];
        let syms = match fs::read(&m.full) {
            Ok(bytes) if !bytes.is_empty() && !bytes.contains(&0) => {
                let text = crate::text::decode_text_cow(&bytes);
                match m.lang {
                    Lang::Cpp => parse_cpp(&m.rel, &text),
                    Lang::Python => parse_python(&m.rel, &text),
                    Lang::JsTs => parse_jsts(&m.rel, &text),
                }
            }
            _ => Vec::new(),
        };
        (idx, Arc::new(syms))
    };

    let workers = max_threads.min(indices.len().max(1));
    if workers <= 1 || indices.len() < 16 {
        return indices.iter().map(parse_one).collect();
    }

    let chunk_size = indices.len().div_ceil(workers);
    let mut out = Vec::with_capacity(indices.len());
    std::thread::scope(|s| {
        let handles: Vec<_> = indices
            .chunks(chunk_size)
            .map(|chunk| s.spawn(move || chunk.iter().map(parse_one).collect::<Vec<_>>()))
            .collect();
        for h in handles {
            if let Ok(mut part) = h.join() {
                out.append(&mut part);
            }
        }
    });
    out
}

pub(super) fn has_ignored_dir(rel: &str) -> bool {
    let Some((dir_part, _)) = rel.rsplit_once('/') else {
        return false;
    };
    dir_part
        .split('/')
        .any(|seg| IGNORED_DIRS.iter().any(|ig| seg.eq_ignore_ascii_case(ig)))
}

pub(super) fn detect_lang(rel: &str) -> Option<Lang> {
    let base = rel.rsplit('/').next().unwrap_or(rel);
    let (_, ext) = base.rsplit_once('.')?;
    match ext.to_ascii_lowercase().as_str() {
        "c" | "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp" | "hxx" | "ino" => Some(Lang::Cpp),
        "py" | "pyi" => Some(Lang::Python),
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Some(Lang::JsTs),
        _ => None,
    }
}

pub(super) fn make_sig(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_SIG_CHARS + 16));
    let mut prev_ws = true;
    let mut chars_len = 0usize;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                if chars_len >= MAX_SIG_CHARS {
                    break;
                }
                out.push(' ');
                chars_len += 1;
                prev_ws = true;
            }
        } else {
            if chars_len >= MAX_SIG_CHARS {
                break;
            }
            out.push(ch);
            chars_len += 1;
            prev_ws = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

pub(super) fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b >= 0x80
}

pub(super) fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

// ---------------------------------------------------------------------------
// C / C++ extractor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CKind {
    Ident,
    DoubleColon,
    Arrow,
    Literal,
    Punct(char),
}

#[derive(Clone, Debug)]
pub(super) struct CTok<'a> {
    pub(super) kind: CKind,
    pub(super) text: &'a str,
    pub(super) line: usize,
    pub(super) start: usize,
    pub(super) end: usize,
}
