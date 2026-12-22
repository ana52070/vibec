//! SVG 图标安全净化：仅放行纯图形元素与内部引用，带脚本、事件属性、外部引用或危险内容的一律丢弃。

const MAX_SVG_BYTES: usize = 128 * 1024;

const ALLOWED_TAGS: &[&str] = &[
    "svg",
    "g",
    "path",
    "circle",
    "ellipse",
    "rect",
    "line",
    "polyline",
    "polygon",
    "defs",
    "lineargradient",
    "radialgradient",
    "stop",
    "clippath",
    "mask",
    "pattern",
    "symbol",
    "title",
    "desc",
    "style",
    "filter",
    "fegaussianblur",
    "feoffset",
    "feblend",
    "fecolormatrix",
    "fecomposite",
    "feflood",
    "femerge",
    "femergenode",
    "use",
];

/// 返回安全的纯图形 SVG 字符串；任何不合规内容返回空字符串。
pub fn sanitize_svg(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() || trimmed.len() > MAX_SVG_BYTES {
        return String::new();
    }

    let cleaned = match strip_xml_prolog_and_comments(trimmed) {
        Some(s) => s,
        None => return String::new(),
    };
    let s = cleaned.trim();
    if s.is_empty() {
        return String::new();
    }

    let lower = s.to_ascii_lowercase();
    if lower.contains("<!doctype") || lower.contains("<!entity") || lower.contains("<![cdata[") {
        return String::new();
    }
    if !lower.starts_with("<svg") || !lower.ends_with("</svg>") {
        return String::new();
    }
    // 确认 `<svg` 后面是空白或 `>`
    if let Some(ch) = lower.as_bytes().get(4).copied() {
        if !matches!(ch, b' ' | b'\t' | b'\r' | b'\n' | b'>') {
            return String::new();
        }
    } else {
        return String::new();
    }

    if !validate_markup(s) {
        return String::new();
    }
    s.to_string()
}

/// 剥离前置 `<?xml ...?>` 与全部 HTML/XML 注释；注释未闭合直接拒绝。
fn strip_xml_prolog_and_comments(mut s: &str) -> Option<String> {
    loop {
        let t = s.trim_start();
        if let Some(rest) = t.strip_prefix("<?") {
            let end = rest.find("?>")?;
            let decl = rest[..end].to_ascii_lowercase();
            // 只允许 xml 声明，不允许任意处理指令（如 xml-stylesheet）
            if !decl.starts_with("xml")
                || decl
                    .as_bytes()
                    .get(3)
                    .is_some_and(|b| !b.is_ascii_whitespace())
            {
                return None;
            }
            s = &rest[end + 2..];
        } else {
            s = t;
            break;
        }
    }

    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        let end = after.find("-->")?;
        rest = &after[end + 3..];
    }
    out.push_str(rest);
    Some(out)
}

fn validate_markup(svg: &str) -> bool {
    let bytes = svg.as_bytes();
    let mut i = 0;
    let mut in_style = false;
    let mut style_start = 0;
    let mut saw_root = false;
    let mut stack: Vec<String> = Vec::new();

    while i < bytes.len() {
        if bytes[i] == b'<' {
            if in_style {
                if svg[i..].len() >= 8 && svg[i..i + 8].eq_ignore_ascii_case("</style>") {
                    let style_body = &svg[style_start..i];
                    if !validate_style_content(style_body) {
                        return false;
                    }
                    in_style = false;
                    if stack.pop().as_deref() != Some("style") {
                        return false;
                    }
                    i += 8;
                    continue;
                }
                i += 1;
                continue;
            }

            if i + 1 >= bytes.len() {
                return false;
            }
            // 不允许任何 `<!` 或 `<?` 混入正文
            if bytes[i + 1] == b'!' || bytes[i + 1] == b'?' {
                return false;
            }

            let is_close = bytes[i + 1] == b'/';
            let tag_end = match find_tag_end(bytes, i + 1) {
                Some(idx) => idx,
                None => return false,
            };
            let inside = &svg[i + 1..tag_end];
            if is_close {
                let name = inside[1..].trim().to_ascii_lowercase();
                if !ALLOWED_TAGS.contains(&name.as_str()) {
                    return false;
                }
                if stack.pop().as_deref() != Some(name.as_str()) {
                    return false;
                }
                i = tag_end + 1;
                continue;
            }

            let self_closing = inside.trim_end().ends_with('/');
            let body = if self_closing {
                inside.trim_end().trim_end_matches('/').trim()
            } else {
                inside.trim()
            };
            let (tag_name, attrs_str) = split_tag_name_and_attrs(body);
            let tag_lower = tag_name.to_ascii_lowercase();
            if !ALLOWED_TAGS.contains(&tag_lower.as_str()) {
                return false;
            }
            if !saw_root {
                if tag_lower != "svg" {
                    return false;
                }
                saw_root = true;
            }
            if !validate_attrs(attrs_str) {
                return false;
            }
            if !self_closing {
                stack.push(tag_lower.clone());
                if tag_lower == "style" {
                    in_style = true;
                    style_start = tag_end + 1;
                }
            }
            i = tag_end + 1;
        } else {
            i += 1;
        }
    }

    saw_root && !in_style && stack.is_empty()
}

