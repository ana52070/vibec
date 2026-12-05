//! 工程补全索引：独立于画布 include/exclude，保留库头文件。
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    time::UNIX_EPOCH,
};
use tree_sitter::{Node, Parser};

const MAX_SYMBOLS: usize = 200_000;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub detail: String,
    pub file: String,
    pub line: usize,
}
#[derive(Default, Serialize, Deserialize)]
pub struct SymbolCache {
    files: BTreeMap<String, CachedFile>,
}
#[derive(Serialize, Deserialize)]
struct CachedFile {
    stamp: String,
    len: u64,
    symbols: Vec<Symbol>,
}
impl SymbolCache {
    pub fn scan(&mut self, root: &Path) -> Result<Vec<Symbol>> {
        anyhow::ensure!(root.is_dir(), "工程目录不存在");
        let mut parser = Parser::new();
        parser.set_language(&tree_sitter_cpp::LANGUAGE.into())?;
        let mut seen = HashSet::new();
        let mut result = Vec::new();
        let walker = walkdir::WalkDir::new(root)
            .follow_links(false)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| {
                if !e.file_type().is_dir() {
                    return true;
                }
                let name = e.file_name().to_string_lossy().to_lowercase();
                ![
                    ".git",
                    ".vibec",
                    "build",
                    "out",
                    "target",
                    "node_modules",
                    ".idea",
                    ".vscode",
                ]
                .contains(&name.as_str())
                    && !name.starts_with("cmake-build-")
            });
        for entry in walker {
            let entry = entry?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase();
            if !["c", "h", "cpp", "hpp", "cc", "cxx", "hh", "hxx"].contains(&ext.as_str()) {
                continue;
            }
            let meta = entry.metadata()?;
            if meta.len() > 2 * 1024 * 1024 {
                continue;
            }
            let file = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            seen.insert(file.clone());
            let stamp = meta
                .modified()?
                .duration_since(UNIX_EPOCH)?
                .as_nanos()
                .to_string();
            if !self
                .files
                .get(&file)
                .is_some_and(|c| c.stamp == stamp && c.len == meta.len())
            {
                let (source, _) = crate::text::decode(&std::fs::read(path)?);
                let symbols = parse(&mut parser, &source, &file);
                self.files.insert(
                    file.clone(),
                    CachedFile {
                        stamp,
                        len: meta.len(),
                        symbols,
                    },
                );
            }
            if let Some(c) = self.files.get(&file) {
                result.extend(c.symbols.iter().take(MAX_SYMBOLS - result.len()).cloned());
            }
            if result.len() >= MAX_SYMBOLS {
                break;
            }
        }
        self.files.retain(|file, _| seen.contains(file));
        Ok(result)
    }
}
/// CLI 进程间缓存，始终由 mtime 校验。
pub fn scan_disk(root: &Path) -> Result<Vec<Symbol>> {
    let path = root.join(".vibec/symbols-cache-v1.json");
    let mut cache: SymbolCache = std::fs::read(&path)
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default();
    let symbols = cache.scan(root)?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // 原子替换避免并发 CLI 读取半份缓存。
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    if let Ok(data) = serde_json::to_vec(&cache) {
        if std::fs::write(&tmp, data).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
        let _ = std::fs::remove_file(tmp);
    }
    Ok(symbols)
}
pub fn matching(items: Vec<Symbol>, prefix: &str, limit: usize) -> Vec<Symbol> {
    let prefix = prefix.to_lowercase();
    let mut ranked: Vec<_> = items
        .into_iter()
        .filter_map(|s| {
            let name = s.name.to_lowercase();
            let mut chars = name.chars();
            let fuzzy = prefix.chars().all(|c| chars.by_ref().any(|n| n == c));
            fuzzy.then(|| ((!name.starts_with(&prefix), name.len(), name), s))
        })
        .collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0));
    ranked
        .into_iter()
        .take(limit.min(MAX_SYMBOLS))
        .map(|(_, s)| s)
        .collect()
}
#[cfg(test)]
fn extract(source: &str, file: &str) -> Vec<Symbol> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_cpp::LANGUAGE.into())
        .unwrap();
    parse(&mut parser, source, file)
}
fn parse(parser: &mut Parser, source: &str, file: &str) -> Vec<Symbol> {
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    fn text<'a>(n: Node, s: &'a str) -> &'a str {
        n.utf8_text(s.as_bytes()).unwrap_or("")
    }
    fn name(n: Node) -> Option<Node> {
        if [
            "identifier",
            "type_identifier",
            "field_identifier",
            "namespace_identifier",
            "operator_name",
            "destructor_name",
        ]
        .contains(&n.kind())
        {
            return Some(n);
        }
        if n.kind() == "qualified_identifier" {
            return n.child_by_field_name("name").and_then(name);
        }
        n.child_by_field_name("declarator")
            .or_else(|| {
                (n.kind() == "parenthesized_declarator")
                    .then(|| n.named_child(0))
                    .flatten()
            })
            .and_then(name)
    }
    fn has_function(n: Node) -> bool {
        let declarator = n.child_by_field_name("declarator").or_else(|| {
            (n.kind() == "parenthesized_declarator")
                .then(|| n.named_child(0))
                .flatten()
        });
        match declarator {
            Some(d)
                if matches!(
                    d.kind(),
                    "identifier"
                        | "field_identifier"
                        | "type_identifier"
                        | "qualified_identifier"
                        | "destructor_name"
                        | "operator_name"
                ) =>
            {
                n.kind() == "function_declarator"
            }
            Some(d) => has_function(d),
            None => false,
        }
    }
    fn visit(n: Node, s: &str, file: &str, local: bool, out: &mut Vec<Symbol>) {
        if out.len() >= MAX_SYMBOLS {
            return;
        }
        let mut push = |id: Node, kind: &str, detail: String| {
            out.push(Symbol {
                name: text(id, s).into(),
                kind: kind.into(),
                detail,
                file: file.into(),
                line: id.start_position().row + 1,
            });
        };
        let compact = |node: Node| {
            text(node, s)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        match n.kind() {
            "preproc_def" | "preproc_function_def" => {
                if let Some(id) = n.child_by_field_name("name") {
                    let params = n
                        .child_by_field_name("parameters")
                        .map(|p| text(p, s))
                        .unwrap_or("");
                    let value: String = n
                        .child_by_field_name("value")
                        .map(|v| compact(v).chars().take(80).collect())
                        .unwrap_or_default();
                    push(
                        id,
                        "macro",
                        format!("#define {}{} {}", text(id, s), params, value),
                    );
                }
                return;
            }
            "function_definition" => {
                if let Some(d) = n.child_by_field_name("declarator") {
                    if let Some(id) = name(d) {
                        let end = n
                            .child_by_field_name("body")
                            .map(|b| b.start_byte())
                            .unwrap_or(n.end_byte());
                        push(
                            id,
                            "function",
                            s[n.start_byte()..end]
                                .split_whitespace()
                                .collect::<Vec<_>>()
                                .join(" "),
                        );
                    }
                }
                return;
            }
            "declaration" | "field_declaration" | "type_definition" => {
                let mut c = n.walk();
                for (i, child) in n.children(&mut c).enumerate() {
                    if n.field_name_for_child(i as u32) != Some("declarator") {
                        continue;
                    }
                    if let Some(id) = name(child) {
                        let kind = if n.kind() == "type_definition" {
                            "type"
                        } else if has_function(child) {
                            "function"
                        } else if !local && n.kind() == "declaration" {
                            "variable"
                        } else {
                            continue;
                        };
                        push(id, kind, compact(n));
                    }
                }
            }
            "struct_specifier"
            | "union_specifier"
            | "enum_specifier"
            | "class_specifier"
            | "namespace_definition" => {
                if let Some(id) = n.child_by_field_name("name") {
                    push(
                        id,
                        if n.kind() == "namespace_definition" {
                            "namespace"
                        } else {
                            "type"
                        },
                        format!(
                            "{} {}",
                            n.kind()
                                .trim_end_matches("_specifier")
                                .trim_end_matches("_definition"),
                            text(id, s)
                        ),
                    );
                }
            }
            "enumerator" => {
                if let Some(id) = n.child_by_field_name("name") {
                    push(id, "enum", compact(n));
                }
            }
            "alias_declaration" => {
                if let Some(id) = n.child_by_field_name("name") {
                    push(id, "type", compact(n));
                }
            }
            _ => {}
        }
        let local = local || matches!(n.kind(), "compound_statement" | "field_declaration_list");
        let mut c = n.walk();
        for child in n.named_children(&mut c) {
            visit(child, s, file, local, out);
        }
    }
    let mut out = Vec::new();
    visit(tree.root_node(), source, file, false, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_initialized_globals_and_function_pointers() {
        let items = extract(
            "int count = 3; void (*callback)(int); int run(int); void work() { int local; }",
            "a.cpp",
        );
        for name in ["count", "callback"] {
            assert!(
                items.iter().any(|s| s.name == name && s.kind == "variable"),
                "{name}: {items:?}"
            );
        }
        assert!(!items.iter().any(|s| s.name == "local"));
    }
    #[test]
    fn extracts_cpp_symbols() {
        let source = "#define USART1 ((USART_TypeDef*) 0x1234)\n#define ADD(x,y) ((x)+(y))\nint run(int x);\nvoid work() {}\nint global_a, *global_b;\ntypedef unsigned long Size;\nstruct Device { int field; };\nunion Data { int x; };\nenum Mode { ON=1, OFF };\nnamespace ns { class Driver {}; }\n";
        let items = extract(source, "test.h");
        for (name, kind) in [
            ("USART1", "macro"),
            ("ADD", "macro"),
            ("run", "function"),
            ("work", "function"),
            ("global_a", "variable"),
            ("global_b", "variable"),
            ("Size", "type"),
            ("Device", "type"),
            ("Data", "type"),
            ("Mode", "type"),
            ("ON", "enum"),
            ("OFF", "enum"),
            ("ns", "namespace"),
            ("Driver", "type"),
        ] {
            assert!(
                items.iter().any(|s| s.name == name && s.kind == kind),
                "缺少 {name}: {items:?}"
            );
        }
        assert!(!items.iter().any(|s| s.name == "field"));
        assert!(
            items
                .iter()
                .find(|s| s.name == "ADD")
                .unwrap()
                .detail
                .contains("(x,y)")
        );
        assert_eq!(items.iter().find(|s| s.name == "run").unwrap().line, 3);
    }
    #[test]
    fn scans_gbk_libraries_and_refreshes_cache() {
        let root = std::env::temp_dir().join(format!("vibec-symbols-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("vendor")).unwrap();
        std::fs::create_dir_all(root.join("build")).unwrap();
        std::fs::create_dir_all(root.join(".vibec")).unwrap();
        std::fs::write(root.join(".vibec/config.json"), r#"{"exclude":["vendor"]}"#).unwrap();
        std::fs::write(root.join("large.h"), vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
        let file = root.join("vendor/a.h");
        std::fs::write(
            &file,
            crate::text::encode("// 中文\n#define USART1 1\n", crate::text::Enc::Gbk).unwrap(),
        )
        .unwrap();
        std::fs::write(root.join("build/skip.c"), "int hidden;").unwrap();
        let mut cache = SymbolCache::default();
        let first = cache.scan(&root).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].name, "USART1");
        std::fs::write(&file, "#define USART2 222\n").unwrap();
        assert_eq!(cache.scan(&root).unwrap()[0].name, "USART2");
        std::fs::remove_file(file).unwrap();
        assert!(cache.scan(&root).unwrap().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn matches_case_insensitively_with_prefix_before_fuzzy_and_limit() {
        let items = extract("int uSxArt; int UsartLong; int USART1;", "a.h");
        let found = matching(items, "usart", 2);
        assert_eq!(
            found.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            vec!["USART1", "UsartLong"]
        );
        let macro_source = format!("#define LONG {}\n", "x".repeat(100));
        let items = extract(&macro_source, "a.h");
        assert_eq!(items[0].detail, format!("#define LONG {}", "x".repeat(80)));
    }
}
