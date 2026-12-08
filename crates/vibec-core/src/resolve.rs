//! 跨语言调用解析核心：基于词法作用域、限定名与成员接收者类型的保守解析。
//! 各语言前端只需构造 `SymbolRef`、`CallRequest` 与作用域/字段查询回调即可复用。

use std::collections::HashMap;

/// 参与调用解析的被调函数描述（与具体语言无关）。
#[derive(Debug, Clone, Copy)]
pub struct SymbolRef<'a> {
    pub qual: &'a str,
    pub class: Option<&'a str>,
    pub file: &'a str,
}

/// 成员类型解析回调所需上下文。
pub trait TypeContext {
    fn class_in_type(&self, ty: &str) -> Option<String>;
    fn virtual_dispatch(&self, class_name: &str) -> Vec<usize>;
    fn field_type(&self, class_name: &str, field_name: &str) -> Option<String>;
    fn variable_type(&self, root_var: &str) -> Option<String>;
}

/// 通用调用请求。
pub struct CallRequest<'a> {
    pub name: &'a str,
    pub qualifier: Option<&'a str>,
    pub object: Option<&'a str>,
    pub caller_qual: &'a str,
    pub caller_class: Option<&'a str>,
    pub caller_file: &'a str,
    pub shadowed_by_local_fn_ptr: bool,
    pub external_qualifiers: &'a [&'a str],
}

/// 抽取调用者的词法作用域链（从最内层向外层排列）。
/// 若在类成员内，先跳过函数名与直接所属类名，以获取外层命名空间链。
pub fn lexical_scopes(caller_qual: &str, has_class: bool) -> Vec<&str> {
    let mut scopes: Vec<&str> = caller_qual.rsplit_once("::").map(|(scope, _)| scope).into_iter().collect();
    if has_class {
        scopes = scopes
            .into_iter()
            .filter_map(|scope| scope.rsplit_once("::").map(|(parent, _)| parent))
            .collect();
    }
    while let Some(parent) = scopes.last().and_then(|scope| scope.rsplit_once("::").map(|(parent, _)| parent)) {
        scopes.push(parent);
    }
    scopes
}

fn is_external_qualifier(q: &str, external_qualifiers: &[&str]) -> bool {
    external_qualifiers
        .iter()
        .any(|ext| q == *ext || q.starts_with(&format!("{ext}::")))
}

/// 按词法作用域从内到外精确匹配限定名；不做后缀匹配或跨命名空间猜测。
pub fn resolve_qualified_name(
    scopes: &[&str],
    qualified_call: &str,
    cands: &[usize],
    symbols: &[SymbolRef<'_>],
) -> Vec<usize> {
    let trimmed = qualified_call.trim_start_matches("::");
    let search_roots: Vec<String> = if qualified_call.starts_with("::") {
        vec![trimmed.to_string()]
    } else {
        scopes
            .iter()
            .map(|scope| format!("{scope}::{trimmed}"))
            .chain(std::iter::once(trimmed.to_string()))
            .collect()
    };

    for qualified in search_roots {
        let found: Vec<usize> = cands
            .iter()
            .copied()
            .filter(|&j| symbols[j].qual == qualified)
            .collect();
        if !found.is_empty() {
            return found;
        }
    }
    vec![]
}

fn split_member_chain(obj: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut rest = obj.trim();
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let ident_len = rest
            .char_indices()
            .take_while(|&(_, c)| c.is_alphanumeric() || c == '_')
            .map(|(idx, c)| idx + c.len_utf8())
            .last()?;
        let ident = &rest[..ident_len];
        parts.push(ident);
        rest = &rest[ident_len..];
        if let Some(after) = rest.strip_prefix("->") {
            rest = after;
        } else if let Some(after) = rest.strip_prefix('.') {
            rest = after;
        } else if rest.is_empty() {
            break;
        } else {
            return None;
        }
    }
    Some(parts)
}

