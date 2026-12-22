use crate::{hash, path, Text};
use encoding_rs::GBK;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use vibec_lang::tr;

const MAX_EDIT_BYTES: u64 = 2 * 1024 * 1024;
const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn read(root: &Path, rel_raw: &str) -> Result<Text, String> {
    let rel = path::validate_rel_path(rel_raw)?;
    let full = path::resolve_safe_dir_file(root, &rel)?;
    let meta = fs::symlink_metadata(&full).map_err(|e| {
        tr!(
            "读取文件信息失败（{rel}）：{e}",
            "Could not read file info for {rel}: {e}"
        )
    })?;
    if meta.is_dir() {
        return Err(tr!(
            "目标是目录，不是文件：{rel}",
            "Target is a folder, not a file: {rel}"
        ));
    }
    if meta.len() > MAX_EDIT_BYTES {
        let f = File::open(&full)
            .map_err(|e| tr!("打开文件失败（{rel}）：{e}", "Could not open {rel}: {e}"))?;
        let digest = hash::sha256_reader(f).map_err(|e| {
            tr!(
                "计算文件哈希失败（{rel}）：{e}",
                "Could not hash {rel}: {e}"
            )
        })?;
        return Ok(Text {
            text: String::new(),
            hash: digest,
            encoding: "utf-8".to_string(),
            eol: "\n".to_string(),
            bom: false,
            readonly: Some(tr!(
                "文件超过 2 MB，只读",
                "File is larger than 2 MB (read-only)"
            )),
        });
    }
    let bytes = fs::read(&full)
        .map_err(|e| tr!("读取文件失败（{rel}）：{e}", "Could not read {rel}: {e}"))?;
    Ok(decode_file_bytes(&bytes))
}

/// 图片预览用的原始字节
pub fn bytes(root: &Path, rel_raw: &str) -> Result<Vec<u8>, String> {
    const MAX: u64 = 20 * 1024 * 1024;
    let rel = path::validate_rel_path(rel_raw)?;
    let full = path::resolve_safe_dir_file(root, &rel)?;
    let meta = fs::metadata(&full).map_err(|e| {
        tr!(
            "读取文件信息失败（{rel}）：{e}",
            "Could not read file info for {rel}: {e}"
        )
    })?;
    if !meta.is_file() {
        return Err(tr!("不是文件：{rel}", "Not a file: {rel}"));
    }
    if meta.len() > MAX {
        return Err(tr!(
            "图片超过 20 MB，不预览",
            "Image is larger than 20 MB and cannot be previewed"
        ));
    }
    fs::read(&full).map_err(|e| tr!("读取文件失败（{rel}）：{e}", "Could not read {rel}: {e}"))
}

pub fn save(root: &Path, rel_raw: &str, text: &str, expected_hash: &str) -> Result<Text, String> {
    let rel = path::validate_rel_path(rel_raw)?;
    let full = path::resolve_safe_dir_file(root, &rel)?;

    let (encoding, eol, bom) = match fs::symlink_metadata(&full) {
        Ok(meta) => {
            if meta.is_dir() {
                return Err(tr!(
                    "目标是目录，不能保存：{rel}",
                    "Target is a folder and cannot be saved: {rel}"
                ));
            }
            let current = read(root, &rel)?;
            if current.hash != expected_hash {
                return Err(tr!(
                    "文件在外面被改过，拒绝覆盖",
                    "This file changed outside Vibec; refused to overwrite"
                ));
            }
            if let Some(reason) = current.readonly {
                return Err(tr!(
                    "只读文件不能保存：{reason}",
                    "Cannot save read-only file: {reason}"
                ));
            }
            (current.encoding, current.eol, current.bom)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !expected_hash.is_empty() {
                return Err(tr!(
                    "文件在外面被改过（文件已不存在），拒绝覆盖",
                    "This file changed outside Vibec (it was deleted); refused to overwrite"
                ));
            }
            ("utf-8".to_string(), "\n".to_string(), false)
        }
        Err(e) => {
            return Err(tr!(
                "检查文件失败（{rel}）：{e}",
                "Could not inspect {rel}: {e}"
            ));
        }
    };

    let normalized = normalize_to_lf(text);
    let output_text = if eol == "\r\n" {
        normalized.replace('\n', "\r\n")
    } else {
        normalized.clone()
    };

    let out_bytes = encode_file_bytes(&output_text, &encoding, bom)?;
    let parent = full.parent().ok_or_else(|| {
        tr!(
            "无法确定目标目录：{rel}",
            "Could not determine parent folder for {rel}"
        )
    })?;
    fs::create_dir_all(parent).map_err(|e| {
        let target = tr!("创建目录失败（{rel}）", "Could not create folder for {rel}");
        path::io_write_err(&e, &target)
    })?;

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".vibec_tmp_{}_{}", std::process::id(), seq);
    let tmp_path = parent.join(tmp_name);

    let write_res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp_path).map_err(|e| {
            let target = tr!(
                "创建临时文件失败（{rel}）",
                "Could not create temp file for {rel}"
            );
            path::io_write_err(&e, &target)
        })?;
        f.write_all(&out_bytes).map_err(|e| {
            let target = tr!(
                "写入临时文件失败（{rel}）",
                "Could not write temp file for {rel}"
            );
            path::io_write_err(&e, &target)
        })?;
        f.sync_all().map_err(|e| {
            tr!(
                "刷新临时文件失败（{rel}）：{e}",
                "Could not flush temp file for {rel}: {e}"
            )
        })?;
        drop(f);
        fs::rename(&tmp_path, &full).map_err(|e| {
            let target = tr!("替换目标文件失败（{rel}）", "Could not replace {rel}");
            path::io_write_err(&e, &target)
        })?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    Ok(Text {
        text: normalized,
        hash: hash::sha256_bytes(&out_bytes),
        encoding,
        eol,
        bom,
        readonly: None,
    })
}

