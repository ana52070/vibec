//! 函数体范围定位：花括号语言跳过注释/字符串/字符/数字分隔符/原始字符串/模板字符串，Python 按缩进定位。
mod comments;
mod func;
mod items;
mod non_code;

use comments::scan_line_comments_impl;
use func::{find_brace_function, find_python_function};
use items::scan_items_impl;
use non_code::{
    brace_non_code_spans, hash_non_code_spans, html_comment_spans, lua_non_code_spans,
    python_non_code_spans, sql_non_code_spans,
};
#[derive(Clone, Debug)]
pub struct FnSpan {
    /// 1 起的函数起始行号。
    pub line: usize,
    /// 函数定义行行首的字节偏移。
    pub start_byte: usize,
    /// 步骤锚点搜索上界（`}` 后 1 字节，Python 为结尾行行尾）。
    pub anchor_end_byte: usize,
    /// 函数全部源码行（不含换行符）。
    pub code: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Gbk,
    Lossy,
}

pub fn decode_text_with_encoding(bytes: &[u8]) -> (String, TextEncoding) {
    let without_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let (decoded, enc) = if let Ok(s) = std::str::from_utf8(without_bom) {
        (s.to_owned(), TextEncoding::Utf8)
    } else if let Some(cow) =
        encoding_rs::GBK.decode_without_bom_handling_and_without_replacement(bytes)
    {
        (cow.into_owned(), TextEncoding::Gbk)
    } else {
        (
            String::from_utf8_lossy(without_bom).into_owned(),
            TextEncoding::Lossy,
        )
    };
    let text = if decoded.contains("\r\n") {
        decoded.replace("\r\n", "\n")
    } else {
        decoded
    };
    (text, enc)
}

pub fn decode_text(bytes: &[u8]) -> String {
    decode_text_with_encoding(bytes).0
}

pub fn is_python_file(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".py") || lower.ends_with(".pyw")
}

pub fn find_function(text: &str, file: &str, sig: &str) -> Option<FnSpan> {
    if sig.is_empty() {
        return None;
    }
    if is_python_file(file) {
        find_python_function(text, sig)
    } else {
        find_brace_function(text, file, sig)
    }
}

pub(super) fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub(super) fn matches_any_ext(lower: &str, exts: &[&str]) -> bool {
    exts.iter().any(|ext| lower.ends_with(ext))
}

pub(super) fn first_span_after(spans: &[(usize, usize)], idx: usize) -> usize {
    spans.partition_point(|&(_, end)| end <= idx)
}

pub(super) fn advance_in_spans(spans: &[(usize, usize)], sp: &mut usize, idx: usize) -> bool {
    while *sp < spans.len() && spans[*sp].1 <= idx {
        *sp += 1;
    }
    *sp < spans.len() && spans[*sp].0 <= idx && idx < spans[*sp].1
}

pub(super) fn is_in_spans(spans: &[(usize, usize)], idx: usize) -> bool {
    let sp = first_span_after(spans, idx);
    sp < spans.len() && spans[sp].0 <= idx && idx < spans[sp].1
}

pub(super) fn line_start(bytes: &[u8], pos: usize) -> usize {
    bytes[..pos]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1)
}

pub(super) fn line_end(bytes: &[u8], pos: usize) -> usize {
    bytes[pos..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |i| pos + i)
}

pub fn count_lines_before(bytes: &[u8], pos: usize) -> usize {
    bytes[..pos].iter().filter(|&&b| b == b'\n').count()
}

/// 预计算每行起始字节偏移（1 起行号用 `line_of_offset` 二分查询）。
pub(crate) fn line_starts(bytes: &[u8]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(bytes.len() / 32 + 2);
    starts.push(0);
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    starts
}

pub(crate) fn line_of_offset(starts: &[usize], pos: usize) -> usize {
    starts.partition_point(|&s| s <= pos).max(1)
}

pub(crate) fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

pub(crate) fn is_ident_cont(b: u8) -> bool {
    is_ident_byte(b)
}

pub(super) fn file_lower_and_name(file: &str) -> (String, String) {
    let lower = file.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower).to_string();
    (lower, name)
}

pub(super) fn is_cpp_ext(lower: &str) -> bool {
    matches_any_ext(
        lower,
        &[
            ".c", ".h", ".cc", ".hh", ".cpp", ".hpp", ".cxx", ".hxx", ".inl", ".ipp", ".m", ".mm",
            ".tpp", ".cu", ".cuh",
        ],
    )
}

pub(super) fn is_js_ext(lower: &str) -> bool {
    matches_any_ext(
        lower,
        &[".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".mts", ".cts"],
    )
}

pub(super) fn is_py_ext(lower: &str) -> bool {
    matches_any_ext(lower, &[".py", ".pyw", ".pyi"])
}

/// 按语言返回注释/字符串的非代码区间（半开字节区间，有序不重叠）。
pub(crate) fn non_code_spans(bytes: &[u8], file: &str) -> Vec<(usize, usize)> {
    let (lower, name) = file_lower_and_name(file);
    if is_py_ext(&lower) {
        return python_non_code_spans(bytes);
    }
    if matches_any_ext(&lower, &[".sql"]) {
        return sql_non_code_spans(bytes);
    }
    if matches_any_ext(&lower, &[".lua"]) {
        return lua_non_code_spans(bytes);
    }
    if matches_any_ext(&lower, &[".html", ".htm", ".xml", ".svg", ".vue"]) {
        return html_comment_spans(bytes);
    }
    if matches_any_ext(
        &lower,
        &[
            ".sh", ".bash", ".zsh", ".fish", ".rb", ".pl", ".pm", ".r", ".ps1", ".cmake",
        ],
    ) || name == "cmakelists.txt"
    {
        return hash_non_code_spans(bytes);
    }
    brace_non_code_spans(bytes, file)
}

// ---------- 代码条目（函数/类）扫描 ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemKind {
    Func,
    Class,
}

#[derive(Clone, Debug)]
pub(crate) struct CodeItem {
    pub name: String,
    pub short_name: String,
    pub kind: ItemKind,
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    #[allow(dead_code)]
    pub end_byte: usize,
    pub sig_end_byte: usize,
}

pub(crate) fn scan_items(text: &str, file: &str) -> Vec<CodeItem> {
    scan_items_impl(text, file)
}

// ---------- 行级注释分析（供 skip = "comment" 使用） ----------

#[derive(Clone, Debug, Default)]
pub(crate) struct LineCommentInfo {
    pub code: String,
    pub comments: Vec<String>,
    pub has_comment: bool,
    pub has_code: bool,
    pub exit_block_comment: bool,
}

/// 逐行分离代码与注释；未知或不支持注释的格式返回 `None`。
pub(crate) fn scan_line_comments(lines: &[&str], file: &str) -> Option<Vec<LineCommentInfo>> {
    scan_line_comments_impl(lines, file)
}
