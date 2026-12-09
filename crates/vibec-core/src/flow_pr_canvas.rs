use super::{StoreLock, git, git_command, load_pr, unique, validate_rel_path};
use crate::{Project, ProjectView, blocks::Block};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrCanvas {
    pub commit: String,
    pub project: ProjectView,
}

fn commit_for(root: &Path, id: &str, side: &str) -> Result<String> {
    let _lock = StoreLock::acquire(root)?;
    let pr = load_pr(root, id)?;
    let commit = match side {
        "before" => pr.base_commit,
        "after" => pr.head,
        _ => bail!("画布版本必须是 before 或 after"),
    };
    ensure!(
        matches!(commit.len(), 40 | 64) && commit.bytes().all(|b| b.is_ascii_hexdigit()),
        "PR 登记了无效的提交 ID"
    );
    Ok(commit)
}

struct SnapshotDir(PathBuf);

impl Drop for SnapshotDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn snapshot_path(rel: &str) -> bool {
    if matches!(
        rel,
        ".vibec/config.json" | ".vibec/annotations.json" | ".vibec/layout.json"
    ) {
        return true;
    }
    validate_rel_path(rel).is_ok()
        && rel.split('/').all(|part| {
            let device = part
                .split('.')
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_ascii_uppercase();
            !part.ends_with(['.', ' '])
                && !part.contains(['<', '>', '"', '|', '?', '*'])
                && !part.chars().any(char::is_control)
                && !matches!(
                    device.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                )
                && !["COM", "LPT"].iter().any(|prefix| {
                    device.strip_prefix(prefix).is_some_and(|n| {
                        matches!(
                            n,
                            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                        )
                    })
                })
        })
        && Path::new(rel)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                crate::EXTS
                    .iter()
                    .any(|supported| ext.eq_ignore_ascii_case(supported))
            })
}

fn materialize(root: &Path, commit: &str, dir: &Path) -> Result<()> {
    let tree = git(root, &["ls-tree", "-r", "-z", "--long", commit])?;
    let mut child = git_command(root, &["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().context("Git 对象输入流不可用")?;
    let mut output = BufReader::new(child.stdout.take().context("Git 对象输出流不可用")?);
    let result = (|| -> Result<()> {
        for line in tree.split(|&b| b == 0).filter(|line| !line.is_empty()) {
            let line = std::str::from_utf8(line)?;
            let (header, rel) = line.split_once('\t').context("无效 Git 树条目")?;
            let mut fields = header.split_whitespace();
            if !matches!(fields.next(), Some("100644" | "100755"))
                || fields.next() != Some("blob")
                || !snapshot_path(rel)
            {
                continue;
            }
            let oid = fields.next().context("缺少 Git 对象 ID")?;
            let size: usize = fields.next().context("缺少 Git 对象大小")?.parse()?;
            if !rel.starts_with(".vibec/") && size > crate::MAX_FILE as usize {
                continue;
            }
            writeln!(input, "{oid}")?;
            let mut header = String::new();
            output.read_line(&mut header)?;
            ensure!(
                header.trim_end() == format!("{oid} blob {size}"),
                "Git 对象与树记录不一致"
            );
            let mut bytes = vec![0; size];
            output.read_exact(&mut bytes)?;
            let mut separator = [0];
            output.read_exact(&mut separator)?;
            ensure!(separator[0] == b'\n', "无效 Git 对象分隔符");
            let dest = dir.join(rel);
            fs::create_dir_all(dest.parent().context("缺少快照文件父目录")?)?;
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(dest)?
                .write_all(&bytes)?;
        }
        Ok(())
    })();
    drop(input);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    ensure!(status.success(), "读取 Git 提交快照失败");
    Ok(())
}

pub fn pr_canvas(root: &Path, id: &str, side: &str) -> Result<PrCanvas> {
    let commit = commit_for(root, id, side)?;
    let dir = std::env::temp_dir().join(format!("vibec-pr-canvas-{}", unique()));
    fs::create_dir(&dir)?;
    let snapshot = SnapshotDir(dir);
    materialize(root, &commit, &snapshot.0)?;
    let mut project = Project::open(&snapshot.0)?.view();
    project.root = root.to_string_lossy().replace('\\', "/");
    Ok(PrCanvas { commit, project })
}

pub fn pr_canvas_blocks(
    root: &Path,
    id: &str,
    side: &str,
    fn_id: &str,
    expected: &str,
) -> Result<Vec<Block>> {
    let commit = commit_for(root, id, side)?;
    ensure!(commit == expected, "PR 已更新，请刷新审查页");
    let (file, _) = fn_id.rsplit_once('#').context("无效函数 ID")?;
    validate_rel_path(file)?;
    let bytes = git(root, &["show", &format!("{commit}:./{file}")])?;
    let (source, _) = crate::text::decode(&bytes);
    let raw = crate::cpp::parse_file(file, &source).context("无法解析快照源码")?;
    let graph = crate::cpp::link("", vec![file.to_owned()], vec![raw]);
    let function = graph
        .functions
        .iter()
        .find(|f| f.id == fn_id)
        .context("快照中没有该函数")?;
    crate::blocks::function_blocks(&source, function).context("无法解析快照函数体")
}
