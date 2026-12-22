use super::non_code::{is_char_literal_prefix, is_cpp_raw_prefix, is_rust_lifetime};
use super::{
    file_lower_and_name, is_cpp_ext, is_ident_byte, is_js_ext, is_py_ext, matches_any_ext,
    LineCommentInfo,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CommentStyle {
    CLike,
    Python,
    HashWs,
    Ini,
    Properties,
    Html,
    Sql,
    Lua,
}

fn comment_style_for_file(file: &str) -> Option<CommentStyle> {
    let (lower, name) = file_lower_and_name(file);
    if lower.ends_with(".json") {
        return None;
    }
    if is_py_ext(&lower) {
        return Some(CommentStyle::Python);
    }
    if lower.ends_with(".ini") {
        return Some(CommentStyle::Ini);
    }
    if lower.ends_with(".properties") {
        return Some(CommentStyle::Properties);
    }
    if matches_any_ext(&lower, &[".html", ".htm", ".xml", ".svg", ".md", ".vue"]) {
        return Some(CommentStyle::Html);
    }
    if lower.ends_with(".sql") {
        return Some(CommentStyle::Sql);
    }
    if lower.ends_with(".lua") {
        return Some(CommentStyle::Lua);
    }
    if is_cpp_ext(&lower)
        || is_js_ext(&lower)
        || matches_any_ext(
            &lower,
            &[
                ".rs", ".go", ".java", ".cs", ".kt", ".kts", ".swift", ".dart", ".php", ".scala",
                ".groovy", ".jsonc", ".css", ".scss", ".less", ".proto", ".zig", ".v", ".sv",
            ],
        )
    {
        return Some(CommentStyle::CLike);
    }
    if matches_any_ext(
        &lower,
        &[
            ".sh",
            ".bash",
            ".zsh",
            ".fish",
            ".rb",
            ".pl",
            ".pm",
            ".yaml",
            ".yml",
            ".toml",
            ".mk",
            ".mak",
            ".env",
            ".cfg",
            ".conf",
            ".cmake",
            ".dockerfile",
            ".r",
            ".ps1",
        ],
    ) || matches!(
        name.as_str(),
        "makefile"
            | "gnumakefile"
            | "dockerfile"
            | ".env"
            | "cmakelists.txt"
            | ".gitignore"
            | ".gitattributes"
    ) || name.starts_with(".env.")
    {
        return Some(CommentStyle::HashWs);
    }
    None
}

/// 逐行分离代码与注释；未知或不支持注释的格式返回 `None`。
pub(super) fn scan_line_comments_impl(lines: &[&str], file: &str) -> Option<Vec<LineCommentInfo>> {
    let style = comment_style_for_file(file)?;
    match style {
        CommentStyle::CLike => Some(scan_clike_comments(lines, file)),
        CommentStyle::Python => Some(scan_python_comments(lines)),
        CommentStyle::HashWs => Some(scan_hash_comments(lines, file, false, false)),
        CommentStyle::Ini => Some(scan_hash_comments(lines, file, true, false)),
        CommentStyle::Properties => Some(scan_hash_comments(lines, file, false, true)),
        CommentStyle::Html => Some(scan_delim_block_comments(lines, b"<!--", b"-->")),
        CommentStyle::Sql => Some(scan_sql_comments(lines)),
        CommentStyle::Lua => Some(scan_lua_comments(lines)),
    }
}

fn scan_clike_comments(lines: &[&str], file: &str) -> Vec<LineCommentInfo> {
    let joined = lines.join("\n");
    let bytes = joined.as_bytes();
    let lower = file.to_ascii_lowercase();
    let is_go = lower.ends_with(".go");
    let is_rust = lower.ends_with(".rs");
    let is_js_like = is_js_ext(&lower);
    let allow_cpp_raw = is_cpp_ext(&lower);

    let mut out = Vec::with_capacity(lines.len());
    let mut cur = LineCommentInfo::default();
    let mut i = 0usize;
    let mut in_block = false;
    let mut in_str: Option<u8> = None;
    let mut in_raw_delim: Option<Vec<u8>> = None;
    let mut in_go_raw = false;
    let mut brace_depth = 0usize;
    let mut tpl_stack: Vec<usize> = Vec::new();
    let mut in_tpl = false;
    let mut comment_buf = String::new();

    let flush_line = |out: &mut Vec<LineCommentInfo>,
                      cur: &mut LineCommentInfo,
                      comment_buf: &mut String,
                      in_block: bool| {
        if !comment_buf.is_empty() {
            cur.comments.push(std::mem::take(comment_buf));
        }
        cur.exit_block_comment = in_block;
        out.push(std::mem::take(cur));
    };

    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();

        if in_block {
            if b == b'\n' {
                cur.has_comment = true;
                flush_line(&mut out, &mut cur, &mut comment_buf, true);
                i += 1;
                continue;
            }
            cur.has_comment = true;
            if b == b'*' && next == Some(b'/') {
                comment_buf.push_str("*/");
                cur.comments.push(std::mem::take(&mut comment_buf));
                cur.code.push(' ');
                in_block = false;
                i += 2;
                continue;
            }
            let ch_len = utf8_char_len(b);
            let end = (i + ch_len).min(bytes.len());
            comment_buf.push_str(&joined[i..end]);
            i = end;
            continue;
        }

        if let Some(ref delim) = in_raw_delim {
            if b == b'\n' {
                cur.has_code = true;
                flush_line(&mut out, &mut cur, &mut comment_buf, false);
                i += 1;
                continue;
            }
            cur.has_code = true;
            if b == b')'
                && i + 1 + delim.len() < bytes.len()
                && &bytes[i + 1..i + 1 + delim.len()] == delim.as_slice()
                && bytes[i + 1 + delim.len()] == b'"'
            {
                let end = i + 2 + delim.len();
                cur.code.push_str(&joined[i..end]);
                in_raw_delim = None;
                i = end;
                continue;
            }
            let ch_len = utf8_char_len(b);
            let end = (i + ch_len).min(bytes.len());
            cur.code.push_str(&joined[i..end]);
            i = end;
            continue;
        }

        if in_go_raw {
            if b == b'\n' {
                cur.has_code = true;
                flush_line(&mut out, &mut cur, &mut comment_buf, false);
                i += 1;
                continue;
            }
            cur.has_code = true;
            if b == b'`' {
                cur.code.push('`');
                in_go_raw = false;
                i += 1;
                continue;
            }
            let ch_len = utf8_char_len(b);
            let end = (i + ch_len).min(bytes.len());
            cur.code.push_str(&joined[i..end]);
            i = end;
            continue;
        }

        if in_tpl {
            if b == b'\n' {
                cur.has_code = true;
                flush_line(&mut out, &mut cur, &mut comment_buf, false);
                i += 1;
                continue;
            }
            cur.has_code = true;
            if b == b'\\' && next.is_some() {
                let end = if next == Some(b'\n') {
                    i + 1
                } else {
                    (i + 2).min(bytes.len())
                };
                cur.code.push_str(&joined[i..end]);
                i = end;
                continue;
            }
            if b == b'`' {
                cur.code.push('`');
                in_tpl = false;
                i += 1;
                continue;
            }
            if b == b'$' && next == Some(b'{') {
                cur.code.push_str("${");
                tpl_stack.push(brace_depth);
                in_tpl = false;
                i += 2;
                continue;
            }
            let ch_len = utf8_char_len(b);
            let end = (i + ch_len).min(bytes.len());
            cur.code.push_str(&joined[i..end]);
            i = end;
            continue;
        }

        if let Some(q) = in_str {
            if b == b'\n' {
                cur.has_code = true;
                if q == b'\'' {
                    in_str = None;
                }
                flush_line(&mut out, &mut cur, &mut comment_buf, false);
                i += 1;
                continue;
            }
            cur.has_code = true;
            if b == b'\\' && next.is_some() {
                let end = if next == Some(b'\n') {
                    i + 1
                } else {
                    (i + 2).min(bytes.len())
                };
                cur.code.push_str(&joined[i..end]);
                i = end;
                continue;
            }
            let ch_len = utf8_char_len(b);
            let end = (i + ch_len).min(bytes.len());
            cur.code.push_str(&joined[i..end]);
            if b == q {
                in_str = None;
            }
            i = end;
            continue;
        }

        if b == b'\n' {
            flush_line(&mut out, &mut cur, &mut comment_buf, false);
            i += 1;
            continue;
        }
        if b == b'/' && next == Some(b'/') {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            cur.has_comment = true;
            cur.comments.push(joined[start..i].to_string());
            continue;
        }
        if b == b'/' && next == Some(b'*') {
            cur.has_comment = true;
            comment_buf.push_str("/*");
            in_block = true;
            i += 2;
            continue;
        }
        if allow_cpp_raw && b == b'R' && next == Some(b'"') && is_cpp_raw_prefix(bytes, i) {
            let mut j = i + 2;
            let mut ok = true;
            while j < bytes.len() && bytes[j] != b'(' {
                if bytes[j].is_ascii_whitespace() || bytes[j] == b'\\' || j - (i + 2) > 16 {
                    ok = false;
                    break;
                }
                j += 1;
            }
            if ok && j < bytes.len() {
                let delim = bytes[i + 2..j].to_vec();
                cur.has_code = true;
                cur.code.push_str(&joined[i..j + 1]);
                in_raw_delim = Some(delim);
                i = j + 1;
                continue;
            }
        }
        if b == b'"' {
            cur.has_code = true;
            cur.code.push('"');
            in_str = Some(b'"');
            i += 1;
            continue;
        }
        if b == b'\'' {
            let prefixed = is_char_literal_prefix(bytes, i);
            if !prefixed && i > 0 && is_ident_byte(bytes[i - 1]) {
                cur.has_code = true;
                cur.code.push('\'');
                i += 1;
                continue;
            }
            if is_rust && !prefixed && is_rust_lifetime(bytes, i) {
                cur.has_code = true;
                cur.code.push('\'');
                i += 1;
                continue;
            }
            cur.has_code = true;
            cur.code.push('\'');
            in_str = Some(b'\'');
            i += 1;
            continue;
        }
        if b == b'`' {
            cur.has_code = true;
            cur.code.push('`');
            if is_go {
                in_go_raw = true;
            } else if is_js_like || !is_rust {
                in_tpl = true;
            }
            i += 1;
            continue;
        }
        if b == b'{' {
            brace_depth += 1;
        } else if b == b'}' {
            if tpl_stack.last() == Some(&brace_depth) {
                tpl_stack.pop();
                in_tpl = true;
                cur.has_code = true;
                cur.code.push('}');
                i += 1;
                continue;
            }
            brace_depth = brace_depth.saturating_sub(1);
        }
        if !b.is_ascii_whitespace() {
            cur.has_code = true;
        }
        let ch_len = utf8_char_len(b);
        let end = (i + ch_len).min(bytes.len());
        cur.code.push_str(&joined[i..end]);
        i = end;
    }

    if !lines.is_empty() {
        flush_line(&mut out, &mut cur, &mut comment_buf, in_block);
    }
    out
}

