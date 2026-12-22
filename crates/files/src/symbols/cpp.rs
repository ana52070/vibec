use super::cpp_lex::lex_cpp;
use super::{make_sig, CKind, CTok, Symbol};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CScope {
    Namespace(String),
    Class(String),
    Enum(String),
    Other,
}

pub(super) fn parse_cpp(path: &str, src: &str) -> Vec<Symbol> {
    let mut out = Vec::new();
    let toks = lex_cpp(src, path, &mut out);
    let mut parser = CppParser {
        src,
        path,
        toks: &toks,
        pos: 0,
        scopes: Vec::new(),
        known_namespaces: HashSet::new(),
        out,
    };
    parser.run();
    parser.out.sort_by_key(|s| s.line);
    parser.out
}

pub(super) struct CppParser<'a> {
    src: &'a str,
    path: &'a str,
    toks: &'a [CTok<'a>],
    pos: usize,
    scopes: Vec<CScope>,
    known_namespaces: HashSet<String>,
    out: Vec<Symbol>,
}

impl<'a> CppParser<'a> {
    fn cur(&self) -> Option<&'a CTok<'a>> {
        self.toks.get(self.pos)
    }

    fn peek(&self, off: usize) -> Option<&'a CTok<'a>> {
        self.toks.get(self.pos + off)
    }

    fn is_punct(&self, idx: usize, ch: char) -> bool {
        self.toks
            .get(idx)
            .is_some_and(|t| t.kind == CKind::Punct(ch))
    }

    fn is_ident(&self, idx: usize, name: &str) -> bool {
        self.toks
            .get(idx)
            .is_some_and(|t| t.kind == CKind::Ident && t.text == name)
    }

    fn current_owner(&self) -> String {
        let mut parts = Vec::new();
        for sc in &self.scopes {
            match sc {
                CScope::Namespace(n) | CScope::Class(n) | CScope::Enum(n) => {
                    if !n.is_empty() {
                        parts.push(n.as_str());
                    }
                }
                CScope::Other => {}
            }
        }
        parts.join("::")
    }

    fn current_class_name(&self) -> Option<&str> {
        match self.scopes.last() {
            Some(CScope::Class(n)) => Some(n.as_str()),
            _ => None,
        }
    }

    fn in_class_scope(&self) -> bool {
        matches!(self.scopes.last(), Some(CScope::Class(_)))
    }

    fn skip_balanced(&mut self, open: char, close: char) -> usize {
        let mut depth = 0usize;
        let start = self.pos;
        while let Some(t) = self.toks.get(self.pos) {
            if t.kind == CKind::Punct(open) {
                depth += 1;
            } else if t.kind == CKind::Punct(close) {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                if depth == 0 {
                    self.pos += 1;
                    return self.pos;
                }
            }
            self.pos += 1;
        }
        if start == self.pos && self.pos < self.toks.len() {
            self.pos += 1;
        }
        self.pos
    }

    fn skip_balanced_at(&self, mut idx: usize, open: char, close: char) -> usize {
        let mut depth = 0usize;
        while let Some(t) = self.toks.get(idx) {
            if t.kind == CKind::Punct(open) {
                depth += 1;
            } else if t.kind == CKind::Punct(close) {
                if depth == 0 {
                    return idx;
                }
                depth -= 1;
                if depth == 0 {
                    return idx + 1;
                }
            }
            idx += 1;
        }
        idx
    }

