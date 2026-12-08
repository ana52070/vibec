//! 初始提交的只读预览与确认入口。忽略规则表可按语言扩展。
use super::*;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitFile {
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitPreview {
    pub fingerprint: String,
    pub warnings: Vec<String>,
    pub gitignore: String,
    pub appended: bool,
    pub files: u64,
    pub bytes: u64,
    pub largest: Vec<InitFile>,
    #[serde(skip)]
    entries: BTreeMap<String, u64>,
}

struct RuleSet {
    markers: &'static [&'static str],
    extensions: &'static [&'static str],
    rules: &'static [&'static str],
}
const COMMON: &[&str] = &[
    ".vs/",
    ".vscode/",
    ".idea/",
    "*.log",
    "Thumbs.db",
    ".DS_Store",
    ".vibec/symbols-cache-v1.json",
    ".vibec/layout.json",
    // 非 git 时期写在工作区的旧规则文件；进仓库后改放 .git/vibec/，不应提交
    ".vibec/SKILL.md",
];
const RULES: &[RuleSet] = &[
    RuleSet {
        markers: &["CMakeLists.txt", "Makefile", "platformio.ini"],
        extensions: &[
            "c", "h", "cpp", "cc", "cxx", "hpp", "ino", "uvprojx", "uvproj", "ewp", "s", "asm",
        ],
        rules: &[
            "build/",
            "Debug/",
            "Release/",
            "out/",
            "cmake-build-*/",
            "*.o",
            "*.obj",
            "*.elf",
            "*.hex",
            "*.bin",
            "*.map",
            "*.axf",
            "*.lst",
            "*.d",
            "Objects/",
            "Listings/",
            "*.uvguix.*",
            "*.bak",
        ],
    },
    RuleSet {
        markers: &["package.json", "node_modules"],
        extensions: &["js", "jsx", "ts", "tsx", "mjs", "vue", "svelte"],
        rules: &["node_modules/", "dist/"],
    },
    RuleSet {
        markers: &["pyproject.toml", "requirements.txt", "setup.py", "Pipfile"],
        extensions: &["py", "pyw"],
        rules: &["__pycache__/", ".venv/", "venv/", "*.pyc"],
    },
    RuleSet {
        markers: &["Cargo.toml"],
        extensions: &["rs"],
        rules: &["target/"],
    },
    RuleSet {
        markers: &["pom.xml", "build.gradle", "build.gradle.kts"],
        extensions: &["java", "kt"],
        rules: &["target/", "build/", ".gradle/", "*.class"],
    },
    RuleSet {
        markers: &[],
        extensions: &["csproj", "fsproj", "vbproj", "sln"],
        rules: &["bin/", "obj/"],
    },
    RuleSet {
        markers: &["go.mod"],
        extensions: &["go"],
        rules: &["vendor/"],
    },
    RuleSet {
        markers: &["Gemfile"],
        extensions: &["rb"],
        rules: &[".bundle/", "vendor/bundle/"],
    },
    RuleSet {
        markers: &["composer.json"],
        extensions: &["php"],
        rules: &["vendor/"],
    },
    RuleSet {
        markers: &["pubspec.yaml"],
        extensions: &["dart"],
        rules: &[".dart_tool/", "build/"],
    },
    RuleSet {
        markers: &["Package.swift"],
        extensions: &["swift"],
        rules: &[".build/", "DerivedData/"],
    },
];

