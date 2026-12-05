//! 工程全文搜索，坐标以 Unicode 字符计数。
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchQuery {
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include: Option<String>,
    #[serde(default = "default_max")]
    pub max_results: usize,
    pub include_excluded: bool,
}
fn default_max() -> usize {
    2000
}
impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            case_sensitive: false,
            whole_word: false,
            regex: false,
            include: None,
            max_results: default_max(),
            include_excluded: false,
        }
    }
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub files: Vec<FileHits>,
    pub total: usize,
    pub truncated: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHits {
    pub rel: String,
    pub hits: Vec<Hit>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub line: usize,
    pub col: usize,
    pub len: usize,
    pub text: String,
    /// 截取内容在原行中的字符偏移，用于保留原始列号并正确高亮。
    pub text_start: usize,
}

/// 入口层也使用同一编译器校验，避免非法表达式被误报为没有结果。
pub fn compile_query(q: &SearchQuery) -> Result<Regex, regex::Error> {
    let pattern = if q.regex { q.query.clone() } else { regex::escape(&q.query) };
    let pattern = if q.whole_word { format!(r"\b(?:{pattern})\b") } else { pattern };
    RegexBuilder::new(&pattern).case_insensitive(!q.case_sensitive).build()
}

fn include_pattern(include: &str) -> Option<Regex> {
    if !include.contains(['*', '?']) {
        return None;
    }
    let mut pattern = String::from("^");
    for c in include.chars() {
        match c {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            _ => pattern.push_str(&regex::escape(&c.to_string())),
        }
    }
    pattern.push('$');
    Regex::new(&pattern).ok()
}