    fn skip_to_semicolon(&mut self) {
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = 0usize;
        while let Some(t) = self.cur() {
            match t.kind {
                CKind::Punct('(') => paren += 1,
                CKind::Punct(')') => paren = paren.saturating_sub(1),
                CKind::Punct('[') => bracket += 1,
                CKind::Punct(']') => bracket = bracket.saturating_sub(1),
                CKind::Punct('{') => brace += 1,
                CKind::Punct('}') => {
                    if paren == 0 && bracket == 0 && brace == 0 {
                        return;
                    }
                    brace = brace.saturating_sub(1);
                }
                CKind::Punct(';') if paren == 0 && bracket == 0 && brace == 0 => {
                    self.pos += 1;
                    return;
                }
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn slice_sig(&self, start_byte: usize, end_byte: usize) -> String {
        let s = start_byte.min(self.src.len());
        let e = end_byte.min(self.src.len());
        if s >= e {
            return String::new();
        }
        make_sig(&self.src[s..e])
    }

    fn run(&mut self) {
        while let Some(tok) = self.cur() {
            if tok.kind == CKind::Punct('}') {
                self.scopes.pop();
                self.pos += 1;
                if self.is_punct(self.pos, ';') {
                    self.pos += 1;
                }
                continue;
            }
            if tok.kind == CKind::Punct(';') {
                self.pos += 1;
                continue;
            }
            if matches!(self.scopes.last(), Some(CScope::Enum(_))) {
                self.parse_enum_body();
                continue;
            }

            // 跳过属性 [[...]] / __declspec(...) / alignas(...)
            if tok.kind == CKind::Punct('[') && self.is_punct(self.pos + 1, '[') {
                let _ = self.skip_balanced('[', ']');
                continue;
            }
            if tok.kind == CKind::Ident
                && matches!(tok.text, "__declspec" | "__attribute__" | "alignas")
            {
                self.pos += 1;
                if self.is_punct(self.pos, '(') {
                    let _ = self.skip_balanced('(', ')');
                }
                continue;
            }

            // 访问修饰标签 public:/protected:/private:/signals:/slots:
            if self.in_class_scope()
                && tok.kind == CKind::Ident
                && matches!(
                    tok.text,
                    "public"
                        | "protected"
                        | "private"
                        | "signals"
                        | "Q_SIGNALS"
                        | "slots"
                        | "Q_SLOTS"
                )
            {
                let mut k = self.pos + 1;
                if self.toks.get(k).is_some_and(|t| {
                    t.kind == CKind::Ident && (t.text == "slots" || t.text == "Q_SLOTS")
                }) {
                    k += 1;
                }
                if self.is_punct(k, ':') {
                    self.pos = k + 1;
                    continue;
                }
            }

            // 跳过 template<...> 前缀
            let had_template = if tok.kind == CKind::Ident && tok.text == "template" {
                let t_start = tok.start;
                self.pos += 1;
                if self.is_punct(self.pos, '<') {
                    let _ = self.skip_balanced('<', '>');
                    // 跳过显式模板实例化 template class Foo<int>;
                    if let Some(next) = self.cur() {
                        if next.kind == CKind::Ident
                            && matches!(next.text, "class" | "struct" | "extern")
                        {
                            let mut probe = self.pos;
                            if self.is_ident(probe, "extern") {
                                probe += 1;
                            }
                            if self.is_ident(probe, "class") || self.is_ident(probe, "struct") {
                                probe += 1;
                                let mut has_brace = false;
                                while let Some(pt) = self.toks.get(probe) {
                                    if pt.kind == CKind::Punct('{') {
                                        has_brace = true;
                                        break;
                                    }
                                    if pt.kind == CKind::Punct(';') {
                                        break;
                                    }
                                    probe += 1;
                                }
                                if !has_brace {
                                    self.skip_to_semicolon();
                                    continue;
                                }
                            }
                        }
                    }
                    Some(t_start)
                } else {
                    // 显式模板实例化：template void foo<int>();
                    self.skip_to_semicolon();
                    continue;
                }
            } else {
                None
            };

            let Some(tok) = self.cur() else {
                break;
            };

            // extern "C" { ... }
            if tok.kind == CKind::Ident
                && tok.text == "extern"
                && self
                    .peek(1)
                    .is_some_and(|t| t.kind == CKind::Literal && t.text.starts_with('"'))
            {
                self.pos += 2;
                if self.is_punct(self.pos, '{') {
                    self.scopes.push(CScope::Other);
                    self.pos += 1;
                }
                continue;
            }

            // [inline] namespace [A::B] { ... }
            if (tok.kind == CKind::Ident && tok.text == "namespace")
                || (tok.kind == CKind::Ident
                    && tok.text == "inline"
                    && self.is_ident(self.pos + 1, "namespace"))
            {
                self.parse_namespace();
                continue;
            }

            // friend ...;
            if tok.kind == CKind::Ident && tok.text == "friend" {
                self.skip_to_semicolon();
                continue;
            }

            // using ...;
            if tok.kind == CKind::Ident && tok.text == "using" {
                self.parse_using(had_template);
                continue;
            }

            // typedef ...;
            if tok.kind == CKind::Ident && tok.text == "typedef" {
                self.parse_typedef();
                continue;
            }

            // enum [class|struct] Name ...
            if tok.kind == CKind::Ident && tok.text == "enum" && self.try_parse_enum(had_template) {
                continue;
            }

            // class / struct
            if tok.kind == CKind::Ident
                && (tok.text == "class" || tok.text == "struct")
                && self.try_parse_class(had_template)
            {
                continue;
            }

            // 语句级关键字直接跳过
            if tok.kind == CKind::Ident && is_cpp_stmt_keyword(tok.text) {
                self.skip_statement();
                continue;
            }

            // 裸块 { ... }
            if tok.kind == CKind::Punct('{') {
                let _ = self.skip_balanced('{', '}');
                continue;
            }

            self.parse_decl_or_fn(had_template);
        }
    }

    fn skip_statement(&mut self) {
        let mut paren = 0usize;
        while let Some(t) = self.cur() {
            match t.kind {
                CKind::Punct('(') => paren += 1,
                CKind::Punct(')') => paren = paren.saturating_sub(1),
                CKind::Punct('{') if paren == 0 => {
                    let _ = self.skip_balanced('{', '}');
                    return;
                }
                CKind::Punct(';') if paren == 0 => {
                    self.pos += 1;
                    return;
                }
                CKind::Punct('}') if paren == 0 => return,
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn parse_namespace(&mut self) {
        if self.is_ident(self.pos, "inline") {
            self.pos += 1;
        }
        self.pos += 1; // skip "namespace"
        let mut name_parts = Vec::new();
        while let Some(t) = self.cur() {
            if t.kind == CKind::Ident {
                name_parts.push(t.text);
                self.pos += 1;
                if self.cur().is_some_and(|n| n.kind == CKind::DoubleColon) {
                    self.pos += 1;
                    continue;
                }
                break;
            }
            break;
        }
        if self.is_punct(self.pos, '=') {
            self.skip_to_semicolon();
            return;
        }
        if self.is_punct(self.pos, '{') {
            let ns_name = name_parts.join("::");
            if !ns_name.is_empty() {
                self.known_namespaces.insert(ns_name.clone());
                for part in &name_parts {
                    self.known_namespaces.insert((*part).to_string());
                }
            }
            self.scopes.push(CScope::Namespace(ns_name));
            self.pos += 1;
        } else {
            self.skip_to_semicolon();
        }
    }

    fn parse_using(&mut self, had_template: Option<usize>) {
        let start = had_template.unwrap_or_else(|| self.toks[self.pos].start);
        let line = self.toks[self.pos].line;
        self.pos += 1; // skip "using"
        if self.is_ident(self.pos, "namespace") {
            self.skip_to_semicolon();
            return;
        }
        let Some(name_tok) = self.cur() else {
            return;
        };
        if name_tok.kind != CKind::Ident {
            self.skip_to_semicolon();
            return;
        }
        let name = name_tok.text;
        let next = self.pos + 1;
        if self.is_punct(next, '=') {
            self.skip_to_semicolon();
            let end = self.toks[self.pos.saturating_sub(1)].end;
            self.out.push(Symbol {
                name: name.to_string(),
                kind: "type".to_string(),
                path: self.path.to_string(),
                line,
                sig: self.slice_sig(start, end),
                owner: self.current_owner(),
                def: true,
            });
        } else {
            self.skip_to_semicolon();
        }
    }

    fn parse_typedef(&mut self) {
        let start_idx = self.pos;
        let start = self.toks[start_idx].start;
        let line = self.toks[start_idx].line;
        self.pos += 1;

        // 扫描到分号，如果遇到内嵌 `{ ... }` 则跳过其内容。
        let mut depth_paren = 0usize;
        let mut depth_bracket = 0usize;
        let mut semi_idx = None;
        let mut idx = self.pos;
        while let Some(t) = self.toks.get(idx) {
            match t.kind {
                CKind::Punct('(') => depth_paren += 1,
                CKind::Punct(')') => depth_paren = depth_paren.saturating_sub(1),
                CKind::Punct('[') => depth_bracket += 1,
                CKind::Punct(']') => depth_bracket = depth_bracket.saturating_sub(1),
                CKind::Punct('{') if depth_paren == 0 && depth_bracket == 0 => {
                    idx = self.skip_balanced_at(idx, '{', '}');
                    continue;
                }
                CKind::Punct(';') if depth_paren == 0 && depth_bracket == 0 => {
                    semi_idx = Some(idx);
                    break;
                }
                _ => {}
            }
            idx += 1;
        }
        let Some(end_idx) = semi_idx else {
            self.pos = self.toks.len();
            return;
        };

        // 优先识别函数指针 typedef void (*Cb)(int);
        let mut alias: Option<&str> = None;
        for k in start_idx + 1..end_idx {
            if self.is_punct(k, '(') && self.is_punct(k + 1, '*') {
                let mut m = k + 2;
                while self.is_punct(m, '*') {
                    m += 1;
                }
                if let Some(nt) = self.toks.get(m) {
                    if nt.kind == CKind::Ident {
                        alias = Some(nt.text);
                        break;
                    }
                }
            }
        }
        // 否则取末尾标识符（忽略数组下标 `[N]`）
        if alias.is_none() {
            let mut k = end_idx;
            while k > start_idx + 1 {
                k -= 1;
                if self.is_punct(k, ']') {
                    let mut bd = 1usize;
                    while k > start_idx + 1 && bd > 0 {
                        k -= 1;
                        if self.is_punct(k, ']') {
                            bd += 1;
                        } else if self.is_punct(k, '[') {
                            bd -= 1;
                        }
                    }
                    continue;
                }
                if self.toks[k].kind == CKind::Ident {
                    alias = Some(self.toks[k].text);
                    break;
                }
            }
        }

        if let Some(name) = alias {
            if !is_cpp_stmt_keyword(name) {
                self.out.push(Symbol {
                    name: name.to_string(),
                    kind: "type".to_string(),
                    path: self.path.to_string(),
                    line,
                    sig: self.slice_sig(start, self.toks[end_idx].end),
                    owner: self.current_owner(),
                    def: true,
                });
            }
        }
        self.pos = end_idx + 1;
    }

    fn try_parse_enum(&mut self, had_template: Option<usize>) -> bool {
        let start = had_template.unwrap_or_else(|| self.toks[self.pos].start);
        let line = self.toks[self.pos].line;
        let mut idx = self.pos + 1;
        if self.is_ident(idx, "class") || self.is_ident(idx, "struct") {
            idx += 1;
        }
        let mut name = String::new();
        if let Some(t) = self.toks.get(idx) {
            if t.kind == CKind::Ident {
                name = t.text.to_string();
                idx += 1;
            }
        }
        // 可选底层类型 `: int`
        if self.is_punct(idx, ':') {
            idx += 1;
            while let Some(t) = self.toks.get(idx) {
                if matches!(t.kind, CKind::Punct('{') | CKind::Punct(';')) {
                    break;
                }
                idx += 1;
            }
        }
        if self.is_punct(idx, '{') {
            let end_byte = self.toks[idx].start;
            let owner = self.current_owner();
            if !name.is_empty() {
                self.out.push(Symbol {
                    name: name.clone(),
                    kind: "enum".to_string(),
                    path: self.path.to_string(),
                    line,
                    sig: self.slice_sig(start, end_byte),
                    owner,
                    def: true,
                });
            }
            self.scopes.push(CScope::Enum(name));
            self.pos = idx + 1;
            return true;
        }
        if self.is_punct(idx, ';') && !name.is_empty() {
            let end_byte = self.toks[idx].end;
            self.out.push(Symbol {
                name,
                kind: "enum".to_string(),
                path: self.path.to_string(),
                line,
                sig: self.slice_sig(start, end_byte),
                owner: self.current_owner(),
                def: false,
            });
            self.pos = idx + 1;
            return true;
        }
        false
    }

    fn parse_enum_body(&mut self) {
        let owner = self.current_owner();
        while let Some(t) = self.cur() {
            if t.kind == CKind::Punct('}') {
                self.scopes.pop();
                self.pos += 1;
                if self.is_punct(self.pos, ';') {
                    self.pos += 1;
                }
                return;
            }
            if t.kind == CKind::Ident {
                let name = t.text;
                let line = t.line;
                let start = t.start;
                self.pos += 1;
                // 跳过可选 `= expr`
                let mut depth = 0usize;
                while let Some(nt) = self.cur() {
                    match nt.kind {
                        CKind::Punct('(') | CKind::Punct('[') | CKind::Punct('{') => depth += 1,
                        CKind::Punct(')') | CKind::Punct(']') => depth = depth.saturating_sub(1),
                        CKind::Punct('}') => {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        }
                        CKind::Punct(',') if depth == 0 => break,
                        _ => {}
                    }
                    self.pos += 1;
                }
                let end = self.toks[self.pos.saturating_sub(1)].end;
                self.out.push(Symbol {
                    name: name.to_string(),
                    kind: "const".to_string(),
                    path: self.path.to_string(),
                    line,
                    sig: self.slice_sig(start, end),
                    owner: owner.clone(),
                    def: true,
                });
                if self.is_punct(self.pos, ',') {
                    self.pos += 1;
                }
            } else {
                self.pos += 1;
            }
        }
    }

    fn try_parse_class(&mut self, had_template: Option<usize>) -> bool {
        let kind_tok = self.toks[self.pos].text;
        let start = had_template.unwrap_or_else(|| self.toks[self.pos].start);
        let line = self.toks[self.pos].line;
        let mut idx = self.pos + 1;

        // 跳过导出宏（如 `class MY_API Foo`）和属性
        let mut name_parts: Vec<&str> = Vec::new();
        while let Some(t) = self.toks.get(idx) {
            if t.kind == CKind::Punct('[') && self.is_punct(idx + 1, '[') {
                idx = self.skip_balanced_at(idx, '[', ']');
                continue;
            }
            if t.kind == CKind::Ident
                && matches!(t.text, "__declspec" | "__attribute__" | "alignas")
            {
                idx += 1;
                if self.is_punct(idx, '(') {
                    idx = self.skip_balanced_at(idx, '(', ')');
                }
                continue;
            }
            if t.kind == CKind::Ident {
                if self.peek_ident(idx + 1) && !matches!(self.toks[idx + 1].text, "final") {
                    // 跳过 MY_API 导出宏
                    idx += 1;
                    continue;
                }
                name_parts.push(t.text);
                idx += 1;
                if self.is_punct(idx, '<') {
                    idx = self.skip_balanced_at(idx, '<', '>');
                }
                if self
                    .toks
                    .get(idx)
                    .is_some_and(|n| n.kind == CKind::DoubleColon)
                {
                    idx += 1;
                    continue;
                }
                break;
            }
            break;
        }

        if name_parts.last() == Some(&"final") && name_parts.len() > 1 {
            name_parts.pop();
        }
        if self.is_ident(idx, "final") {
            idx += 1;
        }

        // 基类列表 `: public Base, ...`
        if self.is_punct(idx, ':') {
            idx += 1;
            let mut angle = 0usize;
            while let Some(t) = self.toks.get(idx) {
                match t.kind {
                    CKind::Punct('<') => angle += 1,
                    CKind::Punct('>') => angle = angle.saturating_sub(1),
                    CKind::Punct('{') | CKind::Punct(';') if angle == 0 => break,
                    _ => {}
                }
                idx += 1;
            }
        }

        // 若后面不是 `{` 或 `;`，说明这是修饰类型（如 `struct Foo* bar();`），退回常规解析。
        if self.is_punct(idx, '{') {
            let name = name_parts.join("::");
            let owner = self.current_owner();
            if !name.is_empty() {
                let end_byte = self.toks[idx].start;
                self.out.push(Symbol {
                    name: name.clone(),
                    kind: kind_tok.to_string(),
                    path: self.path.to_string(),
                    line,
                    sig: self.slice_sig(start, end_byte),
                    owner,
                    def: true,
                });
            }
            self.scopes.push(CScope::Class(name));
            self.pos = idx + 1;
            return true;
        }

        if self.is_punct(idx, ';') && !name_parts.is_empty() {
            let name = name_parts.join("::");
            let end_byte = self.toks[idx].end;
            self.out.push(Symbol {
                name,
                kind: kind_tok.to_string(),
                path: self.path.to_string(),
                line,
                sig: self.slice_sig(start, end_byte),
                owner: self.current_owner(),
                def: false,
            });
            self.pos = idx + 1;
            return true;
        }

        false
    }

    fn peek_ident(&self, idx: usize) -> bool {
        self.toks.get(idx).is_some_and(|t| t.kind == CKind::Ident)
    }

    fn parse_decl_or_fn(&mut self, had_template: Option<usize>) {
        let start_idx = self.pos;
        let start_byte = had_template.unwrap_or_else(|| self.toks[start_idx].start);

        // 向前扫描至顶层的 `;`、`{`、`=`、`(` 或 `}`。
        let mut idx = start_idx;
        let mut paren_idx: Option<usize> = None;
        let mut assign_idx: Option<usize> = None;
        let mut end_delim: Option<char> = None;
        let mut angle = 0usize;
        let mut bracket = 0usize;
        let mut paren_depth = 0usize;

        while let Some(t) = self.toks.get(idx) {
            match t.kind {
                CKind::Punct('<') => {
                    // 仅在不是 `operator<` / `operator<=` / `operator<<` / `operator<=>` 时计入模板尖括号。
                    if !is_after_operator(self.toks, idx) {
                        angle += 1;
                    }
                }
                CKind::Punct('>') => {
                    if !is_after_operator(self.toks, idx) {
                        angle = angle.saturating_sub(1);
                    }
                }
                CKind::Punct('[') => {
                    if !is_after_operator(self.toks, idx) {
                        bracket += 1;
                    }
                }
                CKind::Punct(']') => {
                    if !is_after_operator(self.toks, idx) {
                        bracket = bracket.saturating_sub(1);
                    }
                }
                CKind::Punct('(') if angle == 0 && bracket == 0 => {
                    // 函数指针变量：`int (*fp)(int);`
                    if paren_depth == 0 && self.is_punct(idx + 1, '*') {
                        self.parse_fn_ptr_var(start_idx, start_byte, idx);
                        return;
                    }
                    if is_after_operator(self.toks, idx) && self.is_punct(idx + 1, ')') {
                        // `operator()` 的符号括号本身，真正的参数列表在后面。
                        idx += 2;
                        continue;
                    }
                    paren_idx = Some(idx);
                    break;
                }
                CKind::Punct('=') if angle == 0 && bracket == 0 && paren_depth == 0 => {
                    if !is_after_operator(self.toks, idx) {
                        assign_idx = Some(idx);
                        break;
                    }
                }
                CKind::Punct(';') if angle == 0 && bracket == 0 && paren_depth == 0 => {
                    end_delim = Some(';');
                    break;
                }
                CKind::Punct('{') if angle == 0 && bracket == 0 && paren_depth == 0 => {
                    end_delim = Some('{');
                    break;
                }
                CKind::Punct('}') if angle == 0 && bracket == 0 && paren_depth == 0 => {
                    self.pos = idx;
                    return;
                }
                _ => {
                    if t.kind == CKind::Punct('(') {
                        paren_depth += 1;
                    } else if t.kind == CKind::Punct(')') {
                        paren_depth = paren_depth.saturating_sub(1);
                    }
                }
            }
            idx += 1;
        }

        if let Some(p_idx) = paren_idx {
            self.try_parse_function(start_idx, start_byte, p_idx);
            return;
        }

        if let Some(eq_idx) = assign_idx {
            self.try_parse_variable(start_idx, start_byte, eq_idx);
            self.skip_to_semicolon();
            return;
        }

        match end_delim {
            Some(';') => {
                if idx > start_idx {
                    self.try_parse_variable(start_idx, start_byte, idx);
                }
                self.pos = idx + 1;
            }
            Some('{') => {
                // 可能是统一初始化变量 `int x{42};`
                if idx > start_idx
                    && !self.toks[start_idx..idx]
                        .iter()
                        .any(|t| t.kind == CKind::Literal)
                {
                    self.try_parse_variable(start_idx, start_byte, idx);
                }
                self.pos = idx;
                let _ = self.skip_balanced('{', '}');
                if self.is_punct(self.pos, ';') {
                    self.pos += 1;
                }
            }
            _ => {
                self.pos = (idx + 1).min(self.toks.len());
            }
        }
    }

    fn parse_fn_ptr_var(&mut self, start_idx: usize, start_byte: usize, p_idx: usize) {
        let mut m = p_idx + 2;
        while self.is_punct(m, '*') {
            m += 1;
        }
        let name_tok = self.toks.get(m);
        let is_const = self.toks[start_idx..p_idx]
            .iter()
            .any(|t| t.kind == CKind::Ident && (t.text == "const" || t.text == "constexpr"));
        let is_extern = self.toks[start_idx..p_idx]
            .iter()
            .any(|t| t.kind == CKind::Ident && t.text == "extern");
        self.pos = p_idx;
        self.skip_to_semicolon();
        let end_byte = self.toks[self.pos.saturating_sub(1)].end;
        if let Some(nt) = name_tok {
            if nt.kind == CKind::Ident && !is_cpp_stmt_keyword(nt.text) {
                self.out.push(Symbol {
                    name: nt.text.to_string(),
                    kind: if is_const { "const" } else { "var" }.to_string(),
                    path: self.path.to_string(),
                    line: nt.line,
                    sig: self.slice_sig(start_byte, end_byte),
                    owner: self.current_owner(),
                    def: !is_extern,
                });
            }
        }
    }

    fn try_parse_function(&mut self, start_idx: usize, start_byte: usize, p_idx: usize) {
        // 先检查 `(` 前是否为合法函数名（含 operator、~dtor、Owner::name）。
        let Some((name, qual_owner, name_start_idx, name_line, is_ctor_or_dtor, is_op)) =
            extract_cpp_fn_name(self.toks, self.src, start_idx, p_idx)
        else {
            // 可能是带初始化括号的变量或宏调用：跳到 `;` 或 `{...}`。
            self.pos = p_idx;
            let after_p = self.skip_balanced('(', ')');
            let _ = after_p;
            if self.is_punct(self.pos, '{') {
                let _ = self.skip_balanced('{', '}');
            } else if self.is_punct(self.pos, ';') {
                self.pos += 1;
            }
            return;
        };

        // 屏蔽语句关键字和无返回值的普通宏调用 `MY_MACRO(x);`
        if is_cpp_stmt_keyword(&name) {
            self.pos = p_idx;
            self.skip_statement();
            return;
        }
        let has_prefix = name_start_idx > start_idx;
        let matches_class_ctor = self
            .current_class_name()
            .is_some_and(|c| c == name || c.rsplit("::").next() == Some(name.as_str()));
        if !has_prefix && !is_ctor_or_dtor && !is_op && !matches_class_ctor {
            // 既没有返回类型，也不是构造/析构/运算符重载，视为宏调用或变量直接初始化。
            self.pos = p_idx;
            let _ = self.skip_balanced('(', ')');
            if self.is_punct(self.pos, ';') {
                self.pos += 1;
            } else if self.is_punct(self.pos, '{') {
                let _ = self.skip_balanced('{', '}');
            }
            return;
        }

        // 跳过参数列表 `(...)`
        let after_params = self.skip_balanced_at(p_idx, '(', ')');
        let mut idx = after_params;
        let mut sig_end_idx = after_params.saturating_sub(1);

        // 跳过尾部修饰符：const / volatile / noexcept(...) / override / final / & / && / -> Ret / requires
        while let Some(t) = self.toks.get(idx) {
            if t.kind == CKind::Ident
                && matches!(
                    t.text,
                    "const" | "volatile" | "override" | "final" | "mutable" | "throw"
                )
            {
                sig_end_idx = idx;
                idx += 1;
                if t.text == "throw" && self.is_punct(idx, '(') {
                    idx = self.skip_balanced_at(idx, '(', ')');
                    sig_end_idx = idx.saturating_sub(1);
                }
                continue;
            }
            if t.kind == CKind::Ident && t.text == "noexcept" {
                sig_end_idx = idx;
                idx += 1;
                if self.is_punct(idx, '(') {
                    idx = self.skip_balanced_at(idx, '(', ')');
                    sig_end_idx = idx.saturating_sub(1);
                }
                continue;
            }
            if t.kind == CKind::Punct('&') {
                sig_end_idx = idx;
                idx += 1;
                continue;
            }
            if t.kind == CKind::Arrow {
                idx += 1;
                let mut angle = 0usize;
                while let Some(rt) = self.toks.get(idx) {
                    match rt.kind {
                        CKind::Punct('<') => angle += 1,
                        CKind::Punct('>') => angle = angle.saturating_sub(1),
                        CKind::Punct('{')
                        | CKind::Punct(';')
                        | CKind::Punct(':')
                        | CKind::Punct('=')
                            if angle == 0 =>
                        {
                            break;
                        }
                        _ => {}
                    }
                    sig_end_idx = idx;
                    idx += 1;
                }
                continue;
            }
            break;
        }

        // 跳过构造函数初始化列表 `: Base(a), x(b), y{c}, f([](int){}) { ... }`
        let mut is_init_list = false;
        if self.is_punct(idx, ':') {
            if let Some(body_idx) = try_skip_ctor_init_list(self.toks, idx) {
                is_init_list = true;
                idx = body_idx;
            }
        }

        // 确定是定义 `{...}` / `= default;` / `= delete;` 还是声明 `;` / `= 0;`
        let (is_fn, is_def, next_pos) = if self.is_punct(idx, '{') {
            let after_body = self.skip_balanced_at(idx, '{', '}');
            (true, true, after_body)
        } else if self.is_punct(idx, ';') {
            (true, false, idx + 1)
        } else if self.is_punct(idx, '=') {
            let rhs = self.toks.get(idx + 1);
            let def_flag = rhs.is_some_and(|r| {
                r.kind == CKind::Ident && (r.text == "default" || r.text == "delete")
            });
            let pure_zero = rhs.is_some_and(|r| r.kind == CKind::Literal && r.text == "0");
            if def_flag || pure_zero {
                self.pos = idx;
                self.skip_to_semicolon();
                (true, def_flag, self.pos)
            } else {
                // 形如 `Type x(arg) = ...;` 不应是函数
                (false, false, after_params)
            }
        } else {
            (false, false, after_params)
        };

        if !is_fn {
            self.pos = next_pos;
            return;
        }

        // 若没有前缀且是 `Foo(bar);` 而非构造/析构/运算符重载，也不收；已有 init list 的一定是构造函数！
        let _ = is_init_list;
        // 若出现 `static_assert`、`decltype` 或字面量参数且无返回类型且非 ctor，上面已拦截。
        // 计算 owner 与 kind。
        let scope_owner = self.current_owner();
        let (owner, kind) = if let Some(qo) = qual_owner {
            let full_owner = if scope_owner.is_empty() {
                qo.clone()
            } else {
                format!("{scope_owner}::{qo}")
            };
            let is_ns =
                self.known_namespaces.contains(&qo) || self.known_namespaces.contains(&full_owner);
            let kind = if is_ns { "fn" } else { "method" };
            (full_owner, kind)
        } else if self.in_class_scope() {
            (scope_owner, "method")
        } else {
            (scope_owner, "fn")
        };

        let sig_end_byte = self.toks[sig_end_idx].end;
        let sig = self.slice_sig(start_byte, sig_end_byte);
        self.out.push(Symbol {
            name,
            kind: kind.to_string(),
            path: self.path.to_string(),
            line: name_line,
            sig,
            owner,
            def: is_def,
        });
        self.pos = next_pos;
    }

    fn try_parse_variable(&mut self, start_idx: usize, start_byte: usize, end_idx: usize) {
        if end_idx <= start_idx {
            return;
        }
        // 至少要有类型 + 变量名（2 个 token 以上）
        let slice = &self.toks[start_idx..end_idx];
        if slice.len() < 2 {
            return;
        }
        // 跳过前导 `return` / `throw` 等表达式
        if slice[0].kind == CKind::Ident && is_cpp_stmt_keyword(slice[0].text) {
            return;
        }
        // 取末尾标识符（忽略 `[N]` 数组维度与 `: N` 位域）
        let mut k = slice.len();
        let mut name_tok = None;
        while k > 0 {
            k -= 1;
            if slice[k].kind == CKind::Punct(']') {
                let mut bd = 1usize;
                while k > 0 && bd > 0 {
                    k -= 1;
                    if slice[k].kind == CKind::Punct(']') {
                        bd += 1;
                    } else if slice[k].kind == CKind::Punct('[') {
                        bd -= 1;
                    }
                }
                continue;
            }
            if k >= 2 && slice[k].kind == CKind::Literal && slice[k - 1].kind == CKind::Punct(':') {
                k -= 1;
                continue;
            }
            if slice[k].kind == CKind::Ident {
                name_tok = Some(&slice[k]);
                break;
            }
            if matches!(slice[k].kind, CKind::Literal | CKind::Punct(')')) {
                return;
            }
        }
        let Some(nt) = name_tok else {
            return;
        };
        if is_cpp_stmt_keyword(nt.text)
            || matches!(nt.text, "const" | "volatile" | "override" | "final")
        {
            return;
        }
        let is_const = slice.iter().any(|t| {
            t.kind == CKind::Ident && matches!(t.text, "const" | "constexpr" | "constinit")
        });
        let is_extern = slice
            .iter()
            .any(|t| t.kind == CKind::Ident && t.text == "extern");
        let end_byte = slice[slice.len() - 1].end;
        self.out.push(Symbol {
            name: nt.text.to_string(),
            kind: if is_const { "const" } else { "var" }.to_string(),
            path: self.path.to_string(),
            line: nt.line,
            sig: self.slice_sig(start_byte, end_byte),
            owner: self.current_owner(),
            def: !is_extern,
        });
    }
}

pub(super) fn is_after_operator(toks: &[CTok<'_>], idx: usize) -> bool {
    let mut back = idx;
    while back > 0 {
        back -= 1;
        match toks[back].kind {
            CKind::Ident if toks[back].text == "operator" => return true,
            CKind::Punct(
                '+' | '-' | '*' | '/' | '%' | '^' | '&' | '|' | '~' | '!' | '=' | '<' | '>' | '['
                | ']' | ',',
            ) => continue,
            CKind::Arrow => continue,
            _ => return false,
        }
    }
    false
}

pub(super) fn extract_cpp_fn_name(
    toks: &[CTok<'_>],
    src: &str,
    start_idx: usize,
    p_idx: usize,
) -> Option<(String, Option<String>, usize, usize, bool, bool)> {
    if p_idx <= start_idx {
        return None;
    }

    // 检查 `operator ... (`
    let mut op_idx = None;
    let search_from = p_idx.saturating_sub(6).max(start_idx);
    for k in (search_from..p_idx).rev() {
        if toks[k].kind == CKind::Ident && toks[k].text == "operator" {
            op_idx = Some(k);
            break;
        }
        if matches!(
            toks[k].kind,
            CKind::DoubleColon | CKind::Punct(';') | CKind::Punct('{') | CKind::Punct('}')
        ) {
            break;
        }
    }

    if let Some(ok) = op_idx {
        let op_end_byte = toks[p_idx - 1].end;
        let op_start_byte = toks[ok].start;
        let raw_op = &src[op_start_byte..op_end_byte];
        let after = raw_op.strip_prefix("operator")?;
        let trimmed = after.trim();
        let op_name = if trimmed.starts_with("new")
            || trimmed.starts_with("delete")
            || trimmed
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        {
            format!(
                "operator {}",
                trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
            )
        } else {
            format!("operator{}", trimmed.split_whitespace().collect::<String>())
        };
        let (owner, name_start) = extract_qualified_owner(toks, start_idx, ok);
        return Some((op_name, owner, name_start, toks[ok].line, false, true));
    }

    // 普通函数 / 构造 / 析构
    let name_tok = &toks[p_idx - 1];
    if name_tok.kind != CKind::Ident {
        return None;
    }
    let is_dtor = p_idx >= start_idx + 2 && toks[p_idx - 2].kind == CKind::Punct('~');
    let name_idx = if is_dtor { p_idx - 2 } else { p_idx - 1 };
    let name = if is_dtor {
        format!("~{}", name_tok.text)
    } else {
        name_tok.text.to_string()
    };
    let (owner, name_start) = extract_qualified_owner(toks, start_idx, name_idx);
    let is_ctor = owner.as_ref().is_some_and(|o| {
        let last = o.rsplit("::").next().unwrap_or(o.as_str());
        last == name_tok.text
    });
    Some((
        name,
        owner,
        name_start,
        name_tok.line,
        is_dtor || is_ctor,
        false,
    ))
}

pub(super) fn extract_qualified_owner(
    toks: &[CTok<'_>],
    start_idx: usize,
    name_idx: usize,
) -> (Option<String>, usize) {
    let mut parts: Vec<&str> = Vec::new();
    let mut cur = name_idx;
    while cur >= start_idx + 2 && toks[cur - 1].kind == CKind::DoubleColon {
        let mut p = cur - 2;
        if toks[p].kind == CKind::Punct('>') {
            let mut angle = 1usize;
            while p > start_idx && angle > 0 {
                p -= 1;
                if toks[p].kind == CKind::Punct('>') {
                    angle += 1;
                } else if toks[p].kind == CKind::Punct('<') {
                    angle -= 1;
                }
            }
            if p == start_idx {
                break;
            }
            p -= 1;
        }
        if toks[p].kind == CKind::Ident {
            parts.push(toks[p].text);
            cur = p;
        } else {
            break;
        }
    }
    if parts.is_empty() {
        (None, name_idx)
    } else {
        parts.reverse();
        (Some(parts.join("::")), cur)
    }
}

pub(super) fn try_skip_ctor_init_list(toks: &[CTok<'_>], colon_idx: usize) -> Option<usize> {
    let mut idx = colon_idx + 1;
    loop {
        // 解析一个初始化项：`[Owner::]Member[<...>] ( ... ) | { ... }`
        let mut has_name = false;
        while let Some(t) = toks.get(idx) {
            match t.kind {
                CKind::Ident => {
                    has_name = true;
                    idx += 1;
                }
                CKind::DoubleColon => idx += 1,
                CKind::Punct('<') => {
                    let mut angle = 1usize;
                    idx += 1;
                    while let Some(at) = toks.get(idx) {
                        if at.kind == CKind::Punct('<') {
                            angle += 1;
                        } else if at.kind == CKind::Punct('>') {
                            angle -= 1;
                            if angle == 0 {
                                idx += 1;
                                break;
                            }
                        }
                        idx += 1;
                    }
                }
                _ => break,
            }
        }
        if !has_name {
            return None;
        }
        let open = toks.get(idx)?;
        let close_ch = match open.kind {
            CKind::Punct('(') => ')',
            CKind::Punct('{') => '}',
            _ => return None,
        };
        let open_ch = if close_ch == ')' { '(' } else { '{' };
        let mut depth = 0usize;
        while let Some(t) = toks.get(idx) {
            if t.kind == CKind::Punct(open_ch) {
                depth += 1;
            } else if t.kind == CKind::Punct(close_ch) {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    idx += 1;
                    break;
                }
            }
            idx += 1;
        }
        match toks.get(idx)?.kind {
            CKind::Punct(',') => idx += 1,
            CKind::Punct('{') | CKind::Punct(';') => return Some(idx),
            _ => return None,
        }
    }
}

pub(super) fn is_cpp_stmt_keyword(s: &str) -> bool {
    matches!(
        s,
        "if" | "else"
            | "for"
            | "while"
            | "switch"
            | "do"
            | "return"
            | "case"
            | "default"
            | "break"
            | "continue"
            | "goto"
            | "try"
            | "catch"
            | "throw"
            | "static_assert"
            | "sizeof"
            | "alignof"
            | "decltype"
            | "co_return"
            | "co_await"
            | "co_yield"
            | "delete"
            | "new"
            | "asm"
            | "__asm"
            | "module"
            | "import"
            | "requires"
            | "concept"
    )
}
