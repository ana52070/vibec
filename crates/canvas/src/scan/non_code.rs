use super::{is_ident_byte, matches_any_ext};

pub(super) fn brace_non_code_spans(bytes: &[u8], file: &str) -> Vec<(usize, usize)> {
    let lower = file.to_ascii_lowercase();
    let is_go = lower.ends_with(".go");
    let is_rust = lower.ends_with(".rs");
    let is_js_like = matches_any_ext(
        &lower,
        &[".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".mts", ".cts"],
    );
    let allow_cpp_raw = !is_go && !is_rust && !is_js_like;

    let mut spans = Vec::new();
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    // 记录 JS/TS 模板字符串进入 `${` 时的外层 brace_depth。
    let mut tpl_stack: Vec<usize> = Vec::new();
    let mut in_tpl = false;
    let mut tpl_start = 0usize;

    while i < bytes.len() {
        if in_tpl {
            match bytes[i] {
                b'\\' => {
                    i = (i + 2).min(bytes.len());
                }
                b'`' => {
                    spans.push((tpl_start, i + 1));
                    in_tpl = false;
                    i += 1;
                }
                b'$' if bytes.get(i + 1) == Some(&b'{') => {
                    spans.push((tpl_start, i + 2));
                    tpl_stack.push(brace_depth);
                    in_tpl = false;
                    i += 2;
                }
                _ => i += 1,
            }
            continue;
        }

        let b = bytes[i];
        let next = bytes.get(i + 1).copied();

        if b == b'/' && next == Some(b'/') {
            let start = i;
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push((start, i));
            continue;
        }
        if b == b'/' && next == Some(b'*') {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < bytes.len() {
                i + 2
            } else {
                bytes.len()
            };
            spans.push((start, i));
            continue;
        }
        if allow_cpp_raw && b == b'R' && next == Some(b'"') && is_cpp_raw_prefix(bytes, i) {
            if let Some(end) = scan_cpp_raw_string(bytes, i + 2) {
                spans.push((i, end));
                i = end;
                continue;
            }
        }
        if b == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            spans.push((start, i));
            continue;
        }
        if b == b'\'' {
            let prefixed = is_char_literal_prefix(bytes, i);
            // C++14 数字分隔符（如 `1'000`、`0xFF'AA`）不作为字符字面量开头。
            if !prefixed && i > 0 && is_ident_byte(bytes[i - 1]) {
                i += 1;
                continue;
            }
            // Rust 生命周期（如 `'a`、`'_`）不作为字符字面量开头。
            if is_rust && !prefixed && is_rust_lifetime(bytes, i) {
                i += 1;
                continue;
            }
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b'\'' {
                    i += 1;
                    break;
                } else if bytes[i] == b'\n' {
                    break;
                } else {
                    i += 1;
                }
            }
            spans.push((start, i));
            continue;
        }
        if b == b'`' {
            if is_go {
                let start = i;
                i += 1;
                while i < bytes.len() && bytes[i] != b'`' {
                    i += 1;
                }
                i = (i + 1).min(bytes.len());
                spans.push((start, i));
            } else {
                in_tpl = true;
                tpl_start = i;
                i += 1;
            }
            continue;
        }
        if b == b'{' {
            brace_depth += 1;
        } else if b == b'}' {
            if tpl_stack.last() == Some(&brace_depth) {
                tpl_stack.pop();
                in_tpl = true;
                tpl_start = i;
                i += 1;
                continue;
            }
            brace_depth = brace_depth.saturating_sub(1);
        }
        i += 1;
    }

    if in_tpl && tpl_start < bytes.len() {
        spans.push((tpl_start, bytes.len()));
    }
    spans
}

pub(super) fn is_cpp_raw_prefix(bytes: &[u8], r_idx: usize) -> bool {
    if r_idx == 0 {
        return true;
    }
    let prev = bytes[r_idx - 1];
    if !is_ident_byte(prev) {
        return true;
    }
    if matches!(prev, b'L' | b'u' | b'U') {
        return r_idx == 1 || !is_ident_byte(bytes[r_idx - 2]);
    }
    if prev == b'8' && r_idx >= 2 && bytes[r_idx - 2] == b'u' {
        return r_idx == 2 || !is_ident_byte(bytes[r_idx - 3]);
    }
    false
}