pub fn search(root: &Path, q: &SearchQuery) -> SearchResult {
    let mut result = SearchResult::default();
    if q.query.is_empty() {
        return result;
    }
    let Ok(pattern) = compile_query(q) else {
        return result;
    };
    let include = q.include.as_deref().unwrap_or("").replace('\\', "/");
    let glob = include_pattern(&include);
    let excluded = crate::store::default_exclude();
    let walker = walkdir::WalkDir::new(root).sort_by_file_name().into_iter().filter_entry(|e| {
        if e.depth() == 0 || !e.file_type().is_dir() {
            return true;
        }
        let name = e.file_name().to_string_lossy();
        ![".git", "node_modules", "target"].iter().any(|d| name.eq_ignore_ascii_case(d))
            && (q.include_excluded || !excluded.iter().any(|d| name.eq_ignore_ascii_case(d)))
    });
    const MAX_FILE: u64 = 2 * 1024 * 1024;
    for entry in walker.flatten() {
        if !entry.file_type().is_file() || entry.metadata().map(|m| m.len() > MAX_FILE).unwrap_or(true) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !include.is_empty() && !glob.as_ref().map(|g| g.is_match(&rel)).unwrap_or_else(|| rel.contains(&include)) {
            continue;
        }
        let Ok(file) = std::fs::File::open(entry.path()) else {
            continue;
        };
        let mut bytes = Vec::new();
        if file.take(MAX_FILE + 1).read_to_end(&mut bytes).is_err()
            || bytes.len() as u64 > MAX_FILE
            || bytes.iter().take(8192).any(|&b| b == 0)
        {
            continue;
        }
        let (content, _) = crate::text::decode(&bytes);
        let mut hits = Vec::new();
        for (line, text) in content.lines().enumerate() {
            for m in pattern.find_iter(text) {
                if result.total >= q.max_results {
                    if !hits.is_empty() {
                        result.files.push(FileHits { rel, hits });
                    }
                    result.truncated = true;
                    return result;
                }
                let col = text[..m.start()].chars().count();
                let len = m.as_str().chars().count();
                let count = text.chars().count();
                let start = if count <= 300 { 0 } else { col.saturating_sub(80).min(count.saturating_sub(300)) };
                // 命中超过窗口时，从命中首字符开始展示。
                let start = if col + len.min(300) > start + 300 { col } else { start };
                hits.push(Hit { line: line + 1, col, len, text: text.chars().skip(start).take(300).collect(), text_start: start });
                result.total += 1;
            }
        }
        if !hits.is_empty() {
            result.files.push(FileHits { rel, hits });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!("vibec-search-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn put(&self, rel: &str, data: impl AsRef<[u8]>) {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, data).unwrap();
        }
        fn query(&self, query: &str) -> SearchQuery {
            SearchQuery { query: query.into(), max_results: 2000, ..Default::default() }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn gbk_chinese_columns() {
        let f = Fixture::new();
        f.put("main.c", b"// \xd6\xd0\xce\xc4 needle\r\n");
        let r = search(&f.0, &f.query("中文"));
        assert_eq!(r.total, 1);
        assert_eq!(r.files[0].hits[0].col, 3);
        assert_eq!(r.files[0].hits[0].len, 2);
        assert_eq!(r.files[0].hits[0].text, "// 中文 needle");
    }
    #[test]
    fn plain_case_word_and_regex() {
        let f = Fixture::new();
        f.put("src/a.cpp", "中文 foo Foo food\nfoo42 FOO\n");
        let mut q = f.query("foo");
        assert_eq!(search(&f.0, &q).total, 5);
        q.case_sensitive = true;
        assert_eq!(search(&f.0, &q).total, 3);
        q.whole_word = true;
        let r = search(&f.0, &q);
        assert_eq!(r.total, 1);
        assert_eq!(r.files[0].hits[0].col, 3);
        q.regex = true;
        q.whole_word = false;
        q.query = "foo\\d+".into();
        assert_eq!(search(&f.0, &q).total, 1);
    }
    #[test]
    fn limit_and_long_unicode_line() {
        let f = Fixture::new();
        f.put("a", format!("{}needle\nneedle\n", "中".repeat(500)));
        let mut q = f.query("needle");
        q.max_results = 1;
        let r = search(&f.0, &q);
        assert_eq!(r.total, 1);
        assert!(r.truncated);
        let h = &r.files[0].hits[0];
        assert_eq!(h.col, 500);
        assert_eq!(h.len, 6);
        assert!(h.text.chars().count() <= 300);
        assert!(h.text.contains("needle"));
        assert!(h.text_start > 0);
        q.max_results = 2;
        assert!(!search(&f.0, &q).truncated);
    }
    #[test]
    fn skips_binary_large_and_excluded_and_supports_include() {
        let f = Fixture::new();
        f.put("src/a.cpp", "needle");
        f.put("src/a.h", "needle");
        f.put("binary", b"needle\0");
        let mut huge = b"needle".to_vec();
        huge.resize(2 * 1024 * 1024 + 1, b'x');
        f.put("huge", huge);
        f.put("vendor/v.cpp", "needle");
        for d in [".git", "node_modules", "target"] {
            f.put(&format!("{d}/x.cpp"), "needle");
        }
        let mut q = f.query("needle");
        assert_eq!(search(&f.0, &q).total, 3);
        q.include = Some("*.cpp".into());
        assert_eq!(search(&f.0, &q).total, 2);
        q.include_excluded = true;
        assert_eq!(search(&f.0, &q).total, 2);
        q.include = Some("src/".into());
        assert_eq!(search(&f.0, &q).total, 2);
    }
    #[test]
    fn defaults_invalid_empty_lossy_and_zero_width() {
        let q: SearchQuery = serde_json::from_str(r#"{"query":"x"}"#).unwrap();
        assert_eq!(q.max_results, 2000);
        let f = Fixture::new();
        f.put("a", b"\xff needle\n");
        assert_eq!(search(&f.0, &f.query("needle")).total, 1);
        assert_eq!(search(&f.0, &f.query("")).total, 0);
        let mut q = f.query("[");
        q.regex = true;
        assert_eq!(search(&f.0, &q).total, 0);
        q.query = "^".into();
        assert_eq!(search(&f.0, &q).total, 1);
    }
    #[test]
    fn windows_lines_glob_and_zero_limit() {
        let f = Fixture::new();
        f.put("src/a.cpp", "中文 needle\r\nneedle needle\r\n");
        f.put("src/b.h", "needle");
        let mut q = f.query("needle");
        q.include = Some("src/?.cpp".into());
        let r = search(&f.0, &q);
        assert_eq!(r.total, 3);
        assert_eq!(r.files[0].hits[1].line, 2);
        assert_eq!(r.files[0].hits[2].col, 7);
        assert!(!r.files[0].hits[0].text.ends_with('\r'));
        q.max_results = 0;
        let r = search(&f.0, &q);
        assert_eq!(r.total, 0);
        assert!(r.truncated);
        assert!(r.files.is_empty());
    }
}
