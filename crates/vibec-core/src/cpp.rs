//! C/C++ 静态解析：tree-sitter 抽取函数、类、成员变量、调用和线程启动。
//! 不做完整语义分析（没有类型推导），调用解析使用启发式，宁缺毋滥。

use crate::model::*;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use tree_sitter::{Node, Parser};

/// 解析前的原始调用
#[derive(Debug, Clone)]
struct RawCall {
    name: String,
    qualifier: Option<String>,
    /// 调用对象表达式（`obj.f()` / `obj->f()` 中的 obj），保留 this 以区分成员调用。
    object: Option<String>,
    spawn: bool,
    line: u32,
    args: Vec<String>,
    synthetic: bool,
}

struct RawFn {
    func: Function,
    calls: Vec<RawCall>,
    /// 局部变量 / 参数名 → 类型文本
    locals: HashMap<String, String>,
    /// 显式声明为函数指针的局部变量 / 参数名
    fn_ptr_locals: HashSet<String>,
    /// 候选间接调用点（在 link 阶段结合全局信息判定）
    call_sites: Vec<IndirectSite>,
}

pub struct RawFile {
    fns: Vec<RawFn>,
    classes: Vec<(ClassInfo, Vec<String>)>, // (类, 基类)
    /// (全局变量, 是否 extern 声明)
    globals: Vec<(Global, bool)>,
    includes: Vec<String>,
    fn_ptr_types: HashSet<String>,
    fn_types: HashSet<String>,
    fn_ptr_globals: HashSet<String>,
    fn_ptr_fields: HashSet<(String, String)>,
}

const SYNC_HINTS: &[&str] = &[
    "mutex", "condition_variable", "queue", "deque", "atomic", "future", "promise",
    "semaphore", "channel", "ringbuffer", "ring_buffer", "latch", "barrier",
];

const SPAWN_HINTS: &[&str] = &["thread", "async", "jthread", "emplace_back", "submit", "enqueue"];

/// C / RTOS 的线程、任务创建函数：参数里出现的函数名即线程入口
const C_SPAWN_APIS: &[&str] = &[
    "pthread_create", "OSTaskCreate", "OSTaskCreateExt", "xTaskCreate", "xTaskCreateStatic",
    "xTaskCreatePinnedToCore", "osThreadNew", "osThreadCreate", "rt_thread_create", "rt_thread_init",
    "tx_thread_create", "k_thread_create", "CreateThread", "_beginthread", "_beginthreadex",
];

/// 参数是不是“函数名”：`worker`、`&worker`、`(OS_TASK_PTR)worker`、`(void*(*)(void*))worker`
fn fn_ref_arg(a: Node, src: &[u8]) -> Option<String> {
    match a.kind() {
        "identifier" => Some(text(a, src).to_string()),
        "pointer_expression" | "cast_expression" | "parenthesized_expression" => {
            let inner = a.child_by_field_name("argument").or_else(|| a.child_by_field_name("value")).or_else(|| named_children(a).into_iter().last())?;
            fn_ref_arg(inner, src)
        }
        _ => None,
    }
}

const MUTATING: &[&str] = &[
    "push", "push_back", "push_front", "emplace", "emplace_back", "pop", "pop_front", "pop_back", "clear", "insert",
    "erase", "reset", "store", "exchange", "fetch_add", "fetch_sub", "swap", "assign", "resize", "set",
];

/// 表达式写到的“根变量”：`a.b[i]` → a，`this->x_` → x_，`p->q` → p
fn root_var(n: Node, src: &[u8]) -> Option<String> {
    match n.kind() {
        "identifier" | "field_identifier" => Some(text(n, src).to_string()),
        "field_expression" => {
            let a = n.child_by_field_name("argument")?;
            if text(a, src) == "this" {
                return n.child_by_field_name("field").map(|f| text(f, src).to_string());
            }
            root_var(a, src)
        }
        "subscript_expression" | "pointer_expression" | "parenthesized_expression" | "cast_expression" => {
            let a = n.child_by_field_name("argument").or_else(|| n.child_by_field_name("value")).or_else(|| named_children(n).into_iter().last())?;
            root_var(a, src)
        }
        _ => None,
    }
}

/// 单片机中断入口：`USART1_IRQHandler`、`SysTick_Handler`…
pub fn is_isr_name(name: &str) -> bool {
    name.ends_with("_IRQHandler") || name.ends_with("IRQHandler") || matches!(name, "SysTick_Handler" | "HardFault_Handler" | "PendSV_Handler")
}

pub fn is_sync_type(ty: &str) -> bool {
    let t = ty.to_ascii_lowercase().replace(' ', "");
    // atomic<bool> 多是 running_/online_ 这类开关标志，不代表数据流，不算
    if t.contains("atomic<bool>") || t.contains("atomic_bool") || t.contains("atomic_flag") {
        return false;
    }
    SYNC_HINTS.iter().any(|h| t.contains(h))
}

fn text<'a>(n: Node, src: &'a [u8]) -> &'a str {
    n.utf8_text(src).unwrap_or("")
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 去掉模板实参：`Foo<T>::bar` → `Foo::bar`
fn strip_templates(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 && !c.is_whitespace() => out.push(c),
            _ => {}
        }
    }
    out
}

fn split_qual(s: &str) -> Vec<String> {
    strip_templates(s).split("::").filter(|x| !x.is_empty()).map(|x| x.to_string()).collect()
}

fn named_children(n: Node) -> Vec<Node> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}

fn find_function_declarator(n: Node) -> Option<Node> {
    if n.kind() == "function_declarator" {
        return Some(n);
    }
    if let Some(d) = n.child_by_field_name("declarator") {
        if let Some(f) = find_function_declarator(d) {
            return Some(f);
        }
    }
    for ch in named_children(n) {
        if matches!(ch.kind(), "pointer_declarator" | "reference_declarator" | "parenthesized_declarator" | "attributed_declarator") {
            if let Some(f) = find_function_declarator(ch) {
                return Some(f);
            }
        }
    }
    None
}

/// 从声明器中取出变量名（穿透指针、引用、数组、初始化）
fn declarator_name(n: Node, src: &[u8]) -> Option<String> {
    match n.kind() {
        "identifier" | "field_identifier" => Some(text(n, src).to_string()),
        "function_declarator" => None,
        _ => {
            if let Some(d) = n.child_by_field_name("declarator") {
                return declarator_name(d, src);
            }
            for ch in named_children(n) {
                if let Some(x) = declarator_name(ch, src) {
                    return Some(x);
                }
            }
            None
        }
    }
}

struct Ctx {
    ns: Vec<String>,
    class: Vec<String>,
}