fn decode_file_bytes(bytes: &[u8]) -> Text {
    let digest = hash::sha256_bytes(bytes);
    if bytes.contains(&0) {
        return Text {
            text: String::new(),
            hash: digest,
            encoding: "utf-8".to_string(),
            eol: "\n".to_string(),
            bom: false,
            readonly: Some(tr!("二进制文件，只读", "Binary file (read-only)")),
        };
    }

    let bom = bytes.starts_with(&UTF8_BOM);
    let body = if bom { &bytes[3..] } else { bytes };

    let (decoded, encoding, bad_encoding) = match std::str::from_utf8(body) {
        Ok(s) => (s.to_string(), "utf-8".to_string(), false),
        Err(_) if !bom => {
            let (cow, had_errors) = GBK.decode_without_bom_handling(body);
            if !had_errors {
                (cow.into_owned(), "gbk".to_string(), false)
            } else {
                (
                    String::from_utf8_lossy(body).into_owned(),
                    "utf-8".to_string(),
                    true,
                )
            }
        }
        Err(_) => (
            String::from_utf8_lossy(body).into_owned(),
            "utf-8".to_string(),
            true,
        ),
    };

    let (eol, mixed_eol) = detect_eol(&decoded);
    let readonly = if bad_encoding {
        Some(tr!(
            "文件编码既不是 UTF-8 也不是 GBK，只读",
            "Encoding is neither UTF-8 nor GBK (read-only)"
        ))
    } else if mixed_eol {
        Some(tr!(
            "文件混用了换行符（LF/CRLF/CR），只读",
            "Mixed line endings LF/CRLF/CR (read-only)"
        ))
    } else {
        None
    };

    Text {
        text: normalize_to_lf(&decoded),
        hash: digest,
        encoding,
        eol,
        bom,
        readonly,
    }
}

fn encode_file_bytes(content: &str, encoding: &str, bom: bool) -> Result<Vec<u8>, String> {
    match encoding {
        "gbk" => {
            let (cow, _, had_errors) = GBK.encode(content);
            if had_errors {
                return Err(tr!(
                    "内容包含 GBK 无法表示的字符，已拒绝保存",
                    "Text contains characters that GBK cannot encode; save cancelled"
                ));
            }
            Ok(cow.into_owned())
        }
        _ => {
            let mut out = Vec::with_capacity(content.len() + if bom { 3 } else { 0 });
            if bom {
                out.extend_from_slice(&UTF8_BOM);
            }
            out.extend_from_slice(content.as_bytes());
            Ok(out)
        }
    }
}

/// 按 UTF-8 优先、GBK 回退解码字节，尽量零拷贝。
pub(crate) fn decode_text_cow(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    let body = bytes.strip_prefix(&UTF8_BOM).unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(body) {
        return std::borrow::Cow::Borrowed(s);
    }
    let (cow, had_errors) = GBK.decode_without_bom_handling(body);
    if !had_errors {
        cow
    } else {
        String::from_utf8_lossy(body)
    }
}

/// 供 `diff` 复用：按 UTF-8 优先、GBK 回退解码字节并统一换行。
pub fn decode_for_diff(bytes: &[u8]) -> String {
    normalize_to_lf(&decode_text_cow(bytes))
}

fn detect_eol(s: &str) -> (String, bool) {
    let bytes = s.as_bytes();
    let mut crlf = 0usize;
    let mut lf = 0usize;
    let mut cr = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    crlf += 1;
                    i += 2;
                } else {
                    cr += 1;
                    i += 1;
                }
            }
            b'\n' => {
                lf += 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    let mixed = (crlf > 0 && lf > 0) || cr > 0;
    let eol = if crlf > 0 && !mixed { "\r\n" } else { "\n" };
    (eol.to_string(), mixed)
}

pub fn normalize_to_lf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}
