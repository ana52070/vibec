use super::func::{find_matching_brace, indent_width, next_code_byte};
use super::non_code::{brace_non_code_spans, python_non_code_spans};
use super::{
    advance_in_spans, file_lower_and_name, first_span_after, is_cpp_ext, is_ident_cont,
    is_ident_start, is_js_ext, is_py_ext, line_end, line_of_offset, line_start, line_starts,
    matches_any_ext, CodeItem, ItemKind,
};

pub(super) fn scan_items_impl(text: &str, file: &str) -> Vec<CodeItem> {
    let (lower, _) = file_lower_and_name(file);
    let bytes = text.as_bytes();
    let starts = line_starts(bytes);
    if is_py_ext(&lower) {
        scan_python_items(text, &starts)
    } else if lower.ends_with(".rs") {
        scan_rust_items(text, file, &starts)
    } else if lower.ends_with(".go") {
        scan_go_items(text, file, &starts)
    } else if is_js_ext(&lower) {
        scan_js_items(text, file, &starts)
    } else if is_cpp_ext(&lower)
        || matches_any_ext(
            &lower,
            &[
                ".java", ".cs", ".kt", ".kts", ".swift", ".dart", ".php", ".scala", ".groovy",
            ],
        )
    {
        scan_cpp_like_items(text, file, &starts)
    } else {
        Vec::new()
    }
}

