use crate::{git, path, text};
use serde::{Deserialize, Serialize};
use std::path::Path;
use vibec_lang::tr;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GitUser {
    pub name: String,
    pub email: String,
    pub local: bool,
}

pub fn head_text(root: &Path, rel_raw: &str) -> Result<Option<String>, String> {
    path::ensure_dir(root)?;
    let rel = path::validate_safe_rel_path(rel_raw)?;
    if path::is_git_meta_path(&rel) {
        return Err(tr!(
            "不允许读取 .git 目录内容：{rel}",
            "Reading files inside .git is not allowed: {rel}"
        ));
    }
    let _ = path::resolve_safe_dir_file(root, &rel)?;

    if git::rev_parse_git_dirs(root)?.is_none() || !git::has_head(root) {
        return Ok(None);
    }
    let spec = format!("HEAD:{rel}");
    let kind_out = git::run_git(root, &["cat-file", "-t", &spec])?;
    if !kind_out.status.success() {
        return Ok(None);
    }
    if String::from_utf8_lossy(&kind_out.stdout).trim() != "blob" {
        return Ok(None);
    }
    let blob_out = git::run_git(root, &["cat-file", "blob", &spec])?;
    if !blob_out.status.success() || blob_out.stdout.contains(&0) {
        return Ok(None);
    }
    Ok(Some(text::decode_for_diff(&blob_out.stdout)))
}

pub fn git_user(root: &Path) -> Result<GitUser, String> {
    path::ensure_dir(root)?;
    let name = git_config_get(root, &["config", "--get", "user.name"])?.unwrap_or_default();
    let email = git_config_get(root, &["config", "--get", "user.email"])?.unwrap_or_default();
    let local = if git::rev_parse_git_dirs(root)?.is_some() {
        let ln = git_config_get(root, &["config", "--local", "--get", "user.name"])?;
        let le = git_config_get(root, &["config", "--local", "--get", "user.email"])?;
        ln.is_some() || le.is_some()
    } else {
        false
    };
    Ok(GitUser { name, email, local })
}

pub fn set_git_user(root: &Path, name: &str, email: &str) -> Result<GitUser, String> {
    path::ensure_dir(root)?;
    if git::rev_parse_git_dirs(root)?.is_none() {
        return Err(tr!(
            "当前目录不是 Git 仓库，无法设置提交身份",
            "This folder is not a Git repository, so Git identity cannot be set here"
        ));
    }
    if name.contains(['\n', '\r', '\0']) || email.contains(['\n', '\r', '\0']) {
        return Err(tr!(
            "用户名和邮箱不能包含换行符或空字符",
            "User name and email cannot contain newlines or null characters"
        ));
    }
    let name_t = name.trim();
    let email_t = email.trim();
    if name_t.is_empty() && email_t.is_empty() {
        git_config_unset_local(root, "user.name")?;
        git_config_unset_local(root, "user.email")?;
    } else if name_t.is_empty() || email_t.is_empty() {
        return Err(tr!(
            "用户名和邮箱必须同时填写，或同时留空以取消本仓库单独设置",
            "Fill in both name and email, or leave both blank to clear the repository override"
        ));
    } else {
        let out_n = git::run_git(
            root,
            &[
                "config",
                "--local",
                "--replace-all",
                "--",
                "user.name",
                name_t,
            ],
        )?;
        if !out_n.status.success() {
            let err = git::git_stderr(&out_n);
            return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
                tr!(
                    "设置本仓库 user.name 失败：{err}",
                    "Could not set local user.name: {err}"
                )
            }));
        }
        let out_e = git::run_git(
            root,
            &[
                "config",
                "--local",
                "--replace-all",
                "--",
                "user.email",
                email_t,
            ],
        )?;
        if !out_e.status.success() {
            let err = git::git_stderr(&out_e);
            return Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
                tr!(
                    "设置本仓库 user.email 失败：{err}",
                    "Could not set local user.email: {err}"
                )
            }));
        }
    }
    git_user(root)
}

fn git_config_get(root: &Path, args: &[&str]) -> Result<Option<String>, String> {
    let out = git::run_git(root, args)?;
    match out.status.code() {
        Some(0) => {
            let s = String::from_utf8_lossy(&out.stdout);
            Ok(Some(s.trim_end_matches(['\r', '\n']).to_string()))
        }
        Some(1) => Ok(None),
        _ => {
            let err = git::git_stderr(&out);
            Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
                tr!(
                    "读取 git 配置失败：{err}",
                    "Could not read Git config: {err}"
                )
            }))
        }
    }
}

fn git_config_unset_local(root: &Path, key: &str) -> Result<(), String> {
    let out = git::run_git(root, &["config", "--local", "--unset-all", "--", key])?;
    match out.status.code() {
        Some(0) | Some(5) => Ok(()),
        _ => {
            let err = git::git_stderr(&out);
            Err(git::classify_git_err(root, &err).unwrap_or_else(|| {
                tr!(
                    "取消本仓库 {key} 设置失败：{err}",
                    "Could not clear local {key}: {err}"
                )
            }))
        }
    }
}