/// 统一调用解析入口：返回 `(目标索引列表, 是否启发式推断)`。
pub fn resolve_call(
    req: &CallRequest<'_>,
    cands: &[usize],
    symbols: &[SymbolRef<'_>],
    ctx: &dyn TypeContext,
) -> (Vec<usize>, bool) {
    let of_class = |c: &str| -> Vec<usize> {
        cands.iter().copied().filter(|&j| symbols[j].class == Some(c)).collect()
    };
    let scopes = lexical_scopes(req.caller_qual, req.caller_class.is_some());

    // 1. 显式限定调用：`ns::fn()` / `Type::method()` / `::fn()`
    if let Some(q) = req.qualifier {
        if q.is_empty() {
            // 显式全局作用域 `::name()`
            return (resolve_qualified_name(&[], &format!("::{}", req.name), cands, symbols), false);
        }
        if is_external_qualifier(q, req.external_qualifiers) {
            return (vec![], false);
        }
        return (
            resolve_qualified_name(&scopes, &format!("{q}::{}", req.name), cands, symbols),
            false,
        );
    }

    // 2. 成员访问调用：`obj.method()` / `ptr->method()` / `this->method()`
    if let Some(obj) = req.object {
        if obj == "this" {
            let targets = req
                .caller_qual
                .rsplit_once("::")
                .map(|(owner, _)| {
                    cands
                        .iter()
                        .copied()
                        .filter(|&j| symbols[j].class.is_some() && symbols[j].qual == format!("{owner}::{}", req.name))
                        .collect()
                })
                .unwrap_or_default();
            return (targets, false);
        }

        if let Some(chain) = split_member_chain(obj) {
            let mut ty = ctx.variable_type(chain[0]);
            for seg in chain.iter().skip(1) {
                ty = ty
                    .as_deref()
                    .and_then(|t| ctx.class_in_type(t))
                    .and_then(|cls| ctx.field_type(&cls, seg));
            }
            if let Some(ty) = ty {
                if let Some(cls) = ctx.class_in_type(&ty) {
                    let type_names: Vec<_> = ty
                        .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != ':')
                        .filter(|token| !token.is_empty())
                        .collect();
                    let direct: Vec<_> = type_names
                        .iter()
                        .flat_map(|name| {
                            resolve_qualified_name(&scopes, &format!("{name}::{}", req.name), cands, symbols)
                        })
                        .filter(|&j| symbols[j].class.is_some())
                        .collect();
                    if !direct.is_empty() {
                        return (direct, false);
                    }
                    if type_names.contains(&cls.as_str()) {
                        return (ctx.virtual_dispatch(&cls), true);
                    }
                }
            }
        }
        // 成员访问找不到明确项目类方法时保守不连边，绝不回退到自由函数
        return (vec![], false);
    }

    // 3. 裸调用：先检查同名局部函数指针遮蔽
    if req.shadowed_by_local_fn_ptr {
        return (vec![], false);
    }
    if let Some(c) = req.caller_class {
        let v = of_class(c);
        if !v.is_empty() {
            return (v, false);
        }
    }
    let visible = resolve_qualified_name(&scopes, req.name, cands, symbols);
    let free: Vec<usize> = visible.into_iter().filter(|&j| symbols[j].class.is_none()).collect();
    let same_file: Vec<usize> = free
        .iter()
        .copied()
        .filter(|&j| symbols[j].file == req.caller_file)
        .collect();
    if !same_file.is_empty() {
        return (same_file, false);
    }
    if free.len() == 1 {
        return (free, false);
    }
    if cands.len() == 1 && req.caller_class.is_some() && symbols[cands[0]].class.is_some() {
        // 可能是基类方法（仅限类成员方法，不匹配命名空间自由函数）
        return (cands.to_vec(), true);
    }
    (vec![], false)
}

/// 辅助缓存：把同批 symbol slice 转为 `SymbolRef` 向量。
pub fn class_index_lookup(class_idx: &HashMap<String, usize>, cls: &str) -> Option<usize> {
    class_idx.get(cls).copied()
}