fn scan_python_comments(lines: &[&str]) -> Vec<LineCommentInfo> {
    let mut out = Vec::with_capacity(lines.len());
    let mut in_triple: Option<u8> = None;

    for &line in lines {
        let mut info = LineCommentInfo::default();
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut in_str: Option<u8> = None;

        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = in_triple {
                info.has_code = true;
                if b == b'\\' && i + 1 < bytes.len() {
                    let end = (i + 2).min(bytes.len());
                    info.code.push_str(&line[i..end]);
                    i = end;
                    continue;
                }
                if b == q && bytes.get(i + 1) == Some(&q) && bytes.get(i + 2) == Some(&q) {
                    info.code.push_str(&line[i..i + 3]);
                    in_triple = None;
                    i += 3;
                    continue;
                }
                let end = (i + utf8_char_len(b)).min(bytes.len());
                info.code.push_str(&line[i..end]);
                i = end;
                continue;
            }
            if let Some(q) = in_str {
                info.has_code = true;
                if b == b'\\' && i + 1 < bytes.len() {
                    let end = (i + 2).min(bytes.len());
                    info.code.push_str(&line[i..end]);
                    i = end;
                    continue;
                }
                let end = (i + utf8_char_len(b)).min(bytes.len());
                info.code.push_str(&line[i..end]);
                if b == q {
                    in_str = None;
                }
                i = end;
                continue;
            }
            if b == b'#' {
                info.has_comment = true;
                info.comments.push(line[i..].to_string());
                break;
            }
            if b == b'"' || b == b'\'' {
                info.has_code = true;
                if bytes.get(i + 1) == Some(&b) && bytes.get(i + 2) == Some(&b) {
                    info.code.push_str(&line[i..i + 3]);
                    in_triple = Some(b);
                    i += 3;
                    continue;
                }
                info.code.push(b as char);
                in_str = Some(b);
                i += 1;
                continue;
            }
            if !b.is_ascii_whitespace() {
                info.has_code = true;
            }
            let end = (i + utf8_char_len(b)).min(bytes.len());
            info.code.push_str(&line[i..end]);
            i = end;
        }
        info.exit_block_comment = false;
        out.push(info);
    }
    out
}

