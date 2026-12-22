//! `vibec-plugin` 自定义协议资源响应与严格安全头生成。

use crate::install::load_enabled_plugin_in;
use crate::manifest::safe_join_inside;
use crate::state::plugins_dir_in;
use std::fs;
use std::path::Path;

/// Windows 上自定义协议对应的固定源地址。
pub const PLUGIN_ORIGIN: &str = "http://vibec-plugin.localhost";

/// 自定义协议响应（不依赖 http/tauri crate，由外壳层直接转成 Response）。
#[derive(Debug, Clone)]
pub struct AssetResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// 根据请求路径返回状态码、响应头和字节内容。
pub fn asset(path: &str, sdk_js: &str, ui_css: &str) -> AssetResponse {
    asset_in(&vibec_lang::data_dir(), path, sdk_js, ui_css)
}

pub fn asset_in(data_dir: &Path, raw_path: &str, sdk_js: &str, ui_css: &str) -> AssetResponse {
    let path = raw_path
        .split('?')
        .next()
        .unwrap_or(raw_path)
        .split('#')
        .next()
        .unwrap_or(raw_path);
    let trimmed = path.trim_start_matches('/');

    // 内置 SDK 与 UI 样式
    if trimmed == "_vibec/sdk.js" {
        return build_response(
            200,
            "application/javascript; charset=utf-8",
            strict_default_csp(),
            sdk_js.as_bytes().to_vec(),
        );
    }
    if trimmed == "_vibec/ui.css" {
        return build_response(
            200,
            "text/css; charset=utf-8",
            strict_default_csp(),
            ui_css.as_bytes().to_vec(),
        );
    }

    let Some((id, rel_raw)) = trimmed.split_once('/') else {
        return error_response(404, "not found");
    };
    let rel = percent_decode_lossy(rel_raw);

    let (manifest, _record) = match load_enabled_plugin_in(data_dir, id) {
        Ok(pair) => pair,
        Err(msg) => return error_response(403, &msg),
    };

    let csp = plugin_csp(id, &manifest.net_origins());

    // 后台脚本入口页：按顺序加载 sdk.js 与插件 main 模块脚本
    if rel == "__main__" {
        let main_script_tag = match manifest.main.as_deref() {
            Some(main) => {
                let encoded = encode_path_segments(main);
                format!(r#"<script type="module" src="{PLUGIN_ORIGIN}/{id}/{encoded}"></script>"#)
            }
            None => String::new(),
        };
        let html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{id}</title><script src=\"{PLUGIN_ORIGIN}/_vibec/sdk.js\"></script></head><body>{main_script_tag}</body></html>"
        );
        return build_response(200, "text/html; charset=utf-8", csp, html.into_bytes());
    }

    let plugin_dir = plugins_dir_in(data_dir).join(id);
    let file_path = match safe_join_inside(&plugin_dir, &rel, "asset") {
        Ok(p) => p,
        Err(msg) => return error_response_with_csp(404, &msg, csp),
    };
    let bytes = match fs::read(&file_path) {
        Ok(b) => b,
        Err(_) => return error_response_with_csp(404, "file unreadable", csp),
    };
    let mime = content_type_for(&file_path);
    build_response(200, mime, csp, bytes)
}

fn build_response(status: u16, content_type: &str, csp: String, body: Vec<u8>) -> AssetResponse {
    AssetResponse {
        status,
        headers: vec![
            ("Content-Type".to_string(), content_type.to_string()),
            ("Content-Security-Policy".to_string(), csp),
            ("X-Content-Type-Options".to_string(), "nosniff".to_string()),
            ("Access-Control-Allow-Origin".to_string(), "*".to_string()),
            ("Cache-Control".to_string(), "no-store".to_string()),
        ],
        body,
    }
}

fn error_response(status: u16, message: &str) -> AssetResponse {
    error_response_with_csp(status, message, strict_default_csp())
}

fn error_response_with_csp(status: u16, message: &str, csp: String) -> AssetResponse {
    build_response(
        status,
        "text/plain; charset=utf-8",
        csp,
        message.as_bytes().to_vec(),
    )
}

fn strict_default_csp() -> String {
    format!(
        "default-src 'none'; script-src {PLUGIN_ORIGIN}/_vibec/; style-src {PLUGIN_ORIGIN}/_vibec/ 'unsafe-inline'; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; sandbox allow-scripts"
    )
}

/// 生成单个插件专属 CSP：
/// - 只允许自身目录与 `_vibec/` 的脚本和样式
/// - `connect-src` 只放行已声明且被同意的 `net:` 源，没有则 `'none'`
/// - 强制 `sandbox allow-scripts`
fn plugin_csp(id: &str, net_origins: &[String]) -> String {
    let self_dir = format!("{PLUGIN_ORIGIN}/{id}/");
    let shared_dir = format!("{PLUGIN_ORIGIN}/_vibec/");
    let connect_src = if net_origins.is_empty() {
        "'none'".to_string()
    } else {
        net_origins.join(" ")
    };
    format!(
        "default-src 'none'; script-src {self_dir} {shared_dir}; style-src {self_dir} {shared_dir} 'unsafe-inline'; img-src {self_dir} data: blob:; font-src {self_dir} data: blob:; media-src {self_dir} data: blob:; connect-src {connect_src}; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; sandbox allow-scripts"
    )
}

fn content_type_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("wasm") => "application/wasm",
        Some("txt") | Some("md") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn percent_decode_lossy(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn encode_path_segments(path: &str) -> String {
    path.replace('\\', "/")
        .split('/')
        .map(|seg| {
            let mut out = String::with_capacity(seg.len());
            for b in seg.bytes() {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                    out.push(b as char);
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("/")
}