#[derive(Clone, Debug)]
struct Tok {
    kind: TokKind,
    start: usize,
    end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokKind {
    Ident,
    DoubleColon,
    Arrow,
    Punct(u8),
}

fn is_preprocessor_line_start(bytes: &[u8], idx: usize) -> bool {
    if bytes.get(idx) != Some(&b'#') {
        return false;
    }
    let ls = line_start(bytes, idx);
    bytes[ls..idx].iter().all(|b| *b == b' ' || *b == b'\t')
}

fn skip_preprocessor_directive(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let mut prev = i;
            while prev > 0 && bytes[prev - 1] == b'\r' {
                prev -= 1;
            }
            if prev > 0 && bytes[prev - 1] == b'\\' {
                i += 1;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn lex_code_range(
    bytes: &[u8],
    non_code: &[(usize, usize)],
    from: usize,
    to: usize,
    skip_pp: bool,
) -> Vec<Tok> {
    let mut toks = Vec::new();
    let mut i = from;
    let mut sp = first_span_after(non_code, i);
    while i < to {
        if advance_in_spans(non_code, &mut sp, i) {
            i = non_code[sp].1.min(to);
            continue;
        }
        let b = bytes[i];
        if skip_pp && b == b'#' && is_preprocessor_line_start(bytes, i) {
            i = skip_preprocessor_directive(bytes, i).min(to);
            sp = first_span_after(non_code, i);
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if is_ident_start(b) {
            let st = i;
            i += 1;
            while i < to && is_ident_cont(bytes[i]) {
                i += 1;
            }
            toks.push(Tok {
                kind: TokKind::Ident,
                start: st,
                end: i,
            });
            continue;
        }
        if b == b':' && bytes.get(i + 1) == Some(&b':') {
            toks.push(Tok {
                kind: TokKind::DoubleColon,
                start: i,
                end: i + 2,
            });
            i += 2;
            continue;
        }
        if b == b'-' && bytes.get(i + 1) == Some(&b'>') {
            toks.push(Tok {
                kind: TokKind::Arrow,
                start: i,
                end: i + 2,
            });
            i += 2;
            continue;
        }
        toks.push(Tok {
            kind: TokKind::Punct(b),
            start: i,
            end: i + 1,
        });
        i += 1;
    }
    toks
}

fn tok_str<'a>(text: &'a str, t: &Tok) -> &'a str {
    &text[t.start..t.end]
}

fn skip_balanced_pairs(toks: &[Tok], mut i: usize, open: u8, close: u8) -> usize {
    let mut depth = 0usize;
    while i < toks.len() {
        match toks[i].kind {
            TokKind::Punct(b) if b == open => depth += 1,
            TokKind::Punct(b) if b == close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    i
}

fn strip_cpp_leading_attrs_and_template<'a>(text: &str, mut toks: &'a [Tok]) -> &'a [Tok] {
    loop {
        if toks.is_empty() {
            return toks;
        }
        // 跳过 [[...]] 属性
        if toks.len() >= 2
            && toks[0].kind == TokKind::Punct(b'[')
            && toks[1].kind == TokKind::Punct(b'[')
        {
            let next = skip_balanced_pairs(toks, 0, b'[', b']');
            if next > 0 && next <= toks.len() {
                toks = &toks[next..];
                continue;
            }
        }
        // 跳过 template <...>
        if toks[0].kind == TokKind::Ident && tok_str(text, &toks[0]) == "template" {
            if toks.len() >= 2 && toks[1].kind == TokKind::Punct(b'<') {
                let next = skip_balanced_pairs(toks, 1, b'<', b'>');
                toks = &toks[next..];
                continue;
            }
            toks = &toks[1..];
            continue;
        }
        // 跳过 extern "C" 等前导（字符串已在 non_code 中去掉）
        if toks[0].kind == TokKind::Ident && tok_str(text, &toks[0]) == "extern" && toks.len() > 1 {
            toks = &toks[1..];
            continue;
        }
        // 跳过 requires (...) 或简单 requires 子句？仅跳过 [[...]] / template 即可。
        break;
    }
    toks
}

enum CppScope {
    Namespace,
    Extern,
    Class {
        name: String,
        start_line: usize,
        start_byte: usize,
        header_end_byte: usize,
    },
    Enum,
    Other,
}

fn current_cpp_class(scopes: &[CppScope]) -> Option<String> {
    let mut parts = Vec::new();
    for s in scopes {
        if let CppScope::Class { name, .. } = s {
            parts.push(name.as_str());
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("::"))
    }
}

fn scan_cpp_like_items(text: &str, file: &str, starts: &[usize]) -> Vec<CodeItem> {
    let bytes = text.as_bytes();
    let non_code = brace_non_code_spans(bytes, file);
    let skip_pp = is_cpp_ext(&file.to_ascii_lowercase());
    let mut items = Vec::new();
    let mut scopes: Vec<CppScope> = Vec::new();
    let mut stmt: Vec<Tok> = Vec::new();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut i = 0usize;
    let mut sp = first_span_after(&non_code, 0);

    while i < bytes.len() {
        if advance_in_spans(&non_code, &mut sp, i) {
            i = non_code[sp].1;
            continue;
        }
        let b = bytes[i];
        if skip_pp && b == b'#' && is_preprocessor_line_start(bytes, i) {
            i = skip_preprocessor_directive(bytes, i);
            sp = first_span_after(&non_code, i);
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'(' {
            paren_depth += 1;
            stmt.push(Tok {
                kind: TokKind::Punct(b'('),
                start: i,
                end: i + 1,
            });
            i += 1;
            continue;
        }
        if b == b')' {
            paren_depth = paren_depth.saturating_sub(1);
            stmt.push(Tok {
                kind: TokKind::Punct(b')'),
                start: i,
                end: i + 1,
            });
            i += 1;
            continue;
        }
        if b == b'[' {
            bracket_depth += 1;
            stmt.push(Tok {
                kind: TokKind::Punct(b'['),
                start: i,
                end: i + 1,
            });
            i += 1;
            continue;
        }
        if b == b']' {
            bracket_depth = bracket_depth.saturating_sub(1);
            stmt.push(Tok {
                kind: TokKind::Punct(b']'),
                start: i,
                end: i + 1,
            });
            i += 1;
            continue;
        }
        if paren_depth == 0 && bracket_depth == 0 && b == b';' {
            stmt.clear();
            i += 1;
            continue;
        }
        if paren_depth == 0 && bracket_depth == 0 && b == b':' {
            if bytes.get(i + 1) == Some(&b':') {
                stmt.push(Tok {
                    kind: TokKind::DoubleColon,
                    start: i,
                    end: i + 2,
                });
                i += 2;
                continue;
            }
            if is_cpp_access_label(text, &stmt) {
                stmt.clear();
                i += 1;
                continue;
            }
            stmt.push(Tok {
                kind: TokKind::Punct(b':'),
                start: i,
                end: i + 1,
            });
            i += 1;
            continue;
        }
        if paren_depth == 0 && bracket_depth == 0 && b == b'{' {
            let in_enum = matches!(scopes.last(), Some(CppScope::Enum));
            if in_enum {
                scopes.push(CppScope::Other);
                stmt.clear();
                i += 1;
                continue;
            }
            // namespace / extern / class / struct / interface / enum
            let clean = strip_cpp_leading_attrs_and_template(text, &stmt);
            if let Some(scope_kind) = detect_cpp_scope_header(text, clean, &stmt, i, starts, bytes)
            {
                scopes.push(scope_kind);
                stmt.clear();
                i += 1;
                continue;
            }
            // 尝试识别函数定义（需处理构造函数初始化列表中的 `{...}`）。
            if let Some((name, short_name, raw_start)) =
                parse_cpp_func_header(text, clean, current_cpp_class(&scopes).as_deref())
            {
                if let Some(close) = find_matching_brace(bytes, &non_code, i) {
                    if is_cpp_init_list_brace(clean, bytes, &non_code, close) {
                        i = close + 1;
                        sp = first_span_after(&non_code, i);
                        continue;
                    }
                    let sb = line_start(bytes, raw_start);
                    let eb = line_end(bytes, close);
                    items.push(CodeItem {
                        name,
                        short_name,
                        kind: ItemKind::Func,
                        start_line: line_of_offset(starts, sb),
                        end_line: line_of_offset(starts, close),
                        start_byte: sb,
                        end_byte: eb,
                        sig_end_byte: i,
                    });
                    stmt.clear();
                    i = close + 1;
                    sp = first_span_after(&non_code, i);
                    continue;
                }
            }
            scopes.push(CppScope::Other);
            stmt.clear();
            i += 1;
            continue;
        }
        if paren_depth == 0 && bracket_depth == 0 && b == b'}' {
            if let Some(CppScope::Class {
                name,
                start_line,
                start_byte,
                header_end_byte,
            }) = scopes.pop()
            {
                let eb = line_end(bytes, i);
                let short_name = name.rsplit("::").next().unwrap_or(&name).to_string();
                items.push(CodeItem {
                    name,
                    short_name,
                    kind: ItemKind::Class,
                    start_line,
                    end_line: line_of_offset(starts, i),
                    start_byte,
                    end_byte: eb,
                    sig_end_byte: header_end_byte,
                });
            }
            stmt.clear();
            i += 1;
            continue;
        }
        if is_ident_start(b) {
            let st = i;
            i += 1;
            while i < bytes.len() && is_ident_cont(bytes[i]) {
                i += 1;
            }
            stmt.push(Tok {
                kind: TokKind::Ident,
                start: st,
                end: i,
            });
            continue;
        }
        if b == b'-' && bytes.get(i + 1) == Some(&b'>') {
            stmt.push(Tok {
                kind: TokKind::Arrow,
                start: i,
                end: i + 2,
            });
            i += 2;
            continue;
        }
        stmt.push(Tok {
            kind: TokKind::Punct(b),
            start: i,
            end: i + 1,
        });
        i += 1;
    }

    items
}

fn is_cpp_access_label(text: &str, stmt: &[Tok]) -> bool {
    if stmt.is_empty() || stmt.len() > 2 {
        return false;
    }
    if stmt.iter().any(|t| t.kind != TokKind::Ident) {
        return false;
    }
    let first = tok_str(text, &stmt[0]);
    if stmt.len() == 1 {
        return matches!(
            first,
            "public" | "private" | "protected" | "signals" | "slots" | "Q_SIGNALS" | "Q_SLOTS"
        );
    }
    let second = tok_str(text, &stmt[1]);
    matches!(first, "public" | "private" | "protected") && matches!(second, "slots" | "Q_SLOTS")
}

fn detect_cpp_scope_header(
    text: &str,
    clean: &[Tok],
    raw_stmt: &[Tok],
    open_brace: usize,
    starts: &[usize],
    bytes: &[u8],
) -> Option<CppScope> {
    if clean.is_empty() {
        // 裸 `extern "C" {` 被 strip_cpp_leading_attrs_and_template 清空时检查 raw_stmt。
        if raw_stmt
            .first()
            .is_some_and(|t| t.kind == TokKind::Ident && tok_str(text, t) == "extern")
        {
            return Some(CppScope::Extern);
        }
        return None;
    }
    let first = tok_str(text, &clean[0]);
    if first == "namespace"
        || (first == "inline"
            && clean
                .get(1)
                .is_some_and(|t| tok_str(text, t) == "namespace"))
    {
        return Some(CppScope::Namespace);
    }
    if first == "enum" {
        return Some(CppScope::Enum);
    }
    // Java/C#/C++ 的 class/struct/interface/union（先排除含顶层函数括号的声明）。
    let mut class_kw_idx = None;
    for (idx, t) in clean.iter().enumerate() {
        if t.kind == TokKind::Punct(b'(') || t.kind == TokKind::Punct(b'=') {
            return None;
        }
        if t.kind == TokKind::Punct(b':') {
            break;
        }
        if t.kind == TokKind::Ident
            && matches!(tok_str(text, t), "class" | "struct" | "union" | "interface")
        {
            class_kw_idx = Some(idx);
            break;
        }
    }
    let kw_idx = class_kw_idx?;
    // 如果 `:` 前有顶层括号（如 `struct Foo* bar() {`），前面已提前 return None。
    // 取 `:` 或 `final` 或末尾之前的最后一个合法标识符作为类名。
    let mut end_idx = clean.len();
    for (idx, t) in clean.iter().enumerate().skip(kw_idx + 1) {
        if t.kind == TokKind::Punct(b':') || t.kind == TokKind::Punct(b'<') {
            end_idx = idx;
            break;
        }
        if t.kind == TokKind::Ident
            && matches!(
                tok_str(text, t),
                "final" | "extends" | "implements" | "sealed"
            )
        {
            end_idx = idx;
            break;
        }
    }
    let name_tok = clean[kw_idx + 1..end_idx]
        .iter()
        .rev()
        .find(|t| t.kind == TokKind::Ident)?;
    let name = tok_str(text, name_tok).to_string();
    let raw_start = raw_stmt.first().map_or(open_brace, |t| t.start);
    let sb = line_start(bytes, raw_start);
    Some(CppScope::Class {
        name,
        start_line: line_of_offset(starts, sb),
        start_byte: sb,
        header_end_byte: open_brace,
    })
}

fn is_cpp_init_list_brace(
    clean: &[Tok],
    bytes: &[u8],
    non_code: &[(usize, usize)],
    close_brace: usize,
) -> bool {
    // 若参数列表 `)` 后存在顶层单冒号 `:` 且当前 `{...}` 的闭合 `}` 后紧跟 `,` 或 `{`，则是成员初始化列表。
    let Some(param_close) = find_cpp_param_close(clean) else {
        return false;
    };
    let mut pd = 0usize;
    let mut saw_colon = false;
    for t in &clean[param_close + 1..] {
        match t.kind {
            TokKind::Punct(b'(') => pd += 1,
            TokKind::Punct(b')') => pd = pd.saturating_sub(1),
            TokKind::Punct(b':') if pd == 0 => {
                saw_colon = true;
                break;
            }
            _ => {}
        }
    }
    if !saw_colon {
        return false;
    }
    matches!(
        next_code_byte(bytes, non_code, close_brace + 1),
        Some(b',') | Some(b'{')
    )
}

fn find_cpp_param_close(clean: &[Tok]) -> Option<usize> {
    let mut i = 0usize;
    let mut depth = 0usize;
    while i < clean.len() {
        match clean[i].kind {
            TokKind::Punct(b'(') => {
                // `operator()(...)` 的第一个 `()` 是函数名一部分。
                if depth == 0
                    && i > 0
                    && clean[i - 1].kind == TokKind::Ident
                    && clean
                        .get(i + 1)
                        .is_some_and(|t| t.kind == TokKind::Punct(b')'))
                    && clean
                        .get(i + 2)
                        .is_some_and(|t| t.kind == TokKind::Punct(b'('))
                {
                    i += 2;
                    continue;
                }
                depth += 1;
            }
            TokKind::Punct(b')') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            TokKind::Punct(b'=') if depth == 0 => return None,
            _ => {}
        }
        i += 1;
    }
    None
}

fn parse_cpp_func_header(
    text: &str,
    clean: &[Tok],
    enclosing_class: Option<&str>,
) -> Option<(String, String, usize)> {
    if clean.is_empty() {
        return None;
    }
    // 排除语句级赋值/变量初始化与 typedef/using/return 等。
    let first = tok_str(text, &clean[0]);
    if matches!(
        first,
        "if" | "else"
            | "for"
            | "while"
            | "switch"
            | "catch"
            | "do"
            | "try"
            | "return"
            | "typedef"
            | "using"
            | "requires"
            | "static_assert"
            | "co_await"
            | "co_return"
            | "co_yield"
            | "throw"
            | "case"
            | "default"
    ) {
        return None;
    }
    // 查找作为函数参数列表的顶层 `(...)`。
    let mut i = 0usize;
    let mut angle_depth = 0usize;
    let mut param_open = None;
    let mut param_close = None;
    while i < clean.len() {
        match clean[i].kind {
            TokKind::Punct(b'<') => angle_depth += 1,
            TokKind::Punct(b'>') => angle_depth = angle_depth.saturating_sub(1),
            TokKind::Punct(b'=') if angle_depth == 0 => return None,
            TokKind::Punct(b'(') if angle_depth == 0 => {
                // `operator()(...)` 跳过函数名自身的 `()`。
                if i > 0
                    && clean[i - 1].kind == TokKind::Ident
                    && tok_str(text, &clean[i - 1]) == "operator"
                    && clean
                        .get(i + 1)
                        .is_some_and(|t| t.kind == TokKind::Punct(b')'))
                    && clean
                        .get(i + 2)
                        .is_some_and(|t| t.kind == TokKind::Punct(b'('))
                {
                    i += 2;
                    continue;
                }
                let close = skip_balanced_pairs(clean, i, b'(', b')').saturating_sub(1);
                if close <= i || close >= clean.len() || clean[close].kind != TokKind::Punct(b')') {
                    return None;
                }
                param_open = Some(i);
                param_close = Some(close);
                break;
            }
            _ => {}
        }
        i += 1;
    }
    let po = param_open?;
    let pc = param_close?;
    if po == 0 {
        return None;
    }

    // 校验参数列表后方仅包含允许的修饰符、尾置返回类型或初始化列表。
    if pc + 1 < clean.len() {
        let tail = &clean[pc + 1..];
        let mut ti = 0usize;
        while ti < tail.len() {
            match tail[ti].kind {
                TokKind::Punct(b':') | TokKind::Arrow => break,
                TokKind::Punct(b'(') => {
                    ti = skip_balanced_pairs(tail, ti, b'(', b')');
                }
                TokKind::Punct(b'[') => {
                    ti = skip_balanced_pairs(tail, ti, b'[', b']');
                }
                TokKind::Punct(b'&') => ti += 1,
                TokKind::Ident => {
                    let kw = tok_str(text, &tail[ti]);
                    if matches!(
                        kw,
                        "const"
                            | "volatile"
                            | "noexcept"
                            | "override"
                            | "final"
                            | "mutable"
                            | "throw"
                            | "requires"
                            | "throws"
                            | "where"
                    ) {
                        if kw == "requires" || kw == "throws" || kw == "where" {
                            break;
                        }
                        ti += 1;
                    } else {
                        return None;
                    }
                }
                _ => return None,
            }
        }
    }

    // 在 `clean[..po]` 中从右向左解析函数名（支持 `operator...`、`~Cls`、`Ns::Cls<T>::fn`）。
    let (name_start_idx, raw_short) = extract_cpp_func_name(text, &clean[..po])?;
    if matches!(
        raw_short.as_str(),
        "if" | "for"
            | "while"
            | "switch"
            | "catch"
            | "sizeof"
            | "decltype"
            | "alignof"
            | "alignas"
            | "noexcept"
            | "return"
            | "requires"
            | "static_assert"
            | "new"
            | "delete"
    ) {
        return None;
    }

    // 提取可选的 `::` 前置限定符。
    let mut quals = Vec::new();
    let mut q = name_start_idx;
    while q >= 2 && clean[q - 1].kind == TokKind::DoubleColon {
        let mut qi = q - 2;
        if clean[qi].kind == TokKind::Punct(b'>') {
            // 反向跳过模板实参 `<...>`。
            let mut ad = 1usize;
            while qi > 0 && ad > 0 {
                qi -= 1;
                match clean[qi].kind {
                    TokKind::Punct(b'>') => ad += 1,
                    TokKind::Punct(b'<') => ad -= 1,
                    _ => {}
                }
            }
            if qi == 0 {
                break;
            }
            qi -= 1;
        }
        if clean[qi].kind == TokKind::Ident {
            quals.push(tok_str(text, &clean[qi]));
            q = qi;
        } else {
            break;
        }
    }
    quals.reverse();

    let display_name = if !quals.is_empty() {
        format!("{}::{raw_short}", quals.join("::"))
    } else if let Some(cls) = enclosing_class {
        format!("{cls}::{raw_short}")
    } else {
        raw_short.clone()
    };
    Some((display_name, raw_short, clean[0].start))
}

fn extract_cpp_func_name(text: &str, head: &[Tok]) -> Option<(usize, String)> {
    if head.is_empty() {
        return None;
    }
    // 查找最后一个 `operator` 关键字。
    if let Some(op_idx) = head
        .iter()
        .rposition(|t| t.kind == TokKind::Ident && tok_str(text, t) == "operator")
    {
        if op_idx + 1 < head.len() {
            let sym_start = head[op_idx + 1].start;
            let sym_end = head.last()?.end;
            let sym = text[sym_start..sym_end].trim().replace(' ', "");
            return Some((op_idx, format!("operator{sym}")));
        }
    }
    let last = head.last()?;
    if last.kind != TokKind::Ident {
        return None;
    }
    let mut name_idx = head.len() - 1;
    let ident = tok_str(text, last);
    if name_idx > 0 && head[name_idx - 1].kind == TokKind::Punct(b'~') {
        name_idx -= 1;
        return Some((name_idx, format!("~{ident}")));
    }
    Some((name_idx, ident.to_string()))
}

fn scan_rust_items(text: &str, file: &str, starts: &[usize]) -> Vec<CodeItem> {
    let bytes = text.as_bytes();
    let non_code = brace_non_code_spans(bytes, file);
    let toks = lex_code_range(bytes, &non_code, 0, bytes.len(), false);
    let mut items = Vec::new();
    let mut scopes: Vec<Option<String>> = Vec::new();
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    let mut scope_depths: Vec<(usize, Option<String>)> = Vec::new();

    while i < toks.len() {
        match toks[i].kind {
            TokKind::Punct(b'{') => {
                brace_depth += 1;
                i += 1;
            }
            TokKind::Punct(b'}') => {
                if scope_depths.last().is_some_and(|(d, _)| *d == brace_depth) {
                    scope_depths.pop();
                    scopes.pop();
                }
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
            }
            TokKind::Ident => {
                let w = tok_str(text, &toks[i]);
                if w == "impl" {
                    // `impl [Trait for] Type {`
                    let mut j = i + 1;
                    let mut last_type = None;
                    while j < toks.len()
                        && !matches!(toks[j].kind, TokKind::Punct(b'{') | TokKind::Punct(b';'))
                    {
                        if toks[j].kind == TokKind::Punct(b'<') {
                            j = skip_balanced_pairs(&toks, j, b'<', b'>');
                            continue;
                        }
                        if toks[j].kind == TokKind::Ident && tok_str(text, &toks[j]) == "where" {
                            break;
                        }
                        if toks[j].kind == TokKind::Ident {
                            last_type = Some(tok_str(text, &toks[j]).to_string());
                        }
                        j += 1;
                    }
                    while j < toks.len()
                        && toks[j].kind != TokKind::Punct(b'{')
                        && toks[j].kind != TokKind::Punct(b';')
                    {
                        j += 1;
                    }
                    if j < toks.len() && toks[j].kind == TokKind::Punct(b'{') {
                        brace_depth += 1;
                        scopes.push(last_type.clone());
                        scope_depths.push((brace_depth, last_type));
                        i = j + 1;
                        continue;
                    }
                    i = j + 1;
                    continue;
                }
                if w == "fn" {
                    let Some(name_tok) = toks.get(i + 1) else {
                        break;
                    };
                    if name_tok.kind != TokKind::Ident {
                        i += 1;
                        continue;
                    }
                    let short = tok_str(text, name_tok).to_string();
                    let mut j = i + 2;
                    while j < toks.len() {
                        match toks[j].kind {
                            TokKind::Punct(b'<') => {
                                j = skip_balanced_pairs(&toks, j, b'<', b'>');
                            }
                            TokKind::Punct(b'(') => {
                                j = skip_balanced_pairs(&toks, j, b'(', b')');
                            }
                            TokKind::Punct(b';') => {
                                j += 1;
                                break;
                            }
                            TokKind::Punct(b'{') => {
                                let open = toks[j].start;
                                if let Some(close) = find_matching_brace(bytes, &non_code, open) {
                                    let sb = line_start(bytes, toks[i].start);
                                    let eb = line_end(bytes, close);
                                    let name = match scopes.last().and_then(|s| s.as_deref()) {
                                        Some(ty) => format!("{ty}::{short}"),
                                        None => short.clone(),
                                    };
                                    items.push(CodeItem {
                                        name,
                                        short_name: short,
                                        kind: ItemKind::Func,
                                        start_line: line_of_offset(starts, sb),
                                        end_line: line_of_offset(starts, close),
                                        start_byte: sb,
                                        end_byte: eb,
                                        sig_end_byte: open,
                                    });
                                    // 跳过函数体 token。
                                    while j < toks.len() && toks[j].start <= close {
                                        j += 1;
                                    }
                                    i = j;
                                    break;
                                }
                                j += 1;
                                break;
                            }
                            _ => j += 1,
                        }
                    }
                    if i < j {
                        i = j;
                    }
                    continue;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    items
}

fn scan_go_items(text: &str, file: &str, starts: &[usize]) -> Vec<CodeItem> {
    let bytes = text.as_bytes();
    let non_code = brace_non_code_spans(bytes, file);
    let toks = lex_code_range(bytes, &non_code, 0, bytes.len(), false);
    let mut items = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind == TokKind::Ident && tok_str(text, &toks[i]) == "func" {
            let mut j = i + 1;
            let mut recv = None;
            if toks.get(j).is_some_and(|t| t.kind == TokKind::Punct(b'(')) {
                let end_r = skip_balanced_pairs(&toks, j, b'(', b')');
                if let Some(last_id) = toks[j..end_r]
                    .iter()
                    .rev()
                    .find(|t| t.kind == TokKind::Ident)
                {
                    recv = Some(tok_str(text, last_id).to_string());
                }
                j = end_r;
            }
            if toks.get(j).is_some_and(|t| t.kind == TokKind::Ident) {
                let short = tok_str(text, &toks[j]).to_string();
                let mut k = j + 1;
                while k < toks.len()
                    && !matches!(toks[k].kind, TokKind::Punct(b'{') | TokKind::Punct(b';'))
                {
                    if toks[k].kind == TokKind::Punct(b'(') {
                        k = skip_balanced_pairs(&toks, k, b'(', b')');
                        continue;
                    }
                    k += 1;
                }
                if k < toks.len() && toks[k].kind == TokKind::Punct(b'{') {
                    let open = toks[k].start;
                    if let Some(close) = find_matching_brace(bytes, &non_code, open) {
                        let sb = line_start(bytes, toks[i].start);
                        let eb = line_end(bytes, close);
                        let name = match recv {
                            Some(r) => format!("{r}.{short}"),
                            None => short.clone(),
                        };
                        items.push(CodeItem {
                            name,
                            short_name: short,
                            kind: ItemKind::Func,
                            start_line: line_of_offset(starts, sb),
                            end_line: line_of_offset(starts, close),
                            start_byte: sb,
                            end_byte: eb,
                            sig_end_byte: open,
                        });
                        while k < toks.len() && toks[k].start <= close {
                            k += 1;
                        }
                        i = k;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    items
}

fn scan_js_items(text: &str, file: &str, starts: &[usize]) -> Vec<CodeItem> {
    let bytes = text.as_bytes();
    let non_code = brace_non_code_spans(bytes, file);
    let toks = lex_code_range(bytes, &non_code, 0, bytes.len(), false);
    let mut items = Vec::new();
    let mut brace_depth = 0usize;
    let mut class_stack: Vec<(usize, String, usize, usize)> = Vec::new();
    let mut i = 0usize;

    while i < toks.len() {
        match toks[i].kind {
            TokKind::Punct(b'{') => {
                brace_depth += 1;
                i += 1;
            }
            TokKind::Punct(b'}') => {
                if class_stack.last().is_some_and(|(d, ..)| *d == brace_depth) {
                    let (_, name, sb, header_end) = class_stack.pop().unwrap();
                    let eb = line_end(bytes, toks[i].start);
                    items.push(CodeItem {
                        short_name: name.clone(),
                        name,
                        kind: ItemKind::Class,
                        start_line: line_of_offset(starts, sb),
                        end_line: line_of_offset(starts, toks[i].start),
                        start_byte: sb,
                        end_byte: eb,
                        sig_end_byte: header_end,
                    });
                }
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
            }
            TokKind::Ident => {
                let w = tok_str(text, &toks[i]);
                if w == "class" && toks.get(i + 1).is_some_and(|t| t.kind == TokKind::Ident) {
                    let name = tok_str(text, &toks[i + 1]).to_string();
                    let mut j = i + 2;
                    while j < toks.len()
                        && toks[j].kind != TokKind::Punct(b'{')
                        && toks[j].kind != TokKind::Punct(b';')
                    {
                        j += 1;
                    }
                    if j < toks.len() && toks[j].kind == TokKind::Punct(b'{') {
                        brace_depth += 1;
                        let sb = line_start(bytes, toks[i].start);
                        class_stack.push((brace_depth, name, sb, toks[j].start));
                        i = j + 1;
                        continue;
                    }
                }
                if w == "function" {
                    let mut j = i + 1;
                    if toks.get(j).is_some_and(|t| t.kind == TokKind::Punct(b'*')) {
                        j += 1;
                    }
                    if toks.get(j).is_some_and(|t| t.kind == TokKind::Ident) {
                        let short = tok_str(text, &toks[j]).to_string();
                        let mut k = j + 1;
                        if toks.get(k).is_some_and(|t| t.kind == TokKind::Punct(b'<')) {
                            k = skip_balanced_pairs(&toks, k, b'<', b'>');
                        }
                        if toks.get(k).is_some_and(|t| t.kind == TokKind::Punct(b'(')) {
                            k = skip_balanced_pairs(&toks, k, b'(', b')');
                            while k < toks.len()
                                && !matches!(
                                    toks[k].kind,
                                    TokKind::Punct(b'{') | TokKind::Punct(b';')
                                )
                            {
                                k += 1;
                            }
                            if k < toks.len() && toks[k].kind == TokKind::Punct(b'{') {
                                let open = toks[k].start;
                                if let Some(close) = find_matching_brace(bytes, &non_code, open) {
                                    let sb = line_start(bytes, toks[i].start);
                                    let eb = line_end(bytes, close);
                                    items.push(CodeItem {
                                        name: short.clone(),
                                        short_name: short,
                                        kind: ItemKind::Func,
                                        start_line: line_of_offset(starts, sb),
                                        end_line: line_of_offset(starts, close),
                                        start_byte: sb,
                                        end_byte: eb,
                                        sig_end_byte: open,
                                    });
                                    while k < toks.len() && toks[k].start <= close {
                                        k += 1;
                                    }
                                    i = k;
                                    continue;
                                }
                            }
                        }
                    }
                }
                // `const foo = (...) => {` / `let bar = async (...) => {`
                if matches!(w, "const" | "let" | "var")
                    && toks.get(i + 1).is_some_and(|t| t.kind == TokKind::Ident)
                {
                    let short = tok_str(text, &toks[i + 1]).to_string();
                    let mut j = i + 2;
                    while j < toks.len()
                        && !matches!(toks[j].kind, TokKind::Punct(b'=') | TokKind::Punct(b';'))
                    {
                        j += 1;
                    }
                    if j < toks.len() && toks[j].kind == TokKind::Punct(b'=') {
                        j += 1;
                        if toks.get(j).is_some_and(|t| {
                            t.kind == TokKind::Ident && tok_str(text, t) == "async"
                        }) {
                            j += 1;
                        }
                        if toks.get(j).is_some_and(|t| t.kind == TokKind::Punct(b'(')) {
                            let after_p = skip_balanced_pairs(&toks, j, b'(', b')');
                            let mut k = after_p;
                            while k < toks.len()
                                && !matches!(
                                    toks[k].kind,
                                    TokKind::Punct(b';') | TokKind::Punct(b'{')
                                )
                            {
                                if toks[k].kind == TokKind::Punct(b'=')
                                    && toks
                                        .get(k + 1)
                                        .is_some_and(|t| t.kind == TokKind::Punct(b'>'))
                                    && toks
                                        .get(k + 2)
                                        .is_some_and(|t| t.kind == TokKind::Punct(b'{'))
                                {
                                    let open = toks[k + 2].start;
                                    if let Some(close) = find_matching_brace(bytes, &non_code, open)
                                    {
                                        let sb = line_start(bytes, toks[i].start);
                                        let eb = line_end(bytes, close);
                                        items.push(CodeItem {
                                            name: short.clone(),
                                            short_name: short,
                                            kind: ItemKind::Func,
                                            start_line: line_of_offset(starts, sb),
                                            end_line: line_of_offset(starts, close),
                                            start_byte: sb,
                                            end_byte: eb,
                                            sig_end_byte: open,
                                        });
                                        let mut next_i = k + 2;
                                        while next_i < toks.len() && toks[next_i].start <= close {
                                            next_i += 1;
                                        }
                                        i = next_i;
                                        break;
                                    }
                                    break;
                                }
                                k += 1;
                            }
                            if i > j {
                                continue;
                            }
                        }
                    }
                }
                // 类方法定义。
                if class_stack.last().is_some_and(|(d, ..)| *d == brace_depth)
                    && !matches!(
                        w,
                        "public"
                            | "private"
                            | "protected"
                            | "static"
                            | "async"
                            | "get"
                            | "set"
                            | "override"
                            | "abstract"
                            | "if"
                            | "for"
                            | "while"
                            | "switch"
                            | "catch"
                            | "return"
                    )
                    && toks
                        .get(i + 1)
                        .is_some_and(|t| t.kind == TokKind::Punct(b'('))
                {
                    let short = w.to_string();
                    let mut k = skip_balanced_pairs(&toks, i + 1, b'(', b')');
                    while k < toks.len()
                        && !matches!(toks[k].kind, TokKind::Punct(b'{') | TokKind::Punct(b';'))
                    {
                        k += 1;
                    }
                    if k < toks.len() && toks[k].kind == TokKind::Punct(b'{') {
                        let open = toks[k].start;
                        if let Some(close) = find_matching_brace(bytes, &non_code, open) {
                            let sb = line_start(bytes, toks[i].start);
                            let eb = line_end(bytes, close);
                            let cls = &class_stack.last().unwrap().1;
                            items.push(CodeItem {
                                name: format!("{cls}.{short}"),
                                short_name: short,
                                kind: ItemKind::Func,
                                start_line: line_of_offset(starts, sb),
                                end_line: line_of_offset(starts, close),
                                start_byte: sb,
                                end_byte: eb,
                                sig_end_byte: open,
                            });
                            while k < toks.len() && toks[k].start <= close {
                                k += 1;
                            }
                            i = k;
                            continue;
                        }
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    items
}

struct PyScope {
    indent: usize,
    item: CodeItem,
}

fn scan_python_items(text: &str, starts: &[usize]) -> Vec<CodeItem> {
    let bytes = text.as_bytes();
    let non_code = python_non_code_spans(bytes);
    let mut items = Vec::new();
    let mut stack: Vec<PyScope> = Vec::new();
    let mut last_content_line = 1usize;
    let mut last_content_end = 0usize;
    let mut line_pos = 0usize;
    let mut sp = first_span_after(&non_code, 0);

    while line_pos < bytes.len() {
        let cur_end = line_end(bytes, line_pos);
        let cur_line = line_of_offset(starts, line_pos);
        let line_bytes = &bytes[line_pos..cur_end];

        // 跳过起始位置在字符串或注释里的行。
        if advance_in_spans(&non_code, &mut sp, line_pos) {
            if bytes[non_code[sp].0] != b'#' {
                last_content_line = cur_line;
                last_content_end = cur_end;
            }
            line_pos = (cur_end + 1).min(bytes.len());
            continue;
        }

        let Some(first_non_ws) = line_bytes.iter().position(|&b| b != b' ' && b != b'\t') else {
            line_pos = (cur_end + 1).min(bytes.len());
            continue;
        };
        if line_bytes[first_non_ws] == b'#' {
            line_pos = (cur_end + 1).min(bytes.len());
            continue;
        }

        let indent = indent_width(line_bytes);
        while stack.last().is_some_and(|s| s.indent >= indent) {
            let mut closed = stack.pop().unwrap().item;
            closed.end_line = last_content_line.max(closed.start_line);
            closed.end_byte = last_content_end.max(closed.start_byte);
            items.push(closed);
        }

        let content = &text[line_pos + first_non_ws..cur_end];
        let parsed = if let Some(rest) = content.strip_prefix("def ") {
            Some((ItemKind::Func, rest))
        } else if let Some(rest) = content.strip_prefix("async def ") {
            Some((ItemKind::Func, rest))
        } else {
            content
                .strip_prefix("class ")
                .map(|rest| (ItemKind::Class, rest))
        };

        if let Some((kind, rest)) = parsed {
            let rest = rest.trim_start();
            let name_len = rest
                .bytes()
                .position(|b| !is_ident_cont(b))
                .unwrap_or(rest.len());
            if name_len > 0 {
                let short = rest[..name_len].to_string();
                let name = if kind == ItemKind::Func {
                    if let Some(cls) = stack
                        .iter()
                        .rev()
                        .find(|s| s.item.kind == ItemKind::Class && s.indent < indent)
                    {
                        format!("{}.{short}", cls.item.short_name)
                    } else {
                        short.clone()
                    }
                } else {
                    short.clone()
                };
                // 扫描到参数头 `:` 作为 sig_end_byte。
                let mut sig_end = cur_end;
                let mut j = line_pos + first_non_ws;
                let mut sp2 = first_span_after(&non_code, j);
                let mut bd = 0usize;
                let mut single_line = false;
                while j < bytes.len() {
                    if advance_in_spans(&non_code, &mut sp2, j) {
                        j = non_code[sp2].1;
                        continue;
                    }
                    match bytes[j] {
                        b'(' | b'[' | b'{' => bd += 1,
                        b')' | b']' | b'}' => bd = bd.saturating_sub(1),
                        b':' if bd == 0 => {
                            sig_end = j;
                            let h_end = line_end(bytes, j);
                            let mut after = j + 1;
                            let mut spa = first_span_after(&non_code, after);
                            while after < h_end {
                                if advance_in_spans(&non_code, &mut spa, after) {
                                    if bytes[non_code[spa].0] != b'#' {
                                        single_line = true;
                                        break;
                                    }
                                    after = non_code[spa].1;
                                    continue;
                                }
                                if !bytes[after].is_ascii_whitespace() {
                                    single_line = true;
                                    break;
                                }
                                after += 1;
                            }
                            break;
                        }
                        b'\n' if bd == 0 => break,
                        _ => {}
                    }
                    j += 1;
                }
                let header_end_line = line_of_offset(starts, sig_end);
                let header_end_byte = line_end(bytes, sig_end);
                if single_line {
                    items.push(CodeItem {
                        name,
                        short_name: short,
                        kind,
                        start_line: cur_line,
                        end_line: header_end_line,
                        start_byte: line_pos,
                        end_byte: header_end_byte,
                        sig_end_byte: sig_end,
                    });
                } else {
                    stack.push(PyScope {
                        indent,
                        item: CodeItem {
                            name,
                            short_name: short,
                            kind,
                            start_line: cur_line,
                            end_line: header_end_line,
                            start_byte: line_pos,
                            end_byte: header_end_byte,
                            sig_end_byte: sig_end,
                        },
                    });
                }
                // 更新最后内容行以覆盖多行 def 头。
                last_content_line = header_end_line;
                last_content_end = header_end_byte;
                line_pos = (header_end_byte + 1).min(bytes.len());
                continue;
            }
        }

        last_content_line = cur_line;
        last_content_end = cur_end;
        line_pos = (cur_end + 1).min(bytes.len());
    }

    while let Some(scope) = stack.pop() {
        let mut closed = scope.item;
        closed.end_line = last_content_line.max(closed.start_line);
        closed.end_byte = last_content_end.max(closed.start_byte);
        items.push(closed);
    }
    items
}