fn scan_hash_comments(
    lines: &[&str],
    file: &str,
    allow_semi_start: bool,
    allow_bang_start: bool,
) -> Vec<LineCommentInfo> {
    let lower = file.to_ascii_lowercase();
    let is_yaml = lower.ends_with(".yaml") || lower.ends_with(".yml");
    let mut out = Vec::with_capacity(lines.len());
    for &line in lines {
        let mut info = LineCommentInfo::default();
        let bytes = line.as_bytes();
        let first_non_ws = bytes.iter().position(|&b| !b.is_ascii_whitespace());
        if let Some(pos) = first_non_ws {
            let b0 = bytes[pos];
            if b0 == b'#' || (allow_semi_start && b0 == b';') || (allow_bang_start && b0 == b'!') {
                info.has_comment = true;
                info.comments.push(line[pos..].to_string());
                out.push(info);
                continue;
            }
        }
        if allow_semi_start || allow_bang_start {
            // INI/properties 保守起见只把整行注释视为注释。
            info.has_code = first_non_ws.is_some();
            info.code.push_str(line);
            out.push(info);
            continue;
        }
        let mut i = 0usize;
        let mut in_str: Option<u8> = None;
        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = in_str {
                info.has_code = true;
                if is_yaml && q == b'\'' && b == b'\'' && bytes.get(i + 1) == Some(&b'\'') {
                    info.code.push_str("''");
                    i += 2;
                    continue;
                }
                if b == b'\\' && (q == b'"' || !is_yaml) && i + 1 < bytes.len() {
                    let end = (i + 2).min(bytes.len());
                    info.code.push_str(&line[i..end]);
                    i = end;
                    continue;
                }
                let end = (i + utf8_char_len(b)).min(bytes.len());
                info.code.push_str(&line[i..end]);
                if b == q {
                    in_str = None;
                }
                i = end;
                continue;
            }
            if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
                info.has_comment = true;
                info.comments.push(line[i..].to_string());
                break;
            }
            if b == b'"' || b == b'\'' {
                info.has_code = true;
                info.code.push(b as char);
                in_str = Some(b);
                i += 1;
                continue;
            }
            if !b.is_ascii_whitespace() {
                info.has_code = true;
            }
            let end = (i + utf8_char_len(b)).min(bytes.len());
            info.code.push_str(&line[i..end]);
            i = end;
        }
        out.push(info);
    }
    out
}

