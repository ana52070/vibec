//! 源码文本的编码检测与文件读写。
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Enc {
    #[default]
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "utf-8-bom")]
    Utf8Bom,
    #[serde(rename = "gbk")]
    Gbk,
}

impl std::str::FromStr for Enc {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "utf-8" => Ok(Self::Utf8),
            "utf-8-bom" => Ok(Self::Utf8Bom),
            "gbk" => Ok(Self::Gbk),
            _ => bail!("不支持的编码：{s}，请选择 utf-8、utf-8-bom 或 gbk"),
        }
    }
}

pub fn decode(bytes: &[u8]) -> (String, Enc) {
    let enc = if bytes.starts_with(b"\xef\xbb\xbf") { Enc::Utf8Bom }
        else if std::str::from_utf8(bytes).is_ok() { Enc::Utf8 }
        else { Enc::Gbk };
    (decode_as(bytes, enc), enc)
}

pub fn decode_as(bytes: &[u8], enc: Enc) -> String {
    match enc {
        Enc::Utf8 | Enc::Utf8Bom => String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).into_owned(),
        Enc::Gbk => encoding_rs::GBK.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

pub fn encode(text: &str, enc: Enc) -> Result<Vec<u8>> {
    match enc {
        Enc::Utf8 => Ok(text.as_bytes().to_vec()),
        Enc::Utf8Bom => Ok([b"\xef\xbb\xbf".as_slice(), text.as_bytes()].concat()),
        Enc::Gbk => {
            let (bytes, _, errors) = encoding_rs::GBK.encode(text);
            if errors { bail!("文本包含 GBK 无法编码的字符，请改用 UTF-8 保存"); }
            Ok(bytes.into_owned())
        }
    }
}

#[derive(Debug, Serialize)]
pub struct FileMeta {
    pub text: String,
    pub mtime: u64,
    pub encoding: Enc,
}

/// 编辑读写只允许工程内的现有文件，校验真实路径以阻止符号链接越界。
fn editor_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let base = root.canonicalize()?;
    if Path::new(rel).is_absolute() { bail!("路径越界"); }
    let p = base.join(rel).canonicalize()?;
    if !p.starts_with(&base) || !p.is_file() { bail!("路径越界"); }
    Ok(p)
}
fn file_mtime(p: &Path) -> Result<u64> {
    Ok(std::fs::metadata(p)?.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_millis() as u64)
}

pub fn read_file(root: &Path, rel: &str, encoding: Option<Enc>) -> Result<FileMeta> {
    let p = editor_path(root, rel)?;
    let mtime = file_mtime(&p)?;
    let bytes = std::fs::read(&p)?;
    let (text, encoding) = match encoding {
        Some(enc) => (decode_as(&bytes, enc), enc),
        None => decode(&bytes),
    };
    if file_mtime(&p)? != mtime { bail!("文件正在变化，请重试"); }
    Ok(FileMeta { text, mtime, encoding })
}

pub fn write_file(root: &Path, rel: &str, text: &str, encoding: Enc, expected_mtime: Option<u64>) -> Result<u64> {
    let p = editor_path(root, rel)?;
    // 先完成编码，失败时不打开写入目标。
    let bytes = encode(text, encoding)?;
    if let Some(expected) = expected_mtime { if file_mtime(&p)? != expected { bail!("CONFLICT"); } }
    std::fs::write(&p, bytes)?;
    file_mtime(&p)
}
