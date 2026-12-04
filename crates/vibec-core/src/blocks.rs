//! B 视图：把函数体拆成“积木”（语句 / 调用 / 判断 / 循环 / 返回）。
//! 结构完全由解析得到；白话标签来自 annotations 的 blocks（按相对行号）。

use crate::model::Function;
use serde::Serialize;
use tree_sitter::{Node, Parser};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    /// 普通语句（可能是合并后的多行）
    Stmt,
    /// 含函数调用的语句
    Call,
    /// if / else if / else
    If,
    /// while / for / do
    Loop,
    Switch,
    Return,
    /// break / continue / goto / 标签
    Jump,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    /// “是” / “否则如果 …” / “否则” / “case 1”
    pub label: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub kind: BlockKind,
    pub line: u32,
    pub end_line: u32,
    /// 压缩后的代码（单行，≤140 字）
    pub code: String,
    /// if/循环 的条件
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cond: Option<String>,
    /// 本块里调用的函数名（已去掉 printf 之类）
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<String>,
    /// 合并的普通语句行数
    #[serde(skip_serializing_if = "is_zero")]
    pub merged: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<Branch>,
    /// 循环体 / switch 外的子块
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<Block>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// 打印、日志之类：不算“调用”，避免积木里全是 printf
const NOISE: &[&str] = &[
    "printf", "fprintf", "sprintf", "snprintf", "perror", "puts", "putchar", "fflush", "std::cout", "cout", "cerr",
    "logWarn", "logInfo", "logError", "logDebug", "LOG", "LOGI", "LOGE", "LOGW", "LOGD", "spdlog", "memset", "memcpy",
    "strlen", "strcmp", "strncmp", "strcpy", "strncpy", "strcat", "strstr", "strchr", "atoi", "atof", "sizeof",
    "get_current_time", "free", "malloc", "calloc", "strerror", "strdup",
];

fn text<'a>(n: Node, src: &'a [u8]) -> &'a str {
    n.utf8_text(src).unwrap_or("")
}

fn one_line(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > max { s.chars().take(max).collect::<String>() + "…" } else { s }
}

fn named(n: Node) -> Vec<Node> {
    let mut c = n.walk();
    n.named_children(&mut c).filter(|x| x.kind() != "comment").collect()
}

fn line(n: Node) -> u32 {
    n.start_position().row as u32 + 1
}
fn end_line(n: Node) -> u32 {
    n.end_position().row as u32 + 1
}