pub fn parse_file(rel: &str, source: &str) -> Option<RawFile> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_cpp::LANGUAGE.into()).ok()?;
    let tree = parser.parse(source, None)?;
    let src = source.as_bytes();
    let mut out = RawFile {
        fns: vec![],
        classes: vec![],
        globals: vec![],
        includes: vec![],
        fn_ptr_types: HashSet::new(),
        fn_types: HashSet::new(),
        fn_ptr_globals: HashSet::new(),
        fn_ptr_fields: HashSet::new(),
    };
    let mut ctx = Ctx { ns: vec![], class: vec![] };
    visit(tree.root_node(), src, rel, &mut ctx, &mut out);
    Some(out)
}

fn module_of(rel: &str) -> String {
    match rel.rfind('/') {
        Some(i) => rel[..i].to_string(),
        None => ".".to_string(),
    }
}

fn visit(n: Node, src: &[u8], rel: &str, ctx: &mut Ctx, out: &mut RawFile) {
    match n.kind() {
        "preproc_include" => {
            if let Some(p) = n.child_by_field_name("path") {
                let inc = text(p, src).trim().trim_matches(|c| c == '"' || c == '<' || c == '>').trim();
                if !inc.is_empty() {
                    out.includes.push(inc.replace('\\', "/"));
                }
            }
        }
        "namespace_definition" => {
            let name = n.child_by_field_name("name").map(|x| text(x, src).to_string()).unwrap_or_default();
            ctx.ns.push(name);
            if let Some(b) = n.child_by_field_name("body") {
                for ch in named_children(b) {
                    visit(ch, src, rel, ctx, out);
                }
            }
            ctx.ns.pop();
        }
        "class_specifier" | "struct_specifier" | "union_specifier" => {
            let body = n.child_by_field_name("body");
            let name = n.child_by_field_name("name").map(|x| strip_templates(text(x, src)));
            match (body, name) {
                (Some(body), Some(name)) => {
                    let name = split_qual(&name).pop().unwrap_or(name);
                    let mut fields = vec![];
                    for ch in named_children(body) {
                        if ch.kind() == "field_declaration" {
                            collect_field_decl(ch, &name, src, &mut fields, &mut out.fn_ptr_fields);
                        }
                    }
                    let mut bases = vec![];
                    for ch in named_children(n) {
                        if ch.kind() == "base_class_clause" {
                            for b in named_children(ch) {
                                if matches!(b.kind(), "type_identifier" | "qualified_identifier" | "template_type") {
                                    if let Some(last) = split_qual(text(b, src)).pop() {
                                        bases.push(last);
                                    }
                                }
                            }
                        }
                    }
                    out.classes.push((
                        ClassInfo { name: name.clone(), file: rel.to_string(), line: n.start_position().row as u32 + 1, fields },
                        bases,
                    ));
                    ctx.class.push(name);
                    for ch in named_children(body) {
                        visit(ch, src, rel, ctx, out);
                    }
                    ctx.class.pop();
                }
                (Some(body), None) => {
                    for ch in named_children(body) {
                        visit(ch, src, rel, ctx, out);
                    }
                }
                _ => {}
            }
        }
        "declaration" if ctx.class.is_empty() => {
            // 文件级变量声明（函数原型跳过；函数指针变量按全局变量记录）
            let t = text(n, src);
            let is_extern = t.trim_start().starts_with("extern");
            let ty = n.child_by_field_name("type").map(|x| collapse_ws(text(x, src))).unwrap_or_default();
            let has_volatile_qual = |node: Node| {
                named_children(node).into_iter().any(|ch| ch.kind() == "type_qualifier" && text(ch, src).trim() == "volatile")
            };
            let n_volatile = has_volatile_qual(n);
            let is_const = t.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "const" || w == "constexpr");
            let mut c = n.walk();
            for d in n.children_by_field_name("declarator", &mut c) {
                if let Some(name) = fn_ptr_declarator_name(d, src) {
                    let decl_hash = decl_fingerprint(n, d, src);
                    let fpty = fn_ptr_type_summary(n, d, src, &ty);
                    out.fn_ptr_globals.insert(name.clone());
                    out.globals.push((
                        Global { name, ty: fpty, file: rel.to_string(), line: n.start_position().row as u32 + 1, is_const, decl_hash },
                        is_extern,
                    ));
                    continue;
                }
                if find_function_declarator(d).is_some() {
                    continue;
                }
                if let Some(name) = declarator_name(d, src) {
                    let decl_hash = decl_fingerprint(n, d, src);
                    let decl_node = if d.kind() == "init_declarator" { d.child_by_field_name("declarator").unwrap_or(d) } else { d };
                    let is_volatile = n_volatile || has_volatile_qual(decl_node);
                    let mut var_ty = ty.clone();
                    if is_volatile && !var_ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "volatile") {
                        var_ty = if var_ty.is_empty() { "volatile".to_string() } else { format!("volatile {var_ty}") };
                    }
                    out.globals.push((
                        Global { name, ty: var_ty, file: rel.to_string(), line: n.start_position().row as u32 + 1, is_const, decl_hash },
                        is_extern,
                    ));
                }
            }
            // `struct Foo {...} g;` 里的类定义
            for ch in named_children(n) {
                if matches!(ch.kind(), "class_specifier" | "struct_specifier" | "union_specifier") {
                    visit(ch, src, rel, ctx, out);
                }
            }
        }
        "type_definition" | "alias_declaration" => {
            visit_type_alias(n, src, rel, ctx, out);
        }
        "function_definition" => {
            if let Some(fs) = parse_function(n, src, rel, ctx) {
                out.fns.extend(fs);
            }
        }
        _ => {
            for ch in named_children(n) {
                visit(ch, src, rel, ctx, out);
            }
        }
    }
}

