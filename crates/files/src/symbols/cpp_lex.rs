use super::{is_ident_cont, is_ident_start, make_sig, CKind, CTok, Symbol};

pub(super) fn lex_cpp<'a>(src: &'a str, path: &str, out_macros: &mut Vec<Symbol>) -> Vec<CTok<'a>> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut at_line_start = true;
    let mut toks = Vec::with_capacity(len / 8 + 16);

    while i < len {
        let b = bytes[i];

        if b == b'\r' {
            i += 1;
            if i < len && bytes[i] == b'\n' {
                i += 1;
            }
            line += 1;
            at_line_start = true;
            continue;
        }
        if b == b'\n' {
            i += 1;
            line += 1;
            at_line_start = true;
            continue;
        }
        if b == b' ' || b == b'\t' || b == b'\x0c' || b == b'\x0b' {
            i += 1;
            continue;
        }

        // 注释
        if b == b'/' && i + 1 < len {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < len && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len {
                    if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    if bytes[i] == b'\r' {
                        i += 1;
                        if i < len && bytes[i] == b'\n' {
                            i += 1;
                        }
                        line += 1;
                    } else if bytes[i] == b'\n' {
                        i += 1;
                        line += 1;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }
        }

        // 预处理指令（支持反斜杠续行）
        if b == b'#' && at_line_start {
            let dir_start = i;
            let dir_line = line;
            let mut first_line_end = None;
            i += 1;
            while i < len {
                let c = bytes[i];
                if c == b'\\' {
                    if i + 1 < len && bytes[i + 1] == b'\n' {
                        if first_line_end.is_none() {
                            first_line_end = Some(i);
                        }
                        i += 2;
                        line += 1;
                        continue;
                    }
                    if i + 2 < len && bytes[i + 1] == b'\r' && bytes[i + 2] == b'\n' {
                        if first_line_end.is_none() {
                            first_line_end = Some(i);
                        }
                        i += 3;
                        line += 1;
                        continue;
                    }
                }
                if c == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    i += 2;
                    while i + 1 < len {
                        if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                            i += 2;
                            break;
                        }
                        if bytes[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                    continue;
                }
                if c == b'\n' || c == b'\r' {
                    break;
                }
                i += 1;
            }
            let dir_end = first_line_end.unwrap_or(i);
            let directive = &src[dir_start..dir_end];
            if let Some(sym) = parse_cpp_define(directive, path, dir_line) {
                out_macros.push(sym);
            }
            at_line_start = false;
            continue;
        }

        // C++ 原始字符串字面量：[u8|u|U|L]R"delim(...)delim"
        if let Some((end_idx, newlines)) = try_skip_cpp_raw_string(bytes, i) {
            toks.push(CTok {
                kind: CKind::Literal,
                text: &src[i..end_idx],
                line,
                start: i,
                end: end_idx,
            });
            i = end_idx;
            line += newlines;
            at_line_start = false;
            continue;
        }

        // 普通字符串/字符字面量
        if b == b'"' || b == b'\'' {
            let start = i;
            let start_line = line;
            let quote = b;
            i += 1;
            while i < len {
                let c = bytes[i];
                if c == b'\\' {
                    i += 1;
                    if i < len {
                        if bytes[i] == b'\r' {
                            i += 1;
                            if i < len && bytes[i] == b'\n' {
                                i += 1;
                            }
                            line += 1;
                        } else if bytes[i] == b'\n' {
                            i += 1;
                            line += 1;
                        } else {
                            i += 1;
                        }
                    }
                    continue;
                }
                if c == b'\r' {
                    i += 1;
                    if i < len && bytes[i] == b'\n' {
                        i += 1;
                    }
                    line += 1;
                    continue;
                }
                if c == b'\n' {
                    i += 1;
                    line += 1;
                    continue;
                }
                i += 1;
                if c == quote {
                    break;
                }
            }
            toks.push(CTok {
                kind: CKind::Literal,
                text: &src[start..i],
                line: start_line,
                start,
                end: i,
            });
            at_line_start = false;
            continue;
        }

        // 标识符
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_cont(bytes[i]) {
                i += 1;
            }
            toks.push(CTok {
                kind: CKind::Ident,
                text: &src[start..i],
                line,
                start,
                end: i,
            });
            at_line_start = false;
            continue;
        }

        // 数字字面量
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'\'')
            {
                i += 1;
            }
            toks.push(CTok {
                kind: CKind::Literal,
                text: &src[start..i],
                line,
                start,
                end: i,
            });
            at_line_start = false;
            continue;
        }

        if b == b':' && i + 1 < len && bytes[i + 1] == b':' {
            toks.push(CTok {
                kind: CKind::DoubleColon,
                text: "::",
                line,
                start: i,
                end: i + 2,
            });
            i += 2;
            at_line_start = false;
            continue;
        }

        if b == b'-' && i + 1 < len && bytes[i + 1] == b'>' {
            toks.push(CTok {
                kind: CKind::Arrow,
                text: "->",
                line,
                start: i,
                end: i + 2,
            });
            i += 2;
            at_line_start = false;
            continue;
        }

        let ch = b as char;
        toks.push(CTok {
            kind: CKind::Punct(ch),
            text: &src[i..i + 1],
            line,
            start: i,
            end: i + 1,
        });
        i += 1;
        at_line_start = false;
    }

    toks
}

pub(super) fn try_skip_cpp_raw_string(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let mut i = start;
    if bytes.get(i) == Some(&b'u') && bytes.get(i + 1) == Some(&b'8') {
        i += 2;
    } else if matches!(bytes.get(i), Some(b'u' | b'U' | b'L')) {
        i += 1;
    }
    if bytes.get(i) != Some(&b'R') || bytes.get(i + 1) != Some(&b'"') {
        return None;
    }
    i += 2;
    let delim_start = i;
    while i < bytes.len() && bytes[i] != b'(' {
        if bytes[i] == b' '
            || bytes[i] == b'\t'
            || bytes[i] == b'\\'
            || bytes[i] == b'\n'
            || bytes[i] == b'\r'
        {
            return None;
        }
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    let delim = &bytes[delim_start..i];
    i += 1; // skip '('
    let mut newlines = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b')' {
            let after = i + 1;
            if bytes.len() > after + delim.len()
                && &bytes[after..after + delim.len()] == delim
                && bytes[after + delim.len()] == b'"'
            {
                return Some((after + delim.len() + 1, newlines));
            }
        }
        if c == b'\r' {
            newlines += 1;
            if bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
        } else if c == b'\n' {
            newlines += 1;
        }
        i += 1;
    }
    Some((bytes.len(), newlines))
}

pub(super) fn parse_cpp_define(directive: &str, path: &str, line: usize) -> Option<Symbol> {
    let rest = directive.strip_prefix('#')?.trim_start();
    let after_def = rest.strip_prefix("define")?;
    let mut chars = after_def.chars();
    let first = chars.next()?;
    if !first.is_whitespace() {
        return None;
    }
    let body = after_def.trim_start();
    let name_end = body
        .bytes()
        .position(|b| !is_ident_cont(b))
        .unwrap_or(body.len());
    if name_end == 0 {
        return None;
    }
    let name = &body[..name_end];
    if !is_ident_start(name.as_bytes()[0]) {
        return None;
    }
    let clean_sig = if let Some(p) = directive.find("//") {
        &directive[..p]
    } else {
        directive
    };
    Some(Symbol {
        name: name.to_string(),
        kind: "const".to_string(),
        path: path.to_string(),
        line,
        sig: make_sig(clean_sig),
        owner: String::new(),
        def: true,
    })
}