fn scan_delim_block_comments(lines: &[&str], open: &[u8], close: &[u8]) -> Vec<LineCommentInfo> {
    let mut out = Vec::with_capacity(lines.len());
    let mut in_block = false;
    for &line in lines {
        let mut info = LineCommentInfo::default();
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut buf = String::new();
        while i < bytes.len() {
            if in_block {
                info.has_comment = true;
                if bytes[i..].starts_with(close) {
                    buf.push_str(&line[i..i + close.len()]);
                    info.comments.push(std::mem::take(&mut buf));
                    info.code.push(' ');
                    in_block = false;
                    i += close.len();
                    continue;
                }
                let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
                buf.push_str(&line[i..end]);
                i = end;
                continue;
            }
            if bytes[i..].starts_with(open) {
                info.has_comment = true;
                buf.push_str(&line[i..i + open.len()]);
                in_block = true;
                i += open.len();
                continue;
            }
            if !bytes[i].is_ascii_whitespace() {
                info.has_code = true;
            }
            let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
            info.code.push_str(&line[i..end]);
            i = end;
        }
        if !buf.is_empty() {
            info.comments.push(buf);
        }
        info.exit_block_comment = in_block;
        out.push(info);
    }
    out
}

fn scan_sql_comments(lines: &[&str]) -> Vec<LineCommentInfo> {
    let mut out = Vec::with_capacity(lines.len());
    let mut in_block = false;
    for &line in lines {
        let mut info = LineCommentInfo::default();
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut in_str = false;
        let mut buf = String::new();
        while i < bytes.len() {
            if in_block {
                info.has_comment = true;
                if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    buf.push_str("*/");
                    info.comments.push(std::mem::take(&mut buf));
                    info.code.push(' ');
                    in_block = false;
                    i += 2;
                    continue;
                }
                let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
                buf.push_str(&line[i..end]);
                i = end;
                continue;
            }
            if in_str {
                info.has_code = true;
                if bytes[i] == b'\'' {
                    if bytes.get(i + 1) == Some(&b'\'') {
                        info.code.push_str("''");
                        i += 2;
                        continue;
                    }
                    info.code.push('\'');
                    in_str = false;
                    i += 1;
                    continue;
                }
                let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
                info.code.push_str(&line[i..end]);
                i = end;
                continue;
            }
            if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'-') {
                info.has_comment = true;
                info.comments.push(line[i..].to_string());
                break;
            }
            if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                info.has_comment = true;
                buf.push_str("/*");
                in_block = true;
                i += 2;
                continue;
            }
            if bytes[i] == b'\'' {
                info.has_code = true;
                info.code.push('\'');
                in_str = true;
                i += 1;
                continue;
            }
            if !bytes[i].is_ascii_whitespace() {
                info.has_code = true;
            }
            let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
            info.code.push_str(&line[i..end]);
            i = end;
        }
        if !buf.is_empty() {
            info.comments.push(buf);
        }
        info.exit_block_comment = in_block;
        out.push(info);
    }
    out
}

