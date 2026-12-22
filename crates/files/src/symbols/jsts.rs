use super::{is_ident_cont, is_ident_start, make_sig, CKind, CTok, Symbol};

// ---------------------------------------------------------------------------
// JS / TS extractor
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum JsScope {
    Namespace(String),
    Class(String),
    Enum(String),
    Other,
}

pub(super) fn lex_jsts<'a>(src: &'a str) -> Vec<CTok<'a>> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut toks = Vec::with_capacity(len / 8 + 16);

    while i < len {
        let b = bytes[i];
        if b == b'\r' {
            i += 1;
            if i < len && bytes[i] == b'\n' {
                i += 1;
            }
            line += 1;
            continue;
        }
        if b == b'\n' {
            i += 1;
            line += 1;
            continue;
        }
        if b == b' ' || b == b'\t' || b == b'\x0c' || b == b'\x0b' {
            i += 1;
            continue;
        }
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
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
                continue;
            }
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let start = i;
            let start_line = line;
            let quote = b;
            i += 1;
            while i < len {
                let c = bytes[i];
                if c == b'\\' {
                    i += 1;
                    if i < len {
                        if bytes[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                    continue;
                }
                if c == b'\n' {
                    line += 1;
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
            continue;
        }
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
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(CTok {
                kind: CKind::Literal,
                text: &src[start..i],
                line,
                start,
                end: i,
            });
            continue;
        }
        if b == b'=' && i + 1 < len && bytes[i + 1] == b'>' {
            toks.push(CTok {
                kind: CKind::Arrow,
                text: "=>",
                line,
                start: i,
                end: i + 2,
            });
            i += 2;
            continue;
        }
        toks.push(CTok {
            kind: CKind::Punct(b as char),
            text: &src[i..i + 1],
            line,
            start: i,
            end: i + 1,
        });
        i += 1;
    }
    toks
}

pub(super) fn parse_jsts(path: &str, src: &str) -> Vec<Symbol> {
    let toks = lex_jsts(src);
    let mut p = JsParser {
        src,
        path,
        toks: &toks,
        pos: 0,
        scopes: Vec::new(),
        out: Vec::new(),
    };
    p.run();
    p.out
}

pub(super) struct JsParser<'a> {
    src: &'a str,
    path: &'a str,
    toks: &'a [CTok<'a>],
    pos: usize,
    scopes: Vec<JsScope>,
    out: Vec<Symbol>,
}

impl<'a> JsParser<'a> {
    fn cur(&self) -> Option<&'a CTok<'a>> {
        self.toks.get(self.pos)
    }

    fn is_punct(&self, idx: usize, ch: char) -> bool {
        self.toks
            .get(idx)
            .is_some_and(|t| t.kind == CKind::Punct(ch))
    }

