use super::users::next_non_ws;
use super::{has_any_ext, utf8_len, OutValue, MAX_VALUE_CHARS};
use saphyr::{LoadableYamlNode, MarkedYaml, Scalar, YamlData};
use serde_json::Value as JsonValue;
use std::collections::{BTreeMap, HashMap, HashSet};

// ---------- 配置文件 values 摊平对比 ----------

pub(super) type FlatMap = BTreeMap<String, (String, usize)>;

pub(super) fn diff_config_values(
    path: &str,
    old_text: &str,
    new_text: &str,
    status: char,
) -> Vec<OutValue> {
    let old_map = if status == 'A' || old_text.trim().is_empty() {
        Some(FlatMap::new())
    } else {
        parse_config_flat(path, old_text)
    };
    let new_map = if status == 'D' || new_text.trim().is_empty() {
        Some(FlatMap::new())
    } else {
        parse_config_flat(path, new_text)
    };
    let (Some(om), Some(nm)) = (old_map, new_map) else {
        return Vec::new();
    };

    let mut keys: Vec<&String> = om.keys().chain(nm.keys()).collect();
    keys.sort();
    keys.dedup();

    let mut out = Vec::new();
    for key in keys {
        let ov = om.get(key).map(|(v, _)| v.clone());
        let nv = nm.get(key).map(|(v, _)| v.clone());
        if ov == nv {
            continue;
        }
        let line = nm.get(key).map(|(_, ln)| *ln).unwrap_or(0);
        out.push(OutValue {
            key: key.clone(),
            old: ov,
            new: nv,
            line,
        });
    }
    out.sort_by_key(|v| (if v.new.is_some() { 0 } else { 1 }, v.line, v.key.clone()));
    out
}

pub(super) fn parse_config_flat(path: &str, text: &str) -> Option<FlatMap> {
    let lower = path.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        parse_yaml_flat(text)
    } else if lower.ends_with(".json") {
        parse_json_flat(text, false)
    } else if lower.ends_with(".jsonc") {
        parse_json_flat(text, true)
    } else if lower.ends_with(".toml") {
        parse_toml_flat(text)
    } else if base == ".env" || base.starts_with(".env.") || lower.ends_with(".env") {
        Some(parse_env_flat(text))
    } else if lower.ends_with(".properties") {
        Some(parse_properties_flat(text))
    } else if has_any_ext(&lower, &[".ini", ".cfg", ".conf"]) {
        Some(parse_ini_flat(text, lower.ends_with(".cfg")))
    } else {
        None
    }
}

pub(super) fn format_value_one_line(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\r' | '\n' | '\t' => {
                if !s.ends_with(' ') {
                    s.push(' ');
                }
            }
            _ => s.push(ch),
        }
    }
    let trimmed = s.trim();
    if trimmed.chars().count() <= MAX_VALUE_CHARS {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(MAX_VALUE_CHARS - 1).collect();
        out.push('…');
        out
    }
}

pub(super) fn join_key(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{prefix}.{key}")
    }
}

pub(super) fn parse_yaml_flat(text: &str) -> Option<FlatMap> {
    let docs = MarkedYaml::load_from_str(text).ok()?;
    let mut map = FlatMap::new();
    let multi = docs.len() > 1;
    for (idx, doc) in docs.iter().enumerate() {
        let prefix = if multi {
            format!("[{idx}]")
        } else {
            String::new()
        };
        flatten_yaml_node(doc, &prefix, doc.span.start.line(), &mut map)?;
    }
    Some(map)
}

pub(super) fn yaml_key_str(node: &MarkedYaml<'_>) -> Option<String> {
    match &node.data {
        YamlData::Value(sc) => Some(yaml_scalar_str(sc)),
        YamlData::Representation(raw, _, _) => Some(raw.to_string()),
        YamlData::Tagged(_, inner) => yaml_key_str(inner),
        _ => None,
    }
}

