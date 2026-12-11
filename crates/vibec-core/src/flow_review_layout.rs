use crate::store;
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct ReviewLayoutPatch {
    pages: BTreeMap<String, PagePatch>,
    hidden: BTreeMap<String, bool>,
    edge_sides: BTreeMap<String, Option<[i64; 2]>>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PagePatch {
    positions: BTreeMap<String, Option<[f64; 2]>>,
    expanded: BTreeMap<String, bool>,
    expanded_tools: BTreeMap<String, bool>,
}

pub(super) fn read_patches(action: &Value) -> Result<BTreeMap<String, ReviewLayoutPatch>> {
    action.get("reviewLayouts").map_or_else(
        || Ok(BTreeMap::new()),
        |value| serde_json::from_value(value.clone()).context("审查画布布局格式无效"),
    )
}

fn object(value: &mut Value) -> &mut serde_json::Map<String, Value> {
    if !value.is_object() {
        *value = json!({});
    }
    value.as_object_mut().unwrap()
}

fn update_flags(value: &mut Value, flags: &BTreeMap<String, bool>) {
    let mut ids: BTreeSet<String> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect();
    for (id, enabled) in flags {
        if *enabled {
            ids.insert(id.clone());
        } else {
            ids.remove(id);
        }
    }
    *value = json!(ids);
}

pub(super) fn apply(
    root: &Path,
    patches: &BTreeMap<String, ReviewLayoutPatch>,
    merged: &[String],
) -> Result<()> {
    let mut applicable = merged.iter().filter_map(|id| patches.get(id)).peekable();
    if applicable.peek().is_none() {
        return Ok(());
    }
    let mut layout = store::load_layout(root)?;
    for patch in applicable {
        if !patch.pages.is_empty() {
            let pages = object(layout.views.entry("framework.v4".into()).or_default());
            for (key, edits) in &patch.pages {
                let page = object(pages.entry(key.clone()).or_insert_with(|| {
                    json!({
                        "positions": {}, "expanded": [], "expandedTools": []
                    })
                }));
                let positions = object(page.entry("positions").or_insert(Value::Null));
                for (id, position) in &edits.positions {
                    match position {
                        Some(position) => {
                            positions.insert(id.clone(), json!(position));
                        }
                        None => {
                            positions.remove(id);
                        }
                    }
                }
                if !edits.expanded.is_empty() {
                    update_flags(
                        page.entry("expanded").or_insert(Value::Null),
                        &edits.expanded,
                    );
                }
                if !edits.expanded_tools.is_empty() {
                    update_flags(
                        page.entry("expandedTools").or_insert(Value::Null),
                        &edits.expanded_tools,
                    );
                }
            }
        }
        if !patch.hidden.is_empty() {
            let hidden = object(
                layout
                    .views
                    .entry("framework.v4.hidden".into())
                    .or_default(),
            );
            for (id, enabled) in &patch.hidden {
                if *enabled {
                    hidden.insert(id.clone(), Value::Bool(true));
                } else {
                    hidden.remove(id);
                }
            }
        }
        if !patch.edge_sides.is_empty() {
            let edge_sides = object(
                layout
                    .views
                    .entry("framework.v4.edgeSides".into())
                    .or_default(),
            );
            for (id, pair) in &patch.edge_sides {
                match pair {
                    Some(pair) => {
                        edge_sides.insert(id.clone(), json!(pair));
                    }
                    None => {
                        edge_sides.remove(id);
                    }
                }
            }
        }
    }
    store::save_layout(root, &layout)
}
