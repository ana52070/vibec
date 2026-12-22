use super::non_code::{brace_non_code_spans, python_non_code_spans};
use super::{
    advance_in_spans, count_lines_before, first_span_after, is_in_spans, line_end, line_start,
    FnSpan,
};

pub(super) fn find_brace_function(text: &str, file: &str, sig: &str) -> Option<FnSpan> {
    let bytes = text.as_bytes();
    let non_code = brace_non_code_spans(bytes, file);
    let sig_ends_brace = sig.trim_end().ends_with('{');

    let mut search_from = 0usize;
    while search_from <= text.len() {
        let rel = text[search_from..].find(sig)?;
        let pos = search_from + rel;
        let next_step = text[pos..].chars().next().map_or(1, char::len_utf8);
        search_from = pos + next_step;

        if is_in_spans(&non_code, pos) {
            continue;
        }

        let sig_end = pos + sig.len();
        let close_brace = if sig_ends_brace {
            let rel_brace = sig.rfind('{')?;
            let open_brace = pos + rel_brace;
            if is_in_spans(&non_code, open_brace) {
                continue;
            }
            find_matching_brace(bytes, &non_code, open_brace)?
        } else {
            // 计算 sig 自身未闭合的圆括号深度，避免把 `if (foo()) {` 误认成函数定义。
            let mut paren_depth: i32 = 0;
            let mut sp = first_span_after(&non_code, pos);
            let mut invalid_paren = false;
            for (i, &b) in bytes.iter().enumerate().take(sig_end).skip(pos) {
                if advance_in_spans(&non_code, &mut sp, i) {
                    continue;
                }
                match b {
                    b'(' => paren_depth += 1,
                    b')' => {
                        paren_depth -= 1;
                        if paren_depth < 0 {
                            invalid_paren = true;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if invalid_paren {
                continue;
            }

            let mut i = sig_end;
            let mut sp = first_span_after(&non_code, i);
            let mut saw_colon_after_params = false;
            let mut found_close = None;
            let mut rejected = false;

            while i < bytes.len() {
                if advance_in_spans(&non_code, &mut sp, i) {
                    i = non_code[sp].1;
                    continue;
                }
                match bytes[i] {
                    b'(' => paren_depth += 1,
                    b')' => {
                        if paren_depth == 0 {
                            rejected = true;
                            break;
                        }
                        paren_depth -= 1;
                    }
                    b';' if paren_depth == 0 => {
                        rejected = true;
                        break;
                    }
                    b':' if paren_depth == 0 => {
                        if bytes.get(i + 1) == Some(&b':') {
                            i += 2;
                            continue;
                        }
                        saw_colon_after_params = true;
                    }
                    b'{' if paren_depth == 0 => {
                        let Some(close) = find_matching_brace(bytes, &non_code, i) else {
                            // 花括号不配对，直接放弃，不 panic 也不死循环。
                            return None;
                        };
                        if saw_colon_after_params {
                            // 跳过 C++ 构造函数成员列表初始化 `{...}` 或 TS 对象返回类型。
                            if let Some(next_b) = next_code_byte(bytes, &non_code, close + 1) {
                                if next_b == b',' || next_b == b'{' {
                                    i = close + 1;
                                    sp = first_span_after(&non_code, i);
                                    continue;
                                }
                            }
                        }
                        found_close = Some(close);
                        break;
                    }
                    _ => {}
                }
                i += 1;
            }

            if rejected {
                continue;
            }
            found_close?
        };

        let start_byte = line_start(bytes, pos);
        let anchor_end_byte = (close_brace + 1).min(text.len());
        let code_end_byte = line_end(bytes, close_brace);
        let line = count_lines_before(bytes, start_byte) + 1;
        let code = text[start_byte..code_end_byte]
            .split('\n')
            .map(str::to_string)
            .collect();
        return Some(FnSpan {
            line,
            start_byte,
            anchor_end_byte,
            code,
        });
    }
    None
}

pub(super) fn find_matching_brace(
    bytes: &[u8],
    non_code: &[(usize, usize)],
    open_brace: usize,
) -> Option<usize> {
    let mut i = open_brace;
    let mut depth = 0usize;
    let mut sp = first_span_after(non_code, i);
    while i < bytes.len() {
        if advance_in_spans(non_code, &mut sp, i) {
            i = non_code[sp].1;
            continue;
        }
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

pub(super) fn next_code_byte(
    bytes: &[u8],
    non_code: &[(usize, usize)],
    mut i: usize,
) -> Option<u8> {
    let mut sp = first_span_after(non_code, i);
    while i < bytes.len() {
        if advance_in_spans(non_code, &mut sp, i) {
            i = non_code[sp].1;
            continue;
        }
        let b = bytes[i];
        if !b.is_ascii_whitespace() {
            return Some(b);
        }
        i += 1;
    }
    None
}

pub(super) fn find_python_function(text: &str, sig: &str) -> Option<FnSpan> {
    let bytes = text.as_bytes();
    let non_code = python_non_code_spans(bytes);

    let mut search_from = 0usize;
    while search_from <= text.len() {
        let rel = text[search_from..].find(sig)?;
        let pos = search_from + rel;
        let next_step = text[pos..].chars().next().map_or(1, char::len_utf8);
        search_from = pos + next_step;

        if is_in_spans(&non_code, pos) {
            continue;
        }

        let start_byte = line_start(bytes, pos);
        let mut i = start_byte;
        let mut sp = first_span_after(&non_code, i);
        let mut bracket_depth = 0usize;
        let mut header_colon = None;
        let mut rejected = false;

        while i < bytes.len() {
            if advance_in_spans(&non_code, &mut sp, i) {
                i = non_code[sp].1;
                continue;
            }
            match bytes[i] {
                b'(' | b'[' | b'{' => bracket_depth += 1,
                b')' | b']' | b'}' => bracket_depth = bracket_depth.saturating_sub(1),
                b':' if bracket_depth == 0 => {
                    header_colon = Some(i);
                    break;
                }
                b'\\' if bytes.get(i + 1) == Some(&b'\n') => {
                    i += 2;
                    continue;
                }
                b'\n' if bracket_depth == 0 => {
                    rejected = true;
                    break;
                }
                _ => {}
            }
            i += 1;
        }

        if rejected {
            continue;
        }
        let colon_pos = header_colon?;

        let header_end_byte = line_end(bytes, colon_pos);
        // 单行 def（如 `def f(x): return x`）直接以该行结束。
        let mut after_colon = colon_pos + 1;
        let mut sp_after = first_span_after(&non_code, after_colon);
        let mut single_line = false;
        while after_colon < header_end_byte {
            if advance_in_spans(&non_code, &mut sp_after, after_colon) {
                // 字符串常量出现在冒号后算单行体，注释不算。
                if bytes[non_code[sp_after].0] != b'#' {
                    single_line = true;
                    break;
                }
                after_colon = non_code[sp_after].1;
                continue;
            }
            if !bytes[after_colon].is_ascii_whitespace() {
                single_line = true;
                break;
            }
            after_colon += 1;
        }

        let end_byte = if single_line {
            header_end_byte
        } else {
            let base_indent = indent_width(&bytes[start_byte..line_end(bytes, start_byte)]);
            let mut last_content_end = header_end_byte;
            let mut line_pos = (header_end_byte + 1).min(bytes.len());
            let mut in_triple: Option<u8> = None;
            let mut body_brackets = 0usize;

            while line_pos < bytes.len() {
                let cur_end = line_end(bytes, line_pos);
                let line_bytes = &bytes[line_pos..cur_end];

                if in_triple.is_none() && body_brackets == 0 {
                    let trimmed = line_bytes.iter().position(|&b| b != b' ' && b != b'\t');
                    if let Some(first_non_ws) = trimmed {
                        if line_bytes[first_non_ws] != b'#' {
                            if indent_width(line_bytes) <= base_indent {
                                break;
                            }
                            last_content_end = cur_end;
                        }
                    }
                } else {
                    last_content_end = cur_end;
                }

                update_python_line_state(line_bytes, &mut in_triple, &mut body_brackets);
                if cur_end >= bytes.len() {
                    break;
                }
                line_pos = cur_end + 1;
            }
            last_content_end
        };

        let line = count_lines_before(bytes, start_byte) + 1;
        let code = text[start_byte..end_byte]
            .split('\n')
            .map(str::to_string)
            .collect();
        return Some(FnSpan {
            line,
            start_byte,
            anchor_end_byte: end_byte,
            code,
        });
    }
    None
}

pub(super) fn update_python_line_state(
    line: &[u8],
    in_triple: &mut Option<u8>,
    brackets: &mut usize,
) {
    let mut i = 0usize;
    while i < line.len() {
        let b = line[i];
        if let Some(q) = *in_triple {
            if b == b'\\' {
                i = (i + 2).min(line.len());
                continue;
            }
            if b == q && line.get(i + 1) == Some(&q) && line.get(i + 2) == Some(&q) {
                *in_triple = None;
                i += 3;
                continue;
            }
            i += 1;
            continue;
        }
        if b == b'#' {
            break;
        }
        if b == b'"' || b == b'\'' {
            if line.get(i + 1) == Some(&b) && line.get(i + 2) == Some(&b) {
                *in_triple = Some(b);
                i += 3;
                continue;
            }
            i += 1;
            while i < line.len() {
                if line[i] == b'\\' {
                    i = (i + 2).min(line.len());
                } else if line[i] == b {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        match b {
            b'(' | b'[' | b'{' => *brackets += 1,
            b')' | b']' | b'}' => *brackets = brackets.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
}

pub(super) fn indent_width(line: &[u8]) -> usize {
    let mut width = 0usize;
    for &b in line {
        match b {
            b' ' => width += 1,
            b'\t' => width += 8 - (width % 8),
            _ => break,
        }
    }
    width
}