pub(super) fn yaml_scalar_str(sc: &Scalar<'_>) -> String {
    match sc {
        Scalar::Null => "null".to_string(),
        Scalar::Boolean(b) => b.to_string(),
        Scalar::Integer(i) => i.to_string(),
        Scalar::FloatingPoint(f) => f.into_inner().to_string(),
        Scalar::String(s) => s.to_string(),
    }
}

pub(super) fn flatten_yaml_node(
    node: &MarkedYaml<'_>,
    prefix: &str,
    fallback_line: usize,
    out: &mut FlatMap,
) -> Option<()> {
    let line = if node.span.start.line() > 0 {
        node.span.start.line()
    } else {
        fallback_line
    };
    match &node.data {
        YamlData::Value(sc) => {
            if !prefix.is_empty() {
                out.insert(
                    prefix.to_string(),
                    (format_value_one_line(&yaml_scalar_str(sc)), line),
                );
            }
        }
        YamlData::Representation(raw, _, _) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), (format_value_one_line(raw), line));
            }
        }
        YamlData::Sequence(seq) => {
            if seq.is_empty() {
                if !prefix.is_empty() {
                    out.insert(prefix.to_string(), ("[]".to_string(), line));
                }
            } else {
                for (i, item) in seq.iter().enumerate() {
                    let kp = format!("{prefix}[{i}]");
                    flatten_yaml_node(item, &kp, line, out)?;
                }
            }
        }
        YamlData::Mapping(m) => {
            if m.is_empty() {
                if !prefix.is_empty() {
                    out.insert(prefix.to_string(), ("{}".to_string(), line));
                }
            } else {
                let mut explicit_keys = HashSet::new();
                let mut merges: Vec<(&MarkedYaml<'_>, usize)> = Vec::new();
                for (k, v) in m {
                    let kname = yaml_key_str(k)?;
                    let kline = if k.span.start.line() > 0 {
                        k.span.start.line()
                    } else {
                        line
                    };
                    if kname == "<<" {
                        merges.push((v, kline));
                        continue;
                    }
                    explicit_keys.insert(kname.clone());
                    let kp = join_key(prefix, &kname);
                    flatten_yaml_node(v, &kp, kline, out)?;
                }
                for (mv, mline) in merges {
                    apply_yaml_merge(mv, prefix, mline, &mut explicit_keys, out)?;
                }
            }
        }
        YamlData::Tagged(_, inner) => {
            flatten_yaml_node(inner, prefix, line, out)?;
        }
        YamlData::Alias(_) | YamlData::BadValue => return None,
    }
    Some(())
}

pub(super) fn apply_yaml_merge(
    node: &MarkedYaml<'_>,
    prefix: &str,
    merge_line: usize,
    explicit_keys: &mut HashSet<String>,
    out: &mut FlatMap,
) -> Option<()> {
    match &node.data {
        YamlData::Mapping(m) => {
            for (k, v) in m {
                let kname = yaml_key_str(k)?;
                if explicit_keys.insert(kname.clone()) {
                    let kp = join_key(prefix, &kname);
                    flatten_yaml_node(v, &kp, merge_line, out)?;
                }
            }
        }
        YamlData::Sequence(seq) => {
            for item in seq {
                if let YamlData::Mapping(_) = &item.data {
                    apply_yaml_merge(item, prefix, merge_line, explicit_keys, out)?;
                }
            }
        }
        _ => {}
    }
    Some(())
}

pub(super) fn parse_json_flat(text: &str, allow_comments: bool) -> Option<FlatMap> {
    let clean = if allow_comments {
        strip_jsonc(text)
    } else {
        text.to_string()
    };
    if serde_json::from_str::<JsonValue>(&clean).is_err() {
        return None;
    }
    let mut p = JsonLineParser {
        bytes: text.as_bytes(),
        text,
        pos: 0,
        line: 1,
        allow_comments,
    };
    let mut map = FlatMap::new();
    p.skip_ws();
    p.parse_value("", &mut map)?;
    Some(map)
}