fn scan_lua_comments(lines: &[&str]) -> Vec<LineCommentInfo> {
    let mut out = Vec::with_capacity(lines.len());
    let mut block_eq: Option<usize> = None;
    for &line in lines {
        let mut info = LineCommentInfo::default();
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut in_str: Option<u8> = None;
        let mut buf = String::new();
        while i < bytes.len() {
            if let Some(eq) = block_eq {
                info.has_comment = true;
                if bytes[i] == b']' {
                    let mut m = i + 1;
                    let mut matched = 0usize;
                    while matched < eq && bytes.get(m) == Some(&b'=') {
                        matched += 1;
                        m += 1;
                    }
                    if matched == eq && bytes.get(m) == Some(&b']') {
                        buf.push_str(&line[i..m + 1]);
                        info.comments.push(std::mem::take(&mut buf));
                        info.code.push(' ');
                        block_eq = None;
                        i = m + 1;
                        continue;
                    }
                }
                let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
                buf.push_str(&line[i..end]);
                i = end;
                continue;
            }
            if let Some(q) = in_str {
                info.has_code = true;
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    let end = (i + 2).min(bytes.len());
                    info.code.push_str(&line[i..end]);
                    i = end;
                    continue;
                }
                let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
                info.code.push_str(&line[i..end]);
                if bytes[i] == q {
                    in_str = None;
                }
                i = end;
                continue;
            }
            if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'-') {
                info.has_comment = true;
                if bytes.get(i + 2) == Some(&b'[') {
                    let mut eq = 0usize;
                    let mut j = i + 3;
                    while bytes.get(j) == Some(&b'=') {
                        eq += 1;
                        j += 1;
                    }
                    if bytes.get(j) == Some(&b'[') {
                        buf.push_str(&line[i..j + 1]);
                        block_eq = Some(eq);
                        i = j + 1;
                        continue;
                    }
                }
                info.comments.push(line[i..].to_string());
                break;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                info.has_code = true;
                info.code.push(bytes[i] as char);
                in_str = Some(bytes[i]);
                i += 1;
                continue;
            }
            if !bytes[i].is_ascii_whitespace() {
                info.has_code = true;
            }
            let end = (i + utf8_char_len(bytes[i])).min(bytes.len());
            info.code.push_str(&line[i..end]);
            i = end;
        }
        if !buf.is_empty() {
            info.comments.push(buf);
        }
        info.exit_block_comment = block_eq.is_some();
        out.push(info);
    }
    out
}

fn utf8_char_len(first_byte: u8) -> usize {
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
