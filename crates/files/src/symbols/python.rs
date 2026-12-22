use super::{is_ident_cont, is_ident_start, make_sig, Symbol};

// ---------------------------------------------------------------------------
// Python extractor
// ---------------------------------------------------------------------------

pub(super) fn parse_python(path: &str, src: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    let lines: Vec<&str> = src.lines().collect();
    // (indent, name, is_class)
    let mut scopes: Vec<(usize, String, bool)> = Vec::new();
    let mut in_triple: Option<&'static str> = None;
    let mut i = 0usize;

    while i < lines.len() {
        let raw = lines[i];
        if let Some(q) = in_triple {
            if contains_unescaped_triple(raw, q) {
                in_triple = None;
            }
            i += 1;
            continue;
        }
        let trimmed = raw.trim_start_matches([' ', '\t']);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if let Some(q) = starts_or_opens_triple(trimmed) {
            in_triple = Some(q);
            i += 1;
            continue;
        }

        let indent = raw
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum::<usize>();

        while let Some(&(top_indent, _, _)) = scopes.last() {
            if indent <= top_indent {
                scopes.pop();
            } else {
                break;
            }
        }

        // 若处于函数作用域内部，跳过局部变量、嵌套语句。
        if scopes.iter().any(|(_, _, is_cls)| !*is_cls) {
            if let Some((q, _)) = check_inline_triple_open(trimmed) {
                in_triple = Some(q);
            }
            i += 1;
            continue;
        }

        let owner = scopes
            .iter()
            .map(|(_, n, _)| n.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let in_class = scopes.last().is_some_and(|(_, _, is_cls)| *is_cls);

        if let Some(rest) = trimmed.strip_prefix("class ") {
            let name = take_py_ident(rest.trim_start());
            if !name.is_empty() {
                let sig_line = trimmed.trim_end_matches(':');
                out.push(Symbol {
                    name: name.to_string(),
                    kind: "class".to_string(),
                    path: path.to_string(),
                    line: i + 1,
                    sig: make_sig(sig_line),
                    owner,
                    def: true,
                });
                scopes.push((indent, name.to_string(), true));
            }
            i += 1;
            continue;
        }

        let def_rest = trimmed
            .strip_prefix("async def ")
            .or_else(|| trimmed.strip_prefix("def "));
        if let Some(rest) = def_rest {
            let name = take_py_ident(rest.trim_start());
            if !name.is_empty() {
                let mut sig_buf = trimmed.to_string();
                let mut j = i;
                while !sig_buf.contains("):")
                    && !sig_buf.contains("->")
                    && !sig_buf.trim_end().ends_with(':')
                    && j + 1 < lines.len()
                    && j - i < 8
                {
                    j += 1;
                    sig_buf.push(' ');
                    sig_buf.push_str(lines[j].trim());
                }
                let sig_clean = sig_buf.trim_end().trim_end_matches(':');
                out.push(Symbol {
                    name: name.to_string(),
                    kind: if in_class { "method" } else { "fn" }.to_string(),
                    path: path.to_string(),
                    line: i + 1,
                    sig: make_sig(sig_clean),
                    owner,
                    def: true,
                });
                scopes.push((indent, name.to_string(), false));
            }
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("type ") {
            let rest_t = rest.trim_start();
            let name = take_py_ident(rest_t);
            if !name.is_empty() && rest_t[name.len()..].trim_start().starts_with('=') {
                out.push(Symbol {
                    name: name.to_string(),
                    kind: "type".to_string(),
                    path: path.to_string(),
                    line: i + 1,
                    sig: make_sig(trimmed),
                    owner,
                    def: true,
                });
                i += 1;
                continue;
            }
        }

        // 模块级 / 类级变量或常量赋值
        let name = take_py_ident(trimmed);
        if !name.is_empty()
            && !matches!(
                name,
                "if" | "elif"
                    | "else"
                    | "for"
                    | "while"
                    | "with"
                    | "try"
                    | "except"
                    | "finally"
                    | "import"
                    | "from"
                    | "return"
                    | "raise"
                    | "assert"
                    | "pass"
                    | "del"
                    | "global"
                    | "nonlocal"
            )
        {
            let after = trimmed[name.len()..].trim_start();
            let is_assign = (after.starts_with('=') && !after.starts_with("=="))
                || (after.starts_with(':') && !after.starts_with(":="));
            if is_assign {
                let is_const = (name.len() >= 2
                    && name
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                    && name.chars().any(|c| c.is_ascii_uppercase()))
                    || after.contains("Final");
                out.push(Symbol {
                    name: name.to_string(),
                    kind: if is_const { "const" } else { "var" }.to_string(),
                    path: path.to_string(),
                    line: i + 1,
                    sig: make_sig(trimmed),
                    owner,
                    def: true,
                });
            }
        }

        if let Some((q, _)) = check_inline_triple_open(trimmed) {
            in_triple = Some(q);
        }
        i += 1;
    }

    out
}

pub(super) fn take_py_ident(s: &str) -> &str {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return "";
    }
    let mut end = 1usize;
    while end < bytes.len() && is_ident_cont(bytes[end]) {
        end += 1;
    }
    &s[..end]
}

pub(super) fn starts_or_opens_triple(trimmed: &str) -> Option<&'static str> {
    for q in ["\"\"\"", "'''"] {
        if let Some(rest) = trimmed.strip_prefix(q) {
            if !contains_unescaped_triple(rest, q) {
                return Some(q);
            }
            return None;
        }
    }
    None
}

pub(super) fn check_inline_triple_open(line: &str) -> Option<(&'static str, usize)> {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            return None;
        }
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i..].starts_with(b"\"\"\"") {
            if !contains_unescaped_triple_bytes(&bytes[i + 3..], b"\"\"\"") {
                return Some(("\"\"\"", i));
            }
            return None;
        }
        if bytes[i..].starts_with(b"'''") {
            if !contains_unescaped_triple_bytes(&bytes[i + 3..], b"'''") {
                return Some(("'''", i));
            }
            return None;
        }
        i += 1;
    }
    None
}

pub(super) fn contains_unescaped_triple(s: &str, q: &str) -> bool {
    contains_unescaped_triple_bytes(s.as_bytes(), q.as_bytes())
}

pub(super) fn contains_unescaped_triple_bytes(bytes: &[u8], q: &[u8]) -> bool {
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i..].starts_with(q) {
            return true;
        }
        i += 1;
    }
    false
}