pub(super) fn strip_jsonc(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                let end = (i + 2).min(bytes.len());
                out.push_str(&text[i..end]);
                i = end;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            let end = (i + utf8_len(b)).min(bytes.len());
            out.push_str(&text[i..end]);
            i = end;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        let end = (i + utf8_len(b)).min(bytes.len());
        out.push_str(&text[i..end]);
        i = end;
    }
    // 去掉对象/数组闭合前的尾逗号。
    let ob = out.as_bytes();
    let mut cleaned = String::with_capacity(out.len());
    let mut j = 0usize;
    let mut in_s = false;
    while j < ob.len() {
        let b = ob[j];
        if in_s {
            if b == b'\\' && j + 1 < ob.len() {
                let end = (j + 2).min(ob.len());
                cleaned.push_str(&out[j..end]);
                j = end;
                continue;
            }
            if b == b'"' {
                in_s = false;
            }
            let end = (j + utf8_len(b)).min(ob.len());
            cleaned.push_str(&out[j..end]);
            j = end;
            continue;
        }
        if b == b'"' {
            in_s = true;
            cleaned.push('"');
            j += 1;
            continue;
        }
        if b == b',' {
            if let Some(np) = next_non_ws(ob, j + 1) {
                if ob[np] == b'}' || ob[np] == b']' {
                    j += 1;
                    continue;
                }
            }
        }
        let end = (j + utf8_len(b)).min(ob.len());
        cleaned.push_str(&out[j..end]);
        j = end;
    }
    cleaned
}

pub(super) struct JsonLineParser<'a> {
    bytes: &'a [u8],
    text: &'a str,
    pos: usize,
    line: usize,
    allow_comments: bool,
}

