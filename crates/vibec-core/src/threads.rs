//! L0 线程地图：谁启动了哪些线程，线程之间通过哪些同步对象交互。

use crate::model::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ThreadMap {
    /// 线程根：main + 所有线程入口
    pub roots: Vec<String>,
    /// 启动线程的函数（不一定本身是线程根）
    pub spawners: Vec<String>,
    /// 线程根 → 该线程会执行到的函数（不穿过其他线程入口）
    pub groups: BTreeMap<String, Vec<String>>,
    /// 线程根 → 用到的同步对象 `Class::field`
    pub sync: BTreeMap<String, Vec<String>>,
    pub edges: Vec<Edge>,
}

const MAX_DEPTH: usize = 8;

pub fn thread_map(g: &Graph) -> ThreadMap {
    let by_id: HashMap<&str, &Function> = g.functions.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut calls: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in &g.edges {
        if e.kind == EdgeKind::Call {
            calls.entry(e.from.as_str()).or_default().push(e.to.as_str());
        }
    }
    let roots: Vec<&str> = g.functions.iter().filter(|f| f.thread_entry || f.name == "main").map(|f| f.id.as_str()).collect();
    let root_set: HashSet<&str> = roots.iter().copied().collect();

    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for &r in &roots {
        let mut seen: HashSet<&str> = HashSet::from([r]);
        let mut q = VecDeque::from([(r, 0usize)]);
        let mut order = vec![r.to_string()];
        while let Some((x, d)) = q.pop_front() {
            if d >= MAX_DEPTH {
                continue;
            }
            for &y in calls.get(x).map(|v| v.as_slice()).unwrap_or(&[]) {
                if root_set.contains(y) || !seen.insert(y) {
                    continue;
                }
                order.push(y.to_string());
                q.push_back((y, d + 1));
            }
        }
        groups.insert(r.to_string(), order);
    }

    let class_fields: HashMap<&str, HashMap<&str, bool>> =
        g.classes.iter().map(|c| (c.name.as_str(), c.fields.iter().map(|f| (f.name.as_str(), f.sync)).collect())).collect();

    let mutable_globals: HashSet<&str> = g.globals.iter().filter(|x| !x.is_const).map(|x| x.name.as_str()).collect();
    let mut sync: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (r, members) in &groups {
        let mut s = BTreeSet::new();
        for m in members {
            let Some(f) = by_id.get(m.as_str()) else { continue };
            for gname in &f.globals {
                if mutable_globals.contains(gname.as_str()) {
                    s.insert(format!("::{gname}"));
                }
            }
            let Some(cls) = &f.class else { continue };
            let Some(fields) = class_fields.get(cls.as_str()) else { continue };
            for fld in &f.fields {
                if fields.get(fld.as_str()).copied().unwrap_or(false) {
                    s.insert(format!("{cls}::{fld}"));
                }
            }
        }
        sync.insert(r.clone(), s.into_iter().collect());
    }

    let mut edges = vec![];
    let mut spawners = BTreeSet::new();
    for e in &g.edges {
        if e.kind == EdgeKind::Spawn {
            spawners.insert(e.from.clone());
            edges.push(e.clone());
        }
    }
    // 线程根 → 它里面调用到的 spawner（spawner 本身不是根时）
    for sp in &spawners {
        if root_set.contains(sp.as_str()) {
            continue;
        }
        for (r, members) in &groups {
            if r != sp && members.iter().any(|m| m == sp) {
                edges.push(Edge { from: r.clone(), to: sp.clone(), kind: EdgeKind::Call, label: Some("调用".into()), inferred: false });
            }
        }
    }
    // 共享同步对象
    let rs: Vec<&String> = sync.keys().collect();
    for i in 0..rs.len() {
        for j in i + 1..rs.len() {
            let a = &sync[rs[i]];
            let b = &sync[rs[j]];
            let common: Vec<&str> = a.iter().filter(|x| b.contains(x)).map(|x| x.rsplit("::").next().unwrap_or(x)).collect();
            if !common.is_empty() {
                edges.push(Edge { from: rs[i].clone(), to: rs[j].clone(), kind: EdgeKind::Shared, label: Some(common.join(", ")), inferred: true });
            }
        }
    }

    ThreadMap { roots: roots.iter().map(|s| s.to_string()).collect(), spawners: spawners.into_iter().collect(), groups, sync, edges }
}
