//! vibec-canvas：读取画布 `.vibec/canvas.json`、把步骤锚点对到源码行号、独立比对两个 Git 提交。

mod git;
mod load;
mod outside;
mod path;
mod review;
mod scan;

pub use outside::{outside, OutFile, OutFn, OutHunk, OutUser, OutValue, Outside, OutsideNote};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use vibec_lang::tr;

#[derive(Clone, Debug)]
pub enum Tree {
    Dir(PathBuf),
    Rev { repo: PathBuf, rev: String },
}

#[derive(Clone, Debug)]
pub struct Loaded {
    pub graph: Value,
    pub problems: Vec<Problem>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub func: String,
    pub step: String,
    pub text: String,
}

impl Tree {
    /// 读取树中的文件，不存在返回 `Ok(None)`，换行统一为 `\n`。
    pub fn read(&self, path: &str) -> Result<Option<String>, String> {
        let rel = path::validate_rel_path(path)?;
        match self {
            Tree::Dir(root) => {
                let full = path::resolve_safe_dir_file(root, &rel)?;
                let meta = match std::fs::symlink_metadata(&full) {
                    Ok(m) => m,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => {
                        return Err(tr!(
                            "读取文件信息失败（{rel}）：{e}",
                            "Could not read file info for {rel}: {e}"
                        ));
                    }
                };
                if meta.is_dir() {
                    return Ok(None);
                }
                let bytes = match std::fs::read(&full) {
                    Ok(b) => b,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => {
                        return Err(tr!(
                            "读取文件失败（{rel}）：{e}",
                            "Could not read {rel}: {e}"
                        ));
                    }
                };
                Ok(Some(scan::decode_text(&bytes)))
            }
            Tree::Rev { repo, rev } => {
                if rev.is_empty() || rev.starts_with('-') {
                    return Err(tr!("无效的版本标识：{rev}", "Invalid revision: {rev}"));
                }
                let query = format!("{rev}:{rel}");
                let mut map = git::cat_file_batch(repo, std::slice::from_ref(&query))?;
                match map.remove(&query).flatten() {
                    Some(bytes) => Ok(Some(scan::decode_text(&bytes))),
                    None => Ok(None),
                }
            }
        }
    }
}

pub fn load(tree: &Tree) -> Result<Loaded, String> {
    load::load(tree)
}

pub fn review(repo: &Path, base: &str, head: &str) -> Result<Value, String> {
    review::review(repo, base, head)
}