fn parse_function(n: Node, src: &[u8], rel: &str, ctx: &Ctx) -> Option<Vec<RawFn>> {
    let body = n.child_by_field_name("body")?;
    let fd = find_function_declarator(n.child_by_field_name("declarator")?)?;
    let name_node = fd.child_by_field_name("declarator")?;
    let mut segs = split_qual(text(name_node, src));
    let name = segs.pop()?;
    let class = if let Some(c) = ctx.class.last() {
        Some(c.clone())
    } else {
        segs.pop()
    };
    let qual = match &class {
        Some(c) => {
            let mut scope = ctx.ns.clone();
            if ctx.class.is_empty() {
                scope.extend(segs);
                scope.push(c.clone());
            } else {
                scope.extend(ctx.class.clone());
            }
            scope.push(name.clone());
            scope.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("::")
        }
        None => {
            let ns: Vec<&str> = ctx.ns.iter().filter(|s| !s.is_empty()).map(|s| s.as_str()).collect();
            if ns.is_empty() { name.clone() } else { format!("{}::{}", ns.join("::"), name) }
        }
    };

    let sig_end = body.start_byte();
    let signature = collapse_ws(std::str::from_utf8(&src[n.start_byte()..sig_end]).unwrap_or(""));
    let signature: String = signature.chars().take(240).collect();

    let mut locals = HashMap::new();
    let mut fn_ptr_locals = HashSet::new();
    if let Some(params) = fd.child_by_field_name("parameters") {
        for p in named_children(params) {
            let ty = p.child_by_field_name("type").map(|t| collapse_ws(text(t, src))).unwrap_or_default();
            if let Some(d) = p.child_by_field_name("declarator") {
                if let Some(v) = fn_ptr_declarator_name(d, src) {
                    fn_ptr_locals.insert(v.clone());
                    locals.insert(v, collapse_ws(text(p, src)));
                } else if let Some(v) = declarator_name(d, src) {
                    locals.insert(v, ty);
                }
            }
        }
    }

    let mut st = BodyState::new(locals, fn_ptr_locals, Owner { qual: qual.clone(), class: class.clone(), file: rel.to_string() });
    // 构造函数初始化列表也算函数体
    for ch in named_children(n) {
        if ch.kind() == "field_initializer_list" {
            walk_body(ch, src, &mut st, false);
        }
    }
    walk_body(body, src, &mut st, false);
    let subs = std::mem::take(&mut st.subs);
    let main = st.finish(name, signature, n);
    Some(std::iter::once(main).chain(subs).collect())
}

/// 当前正在解析的具名函数（匿名线程 lambda 挂在它名下）
#[derive(Clone)]
struct Owner {
    qual: String,
    class: Option<String>,
    file: String,
}

struct BodyState {
    /// 被写入的变量根名（赋值左边、++/--、&x 传址、x.push() 等）
    writes: HashSet<String>,
    hasher: Sha256,
    calls: Vec<RawCall>,
    is_loop: bool,
    idents: HashSet<String>,
    locals: HashMap<String, String>,
    fn_ptr_locals: HashSet<String>,
    call_sites: Vec<IndirectSite>,
    owner: Owner,
    /// 匿名线程（std::thread([..]{..}) / std::async([..]{..})）
    subs: Vec<RawFn>,
}

impl BodyState {
    fn new(locals: HashMap<String, String>, fn_ptr_locals: HashSet<String>, owner: Owner) -> Self {
        Self { writes: HashSet::new(), hasher: Sha256::new(), calls: vec![], is_loop: false, idents: HashSet::new(), locals, fn_ptr_locals, call_sites: vec![], owner, subs: vec![] }
    }
    fn finish(self, name: String, signature: String, n: Node) -> RawFn {
        let hash = self.hasher.finalize();
        let hash: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
        let qual = if self.owner.qual.ends_with(&name) { self.owner.qual.clone() } else { format!("{}::{}", self.owner.qual, name) };
        RawFn {
            func: Function {
                id: String::new(),
                name,
                qual,
                class: self.owner.class.clone(),
                module: module_of(&self.owner.file),
                file: self.owner.file,
                line: n.start_position().row as u32 + 1,
                end_line: n.end_position().row as u32 + 1,
                signature,
                hash,
                is_loop: self.is_loop,
                thread_entry: false,
                fields: self.idents.into_iter().collect(), // 稍后与类成员/全局变量求交集
                globals: vec![],
                writes: self.writes.into_iter().collect(), // 稍后与全局/成员求交集
                extern_calls: vec![],
                call_sites: vec![],
                indirect: vec![],
            },
            calls: self.calls,
            locals: self.locals,
            fn_ptr_locals: self.fn_ptr_locals,
            call_sites: self.call_sites,
        }
    }
}

/// 节点所在语句里，节点之前的文本（用来判断是不是在 std::thread(...) 里）
fn statement_prefix(n: Node, src: &[u8]) -> String {
    let mut p = n.parent();
    while let Some(x) = p {
        let k = x.kind();
        if k.ends_with("_statement") || k == "declaration" || k == "field_initializer" || k == "compound_statement" {
            let s = x.start_byte();
            let e = n.start_byte();
            if e > s {
                return String::from_utf8_lossy(&src[s..e]).to_string();
            }
            return String::new();
        }
        p = x.parent();
    }
    String::new()
}

fn looks_like_spawn(prefix: &str) -> bool {
    let p = prefix.to_ascii_lowercase();
    SPAWN_HINTS.iter().any(|h| p.contains(h))
}

fn is_forever_cond(cond: &str) -> bool {
    let c = cond.to_ascii_lowercase();
    let c = c.trim_matches(|ch: char| ch == '(' || ch == ')' || ch.is_whitespace());
    c == "true" || c == "1" || ["running", "stop", "exit", "quit", "alive", "shutdown", "ok()", "active"].iter().any(|k| c.contains(k))
}