pub(super) fn scan_cpp_raw_string(bytes: &[u8], delim_start: usize) -> Option<usize> {
    let mut j = delim_start;
    while j < bytes.len() && bytes[j] != b'(' {
        let b = bytes[j];
        if b.is_ascii_whitespace() || b == b'\\' || j - delim_start > 16 {
            return None;
        }
        j += 1;
    }
    if j >= bytes.len() {
        return None;
    }
    let delim = &bytes[delim_start..j];
    let mut k = j + 1;
    while k < bytes.len() {
        if bytes[k] == b')'
            && k + 1 + delim.len() < bytes.len()
            && &bytes[k + 1..k + 1 + delim.len()] == delim
            && bytes[k + 1 + delim.len()] == b'"'
        {
            return Some(k + 2 + delim.len());
        }
        k += 1;
    }
    // 未闭合的原始字符串安全走到文件末尾。
    Some(bytes.len())
}

pub(super) fn is_char_literal_prefix(bytes: &[u8], quote_idx: usize) -> bool {
    if quote_idx == 0 {
        return false;
    }
    let prev = bytes[quote_idx - 1];
    if matches!(prev, b'L' | b'u' | b'U' | b'b') {
        return quote_idx == 1 || !is_ident_byte(bytes[quote_idx - 2]);
    }
    if prev == b'8' && quote_idx >= 2 && bytes[quote_idx - 2] == b'u' {
        return quote_idx == 2 || !is_ident_byte(bytes[quote_idx - 3]);
    }
    false
}

pub(super) fn is_rust_lifetime(bytes: &[u8], quote_idx: usize) -> bool {
    let Some(&c1) = bytes.get(quote_idx + 1) else {
        return false;
    };
    if !(c1.is_ascii_alphabetic() || c1 == b'_') {
        return false;
    }
    bytes.get(quote_idx + 2) != Some(&b'\'')
}

pub(super) fn python_non_code_spans(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'#' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push((start, i));
            continue;
        }
        if b == b'"' || b == b'\'' {
            let start = i;
            if bytes.get(i + 1) == Some(&b) && bytes.get(i + 2) == Some(&b) {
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
            } else {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                    } else if bytes[i] == b {
                        i += 1;
                        break;
                    } else if bytes[i] == b'\n' {
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            spans.push((start, i));
            continue;
        }
        i += 1;
    }
    spans
}

pub(super) fn hash_non_code_spans(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'#' && (i == 0 || bytes[i - 1] == b'\n' || bytes[i - 1].is_ascii_whitespace()) {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push((start, i));
            continue;
        }
        if b == b'"' || b == b'\'' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && b == b'"' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            spans.push((start, i));
            continue;
        }
        i += 1;
    }
    spans
}

pub(super) fn sql_non_code_spans(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        if b == b'-' && next == Some(b'-') {
            let start = i;
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push((start, i));
            continue;
        }
        if b == b'/' && next == Some(b'*') {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < bytes.len() {
                i + 2
            } else {
                bytes.len()
            };
            spans.push((start, i));
            continue;
        }
        if b == b'\'' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\'' {
                    if bytes.get(i + 1) == Some(&b'\'') {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            spans.push((start, i));
            continue;
        }
        i += 1;
    }
    spans
}

pub(super) fn lua_non_code_spans(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        if b == b'-' && next == Some(b'-') {
            let start = i;
            if let Some(end) = lua_long_bracket_end(bytes, i + 2) {
                spans.push((start, end));
                i = end;
                continue;
            }
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push((start, i));
            continue;
        }
        if b == b'"' || b == b'\'' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b {
                    i += 1;
                    break;
                } else if bytes[i] == b'\n' {
                    break;
                } else {
                    i += 1;
                }
            }
            spans.push((start, i));
            continue;
        }
        i += 1;
    }
    spans
}

pub(super) fn lua_long_bracket_end(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'[') {
        return None;
    }
    let mut eq = 0usize;
    let mut j = start + 1;
    while bytes.get(j) == Some(&b'=') {
        eq += 1;
        j += 1;
    }
    if bytes.get(j) != Some(&b'[') {
        return None;
    }
    let mut k = j + 1;
    while k < bytes.len() {
        if bytes[k] == b']' {
            let mut m = k + 1;
            let mut matched = 0usize;
            while matched < eq && bytes.get(m) == Some(&b'=') {
                matched += 1;
                m += 1;
            }
            if matched == eq && bytes.get(m) == Some(&b']') {
                return Some(m + 1);
            }
        }
        k += 1;
    }
    Some(bytes.len())
}

pub(super) fn html_comment_spans(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        if &bytes[i..i + 4] == b"<!--" {
            let start = i;
            i += 4;
            while i + 2 < bytes.len() && &bytes[i..i + 3] != b"-->" {
                i += 1;
            }
            i = if i + 2 < bytes.len() {
                i + 3
            } else {
                bytes.len()
            };
            spans.push((start, i));
            continue;
        }
        i += 1;
    }
    spans
}