/// 节点内的有意义调用（不进入 lambda）
fn calls_in(n: Node, src: &[u8], out: &mut Vec<String>) {
    if n.kind() == "lambda_expression" {
        return;
    }
    if n.kind() == "call_expression" {
        if let Some(f) = n.child_by_field_name("function") {
            let name = match f.kind() {
                "field_expression" => f.child_by_field_name("field").map(|x| text(x, src).to_string()),
                "qualified_identifier" => text(f, src).rsplit("::").next().map(|x| x.to_string()),
                "template_function" => f.child_by_field_name("name").map(|x| text(x, src).to_string()),
                _ => Some(text(f, src).to_string()),
            };
            if let Some(name) = name {
                let full = text(f, src);
                if !NOISE.iter().any(|x| *x == name || full.starts_with(x)) && !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    for ch in named(n) {
        calls_in(ch, src, out);
    }
}

fn strip_parens(s: &str) -> String {
    let t = s.trim();
    let t = t.strip_prefix('(').and_then(|x| x.strip_suffix(')')).unwrap_or(t);
    one_line(t, 120)
}

/// 语句块（compound_statement 或单条语句）→ 积木列表
fn seq(n: Node, src: &[u8]) -> Vec<Block> {
    let items = if n.kind() == "compound_statement" { named(n) } else { vec![n] };
    let mut out: Vec<Block> = vec![];
    for st in items {
        let b = stmt(st, src);
        for b in b {
            // 连续的普通语句合并成一块
            if let (BlockKind::Stmt, Some(last)) = (&b.kind, out.last_mut()) {
                if matches!(last.kind, BlockKind::Stmt) {
                    last.end_line = b.end_line;
                    last.merged += b.merged.max(1);
                    continue;
                }
            }
            out.push(b);
        }
    }
    out
}

fn leaf(kind: BlockKind, n: Node, src: &[u8]) -> Block {
    let mut calls = vec![];
    calls_in(n, src, &mut calls);
    let kind = if matches!(kind, BlockKind::Stmt) && !calls.is_empty() { BlockKind::Call } else { kind };
    Block { kind, line: line(n), end_line: end_line(n), code: one_line(text(n, src), 140), cond: None, calls, merged: 1, branches: vec![], body: vec![] }
}

fn stmt(n: Node, src: &[u8]) -> Vec<Block> {
    match n.kind() {
        "compound_statement" => seq(n, src),
        "if_statement" => {
            let mut branches = vec![];
            let cond = n.child_by_field_name("condition").map(|c| strip_parens(text(c, src))).unwrap_or_default();
            if let Some(c) = n.child_by_field_name("consequence") {
                branches.push(Branch { label: "是".into(), blocks: seq(c, src) });
            }
            // else / else if 链
            let mut alt = n.child_by_field_name("alternative");
            while let Some(a) = alt {
                let inner = if a.kind() == "else_clause" { named(a).into_iter().next() } else { Some(a) };
                match inner {
                    Some(x) if x.kind() == "if_statement" => {
                        let c2 = x.child_by_field_name("condition").map(|c| strip_parens(text(c, src))).unwrap_or_default();
                        if let Some(c) = x.child_by_field_name("consequence") {
                            branches.push(Branch { label: format!("否则如果 {c2}"), blocks: seq(c, src) });
                        }
                        alt = x.child_by_field_name("alternative");
                    }
                    Some(x) => {
                        branches.push(Branch { label: "否则".into(), blocks: seq(x, src) });
                        alt = None;
                    }
                    None => alt = None,
                }
            }
            let mut calls = vec![];
            if let Some(c) = n.child_by_field_name("condition") {
                calls_in(c, src, &mut calls);
            }
            vec![Block { kind: BlockKind::If, line: line(n), end_line: end_line(n), code: format!("if ({cond})"), cond: Some(cond), calls, merged: 0, branches, body: vec![] }]
        }
        "while_statement" | "for_statement" | "for_range_loop" | "do_statement" => {
            let cond = match n.kind() {
                "for_statement" => {
                    let head = text(n, src);
                    let head = head.split('{').next().unwrap_or(head);
                    strip_parens(head.trim_start_matches("for"))
                }
                "for_range_loop" => one_line(text(n, src).split('{').next().unwrap_or(""), 120),
                _ => n.child_by_field_name("condition").map(|c| strip_parens(text(c, src))).unwrap_or_default(),
            };
            let body = n.child_by_field_name("body").map(|b| seq(b, src)).unwrap_or_default();
            let kw = match n.kind() {
                "do_statement" => "do … while",
                "while_statement" => "while",
                _ => "for",
            };
            vec![Block { kind: BlockKind::Loop, line: line(n), end_line: end_line(n), code: format!("{kw} ({cond})"), cond: Some(cond), calls: vec![], merged: 0, branches: vec![], body }]
        }
        "switch_statement" => {
            let cond = n.child_by_field_name("condition").map(|c| strip_parens(text(c, src))).unwrap_or_default();
            let mut branches = vec![];
            if let Some(body) = n.child_by_field_name("body") {
                for cs in named(body) {
                    if cs.kind() != "case_statement" {
                        continue;
                    }
                    let v = cs.child_by_field_name("value").map(|x| format!("case {}", one_line(text(x, src), 40))).unwrap_or_else(|| "default".into());
                    let stmts: Vec<Block> = named(cs).into_iter().filter(|x| Some(*x) != cs.child_by_field_name("value")).flat_map(|x| stmt(x, src)).collect();
                    branches.push(Branch { label: v, blocks: stmts });
                }
            }
            vec![Block { kind: BlockKind::Switch, line: line(n), end_line: end_line(n), code: format!("switch ({cond})"), cond: Some(cond), calls: vec![], merged: 0, branches, body: vec![] }]
        }
        "try_statement" => {
            let mut v = n.child_by_field_name("body").map(|b| seq(b, src)).unwrap_or_default();
            for h in named(n).into_iter().filter(|x| x.kind() == "catch_clause") {
                let body = h.child_by_field_name("body").map(|b| seq(b, src)).unwrap_or_default();
                v.push(Block {
                    kind: BlockKind::If,
                    line: line(h),
                    end_line: end_line(h),
                    code: "出异常时".into(),
                    cond: Some(one_line(h.child_by_field_name("parameters").map(|p| text(p, src)).unwrap_or("catch"), 80)),
                    calls: vec![],
                    merged: 0,
                    branches: vec![Branch { label: "出异常".into(), blocks: body }],
                    body: vec![],
                });
            }
            v
        }
        "return_statement" => vec![leaf(BlockKind::Return, n, src)],
        "break_statement" | "continue_statement" | "goto_statement" => vec![leaf(BlockKind::Jump, n, src)],
        "labeled_statement" => {
            let mut v = vec![Block {
                kind: BlockKind::Jump,
                line: line(n),
                end_line: line(n),
                code: format!("{}:", n.child_by_field_name("label").map(|l| text(l, src)).unwrap_or("")),
                cond: None,
                calls: vec![],
                merged: 0,
                branches: vec![],
                body: vec![],
            }];
            for ch in named(n).into_iter().skip(1) {
                v.extend(stmt(ch, src));
            }
            v
        }
        "preproc_ifdef" | "preproc_if" | "preproc_else" | "preproc_elif" => named(n).into_iter().filter(|x| !x.kind().starts_with("preproc_arg") && x.kind() != "identifier").flat_map(|x| stmt(x, src)).collect(),
        "comment" | ";" | "empty_statement" => vec![],
        _ => vec![leaf(BlockKind::Stmt, n, src)],
    }
}

fn find_at_line<'a>(n: Node<'a>, row: usize, kinds: &[&str]) -> Option<Node<'a>> {
    if n.start_position().row > row || n.end_position().row < row {
        return None;
    }
    if n.start_position().row == row && kinds.contains(&n.kind()) {
        return Some(n);
    }
    let mut c = n.walk();
    let children: Vec<Node> = n.children(&mut c).collect();
    for ch in children {
        if let Some(x) = find_at_line(ch, row, kinds) {
            return Some(x);
        }
    }
    None
}

/// 解析函数体积木。source 为整个文件内容。
pub fn function_blocks(source: &str, f: &Function) -> Option<Vec<Block>> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_cpp::LANGUAGE.into()).ok()?;
    let tree = parser.parse(source, None)?;
    let src = source.as_bytes();
    let row = f.line as usize - 1;
    let kinds: &[&str] = if f.name.starts_with('<') { &["lambda_expression"] } else { &["function_definition"] };
    let node = find_at_line(tree.root_node(), row, kinds)?;
    let body = node.child_by_field_name("body")?;
    Some(seq(body, src))
}