fn walk_body(n: Node, src: &[u8], st: &mut BodyState, in_spawn: bool) {
    let kind = n.kind();
    if kind == "comment" {
        return;
    }
    if n.child_count() == 0 {
        st.hasher.update(text(n, src).as_bytes());
        st.hasher.update(b" ");
        // type_identifier：`std::unique_lock<std::mutex> lock(m_);` 会被解析成函数声明（most vexing parse），
        // m_ 变成了“类型”。之后会与类成员求交集，所以多收集无害。
        if kind == "identifier" || kind == "type_identifier" {
            st.idents.insert(text(n, src).to_string());
        }
        return;
    }
    let spawn_here = in_spawn;
    match kind {
        "call_expression" => {
            if let Some(f) = n.child_by_field_name("function") {
                if let Some(site) = call_site_of(n, f, src) {
                    st.call_sites.push(site);
                }
                if let Some(mut c) = raw_call(f, src) {
                    let call_line = n.start_position().row as u32 + 1;
                    let mut call_args = vec![];
                    // C 风格起线程/任务：函数名作为参数传入，如 pthread_create(&t, NULL, worker, arg)
                    // &x 传址给函数：视为可能被写；x.push(...) 这类修改型方法：视为写
                    if let Some(args) = n.child_by_field_name("arguments") {
                        for a in named_children(args) {
                            call_args.push(collapse_ws(text(a, src)).chars().take(80).collect());
                            if a.kind() == "pointer_expression" && text(a, src).starts_with('&') {
                                if let Some(r) = a.child_by_field_name("argument").and_then(|x| root_var(x, src)) {
                                    st.writes.insert(r);
                                }
                            }
                        }
                    }
                    if f.kind() == "field_expression" && MUTATING.contains(&c.name.as_str()) {
                        if let Some(r) = f.child_by_field_name("argument").and_then(|x| root_var(x, src)) {
                            st.writes.insert(r);
                        }
                    }
                    if C_SPAWN_APIS.contains(&c.name.as_str()) {
                        if let Some(args) = n.child_by_field_name("arguments") {
                            for a in named_children(args) {
                                if let Some(name) = fn_ref_arg(a, src) {
                                    st.calls.push(RawCall { name, qualifier: None, object: None, spawn: true, line: call_line, args: vec![], synthetic: true });
                                }
                            }
                        }
                    }
                    c.spawn = in_spawn;
                    c.line = call_line;
                    c.args = call_args;
                    c.synthetic = false;
                    st.calls.push(c);
                }
            }
        }
        "pointer_expression" => {
            // &Class::method
            if let Some(arg) = n.child_by_field_name("argument") {
                if arg.kind() == "qualified_identifier" && text(n, src).starts_with('&') && looks_like_spawn(&statement_prefix(n, src)) {
                    let mut segs = split_qual(text(arg, src));
                    if let Some(name) = segs.pop() {
                        st.calls.push(RawCall {
                            name,
                            qualifier: if segs.is_empty() { None } else { Some(segs.join("::")) },
                            object: None,
                            spawn: true,
                            line: n.start_position().row as u32 + 1,
                            args: vec![],
                            synthetic: true,
                        });
                    }
                }
            }
        }
        "lambda_expression" => {
            if !in_spawn && looks_like_spawn(&statement_prefix(n, src)) {
                // 匿名线程：单独建一个“线程@行号”节点，里面的调用归它
                let line = n.start_position().row as u32 + 1;
                let name = format!("<线程@{line}>");
                let mut sub = BodyState::new(st.locals.clone(), st.fn_ptr_locals.clone(), st.owner.clone());
                if let Some(b) = n.child_by_field_name("body") {
                    walk_body(b, src, &mut sub, false);
                }
                let nested = std::mem::take(&mut sub.subs);
                let head = statement_prefix(n, src);
                let sig = collapse_ws(head.trim()).chars().take(120).collect::<String>() + "[..]{..}";
                let raw = sub.finish(name.clone(), sig, n);
                st.hasher.update(raw.func.hash.as_bytes());
                st.subs.push(raw);
                st.subs.extend(nested);
                st.calls.push(RawCall { name, qualifier: None, object: None, spawn: true, line, args: vec![], synthetic: true });
                return;
            }
        }
        "while_statement" | "do_statement" => {
            if let Some(c) = n.child_by_field_name("condition") {
                if is_forever_cond(text(c, src)) {
                    st.is_loop = true;
                }
            }
        }
        "for_statement" => {
            if n.child_by_field_name("condition").is_none() {
                let t = collapse_ws(text(n, src));
                if t.starts_with("for (;;)") || t.starts_with("for(;;)") || t.starts_with("for ( ; ; )") {
                    st.is_loop = true;
                }
            }
        }
        "assignment_expression" => {
            if let Some(l) = n.child_by_field_name("left") {
                if let Some(r) = root_var(l, src) {
                    st.writes.insert(r);
                }
            }
        }
        "update_expression" => {
            if let Some(a) = n.child_by_field_name("argument") {
                if let Some(r) = root_var(a, src) {
                    st.writes.insert(r);
                }
            }
        }
        "field_expression" => {
            if let (Some(a), Some(f)) = (n.child_by_field_name("argument"), n.child_by_field_name("field")) {
                if text(a, src) == "this" {
                    st.idents.insert(text(f, src).to_string());
                }
            }
        }
        "declaration" => {
            let ty = n.child_by_field_name("type").map(|t| collapse_ws(text(t, src))).unwrap_or_default();
            let mut c = n.walk();
            for d in n.children_by_field_name("declarator", &mut c) {
                if let Some(v) = fn_ptr_declarator_name(d, src) {
                    st.fn_ptr_locals.insert(v.clone());
                    st.locals.insert(v, fn_ptr_type_summary(n, d, src, &ty));
                } else if let Some(v) = declarator_name(d, src) {
                    st.locals.insert(v, ty.clone());
                }
            }
        }
        _ => {}
    }
    let mut c = n.walk();
    let children: Vec<Node> = n.children(&mut c).collect();
    for ch in children {
        walk_body(ch, src, st, spawn_here);
    }
}

fn raw_call(f: Node, src: &[u8]) -> Option<RawCall> {
    match f.kind() {
        "identifier" => Some(RawCall { name: text(f, src).to_string(), qualifier: None, object: None, spawn: false, line: 0, args: vec![], synthetic: false }),
        "qualified_identifier" => {
            let raw = text(f, src);
            let mut segs = split_qual(raw);
            let name = segs.pop()?;
            let qualifier = if segs.is_empty() {
                if raw.trim_start().starts_with("::") { Some(String::new()) } else { None }
            } else {
                Some(segs.join("::"))
            };
            Some(RawCall { name, qualifier, object: None, spawn: false, line: 0, args: vec![], synthetic: false })
        }
        "template_function" => {
            let n = f.child_by_field_name("name")?;
            raw_call(n, src)
        }
        "field_expression" => {
            let field = f.child_by_field_name("field")?;
            let name = strip_templates(text(field, src));
            let obj = f.child_by_field_name("argument").map(|a| collapse_ws(text(a, src))).unwrap_or_default();
            let obj = obj.trim_start_matches("this->").trim_start_matches('*').trim().to_string();
            let object = Some(obj);
            Some(RawCall { name, qualifier: None, object, spawn: false, line: 0, args: vec![], synthetic: false })
        }
        _ => None,
    }
}

/// 从类型文本中找出一个项目内的类名，如 `std::unique_ptr<LidarProcessor>` → LidarProcessor
fn class_in_type(ty: &str, classes: &HashMap<String, usize>) -> Option<String> {
    let mut found = None;
    let mut cur = String::new();
    for ch in ty.chars().chain(std::iter::once(' ')) {
        if ch.is_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else {
            if classes.contains_key(&cur) {
                found = Some(cur.clone());
            }
            cur.clear();
        }
    }
    found
}