fn suggested_ignore(root: &Path, existing: &str) -> Result<String> {
    let mut names = HashSet::new();
    for entry in fs::read_dir(root)? {
        names.insert(entry?.file_name().to_string_lossy().into_owned());
    }
    let mut extensions = HashSet::new();
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0
                || ![
                    ".git",
                    "node_modules",
                    "target",
                    "build",
                    ".venv",
                    "venv",
                    ".vs",
                    ".idea",
                    ".gradle",
                ]
                .contains(&e.file_name().to_string_lossy().as_ref())
        })
    {
        let entry = entry?;
        names.insert(entry.file_name().to_string_lossy().into_owned());
        if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
            extensions.insert(ext.to_ascii_lowercase());
        }
    }
    let mut rules = COMMON.to_vec();
    for group in RULES {
        if group.markers.iter().any(|m| names.contains(*m))
            || group.extensions.iter().any(|e| extensions.contains(*e))
        {
            rules.extend_from_slice(group.rules);
        }
    }
    let mut seen: HashSet<String> = existing
        .strip_prefix('\u{feff}')
        .unwrap_or(existing)
        .lines()
        .map(|s| s.trim().to_owned())
        .collect();
    let mut text = existing.to_owned();
    for rule in rules {
        if seen.insert(rule.to_owned()) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(rule);
            text.push('\n');
        }
    }
    Ok(text)
}

// 避免将父仓库或已存在历史的工程当作待初始化工程。
fn check_root(root: &Path) -> Result<bool> {
    if !root.is_dir() {
        bail!("工程目录不存在");
    }
    if is_repo(root) {
        let top = git_s(root, &["rev-parse", "--show-toplevel"])?;
        if fs::canonicalize(top)? != fs::canonicalize(root)? {
            bail!("工程位于其他 Git 仓库内，请打开仓库根目录");
        }
        if git(root, &["rev-parse", "--verify", "HEAD"]).is_ok()
            || !git_s(root, &["rev-list", "--all", "--max-count=1"])?.is_empty()
        {
            bail!("仓库已有提交，请刷新循环状态；初始化仅用于无提交工程");
        }
        Ok(true)
    } else {
        if root.join(".git").exists() {
            bail!("已有 .git，但 Git 无法读取，请先修复仓库");
        }
        Ok(false)
    }
}

