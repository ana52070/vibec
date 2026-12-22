use crate::path;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fs;
use std::path::Path;
use vibec_lang::tr;

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LINE_CHARS: usize = 400;
const MAX_FILE_HITS: usize = 200;
const MAX_TOTAL_HITS: usize = 3000;
const BATCH_SIZE: usize = 128;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
pub struct Find {
    pub text: String,
    #[serde(default)]
    pub case: bool,
    #[serde(default)]
    pub word: bool,
    #[serde(default)]
    pub regex: bool,
    #[serde(default)]
    pub include: String,
    #[serde(default)]
    pub exclude: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<FoundFile>,
    pub total: usize,
    pub cut: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    pub path: String,
    pub hits: Vec<Hit>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub line: usize,
    pub text: String,
    pub at: Vec<[usize; 2]>,
}

pub fn find(root: &Path, q: &Find) -> Result<Found, String> {
    path::ensure_dir(root)?;
    if q.text.is_empty() {
        return Ok(Found {
            files: Vec::new(),
            total: 0,
            cut: false,
        });
    }

    let base = if q.regex {
        q.text.clone()
    } else {
        regex::escape(&q.text)
    };
    let pat = if q.word {
        format!(r"\b(?:{base})\b")
    } else {
        base
    };
    let re = RegexBuilder::new(&pat)
        .case_insensitive(!q.case)
        .build()
        .map_err(|e| tr!("正则表达式格式有误：{e}", "Invalid regular expression: {e}"))?;

    let include = PathFilter::compile(&q.include)?;
    let exclude = PathFilter::compile(&q.exclude)?;

    let mut targets: Vec<String> = crate::list(root)?
        .into_iter()
        .filter(|rel| {
            !path::is_protected_path(rel)
                && (include.is_empty() || include.matches(rel))
                && !exclude.matches(rel)
        })
        .collect();
    targets.sort_by_cached_key(|rel| (path::is_vendor_path(rel), rel.clone()));

    if targets.is_empty() {
        return Ok(Found {
            files: Vec::new(),
            total: 0,
            cut: false,
        });
    }

    let max_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);

    let mut files = Vec::new();
    let mut total = 0usize;
    let mut cut = false;

    for batch in targets.chunks(BATCH_SIZE) {
        if total >= MAX_TOTAL_HITS {
            cut = true;
            break;
        }
        let batch_results = search_batch(root, batch, &re, max_threads);
        for (rel, res_opt) in batch.iter().zip(batch_results) {
            let Some((hits, file_cut)) = res_opt else {
                continue;
            };
            if file_cut {
                cut = true;
            }
            if hits.is_empty() {
                continue;
            }
            if total >= MAX_TOTAL_HITS {
                cut = true;
                break;
            }
            let mut accepted = Vec::new();
            for mut hit in hits {
                let rem = MAX_TOTAL_HITS - total;
                if rem == 0 {
                    cut = true;
                    break;
                }
                if hit.at.len() > rem {
                    hit.at.truncate(rem);
                    total += hit.at.len();
                    accepted.push(hit);
                    cut = true;
                    break;
                }
                total += hit.at.len();
                accepted.push(hit);
            }
            if !accepted.is_empty() {
                files.push(FoundFile {
                    path: rel.clone(),
                    hits: accepted,
                });
            }
        }
    }

    Ok(Found { files, total, cut })
}

fn search_batch(
    root: &Path,
    batch: &[String],
    re: &Regex,
    max_threads: usize,
) -> Vec<Option<(Vec<Hit>, bool)>> {
    let workers = max_threads.min(batch.len().max(1));
    if workers <= 1 || batch.len() < 8 {
        return batch.iter().map(|rel| search_file(root, rel, re)).collect();
    }

    let chunk_size = batch.len().div_ceil(workers);
    let mut out = Vec::with_capacity(batch.len());
    std::thread::scope(|s| {
        let handles: Vec<_> = batch
            .chunks(chunk_size)
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .iter()
                        .map(|rel| search_file(root, rel, re))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for h in handles {
            if let Ok(mut part) = h.join() {
                out.append(&mut part);
            }
        }
    });
    out
}