/// 把各文件的解析结果合成一张图，并做调用解析
pub fn link(root: &str, files: Vec<String>, raws: Vec<RawFile>) -> Graph {
    let mut classes: Vec<ClassInfo> = vec![];
    let mut class_idx: HashMap<String, usize> = HashMap::new();
    let mut bases: HashMap<String, Vec<String>> = HashMap::new();
    let mut fns: Vec<RawFn> = vec![];
    let mut globals: HashMap<String, (Global, bool)> = HashMap::new();
    let mut includes: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut fn_ptr_types: HashSet<String> = HashSet::new();
    let mut fn_types: HashSet<String> = HashSet::new();
    let mut fn_ptr_globals: HashSet<String> = HashSet::new();
    let mut fn_ptr_fields: HashSet<(String, String)> = HashSet::new();
    for r in raws {
        includes.extend(r.includes);
        fn_ptr_types.extend(r.fn_ptr_types);
        fn_types.extend(r.fn_types);
        fn_ptr_globals.extend(r.fn_ptr_globals);
        fn_ptr_fields.extend(r.fn_ptr_fields);
        for (c, b) in r.classes {
            if let Some(&i) = class_idx.get(&c.name) {
                // 同名类合并字段（比如条件编译的两个版本）
                for f in c.fields {
                    if !classes[i].fields.iter().any(|x| x.name == f.name) {
                        classes[i].fields.push(f);
                    }
                }
            } else {
                class_idx.insert(c.name.clone(), classes.len());
                classes.push(c.clone());
            }
            bases.entry(c.name).or_default().extend(b);
        }
        fns.extend(r.fns);
        for (g, is_extern) in r.globals {
            match globals.get(&g.name) {
                // 已有定义，extern 声明不覆盖
                Some((_, false)) if is_extern => {}
                _ => {
                    globals.insert(g.name.clone(), (g, is_extern));
                }
            }
        }
    }

    // 子类表：Base → [Derived...]（传递闭包）
    let mut derived: HashMap<String, Vec<String>> = HashMap::new();
    for (d, bs) in &bases {
        for b in bs {
            derived.entry(b.clone()).or_default().push(d.clone());
        }
    }
    let all_derived = |base: &str| -> Vec<String> {
        let mut out = vec![];
        let mut stack = vec![base.to_string()];
        let mut seen = HashSet::new();
        while let Some(x) = stack.pop() {
            if let Some(ds) = derived.get(&x) {
                for d in ds {
                    if seen.insert(d.clone()) {
                        out.push(d.clone());
                        stack.push(d.clone());
                    }
                }
            }
        }
        out
    };

    // 分配 ID
    let mut seen_ids: HashMap<String, u32> = HashMap::new();
    for f in fns.iter_mut() {
        let base = format!("{}#{}", f.func.file, f.func.qual);
        let n = seen_ids.entry(base.clone()).or_insert(0);
        *n += 1;
        f.func.id = if *n == 1 { base } else { format!("{base}~{n}") };
        // 全局变量：标识符与全局变量名求交集，排除同名局部变量/参数
        let mut gs: Vec<String> = f.func.fields.iter().filter(|x| globals.contains_key(*x) && !f.locals.contains_key(*x)).cloned().collect();
        gs.sort();
        f.func.globals = gs;
        // 成员变量：标识符与本类字段求交集
        let mut fields: Vec<String> = match f.func.class.as_ref().and_then(|c| class_idx.get(c)) {
            Some(&ci) => classes[ci].fields.iter().filter(|x| f.func.fields.contains(&x.name)).map(|x| x.name.clone()).collect(),
            None => vec![],
        };
        fields.sort();
        f.func.fields = fields;
        // 写入：只保留全局变量和本类成员
        let mut ws: Vec<String> = f
            .func
            .writes
            .iter()
            .filter(|x| (f.func.globals.contains(x) || f.func.fields.contains(x)) && !(f.locals.contains_key(*x) && !f.func.fields.contains(x)))
            .cloned()
            .collect();
        ws.sort();
        ws.dedup();
        f.func.writes = ws;
    }

    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, f) in fns.iter().enumerate() {
        by_name.entry(f.func.name.clone()).or_default().push(i);
    }

    let mut edges: Vec<Edge> = vec![];
    let mut edge_set: HashSet<(usize, usize, bool)> = HashSet::new();
    let mut entries: HashSet<usize> = HashSet::new();
    let mut call_sites_per_fn: Vec<Vec<CallSite>> = vec![vec![]; fns.len()];
    let mut extern_calls_per_fn: Vec<Vec<String>> = vec![vec![]; fns.len()];

    for (i, f) in fns.iter().enumerate() {
        let my_class = f.func.class.clone();
        for call in &f.calls {
            if !call.synthetic {
                call_sites_per_fn[i].push(CallSite {
                    name: call.name.clone(),
                    line: call.line,
                    args: call.args.clone(),
                    is_method: call.object.is_some(),
                });
            }
            let Some(cands) = by_name.get(&call.name) else {
                if !call.synthetic && call.object.is_none() {
                    extern_calls_per_fn[i].push(call.name.clone());
                }
                continue;
            };
            let (targets, inferred): (Vec<usize>, bool) = resolve(call, f, &my_class, cands, &fns, &classes, &class_idx, &bases, &globals, &all_derived);
            if targets.is_empty() && !call.synthetic && call.object.is_none() {
                extern_calls_per_fn[i].push(call.name.clone());
            }
            for t in targets {
                if edge_set.insert((i, t, call.spawn)) {
                    if call.spawn {
                        entries.insert(t);
                    }
                    edges.push(Edge {
                        from: fns[i].func.id.clone(),
                        to: fns[t].func.id.clone(),
                        kind: if call.spawn { EdgeKind::Spawn } else { EdgeKind::Call },
                        label: None,
                        inferred,
                    });
                }
            }
        }
    }

    collect_indirect_calls(
        &mut fns,
        &by_name,
        &classes,
        &class_idx,
        &bases,
        &globals,
        &fn_ptr_types,
        &fn_types,
        &fn_ptr_globals,
        &fn_ptr_fields,
    );

    let mut functions: Vec<Function> = fns.into_iter().map(|f| f.func).collect();
    for (i, func) in functions.iter_mut().enumerate() {
        let mut ext = std::mem::take(&mut extern_calls_per_fn[i]);
        ext.sort();
        ext.dedup();
        func.extern_calls = ext;
        func.call_sites = std::mem::take(&mut call_sites_per_fn[i]);
    }
    for i in entries {
        functions[i].thread_entry = true;
    }
    // 中断函数没人“调用”，但它是独立的执行入口
    for f in functions.iter_mut() {
        if f.class.is_none() && is_isr_name(&f.name) {
            f.thread_entry = true;
        }
    }
    let mut globals: Vec<Global> = globals.into_values().map(|(g, _)| g).collect();
    globals.sort_by(|a, b| a.name.cmp(&b.name));
    Graph { root: root.to_string(), files, functions, classes, globals, edges, includes: includes.into_iter().collect() }
}