fn read_ignore(root: &Path) -> Result<Option<String>> {
    let path = root.join(".gitignore");
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
            bail!(".gitignore 必须是普通文件")
        }
        Ok(_) => Ok(Some(
            fs::read_to_string(path).context("读取 .gitignore 失败，需要 UTF-8 文本")?,
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn matcher(root: &Path, text: &str, ignore_case: bool) -> Result<Gitignore> {
    let mut builder = GitignoreBuilder::new(root);
    builder.case_insensitive(ignore_case)?;
    for line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
        builder.add_line(None, line)?;
    }
    Ok(builder.build()?)
}

struct Scan {
    files: u64,
    bytes: u64,
    largest: Vec<InitFile>,
    tracked: HashSet<String>,
    ignore_case: bool,
    entries: BTreeMap<String, u64>,
    warnings: Vec<String>,
}
fn ignored(matchers: &[Gitignore], path: &Path, is_dir: bool) -> bool {
    matchers
        .iter()
        .rev()
        .find_map(|m| {
            let matched = m.matched(path, is_dir);
            if matched.is_none() {
                None
            } else {
                Some(matched.is_ignore())
            }
        })
        .unwrap_or(false)
}
impl Scan {
    fn add(&mut self, path: String, size: u64) {
        self.entries.insert(path.clone(), size);
        self.files += 1;
        self.bytes += size;
        self.largest.push(InitFile { path, size });
        self.largest
            .sort_by(|a, b| b.size.cmp(&a.size).then(a.path.cmp(&b.path)));
        self.largest.truncate(10);
    }
    fn walk(
        &mut self,
        root: &Path,
        dir: &Path,
        matchers: &mut Vec<Gitignore>,
        draft: &str,
        parent_ignored: bool,
    ) -> Result<()> {
        let old_len = matchers.len();
        if dir != root && dir.join(".gitignore").is_file() {
            matchers.push(matcher(
                dir,
                &fs::read_to_string(dir.join(".gitignore"))?,
                self.ignore_case,
            )?);
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_name().eq_ignore_ascii_case(".git") {
                continue;
            }
            let meta = fs::symlink_metadata(&path)?;
            let rel = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            let tracked = self.tracked.contains(&rel)
                || (meta.is_dir()
                    && self
                        .tracked
                        .iter()
                        .any(|p| p.starts_with(&format!("{rel}/"))));
            let ignored = parent_ignored || ignored(matchers, &path, meta.is_dir());
            if ignored && !tracked {
                continue;
            }
            if meta.is_dir() {
                if path.join(".git").exists() {
                    self.warnings.push(format!(
                        "发现嵌套 Git 仓库 {rel}，请在 .gitignore 中排除或整理后重新计算"
                    ));
                    continue;
                }
                self.walk(root, &path, matchers, draft, ignored)?;
            } else if meta.is_file() || meta.file_type().is_symlink() {
                let size = if rel == ".gitignore" {
                    draft.len() as u64
                } else if meta.file_type().is_symlink() {
                    fs::read_link(&path)?.as_os_str().len() as u64
                } else {
                    meta.len()
                };
                self.add(rel, size);
            }
        }
        matchers.truncate(old_len);
        Ok(())
    }
}

/// 草稿为 None 时按工程特征补充默认规则；Some 时完全按用户草稿重新计算。
/// 不创建 .git、不改 .gitignore、不触碰真实 index。
pub fn init_preview(root: &Path, gitignore_text: Option<&str>) -> Result<InitPreview> {
    let root = fs::canonicalize(root)?;
    let repo = check_root(&root)?;
    let existing = read_ignore(&root)?;
    let ignore_case = if repo {
        git_s(&root, &["config", "--bool", "core.ignorecase"])
            .map(|s| s == "true")
            .unwrap_or(false)
    } else {
        cfg!(windows)
    };
    let draft = match gitignore_text {
        Some(text) => text.to_owned(),
        None => suggested_ignore(&root, existing.as_deref().unwrap_or_default())?,
    };
    let mut matchers = vec![];
    // 与 git add 一致：全局排除 < 仓库 exclude < 根规则 < 子目录规则。
    if let Ok(global) = git_s(&root, &["config", "--path", "core.excludesfile"]) {
        if Path::new(&global).is_file() {
            matchers.push(matcher(&root, &fs::read_to_string(global)?, ignore_case)?);
        }
    } else if let Some(home) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    {
        let global = home.join("git/ignore");
        if global.is_file() {
            matchers.push(matcher(&root, &fs::read_to_string(global)?, ignore_case)?);
        }
    }
    let mut tracked = HashSet::new();
    if repo {
        let exclude = PathBuf::from(git_s(
            &root,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-path",
                "info/exclude",
            ],
        )?);
        if exclude.is_file() {
            matchers.push(matcher(&root, &fs::read_to_string(exclude)?, ignore_case)?);
        }
        for rel in git(&root, &["ls-files", "-z"])?
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
        {
            tracked.insert(String::from_utf8(rel.to_vec())?);
        }
    }
    matchers.push(matcher(&root, &draft, ignore_case)?);
    let mut scan = Scan {
        files: 0,
        bytes: 0,
        largest: vec![],
        tracked,
        ignore_case,
        entries: BTreeMap::new(),
        warnings: vec![],
    };
    scan.walk(&root, &root, &mut matchers, &draft, false)?;
    if existing.is_none() && !ignored(&matchers, &root.join(".gitignore"), false) {
        scan.add(".gitignore".into(), draft.len() as u64);
    }
    Ok(InitPreview {
        fingerprint: Sha256::digest(serde_json::to_vec(&(
            &existing,
            &draft,
            &scan.entries,
            &scan.warnings,
        ))?)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect(),
        warnings: scan.warnings,
        gitignore: draft,
        appended: existing.is_some(),
        files: scan.files,
        bytes: scan.bytes,
        largest: scan.largest,
        entries: scan.entries,
    })
}