fn find_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn split_tag_name_and_attrs(body: &str) -> (&str, &str) {
    if let Some(idx) = body.find(|c: char| c.is_ascii_whitespace()) {
        (&body[..idx], body[idx..].trim_start())
    } else {
        (body, "")
    }
}

fn validate_attrs(mut s: &str) -> bool {
    loop {
        s = s.trim_start();
        if s.is_empty() {
            return true;
        }
        let Some(eq) = s.find('=') else {
            return false;
        };
        let name = s[..eq].trim().to_ascii_lowercase();
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'.'))
        {
            return false;
        }
        if name.starts_with("on") {
            return false;
        }
        let after_eq = s[eq + 1..].trim_start();
        let bytes = after_eq.as_bytes();
        let Some(&quote) = bytes.first() else {
            return false;
        };
        if quote != b'"' && quote != b'\'' {
            return false;
        }
        let rest = &after_eq[1..];
        let Some(end_q) = rest.find(quote as char) else {
            return false;
        };
        let raw_val = &rest[..end_q];
        if !validate_attr_value(&name, raw_val) {
            return false;
        }
        s = &rest[end_q + 1..];
    }
}

fn validate_attr_value(name: &str, raw_val: &str) -> bool {
    let decoded = decode_xml_entities(raw_val);
    let compact: String = decoded
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect::<String>()
        .to_ascii_lowercase();

    for bad in [
        "javascript:",
        "vbscript:",
        "data:",
        "file:",
        "@import",
        "expression(",
        "behavior:",
    ] {
        if compact.contains(bad) {
            return false;
        }
    }

    if name == "href" || name == "xlink:href" {
        let t = decoded.trim();
        return t.starts_with('#') && !t.contains("://") && !t.starts_with("//");
    }

    if !validate_url_funcs(&compact) {
        return false;
    }

    if compact.contains("http://") || compact.contains("https://") || compact.contains("//") {
        let t = decoded.trim();
        let ok_xmlns = (name == "xmlns" && t == "http://www.w3.org/2000/svg")
            || (name == "xmlns:xlink" && t == "http://www.w3.org/1999/xlink");
        if !ok_xmlns {
            return false;
        }
    }
    true
}

fn validate_style_content(raw_style: &str) -> bool {
    let decoded = decode_xml_entities(raw_style);
    let compact: String = decoded
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect::<String>()
        .to_ascii_lowercase();

    for bad in [
        "javascript:",
        "vbscript:",
        "data:",
        "file:",
        "@import",
        "expression(",
        "behavior:",
        "http://",
        "https://",
        "//",
    ] {
        if compact.contains(bad) {
            return false;
        }
    }
    validate_url_funcs(&compact)
}

/// 所有 CSS/SVG `url(...)` 仅允许 `#id` 本地片段引用。
fn validate_url_funcs(compact_lower: &str) -> bool {
    let mut rest = compact_lower;
    while let Some(pos) = rest.find("url(") {
        let after = &rest[pos + 4..];
        let Some(end) = after.find(')') else {
            return false;
        };
        let inner = after[..end].trim_matches(['\'', '"']);
        if !inner.starts_with('#') {
            return false;
        }
        rest = &after[end + 1..];
    }
    true
}

/// 解码常见 XML 命名与数字实体，防止用 `&#x6a;avascript:` 等编码绕过检查。
fn decode_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        let ent = &after[..semi];
        let decoded = if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else if let Some(dec) = ent.strip_prefix('#') {
            dec.parse::<u32>().ok().and_then(char::from_u32)
        } else {
            match ent.to_ascii_lowercase().as_str() {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "colon" => Some(':'),
                "tab" => Some('\t'),
                "newline" => Some('\n'),
                _ => None,
            }
        };
        if let Some(ch) = decoded {
            out.push(ch);
        } else {
            out.push('&');
            out.push_str(ent);
            out.push(';');
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}