struct CppTypeCtx<'a> {
    caller: &'a RawFn,
    my_class: &'a Option<String>,
    classes: &'a [ClassInfo],
    class_idx: &'a HashMap<String, usize>,
    bases: &'a HashMap<String, Vec<String>>,
    globals: &'a HashMap<String, (Global, bool)>,
    cands: &'a [usize],
    fns: &'a [RawFn],
    all_derived: &'a dyn Fn(&str) -> Vec<String>,
}

impl crate::resolve::TypeContext for CppTypeCtx<'_> {
    fn class_in_type(&self, ty: &str) -> Option<String> {
        class_in_type(ty, self.class_idx)
    }

    fn virtual_dispatch(&self, class_name: &str) -> Vec<usize> {
        let ds = (self.all_derived)(class_name);
        self.cands
            .iter()
            .copied()
            .filter(|&j| self.fns[j].func.class.as_ref().is_some_and(|x| ds.contains(x)))
            .collect()
    }

    fn field_type(&self, class_name: &str, field_name: &str) -> Option<String> {
        class_has_field(class_name, field_name, self.classes, self.class_idx, self.bases)
            .map(|f| f.ty.clone())
    }

    fn variable_type(&self, root_var: &str) -> Option<String> {
        self.caller
            .locals
            .get(root_var)
            .cloned()
            .or_else(|| {
                self.my_class
                    .as_deref()
                    .and_then(|c| class_has_field(c, root_var, self.classes, self.class_idx, self.bases))
                    .map(|f| f.ty.clone())
            })
            .or_else(|| self.globals.get(root_var).map(|(g, _)| g.ty.clone()))
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve(
    call: &RawCall,
    caller: &RawFn,
    my_class: &Option<String>,
    cands: &[usize],
    fns: &[RawFn],
    classes: &[ClassInfo],
    class_idx: &HashMap<String, usize>,
    bases: &HashMap<String, Vec<String>>,
    globals: &HashMap<String, (Global, bool)>,
    all_derived: &dyn Fn(&str) -> Vec<String>,
) -> (Vec<usize>, bool) {
    let symbols: Vec<crate::resolve::SymbolRef<'_>> = fns
        .iter()
        .map(|f| crate::resolve::SymbolRef {
            qual: &f.func.qual,
            class: f.func.class.as_deref(),
            file: &f.func.file,
        })
        .collect();
    let ctx = CppTypeCtx { caller, my_class, classes, class_idx, bases, globals, cands, fns, all_derived };
    let req = crate::resolve::CallRequest {
        name: &call.name,
        qualifier: call.qualifier.as_deref(),
        object: call.object.as_deref(),
        caller_qual: &caller.func.qual,
        caller_class: my_class.as_deref(),
        caller_file: &caller.func.file,
        shadowed_by_local_fn_ptr: caller.fn_ptr_locals.contains(&call.name),
        external_qualifiers: &["std", "boost"],
    };
    crate::resolve::resolve_call(&req, cands, &symbols, &ctx)
}

/// 单个文件里的函数轮廓（ID 规则与 `link` 一致），给 git 审阅时比对新旧版本用
#[derive(Debug, Clone)]
pub struct FnOutline {
    pub id: String,
    pub qual: String,
    pub name: String,
    pub line: u32,
    pub end_line: u32,
    pub hash: String,
}

pub fn outline(rel: &str, source: &str) -> Vec<FnOutline> {
    let Some(r) = parse_file(rel, source) else { return vec![] };
    let mut seen: HashMap<String, u32> = HashMap::new();
    r.fns
        .into_iter()
        .map(|f| {
            let base = format!("{}#{}", rel, f.func.qual);
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            FnOutline { id: if *n == 1 { base } else { format!("{base}~{n}") }, qual: f.func.qual, name: f.func.name, line: f.func.line, end_line: f.func.end_line, hash: f.func.hash }
        })
        .collect()
}

// ---------- 依赖指纹与未解析的间接调用统计（集中实现） ----------

#[derive(Debug, Clone)]
enum IndirectSiteKind {
    /// 语法上确定的间接调用：table[i](...) / (*fp)(...) / get_fn()(...) / ((fn_t)p)(...) / (c ? a : b)(...)
    Always,
    /// 标识符调用：cb(x)
    Ident { name: String },
    /// 成员访问调用：obj->fn(x) / obj.fn(x) / a->b->fn(x)
    Member { chain: Vec<String>, field: String },
}

#[derive(Debug, Clone)]
struct IndirectSite {
    kind: IndirectSiteKind,
    text: String,
    line: u32,
}

fn hash_non_comment_tokens(n: Node, src: &[u8], hasher: &mut Sha256) {
    if n.kind() == "comment" {
        return;
    }
    if n.child_count() == 0 {
        hasher.update(text(n, src).as_bytes());
        hasher.update(b" ");
        return;
    }
    let mut c = n.walk();
    for ch in n.children(&mut c) {
        hash_non_comment_tokens(ch, src, hasher);
    }
}

/// 声明节点的规范化指纹：保留修饰符、类型和目标声明器，忽略注释、空白与其他并列变量
fn decl_fingerprint(decl: Node, target_d: Node, src: &[u8]) -> String {
    let mut hasher = Sha256::new();
    let mut c = decl.walk();
    for (i, ch) in decl.children(&mut c).enumerate() {
        if decl.field_name_for_child(i as u32) == Some("declarator") && ch.id() != target_d.id() {
            continue;
        }
        if !ch.is_named() && matches!(text(ch, src), "," | ";") {
            continue;
        }
        hash_non_comment_tokens(ch, src, &mut hasher);
    }
    hasher.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn contains_ptr_or_ref(n: Node, src: &[u8]) -> bool {
    if matches!(n.kind(), "pointer_declarator" | "reference_declarator" | "abstract_pointer_declarator" | "abstract_reference_declarator") {
        return true;
    }
    if !n.is_named() && matches!(text(n, src), "*" | "&" | "&&") {
        return true;
    }
    let mut c = n.walk();
    for ch in n.children(&mut c) {
        if ch.kind() == "parameter_list" {
            continue;
        }
        if contains_ptr_or_ref(ch, src) {
            return true;
        }
    }
    false
}

fn extract_declarator_ident(n: Node, src: &[u8]) -> Option<String> {
    match n.kind() {
        "identifier" | "field_identifier" | "type_identifier" => Some(text(n, src).to_string()),
        "qualified_identifier" => n.child_by_field_name("name").and_then(|x| extract_declarator_ident(x, src)),
        "parenthesized_declarator" => n.named_child(0).and_then(|x| extract_declarator_ident(x, src)),
        _ => n
            .child_by_field_name("declarator")
            .and_then(|d| extract_declarator_ident(d, src))
            .or_else(|| {
                for ch in named_children(n) {
                    if ch.kind() == "parameter_list" {
                        continue;
                    }
                    if let Some(id) = extract_declarator_ident(ch, src) {
                        return Some(id);
                    }
                }
                None
            }),
    }
}

/// 识别函数指针声明器（如 `void (*cb)(int)`、`void (*table[4])(int)`），排除普通函数原型 `void foo(int)`
fn fn_ptr_declarator_name(n: Node, src: &[u8]) -> Option<String> {
    match n.kind() {
        "function_declarator" => {
            let inner = n.child_by_field_name("declarator")?;
            if inner.kind() == "parenthesized_declarator" && contains_ptr_or_ref(inner, src) {
                return extract_declarator_ident(inner, src);
            }
            None
        }
        "init_declarator" | "pointer_declarator" | "reference_declarator" | "array_declarator" | "attributed_declarator" => {
            if let Some(d) = n.child_by_field_name("declarator") {
                return fn_ptr_declarator_name(d, src);
            }
            for ch in named_children(n) {
                if let Some(name) = fn_ptr_declarator_name(ch, src) {
                    return Some(name);
                }
            }
            None
        }
        "parenthesized_declarator" => n.named_child(0).and_then(|ch| fn_ptr_declarator_name(ch, src)),
        _ => None,
    }
}

fn fn_ptr_type_summary(decl: Node, d: Node, src: &[u8], base_ty: &str) -> String {
    let raw = if d.kind() == "init_declarator" {
        d.child_by_field_name("declarator").map(|x| text(x, src)).unwrap_or_else(|| text(d, src))
    } else {
        text(d, src)
    };
    let s = collapse_ws(&format!("{base_ty} {raw}"));
    if s.is_empty() { collapse_ws(text(decl, src)).trim_end_matches(';').to_string() } else { s }
}

fn collect_field_decl(
    ch: Node,
    class_name: &str,
    src: &[u8],
    fields: &mut Vec<Field>,
    fn_ptr_fields: &mut HashSet<(String, String)>,
) {
    let ty = ch.child_by_field_name("type").map(|t| collapse_ws(text(t, src))).unwrap_or_default();
    let mut c = ch.walk();
    for d in ch.children_by_field_name("declarator", &mut c) {
        if let Some(fname) = fn_ptr_declarator_name(d, src) {
            let fpty = fn_ptr_type_summary(ch, d, src, &ty);
            fn_ptr_fields.insert((class_name.to_string(), fname.clone()));
            fields.push(Field { sync: false, name: fname, ty: fpty });
            continue;
        }
        if find_function_declarator(d).is_some() {
            continue;
        }
        if let Some(fname) = declarator_name(d, src) {
            fields.push(Field { sync: is_sync_type(&ty), name: fname, ty: ty.clone() });
        }
    }
}

fn visit_type_alias(n: Node, src: &[u8], rel: &str, ctx: &mut Ctx, out: &mut RawFile) {
    if n.kind() == "alias_declaration" {
        let name = n.child_by_field_name("name").map(|x| text(x, src).to_string());
        let rhs = n.child_by_field_name("type").map(|x| collapse_ws(text(x, src))).unwrap_or_default();
        if let Some(name) = name {
            if rhs.contains("(*") || rhs.contains("function<") {
                out.fn_ptr_types.insert(name);
            }
        }
        return;
    }
    // type_definition: typedef ...
    let ty_node = n.child_by_field_name("type");
    let ty_text = ty_node.map(|t| collapse_ws(text(t, src))).unwrap_or_default();
    if let Some(tn) = ty_node {
        if matches!(tn.kind(), "class_specifier" | "struct_specifier" | "union_specifier") {
            if let Some(body) = tn.child_by_field_name("body") {
                let mut struct_names = vec![];
                if let Some(sn) = tn.child_by_field_name("name") {
                    let sname = strip_templates(text(sn, src));
                    let sname = split_qual(&sname).pop().unwrap_or(sname);
                    struct_names.push(sname);
                }
                let mut c = n.walk();
                for d in n.children_by_field_name("declarator", &mut c) {
                    if let Some(alias) = extract_declarator_ident(d, src) {
                        if !struct_names.contains(&alias) {
                            struct_names.push(alias);
                        }
                    }
                }
                for sname in &struct_names {
                    let mut fields = vec![];
                    for ch in named_children(body) {
                        if ch.kind() == "field_declaration" {
                            collect_field_decl(ch, sname, src, &mut fields, &mut out.fn_ptr_fields);
                        }
                    }
                    out.classes.push((
                        ClassInfo { name: sname.clone(), file: rel.to_string(), line: tn.start_position().row as u32 + 1, fields },
                        vec![],
                    ));
                }
                if let Some(first) = struct_names.first() {
                    ctx.class.push(first.clone());
                    for ch in named_children(body) {
                        visit(ch, src, rel, ctx, out);
                    }
                    ctx.class.pop();
                } else {
                    for ch in named_children(body) {
                        visit(ch, src, rel, ctx, out);
                    }
                }
                return;
            }
        }
    }
    let mut c = n.walk();
    for d in n.children_by_field_name("declarator", &mut c) {
        if let Some(name) = fn_ptr_declarator_name(d, src) {
            out.fn_ptr_types.insert(name);
        } else if find_function_declarator(d).is_some() {
            if let Some(name) = extract_declarator_ident(d, src) {
                out.fn_types.insert(name);
            }
        } else if ty_text.contains("function<") {
            if let Some(name) = extract_declarator_ident(d, src) {
                out.fn_ptr_types.insert(name);
            }
        }
    }
}

fn compact_call_text(n: Node, src: &[u8]) -> String {
    let s = collapse_ws(text(n, src));
    if s.chars().count() > 80 {
        s.chars().take(79).collect::<String>() + "…"
    } else {
        s
    }
}

/// 从 `a->b[i].c` 中抽出成员路径 `["a", "b", "c"]`；复杂表达式返回空
fn extract_member_chain(n: Node, src: &[u8]) -> Vec<String> {
    match n.kind() {
        "identifier" | "field_identifier" | "this" => vec![text(n, src).to_string()],
        "field_expression" => {
            let Some(arg) = n.child_by_field_name("argument") else { return vec![] };
            let Some(field) = n.child_by_field_name("field") else { return vec![] };
            let mut chain = extract_member_chain(arg, src);
            if chain.is_empty() {
                return vec![];
            }
            chain.push(strip_templates(text(field, src)));
            chain
        }
        "subscript_expression" | "pointer_expression" | "parenthesized_expression" => {
            let inner = n
                .child_by_field_name("argument")
                .or_else(|| n.child_by_field_name("value"))
                .or_else(|| named_children(n).into_iter().next());
            inner.map(|x| extract_member_chain(x, src)).unwrap_or_default()
        }
        _ => vec![],
    }
}

fn call_site_of(call: Node, func: Node, src: &[u8]) -> Option<IndirectSite> {
    let kind = match func.kind() {
        "subscript_expression" | "pointer_expression" | "call_expression" | "conditional_expression" | "cast_expression" => {
            IndirectSiteKind::Always
        }
        "parenthesized_expression" => {
            let inner = named_children(func).into_iter().next()?;
            match inner.kind() {
                "identifier" => IndirectSiteKind::Ident { name: text(inner, src).to_string() },
                "field_expression" => {
                    let field = strip_templates(text(inner.child_by_field_name("field")?, src));
                    let chain = inner.child_by_field_name("argument").map(|a| extract_member_chain(a, src)).unwrap_or_default();
                    IndirectSiteKind::Member { chain, field }
                }
                "qualified_identifier" | "template_function" => return None,
                _ => IndirectSiteKind::Always,
            }
        }
        "identifier" => IndirectSiteKind::Ident { name: text(func, src).to_string() },
        "field_expression" => {
            let field = strip_templates(text(func.child_by_field_name("field")?, src));
            let chain = func.child_by_field_name("argument").map(|a| extract_member_chain(a, src)).unwrap_or_default();
            IndirectSiteKind::Member { chain, field }
        }
        _ => return None,
    };
    Some(IndirectSite {
        kind,
        text: compact_call_text(call, src),
        line: call.start_position().row as u32 + 1,
    })
}

fn looks_like_macro(name: &str) -> bool {
    let mut has_upper = false;
    for ch in name.chars() {
        if ch.is_ascii_lowercase() {
            return false;
        }
        if ch.is_ascii_uppercase() {
            has_upper = true;
        }
    }
    has_upper && name.len() >= 2
}

fn is_fn_ptr_type_text(ty: &str, fn_ptr_types: &HashSet<String>, fn_types: &HashSet<String>) -> bool {
    if ty.contains("(*") || ty.contains("function<") {
        return true;
    }
    let has_star = ty.contains('*');
    for tok in ty.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if fn_ptr_types.contains(tok) || (has_star && fn_types.contains(tok)) {
            return true;
        }
    }
    false
}

fn class_has_field<'a>(
    cls: &str,
    field: &str,
    classes: &'a [ClassInfo],
    class_idx: &HashMap<String, usize>,
    bases: &HashMap<String, Vec<String>>,
) -> Option<&'a Field> {
    let mut stack = vec![cls.to_string()];
    let mut seen = HashSet::new();
    while let Some(c) = stack.pop() {
        if !seen.insert(c.clone()) {
            continue;
        }
        if let Some(&ci) = class_idx.get(&c) {
            if let Some(f) = classes[ci].fields.iter().find(|f| f.name == field) {
                return Some(f);
            }
        }
        if let Some(bs) = bases.get(&c) {
            for b in bs {
                stack.push(b.clone());
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn collect_indirect_calls(
    fns: &mut [RawFn],
    by_name: &HashMap<String, Vec<usize>>,
    classes: &[ClassInfo],
    class_idx: &HashMap<String, usize>,
    bases: &HashMap<String, Vec<String>>,
    globals: &HashMap<String, (Global, bool)>,
    fn_ptr_types: &HashSet<String>,
    fn_types: &HashSet<String>,
    fn_ptr_globals: &HashSet<String>,
    fn_ptr_fields: &HashSet<(String, String)>,
) {
    for f in fns.iter_mut() {
        let is_c_file = f.func.file.to_ascii_lowercase().ends_with(".c");
        let my_class = f.func.class.clone();
        let mut out = vec![];
        for site in &f.call_sites {
            let is_indirect = match &site.kind {
                IndirectSiteKind::Always => true,
                IndirectSiteKind::Ident { name } => {
                    if f.fn_ptr_locals.contains(name) {
                        true
                    } else if let Some(ty) = f.locals.get(name) {
                        is_fn_ptr_type_text(ty, fn_ptr_types, fn_types)
                            || (!looks_like_macro(name) && !by_name.contains_key(name))
                    } else if let Some(cls) = my_class.as_deref() {
                        if fn_ptr_fields.contains(&(cls.to_string(), name.clone())) {
                            true
                        } else if let Some(fld) = class_has_field(cls, name, classes, class_idx, bases) {
                            is_fn_ptr_type_text(&fld.ty, fn_ptr_types, fn_types)
                        } else if let Some((g, _)) = globals.get(name) {
                            fn_ptr_globals.contains(name)
                                || is_fn_ptr_type_text(&g.ty, fn_ptr_types, fn_types)
                                || (!looks_like_macro(name) && !by_name.contains_key(name))
                        } else {
                            false
                        }
                    } else if let Some((g, _)) = globals.get(name) {
                        fn_ptr_globals.contains(name)
                            || is_fn_ptr_type_text(&g.ty, fn_ptr_types, fn_types)
                            || (!looks_like_macro(name) && !by_name.contains_key(name))
                    } else {
                        false
                    }
                }
                IndirectSiteKind::Member { chain, field } => {
                    let mut cur_cls: Option<String> = None;
                    if let Some(first) = chain.first() {
                        cur_cls = if first == "this" {
                            my_class.clone()
                        } else {
                            let ty = f
                                .locals
                                .get(first)
                                .cloned()
                                .or_else(|| {
                                    my_class
                                        .as_deref()
                                        .and_then(|c| class_has_field(c, first, classes, class_idx, bases))
                                        .map(|fld| fld.ty.clone())
                                })
                                .or_else(|| globals.get(first).map(|(g, _)| g.ty.clone()));
                            ty.as_deref().and_then(|t| class_in_type(t, class_idx))
                        };
                        for seg in chain.iter().skip(1) {
                            cur_cls = cur_cls
                                .as_deref()
                                .and_then(|c| class_has_field(c, seg, classes, class_idx, bases))
                                .and_then(|fld| class_in_type(&fld.ty, class_idx));
                        }
                    }
                    if let Some(cls) = cur_cls {
                        fn_ptr_fields.contains(&(cls.clone(), field.clone()))
                            || class_has_field(&cls, field, classes, class_idx, bases).is_some()
                    } else {
                        // 纯 C 文件中结构体没有成员方法，任何 obj->fn(...) / obj.fn(...) 均为成员函数指针调用
                        is_c_file
                    }
                }
            };
            if is_indirect {
                out.push(IndirectCall { text: site.text.clone(), line: site.line });
            }
        }
        f.func.indirect = out;
    }
}
