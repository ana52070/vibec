//! vibec-core：代码 → 画布的映射引擎。
//!
//! 三层分工：
//! - 结构层：tree-sitter 实时解析，永不过期（`model`、`cpp`）
//! - 语义层：AI 写的白话说明，按函数体哈希判断过期（`store::Annotations`）
//! - 布局层：用户拖拽的位置（`store::Layout`）

pub mod blocks;
pub mod ai;
pub mod checks;
pub mod cpp;
pub mod resolve;
pub mod git;
pub mod model;
pub mod flow;
pub mod search;
pub mod scope;
pub mod store;
pub mod threads;
pub mod text;

use anyhow::{Result, bail};
use model::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use store::*;

const EXTS: &[&str] = &["c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx", "ino"];
const MAX_FILE: u64 = 1_500_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// 说明与代码一致
    Fresh,
    /// 代码改过，说明待更新
    Stale,
    /// 还没有说明
    Missing,
}

pub struct Project {
    pub root: PathBuf,
    pub config: Config,
    pub graph: Graph,
    pub ann: Annotations,
    pub scope: scope::Scope,
    index: HashMap<String, usize>,
    global_index: HashMap<String, usize>,
}

pub fn scan_files(root: &Path, cfg: &Config) -> Vec<String> {
    let mut out = vec![];
    let walker = walkdir::WalkDir::new(root).into_iter().filter_entry(|e| {
        if e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy();
        !(e.file_type().is_dir() && cfg.exclude.iter().any(|x| x.eq_ignore_ascii_case(&name)))
    });
    for e in walker.flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if !EXTS.contains(&ext.as_str()) {
            continue;
        }
        if e.metadata().map(|m| m.len() > MAX_FILE).unwrap_or(true) {
            continue;
        }
        let Ok(rel) = p.strip_prefix(root) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !cfg.include.is_empty() && !cfg.include.iter().any(|i| rel.starts_with(i.trim_end_matches('/'))) {
            continue;
        }
        out.push(rel);
    }
    out.sort();
    out
}

pub fn build_graph(root: &Path, cfg: &Config) -> Graph {
    let files = scan_files(root, cfg);
    let mut raws = vec![];
    for rel in &files {
        let Ok(bytes) = std::fs::read(root.join(rel)) else { continue };
        let (src, _) = text::decode(&bytes);
        if let Some(r) = cpp::parse_file(rel, &src) {
            raws.push(r);
        }
    }
    cpp::link(&root.to_string_lossy().replace('\\', "/"), files, raws)
}