fn search_file(root: &Path, rel: &str, re: &Regex) -> Option<(Vec<Hit>, bool)> {
    let full = path::join_rel(root, rel);
    let meta = fs::symlink_metadata(&full).ok()?;
    if path::is_symlink_or_junction(&meta) {
        let _ = path::resolve_safe_dir_file(root, rel).ok()?;
        let real_meta = fs::metadata(&full).ok()?;
        if real_meta.is_dir() || real_meta.len() > MAX_FILE_BYTES {
            return None;
        }
    } else if meta.is_dir() || meta.len() > MAX_FILE_BYTES {
        return None;
    }

    let bytes = fs::read(&full).ok()?;
    if bytes.is_empty() || bytes.contains(&0) {
        return None;
    }
    let decoded = crate::text::decode_text_cow(&bytes);

    let mut hits = Vec::new();
    let mut file_hits = 0usize;
    let mut file_cut = false;

    for (line_idx, line) in iter_logical_lines(&decoded).enumerate() {
        let line_no = line_idx + 1;
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for m in re.find_iter(line) {
            if m.start() >= m.end() {
                continue;
            }
            if file_hits + ranges.len() >= MAX_FILE_HITS {
                file_cut = true;
                break;
            }
            ranges.push((m.start(), m.end()));
        }
        if !ranges.is_empty() {
            file_hits += ranges.len();
            let (text, at) = format_hit_line(line, &ranges);
            if !at.is_empty() {
                hits.push(Hit {
                    line: line_no,
                    text,
                    at,
                });
            }
        }
        if file_cut {
            break;
        }
    }

    if hits.is_empty() && !file_cut {
        None
    } else {
        Some((hits, file_cut))
    }
}

fn iter_logical_lines(text: &str) -> impl Iterator<Item = &str> {
    struct Lines<'a> {
        bytes: &'a [u8],
        text: &'a str,
        pos: usize,
    }
    impl<'a> Iterator for Lines<'a> {
        type Item = &'a str;
        fn next(&mut self) -> Option<Self::Item> {
            if self.pos >= self.bytes.len() {
                return None;
            }
            let start = self.pos;
            let mut i = start;
            while i < self.bytes.len() {
                match self.bytes[i] {
                    b'\n' => {
                        let line = &self.text[start..i];
                        self.pos = i + 1;
                        return Some(line);
                    }
                    b'\r' => {
                        let line = &self.text[start..i];
                        if self.bytes.get(i + 1) == Some(&b'\n') {
                            self.pos = i + 2;
                        } else {
                            self.pos = i + 1;
                        }
                        return Some(line);
                    }
                    _ => i += 1,
                }
            }
            self.pos = self.bytes.len();
            Some(&self.text[start..])
        }
    }
    Lines {
        bytes: text.as_bytes(),
        text,
        pos: 0,
    }
}

fn format_hit_line(line: &str, matches: &[(usize, usize)]) -> (String, Vec<[usize; 2]>) {
    let total_chars = line.chars().count();
    if total_chars <= MAX_LINE_CHARS {
        let at = byte_ranges_to_utf16(line, matches);
        return (line.to_string(), at);
    }

    let first_start_byte = matches[0].0;
    let mut char_to_byte = Vec::with_capacity(total_chars + 1);
    let mut first_start_char = 0usize;
    for (ci, (bi, _)) in line.char_indices().enumerate() {
        if bi == first_start_byte {
            first_start_char = ci;
        }
        char_to_byte.push(bi);
    }
    char_to_byte.push(line.len());

    let mut win_start = first_start_char.saturating_sub(80);
    let has_left = win_start > 0;
    let avail_after_left = MAX_LINE_CHARS - usize::from(has_left);
    let mut win_end = (win_start + avail_after_left).min(total_chars);
    let has_right = win_end < total_chars;
    if has_right {
        let max_inner = MAX_LINE_CHARS - usize::from(has_left) - 1;
        win_end = (win_start + max_inner).min(total_chars);
    } else if win_end - win_start < avail_after_left {
        win_start = total_chars.saturating_sub(avail_after_left);
    }
    let has_left = win_start > 0;
    let has_right = win_end < total_chars;
    // 确保包含首尾省略号后总字符数严格不超过 MAX_LINE_CHARS。
    let allowed_inner = MAX_LINE_CHARS - usize::from(has_left) - usize::from(has_right);
    if win_end - win_start > allowed_inner {
        win_end = win_start + allowed_inner;
    }

    let ws_byte = char_to_byte[win_start];
    let we_byte = char_to_byte[win_end];
    let slice = &line[ws_byte..we_byte];

    let mut snippet = String::with_capacity(slice.len() + 6);
    let prefix_u16 = if has_left {
        snippet.push('…');
        1usize
    } else {
        0usize
    };
    snippet.push_str(slice);
    if has_right {
        snippet.push('…');
    }

    let mut local_ranges = Vec::new();
    for &(ms, me) in matches {
        if ms >= ws_byte && ms < we_byte {
            let clamped_end = me.min(we_byte);
            if clamped_end > ms {
                local_ranges.push((ms - ws_byte, clamped_end - ws_byte));
            }
        }
    }
    let mut at = byte_ranges_to_utf16(slice, &local_ranges);
    if prefix_u16 > 0 {
        for span in &mut at {
            span[0] += prefix_u16;
            span[1] += prefix_u16;
        }
    }
    (snippet, at)
}