pub fn init_repo(root: &Path, gitignore_text: &str, message: &str) -> Result<FlowState> {
    let preview = init_preview(root, Some(gitignore_text))?;
    init_repo_checked(root, gitignore_text, message, &preview.fingerprint)
}

struct ScratchFile(PathBuf);
impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// 确认入口：快照包含原 .gitignore、草稿、文件路径和大小。
pub fn init_repo_checked(
    root: &Path,
    gitignore_text: &str,
    message: &str,
    fingerprint: &str,
) -> Result<FlowState> {
    if message.trim().is_empty() {
        bail!("提交说明不能为空");
    }
    let root = fs::canonicalize(root)?;
    // 提交前再次校验，拒绝对已有提交的仓库执行 add/commit。
    let repo = check_root(&root)?;
    let validate = || -> Result<InitPreview> {
        let preview = init_preview(&root, Some(gitignore_text))?;
        if preview.fingerprint != fingerprint {
            bail!("工程文件或 .gitignore 已变化，请重新计算并确认预览");
        }
        if !preview.warnings.is_empty() {
            bail!("{}", preview.warnings.join("；"));
        }
        Ok(preview)
    };
    validate()?;
    if !repo {
        git(&root, &["init", "-b", "main"])?;
    }
    let _lock = StoreLock::acquire(&root)?;
    check_root(&root)?;
    let index = PathBuf::from(git_s(
        &root,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    )?);
    let lock_path = index.with_file_name(format!(
        "{}.lock",
        index
            .file_name()
            .context("暂存区路径无效")?
            .to_string_lossy()
    ));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .context("Git 暂存区正在使用，请稍后重试")?;
    let index_lock = ScratchFile(lock_path);
    let preview = validate()?;
    let temporary = ScratchFile(index.with_file_name(format!("vibec-init-index-{}", unique())));
    let _temporary_lock = ScratchFile(temporary.0.with_file_name(format!(
        "{}.lock",
        temporary.0.file_name().unwrap().to_string_lossy()
    )));
    if index.exists() {
        fs::copy(&index, &temporary.0)?;
    }
    // 未出生分支没有历史，直接确定初始提交的目标引用。
    git(&root, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
    atomic_write(&root.join(".gitignore"), gitignore_text.as_bytes())?;
    let out = git_command(&root, &["add", "-A"])
        .env("GIT_INDEX_FILE", &temporary.0)
        .output()?;
    if !out.status.success() {
        bail!(
            "暂存失败，原暂存区已保留：{}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let current = init_preview(&root, Some(gitignore_text))?;
    let staged = git_command(&root, &["ls-files", "-z"])
        .env("GIT_INDEX_FILE", &temporary.0)
        .output()?;
    if !staged.status.success() {
        bail!("无法读取待提交暂存区");
    }
    let staged_paths: HashSet<_> = staged
        .stdout
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    if current.entries != preview.entries
        || staged_paths != preview.entries.keys().cloned().collect()
    {
        bail!("暂存时工程文件发生变化，请重新计算并确认预览；原暂存区已保留");
    }
    let marked_message = format!("{message}\n\nVibec-Actor: vibec");
    let out = git_command(&root, &["commit", "--allow-empty", "-m", &marked_message])
        .env("GIT_INDEX_FILE", &temporary.0)
        .envs(ident_env(&root))
        .output()?;
    if !out.status.success() {
        bail!(
            "初始提交失败，工程文件已保留，可修正后重试：{}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    fs::copy(&temporary.0, &index_lock.0)?;
    fs::rename(&index_lock.0, &index)
        .context("初始提交已创建，但暂存区同步失败，请刷新 Git 状态")?;
    // 进入仓库后 SKILL.md 改放 .git/vibec/，立刻补齐，提示词里的路径才读得到
    let _ = crate::store::ensure_skill(&root);
    build_state(&root)
}