impl Project {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        if !root.is_dir() {
            bail!("不是目录：{}", root.display());
        }
        let root = dunce(root.canonicalize()?);
        let config = load_config(&root)?;
        let graph = build_graph(&root, &config);
        let ann = load_annotations(&root)?;
        let index = graph.functions.iter().enumerate().map(|(i, f)| (f.id.clone(), i)).collect();
        let global_index = graph.globals.iter().enumerate().map(|(i, g)| (g.name.clone(), i)).collect();
        let scope = scope::detect(&root, &config);
        Ok(Self { root, config, graph, ann, scope, index, global_index })
    }

    pub fn func(&self, id: &str) -> Option<&Function> {
        self.index.get(id).map(|&i| &self.graph.functions[i])
    }

    pub fn global(&self, name: &str) -> Option<&Global> {
        self.global_index.get(name).map(|&i| &self.graph.globals[i])
    }

    /// 按 ID 精确查找；找不到时按限定名/短名模糊匹配（唯一时）
    pub fn find(&self, q: &str) -> Result<&Function> {
        if let Some(f) = self.func(q) {
            return Ok(f);
        }
        let hits: Vec<&Function> = self.graph.functions.iter().filter(|f| f.qual == q || f.id.ends_with(&format!("#{q}"))).collect();
        let hits = if hits.is_empty() { self.graph.functions.iter().filter(|f| f.name == q).collect() } else { hits };
        match hits.len() {
            1 => Ok(hits[0]),
            0 => bail!("找不到函数：{q}"),
            _ => bail!("“{q}”匹配到多个函数，请用完整 ID：\n  {}", hits.iter().map(|f| f.id.as_str()).collect::<Vec<_>>().join("\n  ")),
        }
    }

    pub fn status(&self, f: &Function) -> Status {
        match self.ann.functions.get(&f.id) {
            None => Status::Missing,
            Some(a) if a.hash == f.hash => Status::Fresh,
            Some(_) => Status::Stale,
        }
    }

    fn global_fingerprint(&self, g: &Global) -> String {
        if !g.decl_hash.is_empty() {
            return format!("{}|{}", g.ty, g.decl_hash);
        }
        // 兜底：若解析器未提供 decl_hash，按类型与声明行文本计算指纹
        let line_text = std::fs::read(self.root.join(&g.file))
            .ok()
            .and_then(|b| {
                let (s, _) = text::decode(&b);
                s.lines().nth(g.line.saturating_sub(1) as usize).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            })
            .unwrap_or_default();
        let mut h = Sha256::new();
        h.update(g.ty.as_bytes());
        h.update(b"\0");
        h.update(line_text.as_bytes());
        let dig: String = h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
        format!("{}|{dig}", g.ty)
    }

    /// 计算函数当前的依赖指纹（直接调用的工程内函数 + 读写的工程内全局变量）
    pub fn compute_deps(&self, f: &Function) -> BTreeMap<String, String> {
        let mut deps = BTreeMap::new();
        for e in self.callees(&f.id) {
            if e.kind != EdgeKind::Call || e.to == f.id {
                continue;
            }
            if let Some(callee) = self.func(&e.to) {
                if !self.scope.is_library(&callee.file) {
                    deps.insert(format!("fn:{}", callee.id), callee.hash.clone());
                }
            }
        }
        for name in &f.globals {
            if let Some(g) = self.global(name) {
                if !self.scope.is_library(&g.file) {
                    deps.insert(format!("global:{name}"), self.global_fingerprint(g));
                }
            }
        }
        deps
    }

    /// 依赖传播判定：说明本体为 fresh，但写说明时记录的依赖指纹已有变化
    pub fn suspect(&self, f: &Function) -> Vec<String> {
        if self.status(f) != Status::Fresh {
            return vec![];
        }
        let Some(ann) = self.ann.functions.get(&f.id) else {
            return vec![];
        };
        if ann.deps.is_empty() {
            return vec![];
        }
        let mut reasons = vec![];
        for (key, recorded) in &ann.deps {
            if let Some(callee_id) = key.strip_prefix("fn:") {
                match self.func(callee_id) {
                    Some(callee) if self.scope.is_library(&callee.file) => {}
                    Some(callee) if callee.hash != *recorded => {
                        reasons.push(format!("调用的 {} 改过", callee.qual));
                    }
                    Some(_) => {}
                    None => {
                        let name = callee_id.rsplit('#').next().unwrap_or(callee_id);
                        reasons.push(format!("调用的 {} 已删除或改名", name));
                    }
                }
            } else if let Some(gname) = key.strip_prefix("global:") {
                match self.global(gname) {
                    Some(g) if self.scope.is_library(&g.file) => {}
                    Some(g) if self.global_fingerprint(g) != *recorded => {
                        reasons.push(format!("全局变量 {} 的声明变了", g.name));
                    }
                    Some(_) => {}
                    None => {
                        reasons.push(format!("全局变量 {} 的声明变了（已不存在）", gname));
                    }
                }
            }
        }
        reasons
    }

    /// 列出所有“可能过期”的工程内函数（按重要程度排序）
    pub fn suspect_list(&self) -> Vec<(&Function, Vec<String>)> {
        let fanout: HashMap<&str, usize> = self.graph.edges.iter().fold(HashMap::new(), |mut m, e| {
            *m.entry(e.from.as_str()).or_default() += 1;
            m
        });
        let mut v: Vec<(&Function, Vec<String>, i64)> = self
            .graph
            .functions
            .iter()
            .filter_map(|f| {
                if self.scope.is_library(&f.file) {
                    return None;
                }
                let reasons = self.suspect(f);
                if reasons.is_empty() {
                    return None;
                }
                let lines = f.end_line.saturating_sub(f.line) + 1;
                let mut score = lines.min(200) as i64 + 8 * *fanout.get(f.id.as_str()).unwrap_or(&0) as i64;
                if f.thread_entry {
                    score += 1000;
                }
                if f.is_loop {
                    score += 500;
                }
                if f.name == "main" {
                    score += 2000;
                }
                Some((f, reasons, score))
            })
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.id.cmp(&b.0.id)));
        v.into_iter().map(|(f, r, _)| (f, r)).collect()
    }

    pub fn callers(&self, id: &str) -> Vec<&Edge> {
        self.graph.edges.iter().filter(|e| e.to == id).collect()
    }
    pub fn callees(&self, id: &str) -> Vec<&Edge> {
        self.graph.edges.iter().filter(|e| e.from == id).collect()
    }

    pub fn source_of(&self, f: &Function) -> Result<String> {
        let s = std::fs::read(self.root.join(&f.file))?;
        let (s, _) = text::decode(&s);
        Ok(s.lines().skip(f.line as usize - 1).take((f.end_line - f.line + 1) as usize).collect::<Vec<_>>().join("\n"))
    }

    /// 需要写/重写说明的函数，按优先级排序（线程入口 > 常驻循环 > 扇出大 > 长）
    pub fn todo(&self, min_lines: u32) -> Vec<(&Function, Status)> {
        let fanout: HashMap<&str, usize> = self.graph.edges.iter().fold(HashMap::new(), |mut m, e| {
            *m.entry(e.from.as_str()).or_default() += 1;
            m
        });
        let mut v: Vec<(&Function, Status, i64)> = self
            .graph
            .functions
            .iter()
            .filter_map(|f| {
                if self.scope.is_library(&f.file) { return None; }
                let s = self.status(f);
                let lines = f.end_line - f.line + 1;
                if s == Status::Fresh || (lines < min_lines && s == Status::Missing) {
                    return None;
                }
                let mut score = lines.min(200) as i64 + 8 * *fanout.get(f.id.as_str()).unwrap_or(&0) as i64;
                if f.thread_entry {
                    score += 1000;
                }
                if f.is_loop {
                    score += 500;
                }
                if f.name == "main" {
                    score += 2000;
                }
                if s == Status::Stale {
                    score += 300;
                }
                Some((f, s, score))
            })
            .collect();
        v.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.id.cmp(&b.0.id)));
        v.into_iter().map(|(f, s, _)| (f, s)).collect()
    }

    /// 写入白话说明，哈希取当前代码。返回 (写入数, 错误列表)
    pub fn annotate(&mut self, input: AnnotateInput) -> Result<(usize, Vec<String>)> {
        let mut n = 0;
        let mut errs = vec![];
        for a in input.functions {
            let agent = a.agent.clone().or_else(|| input.agent.clone());
            let f = match self.find(&a.id) {
                Ok(f) => f.clone(),
                Err(e) => {
                    errs.push(e.to_string());
                    continue;
                }
            };
            if a.summary.trim().is_empty() {
                // 只补块标签：合并进已有且未过期的说明
                match self.ann.functions.get_mut(&f.id) {
                    Some(old) if !a.blocks.is_empty() && old.hash == f.hash => {
                        for (ln, label) in a.blocks {
                            if ln >= f.line && ln <= f.end_line && !label.trim().is_empty() {
                                old.blocks.insert(ln - f.line, label.trim().to_string());
                            } else {
                                errs.push(format!("{}：块标签行号 {ln} 不在函数范围 {}-{} 内", f.id, f.line, f.end_line));
                            }
                        }
                        old.updated = now();
                        old.agent = agent;
                        n += 1;
                    }
                    Some(_) if !a.blocks.is_empty() => errs.push(format!("{}：说明已过期，请连同 summary 一起重写", f.id)),
                    _ => errs.push(format!("{}：summary 不能为空", f.id)),
                }
                continue;
            }
            let deps = self.compute_deps(&f);
            self.ann.functions.insert(
                f.id.clone(),
                {
                    // 块标签：输入是绝对行号，存成相对函数首行的偏移
                    let mut blocks = std::collections::BTreeMap::new();
                    for (ln, label) in a.blocks {
                        if ln >= f.line && ln <= f.end_line && !label.trim().is_empty() {
                            blocks.insert(ln - f.line, label.trim().to_string());
                        } else {
                            errs.push(format!("{}：块标签行号 {ln} 不在函数范围 {}-{} 内", f.id, f.line, f.end_line));
                        }
                    }
                    Annotation { agent, hash: f.hash.clone(), summary: a.summary.trim().to_string(), steps: a.steps, note: a.note.unwrap_or_default(), choices: a.choices.unwrap_or_default(), review: a.review, updated: now(), blocks, deps }
                },
            );
            n += 1;
        }
        for fl in input.flows {
            let (from, to) = match (self.find(&fl.from), self.find(&fl.to)) {
                (Ok(a), Ok(b)) => (a.id.clone(), b.id.clone()),
                (Err(e), _) | (_, Err(e)) => {
                    errs.push(format!("flow {} → {}：{e}", fl.from, fl.to));
                    continue;
                }
            };
            self.ann.flows.retain(|x| !(x.from == from && x.to == to));
            self.ann.flows.push(Flow { from, to, label: fl.label });
            n += 1;
        }
        if n > 0 {
            if !store::dir(&self.root).join("config.json").exists() {
                save_config(&self.root, &self.config)?;
            }
            save_annotations(&self.root, &self.ann)?;
        }
        Ok((n, errs))
    }

    /// 函数体积木
    pub fn blocks(&self, f: &Function) -> Result<Vec<blocks::Block>> {
        let s = std::fs::read(self.root.join(&f.file))?;
        let (s, _) = text::decode(&s);
        blocks::function_blocks(&s, f).ok_or_else(|| anyhow::anyhow!("无法解析 {} 的函数体", f.id))
    }

    /// 删除已不存在的函数的说明
    pub fn prune(&mut self) -> Result<usize> {
        let before = self.ann.functions.len() + self.ann.flows.len();
        let idx = &self.index;
        self.ann.functions.retain(|id, _| idx.contains_key(id));
        self.ann.flows.retain(|f| idx.contains_key(&f.from) && idx.contains_key(&f.to));
        let n = before - self.ann.functions.len() - self.ann.flows.len();
        if n > 0 {
            save_annotations(&self.root, &self.ann)?;
        }
        Ok(n)
    }

    fn build_analysis(&self) -> (Graph, threads::ThreadMap) {
        let mut analysis_graph = self.graph.clone();
        let lib_fn_names: HashMap<&str, &str> = self
            .graph
            .functions
            .iter()
            .filter(|f| self.scope.is_library(&f.file))
            .map(|f| (f.id.as_str(), f.name.as_str()))
            .collect();
        let mut lib_calls_by_fn: HashMap<&str, Vec<&str>> = HashMap::new();
        for e in &self.graph.edges {
            if e.kind == EdgeKind::Call {
                if let Some(&target_name) = lib_fn_names.get(e.to.as_str()) {
                    lib_calls_by_fn.entry(e.from.as_str()).or_default().push(target_name);
                }
            }
        }
        analysis_graph.functions.retain(|f| !self.scope.is_library(&f.file));
        for f in &mut analysis_graph.functions {
            if let Some(extra) = lib_calls_by_fn.get(f.id.as_str()) {
                for name in extra {
                    if !f.extern_calls.iter().any(|x| x == name) {
                        f.extern_calls.push((*name).to_string());
                    }
                }
                f.extern_calls.sort();
            }
        }
        let ids: std::collections::HashSet<_> = analysis_graph.functions.iter().map(|f| f.id.as_str()).collect();
        analysis_graph.edges.retain(|e| ids.contains(e.from.as_str()) && ids.contains(e.to.as_str()));
        analysis_graph.globals.retain(|g| !self.scope.is_library(&g.file));
        analysis_graph.classes.retain(|c| !self.scope.is_library(&c.file));
        let thread_map = threads::thread_map(&analysis_graph);
        (analysis_graph, thread_map)
    }

    /// 运行全部适用规则包的确定性代码检查
    pub fn check(&self) -> Vec<checks::Finding> {
        let (analysis_graph, thread_map) = self.build_analysis();
        let ctx = checks::CheckContext::new(&analysis_graph, &thread_map, &self.graph.files, &self.graph.includes);
        checks::run(&ctx)
    }

    /// 给 UI 的完整视图
    pub fn view(&self) -> ProjectView {
        let (analysis_graph, thread_map) = self.build_analysis();
        let findings = {
            let ctx = checks::CheckContext::new(&analysis_graph, &thread_map, &self.graph.files, &self.graph.includes);
            checks::run(&ctx)
        };
        let extern_by_id: HashMap<&str, &Vec<String>> = analysis_graph
            .functions
            .iter()
            .map(|f| (f.id.as_str(), &f.extern_calls))
            .collect();
        let functions: Vec<FunctionView> = self
            .graph
            .functions
            .iter()
            .map(|f| {
                let mut func = f.clone();
                if let Some(ext) = extern_by_id.get(f.id.as_str()) {
                    func.extern_calls = (*ext).clone();
                }
                FunctionView { library: self.scope.is_library(&f.file), status: self.status(f), annotation: self.ann.functions.get(&f.id).cloned(), suspect: self.suspect(f), func }
            })
            .collect();
        let flows: Vec<Edge> = self
            .ann
            .flows
            .iter()
            .filter(|fl| self.index.contains_key(&fl.from) && self.index.contains_key(&fl.to))
            .map(|fl| Edge { from: fl.from.clone(), to: fl.to.clone(), kind: EdgeKind::Flow, label: Some(fl.label.clone()), inferred: true })
            .collect();
        let mut stats = Stats { total: functions.iter().filter(|f| !f.library).count(), ..Default::default() };
        for f in functions.iter().filter(|f| !f.library) {
            match f.status {
                Status::Fresh => stats.fresh += 1,
                Status::Stale => stats.stale += 1,
                Status::Missing => stats.missing += 1,
            }
        }
        stats.files = self.graph.files.len();
        ProjectView {
            root: self.root.to_string_lossy().replace('\\', "/"),
            scope: self.scope.clone(),
            files: self.graph.files.clone(),
            functions,
            classes: self.graph.classes.clone(),
            globals: self.graph.globals.clone(),
            edges: self.graph.edges.clone(),
            flows,
            thread_map,
            stats,
            layout: load_layout(&self.root).unwrap_or_default(),
            skill: String::new(),
            findings,
        }
    }
}