impl<'a> JsonLineParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\n' {
                self.line += 1;
                self.pos += 1;
            } else if b.is_ascii_whitespace() {
                self.pos += 1;
            } else if self.allow_comments
                && b == b'/'
                && self.bytes.get(self.pos + 1) == Some(&b'/')
            {
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else if self.allow_comments
                && b == b'/'
                && self.bytes.get(self.pos + 1) == Some(&b'*')
            {
                self.pos += 2;
                while self.pos + 1 < self.bytes.len()
                    && !(self.bytes[self.pos] == b'*' && self.bytes[self.pos + 1] == b'/')
                {
                    if self.bytes[self.pos] == b'\n' {
                        self.line += 1;
                    }
                    self.pos += 1;
                }
                self.pos = (self.pos + 2).min(self.bytes.len());
            } else {
                break;
            }
        }
    }

    fn parse_string_raw(&mut self) -> Option<String> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return None;
        }
        let start = self.pos;
        self.pos += 1;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\\' {
                self.pos = (self.pos + 2).min(self.bytes.len());
            } else if b == b'"' {
                self.pos += 1;
                let slice = &self.text[start..self.pos];
                return serde_json::from_str::<String>(slice).ok();
            } else {
                if b == b'\n' {
                    self.line += 1;
                }
                self.pos += utf8_len(b);
            }
        }
        None
    }

    fn parse_value(&mut self, prefix: &str, out: &mut FlatMap) -> Option<()> {
        self.skip_ws();
        let line = self.line;
        let &b = self.bytes.get(self.pos)?;
        match b {
            b'{' => {
                self.pos += 1;
                self.skip_ws();
                if self.bytes.get(self.pos) == Some(&b'}') {
                    self.pos += 1;
                    if !prefix.is_empty() {
                        out.insert(prefix.to_string(), ("{}".to_string(), line));
                    }
                    return Some(());
                }
                loop {
                    self.skip_ws();
                    if self.allow_comments && self.bytes.get(self.pos) == Some(&b'}') {
                        self.pos += 1;
                        break;
                    }
                    let key_line = self.line;
                    let key = self.parse_string_raw()?;
                    self.skip_ws();
                    if self.bytes.get(self.pos) != Some(&b':') {
                        return None;
                    }
                    self.pos += 1;
                    let kp = join_key(prefix, &key);
                    self.skip_ws();
                    let before_len = out.len();
                    let prev_pos = self.line;
                    self.parse_value(&kp, out)?;
                    if out.len() == before_len + 1 {
                        if let Some(entry) = out.get_mut(&kp) {
                            if entry.1 == prev_pos {
                                entry.1 = key_line;
                            }
                        }
                    }
                    self.skip_ws();
                    match self.bytes.get(self.pos)? {
                        b',' => self.pos += 1,
                        b'}' => {
                            self.pos += 1;
                            break;
                        }
                        _ => return None,
                    }
                }
                Some(())
            }
            b'[' => {
                self.pos += 1;
                self.skip_ws();
                if self.bytes.get(self.pos) == Some(&b']') {
                    self.pos += 1;
                    if !prefix.is_empty() {
                        out.insert(prefix.to_string(), ("[]".to_string(), line));
                    }
                    return Some(());
                }
                let mut idx = 0usize;
                loop {
                    self.skip_ws();
                    if self.allow_comments && self.bytes.get(self.pos) == Some(&b']') {
                        self.pos += 1;
                        break;
                    }
                    let kp = format!("{prefix}[{idx}]");
                    self.parse_value(&kp, out)?;
                    idx += 1;
                    self.skip_ws();
                    match self.bytes.get(self.pos)? {
                        b',' => self.pos += 1,
                        b']' => {
                            self.pos += 1;
                            break;
                        }
                        _ => return None,
                    }
                }
                Some(())
            }
            b'"' => {
                let s = self.parse_string_raw()?;
                if !prefix.is_empty() {
                    out.insert(prefix.to_string(), (format_value_one_line(&s), line));
                }
                Some(())
            }
            _ => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && !matches!(self.bytes[self.pos], b',' | b'}' | b']' | b'\n' | b'\r')
                    && !self.bytes[self.pos].is_ascii_whitespace()
                {
                    self.pos += 1;
                }
                let raw = &self.text[start..self.pos];
                if raw.is_empty() {
                    return None;
                }
                if !prefix.is_empty() {
                    out.insert(prefix.to_string(), (format_value_one_line(raw), line));
                }
                Some(())
            }
        }
    }
}

pub(super) fn parse_toml_flat(text: &str) -> Option<FlatMap> {
    let val: toml::Value = toml::from_str(text).ok()?;
    let line_map = scan_toml_lines(text);
    let mut map = FlatMap::new();
    flatten_toml_value(&val, "", &line_map, &mut map);
    Some(map)
}

pub(super) fn flatten_toml_value(
    val: &toml::Value,
    prefix: &str,
    line_map: &HashMap<String, usize>,
    out: &mut FlatMap,
) {
    let line = line_map.get(prefix).copied().unwrap_or(1);
    match val {
        toml::Value::Table(tbl) => {
            if tbl.is_empty() {
                if !prefix.is_empty() {
                    out.insert(prefix.to_string(), ("{}".to_string(), line));
                }
            } else {
                for (k, v) in tbl {
                    flatten_toml_value(v, &join_key(prefix, k), line_map, out);
                }
            }
        }
        toml::Value::Array(arr) => {
            if arr.is_empty() {
                if !prefix.is_empty() {
                    out.insert(prefix.to_string(), ("[]".to_string(), line));
                }
            } else {
                for (i, item) in arr.iter().enumerate() {
                    flatten_toml_value(item, &format!("{prefix}[{i}]"), line_map, out);
                }
            }
        }
        toml::Value::String(s) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), (format_value_one_line(s), line));
            }
        }
        other => {
            if !prefix.is_empty() {
                out.insert(
                    prefix.to_string(),
                    (format_value_one_line(&other.to_string()), line),
                );
            }
        }
    }
}

