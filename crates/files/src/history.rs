//! Git 提交图、提交详情与区间提交列表。

use crate::{git, path, text, Changed, Detail, Node, Ref};
use std::collections::HashMap;
use std::path::Path;
use vibec_lang::tr;

pub fn graph(root: &Path, n: usize) -> Result<Vec<Node>, String> {
    if n == 0 {
        return Ok(Vec::new());
    }
    let mut state = collect_refs(root)?;
    if !state.has_any_ref && state.detached_head.is_none() {
        return Ok(Vec::new());
    }

    let limit = n.to_string();
    let mut args = vec![
        "log",
        "--date-order",
        "-n",
        &limit,
        "-z",
        "--format=tformat:%H%x00%h%x00%P%x00%s%x00%an%x00%at",
        "--branches",
        "--remotes",
        "--tags",
    ];
    if state.detached_head.is_some() {
        args.push("HEAD");
    }

    let out = git::run_git(root, &args)?;
    if !out.status.success() {
        let err = git::git_stderr(&out);
        return Err(tr!(
            "读取提交图失败：{err}",
            "Could not load commit graph: {err}"
        ));
    }
    Ok(parse_log_nodes(&out.stdout, Some(&mut state.refs_map)))
}

pub fn commits(root: &Path, base: &str, head: &str) -> Result<Vec<Node>, String> {
    git::validate_hash(base)?;
    git::validate_hash(head)?;
    let range = format!("{base}..{head}");
    let out = git::run_git(
        root,
        &[
            "log",
            "--date-order",
            "--reverse",
            "-z",
            "--format=tformat:%H%x00%h%x00%P%x00%s%x00%an%x00%at",
            &range,
            "--",
        ],
    )?;
    if !out.status.success() {
        let err = git::git_stderr(&out);
        return Err(tr!(
            "读取提交区间失败（{range}）：{err}",
            "Could not load commits for {range}: {err}"
        ));
    }
    Ok(parse_log_nodes(&out.stdout, None))
}

pub fn show(root: &Path, hash: &str) -> Result<Detail, String> {
    git::validate_hash(hash)?;
    let spec = format!("{hash}^{{commit}}");
    let out = git::run_git(
        root,
        &[
            "show",
            "-s",
            "--format=format:%H%x00%h%x00%P%x00%s%x00%an%x00%at%x00%b",
            &spec,
        ],
    )?;
    if !out.status.success() {
        let err = git::git_stderr(&out);
        return Err(tr!(
            "读取提交详情失败（{hash}）：{err}",
            "Could not load commit {hash}: {err}"
        ));
    }

    let mut fields = out.stdout.splitn(7, |&b| b == 0);
    let (
        Some(h),
        Some(short),
        Some(parents_b),
        Some(title),
        Some(author),
        Some(at_b),
        Some(body_b),
    ) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    )
    else {
        return Err(tr!(
            "解析提交详情失败：{hash}",
            "Could not parse commit details: {hash}"
        ));
    };

    let full_hash = String::from_utf8_lossy(h).trim().to_string();
    let short_hash = String::from_utf8_lossy(short).trim().to_string();
    let parents: Vec<String> = String::from_utf8_lossy(parents_b)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let title = String::from_utf8_lossy(title).into_owned();
    let author = String::from_utf8_lossy(author).into_owned();
    let at = parse_at_ms(at_b);
    let body = text::normalize_to_lf(&String::from_utf8_lossy(body_b))
        .trim_end_matches('\n')
        .to_string();

    let files = show_files(root, parents.first().map(String::as_str), &full_hash)?;
    Ok(Detail {
        hash: full_hash,
        short: short_hash,
        parents,
        title,
        body,
        author,
        at,
        files,
    })
}

fn show_files(
    root: &Path,
    first_parent: Option<&str>,
    full_hash: &str,
) -> Result<Vec<Changed>, String> {
    let (ns_out, num_out) = match first_parent {
        Some(p0) => (
            git::run_git(
                root,
                &[
                    "diff-tree",
                    "-r",
                    "-M",
                    "-z",
                    "--name-status",
                    p0,
                    full_hash,
                    "--",
                ],
            )?,
            git::run_git(
                root,
                &[
                    "diff-tree",
                    "-r",
                    "-M",
                    "-z",
                    "--numstat",
                    p0,
                    full_hash,
                    "--",
                ],
            )?,
        ),
        None => (
            git::run_git(
                root,
                &[
                    "diff-tree",
                    "--root",
                    "--no-commit-id",
                    "-r",
                    "-M",
                    "-z",
                    "--name-status",
                    full_hash,
                    "--",
                ],
            )?,
            git::run_git(
                root,
                &[
                    "diff-tree",
                    "--root",
                    "--no-commit-id",
                    "-r",
                    "-M",
                    "-z",
                    "--numstat",
                    full_hash,
                    "--",
                ],
            )?,
        ),
    };
    if !ns_out.status.success() {
        let err = git::git_stderr(&ns_out);
        return Err(tr!(
            "读取提交文件列表失败：{err}",
            "Could not load commit file list: {err}"
        ));
    }
    if !num_out.status.success() {
        let err = git::git_stderr(&num_out);
        return Err(tr!(
            "读取提交改动行数失败：{err}",
            "Could not load commit line counts: {err}"
        ));
    }

    let entries = git::parse_name_status_z(&ns_out.stdout);
    let numstat = git::parse_numstat_z(&num_out.stdout);
    let mut files = Vec::with_capacity(entries.len());
    for (rel, kind) in entries {
        let (add, cut) = numstat.get(&rel).copied().unwrap_or((0, 0));
        let vibec = path::is_vibec_path(&rel);
        files.push(Changed {
            path: rel,
            kind,
            add,
            cut,
            vibec,
        });
    }
    Ok(files)
}