/// Windows 上 canonicalize 会带 `\\?\` 前缀，去掉
pub(crate) fn dunce(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        if !rest.starts_with("UNC") {
            return PathBuf::from(rest);
        }
    }
    p
}

#[derive(Debug, Deserialize, Default)]
pub struct AnnotateInput {
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub functions: Vec<AnnotateItem>,
    #[serde(default)]
    pub flows: Vec<Flow>,
}

#[derive(Debug, Deserialize)]
pub struct AnnotateItem {
    #[serde(default)]
    pub agent: Option<String>,
    pub id: String,
    pub summary: String,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub choices: Option<Vec<String>>,
    #[serde(default)]
    pub review: Vec<String>,
    /// 积木块标签：绝对行号 → 白话
    #[serde(default)]
    pub blocks: std::collections::BTreeMap<u32, String>,
}

#[derive(Debug, Serialize, Default)]
pub struct Stats {
    pub files: usize,
    pub total: usize,
    pub fresh: usize,
    pub stale: usize,
    pub missing: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionView {
    pub library: bool,
    #[serde(flatten)]
    pub func: Function,
    pub status: Status,
    pub annotation: Option<Annotation>,
    /// 说明本体为 fresh 但依赖已变时的中文原因列表
    #[serde(default)]
    pub suspect: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub scope: scope::Scope,
    pub root: String,
    pub files: Vec<String>,
    pub functions: Vec<FunctionView>,
    pub classes: Vec<ClassInfo>,
    pub globals: Vec<Global>,
    pub edges: Vec<Edge>,
    pub flows: Vec<Edge>,
    pub thread_map: threads::ThreadMap,
    pub stats: Stats,
    pub layout: Layout,
    /// 本次打开时 SKILL.md（git 仓库在 <git-common-dir>/vibec/SKILL.md，非 git 仓库在 .vibec/SKILL.md）的同步结果（created / updated / same），由客户端填
    #[serde(default)]
    pub skill: String,
    /// 确定性代码检查发现的问题
    #[serde(default)]
    pub findings: Vec<checks::Finding>,
}

pub mod symbols;