pub(super) fn scan_toml_lines(text: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    let mut section = String::new();
    let mut arr_counts: HashMap<String, usize> = HashMap::new();

    for (idx, raw) in text.lines().enumerate() {
        let ln = idx + 1;
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(inner) = t.strip_prefix("[[").and_then(|s| s.strip_suffix("]]")) {
            let name = inner.trim().to_string();
            let c = arr_counts.entry(name.clone()).or_insert(0);
            section = format!("{name}[{c}]");
            *c += 1;
            map.entry(section.clone()).or_insert(ln);
            continue;
        }
        if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = inner.trim().to_string();
            map.entry(section.clone()).or_insert(ln);
            continue;
        }
        if let Some((k, _)) = t.split_once('=') {
            let key = k.trim().trim_matches('"').trim_matches('\'');
            let full = join_key(&section, key);
            map.entry(full).or_insert(ln);
        }
    }
    map
}

pub(super) fn parse_ini_flat(text: &str, allow_colon: bool) -> FlatMap {
    let mut map = FlatMap::new();
    let mut section = String::new();
    for (idx, raw) in text.lines().enumerate() {
        let ln = idx + 1;
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = inner.trim().to_string();
            continue;
        }
        let split = t
            .split_once('=')
            .or_else(|| if allow_colon { t.split_once(':') } else { None });
        if let Some((k, v)) = split {
            let key = join_key(&section, k.trim());
            map.insert(key, (format_value_one_line(v), ln));
        }
    }
    map
}

pub(super) fn parse_env_flat(text: &str) -> FlatMap {
    let mut map = FlatMap::new();
    for (idx, raw) in text.lines().enumerate() {
        let ln = idx + 1;
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let t = t.strip_prefix("export ").map(str::trim_start).unwrap_or(t);
        if let Some((k, v)) = t.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                map.insert(key.to_string(), (format_value_one_line(v), ln));
            }
        }
    }
    map
}

pub(super) fn parse_properties_flat(text: &str) -> FlatMap {
    let mut map = FlatMap::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let start_ln = i + 1;
        let t = lines[i].trim_start();
        if t.is_empty() || t.starts_with('#') || t.starts_with('!') {
            i += 1;
            continue;
        }
        let mut combined = t.to_string();
        while ends_with_unescaped_backslash(&combined) && i + 1 < lines.len() {
            combined.pop();
            i += 1;
            combined.push_str(lines[i].trim_start());
        }
        // 按首个未转义的 `=`、`:` 或空白分割键值。
        let bytes = combined.as_bytes();
        let mut sep = None;
        let mut j = 0usize;
        while j < bytes.len() {
            if bytes[j] == b'\\' {
                j += 2;
                continue;
            }
            if matches!(bytes[j], b'=' | b':' | b' ' | b'\t') {
                sep = Some(j);
                break;
            }
            j += 1;
        }
        if let Some(pos) = sep {
            let key = combined[..pos].trim();
            let mut val = combined[pos + 1..].trim_start();
            if bytes[pos] == b' ' || bytes[pos] == b'\t' {
                if let Some(rest) = val.strip_prefix('=').or_else(|| val.strip_prefix(':')) {
                    val = rest.trim_start();
                }
            }
            if !key.is_empty() {
                map.insert(key.to_string(), (format_value_one_line(val), start_ln));
            }
        } else if !combined.trim().is_empty() {
            map.insert(combined.trim().to_string(), (String::new(), start_ln));
        }
        i += 1;
    }
    map
}

pub(super) fn ends_with_unescaped_backslash(s: &str) -> bool {
    let mut count = 0usize;
    for b in s.bytes().rev() {
        if b == b'\\' {
            count += 1;
        } else {
            break;
        }
    }
    count % 2 == 1
}