    fn current_owner(&self) -> String {
        self.scopes
            .iter()
            .filter_map(|s| match s {
                JsScope::Namespace(n) | JsScope::Class(n) | JsScope::Enum(n) => Some(n.as_str()),
                JsScope::Other => None,
            })
            .collect::<Vec<_>>()
            .join(".")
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

    fn skip_stmt(&mut self) {
        let mut paren = 0usize;
        let mut brace = 0usize;
        let mut bracket = 0usize;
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

    fn sig_between(&self, start_byte: usize, end_byte: usize) -> String {
        let s = start_byte.min(self.src.len());
        let e = end_byte.min(self.src.len());
        if s >= e {
            String::new()
        } else {
            make_sig(&self.src[s..e])
        }
    }

    fn run(&mut self) {
        while let Some(tok) = self.cur() {
            if tok.kind == CKind::Punct('}') {
                self.scopes.pop();
                self.pos += 1;
                continue;
            }
            if tok.kind == CKind::Punct(';') {
                self.pos += 1;
                continue;
            }
            if matches!(self.scopes.last(), Some(JsScope::Enum(_))) {
                self.parse_enum_body();
                continue;
            }
            if matches!(self.scopes.last(), Some(JsScope::Class(_))) {
                self.parse_class_member();
                continue;
            }

            // 跳过装饰器 @foo(...)
            if tok.kind == CKind::Punct('@') {
                self.pos += 1;
                if self.cur().is_some_and(|t| t.kind == CKind::Ident) {
                    self.pos += 1;
                    if self.is_punct(self.pos, '(') {
                        self.pos = self.skip_balanced_at(self.pos, '(', ')');
                    }
                }
                continue;
            }

            // 修饰符前缀
            let start_byte = tok.start;
            let mut is_declare = false;
            while let Some(mt) = self.cur() {
                if mt.kind == CKind::Ident {
                    match mt.text {
                        "export" | "default" | "async" | "abstract" => {
                            self.pos += 1;
                            continue;
                        }
                        "declare" => {
                            is_declare = true;
                            self.pos += 1;
                            continue;
                        }
                        _ => {}
                    }
                }
                break;
            }

            let Some(kw) = self.cur() else {
                break;
            };
            if kw.kind != CKind::Ident {
                if kw.kind == CKind::Punct('{') {
                    self.pos = self.skip_balanced_at(self.pos, '{', '}');
                } else {
                    self.pos += 1;
                }
                continue;
            }

            match kw.text {
                "function" => self.parse_fn(start_byte, is_declare),
                "class" => self.parse_class(start_byte, is_declare),
                "interface" => self.parse_interface(start_byte),
                "type" => self.parse_type_alias(start_byte),
                "enum" => self.parse_enum(start_byte),
                "namespace" | "module" => self.parse_namespace(),
                "const" | "let" | "var" => self.parse_var(start_byte, is_declare),
                "import" | "if" | "for" | "while" | "switch" | "try" | "return" => self.skip_stmt(),
                _ => self.skip_stmt(),
            }
        }
    }

    fn parse_fn(&mut self, start_byte: usize, is_declare: bool) {
        let line = self.toks[self.pos].line;
        self.pos += 1; // skip "function"
        if self.is_punct(self.pos, '*') {
            self.pos += 1;
        }
        let Some(nt) = self.cur() else { return };
        if nt.kind != CKind::Ident {
            self.skip_stmt();
            return;
        }
        let name = nt.text.to_string();
        self.pos += 1;
        let mut idx = self.pos;
        while let Some(t) = self.toks.get(idx) {
            if matches!(t.kind, CKind::Punct('{') | CKind::Punct(';')) {
                break;
            }
            idx += 1;
        }
        let has_body = self.is_punct(idx, '{');
        let end_byte = self.toks[idx.saturating_sub(1)].end;
        self.out.push(Symbol {
            name,
            kind: "fn".to_string(),
            path: self.path.to_string(),
            line,
            sig: self.sig_between(start_byte, end_byte),
            owner: self.current_owner(),
            def: has_body && !is_declare,
        });
        if has_body {
            self.pos = self.skip_balanced_at(idx, '{', '}');
        } else {
            self.pos = (idx + 1).min(self.toks.len());
        }
    }

    fn parse_class(&mut self, start_byte: usize, is_declare: bool) {
        let line = self.toks[self.pos].line;
        self.pos += 1;
        let Some(nt) = self.cur() else { return };
        if nt.kind != CKind::Ident {
            self.skip_stmt();
            return;
        }
        let name = nt.text.to_string();
        self.pos += 1;
        let mut idx = self.pos;
        while let Some(t) = self.toks.get(idx) {
            if matches!(t.kind, CKind::Punct('{') | CKind::Punct(';')) {
                break;
            }
            idx += 1;
        }
        let has_body = self.is_punct(idx, '{');
        let end_byte = self.toks[idx.saturating_sub(1)].end;
        self.out.push(Symbol {
            name: name.clone(),
            kind: "class".to_string(),
            path: self.path.to_string(),
            line,
            sig: self.sig_between(start_byte, end_byte),
            owner: self.current_owner(),
            def: has_body && !is_declare,
        });
        if has_body {
            self.scopes.push(JsScope::Class(name));
            self.pos = idx + 1;
        } else {
            self.pos = (idx + 1).min(self.toks.len());
        }
    }

    fn parse_interface(&mut self, start_byte: usize) {
        let line = self.toks[self.pos].line;
        self.pos += 1;
        let Some(nt) = self.cur() else { return };
        if nt.kind != CKind::Ident {
            self.skip_stmt();
            return;
        }
        let name = nt.text.to_string();
        self.pos += 1;
        let mut idx = self.pos;
        while let Some(t) = self.toks.get(idx) {
            if matches!(t.kind, CKind::Punct('{') | CKind::Punct(';')) {
                break;
            }
            idx += 1;
        }
        let end_byte = self.toks[idx.saturating_sub(1)].end;
        self.out.push(Symbol {
            name,
            kind: "type".to_string(),
            path: self.path.to_string(),
            line,
            sig: self.sig_between(start_byte, end_byte),
            owner: self.current_owner(),
            def: true,
        });
        if self.is_punct(idx, '{') {
            self.pos = self.skip_balanced_at(idx, '{', '}');
        } else {
            self.pos = (idx + 1).min(self.toks.len());
        }
    }

    fn parse_type_alias(&mut self, start_byte: usize) {
        let line = self.toks[self.pos].line;
        self.pos += 1;
        let Some(nt) = self.cur() else { return };
        if nt.kind != CKind::Ident {
            self.skip_stmt();
            return;
        }
        let name = nt.text.to_string();
        self.pos += 1;
        self.skip_stmt();
        let end_byte = self.toks[self.pos.saturating_sub(1)].end;
        self.out.push(Symbol {
            name,
            kind: "type".to_string(),
            path: self.path.to_string(),
            line,
            sig: self.sig_between(start_byte, end_byte),
            owner: self.current_owner(),
            def: true,
        });
    }

    fn parse_enum(&mut self, start_byte: usize) {
        let line = self.toks[self.pos].line;
        self.pos += 1;
        let Some(nt) = self.cur() else { return };
        if nt.kind != CKind::Ident {
            self.skip_stmt();
            return;
        }
        let name = nt.text.to_string();
        self.pos += 1;
        let mut idx = self.pos;
        while let Some(t) = self.toks.get(idx) {
            if matches!(t.kind, CKind::Punct('{') | CKind::Punct(';')) {
                break;
            }
            idx += 1;
        }
        let end_byte = self.toks[idx.saturating_sub(1)].end;
        self.out.push(Symbol {
            name: name.clone(),
            kind: "enum".to_string(),
            path: self.path.to_string(),
            line,
            sig: self.sig_between(start_byte, end_byte),
            owner: self.current_owner(),
            def: true,
        });
        if self.is_punct(idx, '{') {
            self.scopes.push(JsScope::Enum(name));
            self.pos = idx + 1;
        } else {
            self.pos = (idx + 1).min(self.toks.len());
        }
    }

    fn parse_enum_body(&mut self) {
        let owner = self.current_owner();
        while let Some(t) = self.cur() {
            if t.kind == CKind::Punct('}') {
                self.scopes.pop();
                self.pos += 1;
                return;
            }
            if t.kind == CKind::Ident {
                let name = t.text.to_string();
                let line = t.line;
                let start = t.start;
                self.pos += 1;
                let mut depth = 0usize;
                while let Some(nt) = self.cur() {
                    match nt.kind {
                        CKind::Punct('(') | CKind::Punct('[') | CKind::Punct('{') => depth += 1,
                        CKind::Punct(')') | CKind::Punct(']') => depth = depth.saturating_sub(1),
                        CKind::Punct('}') if depth == 0 => break,
                        CKind::Punct(',') if depth == 0 => break,
                        _ => {}
                    }
                    self.pos += 1;
                }
                let end = self.toks[self.pos.saturating_sub(1)].end;
                self.out.push(Symbol {
                    name,
                    kind: "const".to_string(),
                    path: self.path.to_string(),
                    line,
                    sig: self.sig_between(start, end),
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

    fn parse_namespace(&mut self) {
        self.pos += 1;
        let Some(nt) = self.cur() else { return };
        let name = if nt.kind == CKind::Ident {
            self.pos += 1;
            nt.text.to_string()
        } else {
            String::new()
        };
        if self.is_punct(self.pos, '{') {
            self.scopes.push(if name.is_empty() {
                JsScope::Other
            } else {
                JsScope::Namespace(name)
            });
            self.pos += 1;
        } else {
            self.skip_stmt();
        }
    }

    fn parse_var(&mut self, start_byte: usize, is_declare: bool) {
        let kw = self.toks[self.pos].text;
        let line = self.toks[self.pos].line;
        self.pos += 1;
        let Some(nt) = self.cur() else { return };
        if nt.kind != CKind::Ident {
            self.skip_stmt();
            return;
        }
        let name = nt.text.to_string();
        self.pos += 1;
        let mut idx = self.pos;
        if self.is_punct(idx, ':') {
            idx += 1;
            let mut angle = 0usize;
            while let Some(t) = self.toks.get(idx) {
                match t.kind {
                    CKind::Punct('<') => angle += 1,
                    CKind::Punct('>') => angle = angle.saturating_sub(1),
                    CKind::Punct('=') | CKind::Punct(';') if angle == 0 => break,
                    _ => {}
                }
                idx += 1;
            }
        }
        let is_fn_expr = if self.is_punct(idx, '=') {
            let rhs = idx + 1;
            if self
                .toks
                .get(rhs)
                .is_some_and(|t| t.kind == CKind::Ident && t.text == "function")
                || (self
                    .toks
                    .get(rhs)
                    .is_some_and(|t| t.kind == CKind::Ident && t.text == "async")
                    && self
                        .toks
                        .get(rhs + 1)
                        .is_some_and(|t| t.kind == CKind::Ident && t.text == "function"))
            {
                true
            } else {
                let mut k = rhs;
                if self
                    .toks
                    .get(k)
                    .is_some_and(|t| t.kind == CKind::Ident && t.text == "async")
                {
                    k += 1;
                }
                if self.is_punct(k, '(') {
                    let after_p = self.skip_balanced_at(k, '(', ')');
                    let mut m = after_p;
                    if self.is_punct(m, ':') {
                        m += 1;
                        while let Some(t) = self.toks.get(m) {
                            if matches!(
                                t.kind,
                                CKind::Arrow | CKind::Punct(';') | CKind::Punct('{')
                            ) {
                                break;
                            }
                            m += 1;
                        }
                    }
                    self.toks.get(m).is_some_and(|t| t.kind == CKind::Arrow)
                } else {
                    false
                }
            }
        } else {
            false
        };

        self.pos = idx;
        self.skip_stmt();
        let end_byte = self.toks[self.pos.saturating_sub(1)].end;
        let kind = if is_fn_expr {
            "fn"
        } else if kw == "const" {
            "const"
        } else {
            "var"
        };
        self.out.push(Symbol {
            name,
            kind: kind.to_string(),
            path: self.path.to_string(),
            line,
            sig: self.sig_between(start_byte, end_byte),
            owner: self.current_owner(),
            def: !is_declare,
        });
    }

    fn parse_class_member(&mut self) {
        let Some(tok) = self.cur() else { return };
        let start_byte = tok.start;
        let mut is_readonly = false;
        while let Some(mt) = self.cur() {
            if mt.kind == CKind::Ident {
                match mt.text {
                    "public" | "private" | "protected" | "static" | "async" | "override"
                    | "abstract" | "get" | "set" => {
                        self.pos += 1;
                        continue;
                    }
                    "readonly" => {
                        is_readonly = true;
                        self.pos += 1;
                        continue;
                    }
                    _ => {}
                }
            }
            break;
        }
        let Some(nt) = self.cur() else { return };
        if nt.kind == CKind::Punct('}') {
            self.scopes.pop();
            self.pos += 1;
            return;
        }
        if nt.kind == CKind::Punct(';') {
            self.pos += 1;
            return;
        }
        if nt.kind != CKind::Ident {
            self.skip_stmt();
            return;
        }
        let name = nt.text.to_string();
        let line = nt.line;
        self.pos += 1;
        let mut idx = self.pos;
        if self.is_punct(idx, '<') {
            idx = self.skip_balanced_at(idx, '<', '>');
        }
        if self.is_punct(idx, '(') {
            let after_p = self.skip_balanced_at(idx, '(', ')');
            let mut k = after_p;
            while let Some(t) = self.toks.get(k) {
                if matches!(t.kind, CKind::Punct('{') | CKind::Punct(';')) {
                    break;
                }
                k += 1;
            }
            let has_body = self.is_punct(k, '{');
            let end_byte = self.toks[k.saturating_sub(1)].end;
            self.out.push(Symbol {
                name,
                kind: "method".to_string(),
                path: self.path.to_string(),
                line,
                sig: self.sig_between(start_byte, end_byte),
                owner: self.current_owner(),
                def: has_body,
            });
            if has_body {
                self.pos = self.skip_balanced_at(k, '{', '}');
            } else {
                self.pos = (k + 1).min(self.toks.len());
            }
        } else {
            self.pos = idx;
            self.skip_stmt();
            let end_byte = self.toks[self.pos.saturating_sub(1)].end;
            self.out.push(Symbol {
                name,
                kind: if is_readonly { "const" } else { "var" }.to_string(),
                path: self.path.to_string(),
                line,
                sig: self.sig_between(start_byte, end_byte),
                owner: self.current_owner(),
                def: true,
            });
        }
    }
}