struct RefState {
    refs_map: HashMap<String, Vec<Ref>>,
    has_any_ref: bool,
    detached_head: Option<String>,
}

fn collect_refs(root: &Path) -> Result<RefState, String> {
    let out = git::run_git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%09%(objecttype)%09%(objectname)%09%(*objecttype)%09%(*objectname)%09%(symref)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )?;
    if !out.status.success() {
        let err = git::git_stderr(&out);
        return Err(tr!(
            "读取分支与标签失败：{err}",
            "Could not load branches and tags: {err}"
        ));
    }

    let sym_out = git::run_git(root, &["symbolic-ref", "-q", "HEAD"])?;
    let (current_ref, detached_head) = if sym_out.status.success() {
        let name = String::from_utf8_lossy(&sym_out.stdout).trim().to_string();
        (if name.is_empty() { None } else { Some(name) }, None)
    } else {
        let head_out = git::run_git(root, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
        let hash = if head_out.status.success() {
            let h = String::from_utf8_lossy(&head_out.stdout).trim().to_string();
            if h.is_empty() {
                None
            } else {
                Some(h)
            }
        } else {
            None
        };
        (None, hash)
    };

    let mut refs_map: HashMap<String, Vec<Ref>> = HashMap::new();
    let mut has_any_ref = false;
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(6, '\t');
        let (
            Some(refname),
            Some(obj_type),
            Some(obj_name),
            Some(peeled_type),
            Some(peeled_name),
            Some(symref),
        ) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        )
        else {
            continue;
        };
        let commit_hash = if obj_type == "commit" {
            obj_name
        } else if obj_type == "tag" && peeled_type == "commit" {
            peeled_name
        } else {
            continue;
        };
        if commit_hash.is_empty() {
            continue;
        }

        let item = if let Some(name) = refname.strip_prefix("refs/heads/") {
            Ref {
                name: name.to_string(),
                kind: "branch".to_string(),
                current: current_ref.as_deref() == Some(refname),
            }
        } else if let Some(name) = refname.strip_prefix("refs/remotes/") {
            if !symref.is_empty() || name.ends_with("/HEAD") {
                continue;
            }
            Ref {
                name: name.to_string(),
                kind: "remote".to_string(),
                current: false,
            }
        } else if let Some(name) = refname.strip_prefix("refs/tags/") {
            Ref {
                name: name.to_string(),
                kind: "tag".to_string(),
                current: false,
            }
        } else {
            continue;
        };

        has_any_ref = true;
        refs_map
            .entry(commit_hash.to_string())
            .or_default()
            .push(item);
    }

    if let Some(ref h) = detached_head {
        refs_map.entry(h.clone()).or_default().push(Ref {
            name: "HEAD".to_string(),
            kind: "head".to_string(),
            current: true,
        });
    }

    for list in refs_map.values_mut() {
        list.sort_by(|a, b| {
            (!a.current, kind_rank(&a.kind), a.name.as_str()).cmp(&(
                !b.current,
                kind_rank(&b.kind),
                b.name.as_str(),
            ))
        });
    }

    Ok(RefState {
        refs_map,
        has_any_ref,
        detached_head,
    })
}

fn kind_rank(kind: &str) -> u8 {
    match kind {
        "head" => 0,
        "branch" => 1,
        "tag" => 2,
        "remote" => 3,
        _ => 4,
    }
}

fn parse_log_nodes(raw: &[u8], mut refs_map: Option<&mut HashMap<String, Vec<Ref>>>) -> Vec<Node> {
    let fields: Vec<&[u8]> = raw.split(|&b| b == 0).collect();
    let mut nodes = Vec::with_capacity(fields.len() / 6);
    for chunk in fields.as_chunks::<6>().0 {
        let hash = String::from_utf8_lossy(chunk[0]).into_owned();
        if hash.is_empty() {
            continue;
        }
        let short = String::from_utf8_lossy(chunk[1]).into_owned();
        let parents = String::from_utf8_lossy(chunk[2])
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let title = String::from_utf8_lossy(chunk[3]).into_owned();
        let author = String::from_utf8_lossy(chunk[4]).into_owned();
        let at = parse_at_ms(chunk[5]);
        let refs = refs_map
            .as_mut()
            .and_then(|m| m.remove(&hash))
            .unwrap_or_default();
        nodes.push(Node {
            hash,
            short,
            parents,
            title,
            author,
            at,
            refs,
        });
    }
    nodes
}

fn parse_at_ms(raw: &[u8]) -> i64 {
    String::from_utf8_lossy(raw)
        .trim()
        .parse::<i64>()
        .unwrap_or(0)
        .saturating_mul(1000)
}