fn byte_ranges_to_utf16(s: &str, ranges: &[(usize, usize)]) -> Vec<[usize; 2]> {
    let mut out = Vec::with_capacity(ranges.len());
    let mut iter = s.char_indices().peekable();
    let mut cur_u16 = 0usize;

    let mut advance_to = |target: usize| -> usize {
        while let Some(&(bi, ch)) = iter.peek() {
            if bi >= target {
                break;
            }
            cur_u16 += ch.len_utf16();
            iter.next();
        }
        cur_u16
    };

    for &(bs, be) in ranges {
        let us = advance_to(bs);
        let ue = advance_to(be);
        out.push([us, ue]);
    }
    out
}

enum FilterRule {
    Literal {
        pattern: String,
        has_slash: bool,
        dir_only: bool,
    },
    Glob {
        regex: Regex,
        has_slash: bool,
    },
}

struct PathFilter {
    rules: Vec<FilterRule>,
}

impl PathFilter {
    fn compile(raw: &str) -> Result<Self, String> {
        let mut rules = Vec::new();
        for part in raw.split(',') {
            let mut p = part.trim().replace('\\', "/");
            while let Some(rest) = p.strip_prefix("./") {
                p = rest.to_string();
            }
            while let Some(rest) = p.strip_prefix('/') {
                p = rest.to_string();
            }
            if p.is_empty() {
                continue;
            }
            let dir_only = p.ends_with('/');
            while p.ends_with('/') {
                p.pop();
            }
            if p.is_empty() {
                continue;
            }
            let has_slash = p.contains('/');
            let has_glob = p.contains('*') || p.contains('?') || p.contains('[');
            if !has_glob {
                let norm = if cfg!(windows) { p.to_lowercase() } else { p };
                rules.push(FilterRule::Literal {
                    pattern: norm,
                    has_slash,
                    dir_only,
                });
            } else {
                let regex_pat = glob_to_regex(&p);
                let regex = RegexBuilder::new(&regex_pat)
                    .case_insensitive(cfg!(windows))
                    .build()
                    .map_err(|e| {
                        tr!(
                            "通配符格式有误（{part}）：{e}",
                            "Invalid glob pattern ({part}): {e}"
                        )
                    })?;
                rules.push(FilterRule::Glob { regex, has_slash });
            }
        }
        Ok(Self { rules })
    }

    fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    fn matches(&self, rel: &str) -> bool {
        if self.rules.is_empty() {
            return false;
        }
        let rel_cmp = if cfg!(windows) {
            Cow::Owned(rel.to_lowercase())
        } else {
            Cow::Borrowed(rel)
        };
        let base_cmp = rel_cmp.rsplit('/').next().unwrap_or(rel_cmp.as_ref());

        for rule in &self.rules {
            let hit = match rule {
                FilterRule::Literal {
                    pattern,
                    has_slash,
                    dir_only,
                } => {
                    if *has_slash {
                        (!*dir_only && rel_cmp.as_ref() == pattern.as_str())
                            || rel_cmp
                                .strip_prefix(pattern.as_str())
                                .is_some_and(|rest| rest.starts_with('/'))
                    } else {
                        (!*dir_only && base_cmp == pattern.as_str())
                            || rel_cmp
                                .split('/')
                                .rev()
                                .skip(1)
                                .any(|seg| seg == pattern.as_str())
                    }
                }
                FilterRule::Glob { regex, has_slash } => {
                    if *has_slash {
                        regex.is_match(rel)
                    } else {
                        let base = rel.rsplit('/').next().unwrap_or(rel);
                        regex.is_match(base)
                    }
                }
            };
            if hit {
                return true;
            }
        }
        false
    }
}

fn glob_to_regex(glob: &str) -> String {
    let chars: Vec<char> = glob.chars().collect();
    let mut out = String::from("^");
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '*' => {
                if chars.get(i + 1) == Some(&'*') {
                    if chars.get(i + 2) == Some(&'/') {
                        out.push_str("(?:.*/)?");
                        i += 3;
                    } else {
                        out.push_str(".*");
                        i += 2;
                    }
                } else {
                    out.push_str("[^/]*");
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*')
                && chars.get(i + 2) == Some(&'*')
                && i + 3 == chars.len() =>
            {
                out.push_str("(?:/.*)?");
                i += 3;
            }
            '?' => {
                out.push_str("[^/]");
                i += 1;
            }
            '[' => {
                out.push('[');
                i += 1;
                if i < chars.len() && chars[i] == '!' {
                    out.push('^');
                    i += 1;
                } else if i < chars.len() && chars[i] == '^' {
                    out.push_str("\\^");
                    i += 1;
                }
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i];
                    out.push(c);
                    i += 1;
                    if c == ']' {
                        closed = true;
                        break;
                    }
                }
                if !closed {
                    out.push(']');
                }
            }
            c if ".+^${}()|\\".contains(c) => {
                out.push('\\');
                out.push(c);
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.push('$');
    out
}
