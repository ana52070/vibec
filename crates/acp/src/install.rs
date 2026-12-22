//! Agent 安装与卸载：支持 npx（npm install --prefix）、binary（zip / tar.gz / 裸 exe + SHA-256 校验）、uvx。

use crate::env_tools::{build_npm_install_command, find_node_22, find_npm_for_node, find_uv};
use crate::registry::{
    agents_dir, http_client, list_agents, load_registry, set_active_version, ChosenDist,
    InstallMeta, ValidRegistryAgent, INSTALL_META_FILE,
};
use crate::types::{Agent, Progress};
use crate::util::{
    is_symlink_or_reparse, make_temp_dir, safe_join_inside, sanitize_archive_rel_path,
    sanitize_rel_path, strip_verbatim, validate_https_url, validate_registry_id, write_atomic,
    TempDirGuard,
};
use flate2::read::GzDecoder;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tar::Archive;
use vibec_lang::tr;
use zip::ZipArchive;

pub const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_EXTRACT_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_EXTRACT_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_EXTRACT_FILES: usize = 20_000;

/// 并发安装锁守卫：Drop 时自动释放 `id`。
pub struct InstallGuard {
    set: Arc<Mutex<HashSet<String>>>,
    id: String,
}

impl InstallGuard {
    pub fn acquire(set: Arc<Mutex<HashSet<String>>>, id: &str) -> Result<Self, String> {
        let mut guard = set.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.insert(id.to_string()) {
            return Err(tr!(
                "{id} 正在安装中，请等这一步完成",
                "{id} is already being installed"
            ));
        }
        Ok(Self {
            set: set.clone(),
            id: id.to_string(),
        })
    }
}

impl Drop for InstallGuard {
    fn drop(&mut self) {
        let mut guard = self.set.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&self.id);
    }
}

/// 安装或更新官方清单中的 Agent。
pub fn install_agent(
    data_dir: &Path,
    installing: Arc<Mutex<HashSet<String>>>,
    in_use_dirs: &[PathBuf],
    id: &str,
    allow_network: bool,
    on_progress: impl Fn(Progress) + Send + Sync + 'static,
) -> Result<Agent, String> {
    validate_registry_id(id)?;
    let _guard = InstallGuard::acquire(installing, id)?;

    let (agents, _) = load_registry(data_dir, false, allow_network);
    let target = agents.into_iter().find(|a| a.id == id).ok_or_else(|| {
        tr!(
            "清单里找不到 Agent：{id}",
            "Agent not found in registry: {id}"
        )
    })?;

    let root = agents_dir(data_dir).join(&target.id);
    fs::create_dir_all(&root).map_err(|e| {
        tr!(
            "无法创建 Agent 安装目录：{e}",
            "Failed to create agent directory: {e}"
        )
    })?;

    let dest_dir = root.join(&target.version);
    if is_dir_in_use(&dest_dir, in_use_dirs) {
        return Err(tr!(
            "{id} 的当前版本（{ver}）正在对话中使用，请先关闭相关对话后再重新安装",
            "{id} ({ver}) is currently in use by an active chat",
            ver = target.version
        ));
    }

    let stage = make_temp_dir(&root, ".tmp-install")?;
    let stage_guard = TempDirGuard::new(stage.clone());

    let meta = match &target.dist {
        ChosenDist::Binary {
            archive,
            cmd,
            sha256,
            args,
            env,
        } => install_binary(
            &target,
            archive,
            cmd,
            sha256.as_deref(),
            args,
            env,
            &stage,
            &on_progress,
        )?,
        ChosenDist::Npx { package, args, env } => {
            install_npx(&target, package, args, env, &stage, &on_progress)?
        }
        ChosenDist::Uvx { package, args, env } => {
            install_uvx(&target, package, args, env, &on_progress)?
        }
    };

    let meta_bytes = serde_json::to_vec_pretty(&meta).map_err(|e| {
        tr!(
            "序列化安装信息失败：{e}",
            "Failed to serialize install meta: {e}"
        )
    })?;
    write_atomic(&stage.join(INSTALL_META_FILE), &meta_bytes)?;

    // 同盘原子换入目标版本目录；若已有同版本目录先备份再替换
    let mut backup: Option<PathBuf> = None;
    if dest_dir.exists() || fs::symlink_metadata(&dest_dir).is_ok() {
        let bak_meta = fs::symlink_metadata(&dest_dir)
            .map_err(|e| tr!("检查旧目录失败：{e}", "Failed to inspect existing dir: {e}"))?;
        if is_symlink_or_reparse(&bak_meta) {
            return Err(tr!(
                "目标安装目录是符号链接或联接，拒绝覆盖",
                "Target install directory is a symlink or junction"
            ));
        }
        let bak = make_temp_dir(&root, ".bak")?;
        let _ = fs::remove_dir_all(&bak);
        fs::rename(&dest_dir, &bak)
            .map_err(|e| tr!("备份旧版本失败：{e}", "Failed to back up old version: {e}"))?;
        backup = Some(bak);
    }

    if let Err(e) = fs::rename(&stage, &dest_dir) {
        if let Some(bak) = backup {
            let _ = fs::rename(&bak, &dest_dir);
        }
        return Err(tr!(
            "切换新版本目录失败，已恢复旧版本：{e}",
            "Failed to swap in new version; restored previous version: {e}"
        ));
    }
    let _ = stage_guard.defuse();

    if let Err(e) = set_active_version(data_dir, &target.id, Some(target.version.clone())) {
        let _ = fs::remove_dir_all(&dest_dir);
        if let Some(bak) = backup {
            let _ = fs::rename(&bak, &dest_dir);
        }
        return Err(e);
    }

    if let Some(bak) = backup {
        let _ = fs::remove_dir_all(&bak);
    }

    // 清理旧版本，跳过正在使用的目录
    cleanup_old_versions(&root, &target.version, in_use_dirs);

    on_progress(Progress {
        step: "done".to_string(),
        text: tr!(
            "{name} {ver} 已安装",
            "{name} {ver} installed",
            name = target.name,
            ver = target.version
        ),
        done: 1,
        total: 1,
    });

    list_agents(data_dir, false, false)
        .into_iter()
        .find(|a| a.id == target.id)
        .ok_or_else(|| {
            tr!(
                "安装完成但读取条目失败",
                "Installed, but failed to reload entry"
            )
        })
}

/// 卸载托管安装的 Agent；正在使用或正在安装时拒绝。
pub fn uninstall_agent(
    data_dir: &Path,
    installing: &Arc<Mutex<HashSet<String>>>,
    in_use_dirs: &[PathBuf],
    id: &str,
) -> Result<(), String> {
    validate_registry_id(id)?;
    if installing
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(id)
    {
        return Err(tr!(
            "{id} 正在安装中，无法卸载",
            "{id} is currently installing and cannot be uninstalled"
        ));
    }

    let root = agents_dir(data_dir).join(id);
    if root.exists() {
        let meta = fs::symlink_metadata(&root).map_err(|e| {
            tr!(
                "无法检查安装目录：{e}",
                "Failed to inspect install dir: {e}"
            )
        })?;
        if is_symlink_or_reparse(&meta) {
            return Err(tr!(
                "安装目录是符号链接或联接，拒绝删除",
                "Install directory is a symlink or junction; refusing to delete"
            ));
        }
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                if is_dir_in_use(&entry.path(), in_use_dirs) {
                    return Err(tr!(
                        "{id} 正在对话中使用，请先停止相关对话再卸载",
                        "{id} is currently in use; stop active chats before uninstalling"
                    ));
                }
            }
        }
        let canon_base = fs::canonicalize(agents_dir(data_dir))
            .map_err(|e| tr!("解析目录失败：{e}", "Failed to canonicalize root: {e}"))?;
        let canon_target = fs::canonicalize(&root)
            .map_err(|e| tr!("解析目录失败：{e}", "Failed to canonicalize target: {e}"))?;
        if canon_target.parent() != Some(canon_base.as_path()) {
            return Err(tr!(
                "目标路径不在 agents 目录内，拒绝删除",
                "Target path is outside agents directory; refusing to delete"
            ));
        }
        fs::remove_dir_all(&root).map_err(|e| {
            tr!(
                "删除 Agent 文件失败（可能被其他程序占用）：{e}",
                "Failed to remove agent files: {e}"
            )
        })?;
    }

    set_active_version(data_dir, id, None)
}

#[allow(clippy::too_many_arguments)]
fn install_binary(
    target: &ValidRegistryAgent,
    archive_url: &str,
    cmd_rel: &str,
    expected_sha256: Option<&str>,
    args: &[String],
    env: &[(String, String)],
    stage: &Path,
    on_progress: &(impl Fn(Progress) + Send + Sync),
) -> Result<InstallMeta, String> {
    let url = validate_https_url(archive_url)?;
    let _ = sanitize_rel_path(cmd_rel)?;

    let dl_file = stage.join(".download.part");
    let client = http_client(Duration::from_secs(300))?;
    let mut resp = client
        .get(url.clone())
        .send()
        .map_err(|e| tr!("下载失败：{e}", "Download failed: {e}"))?;
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        return Err(tr!(
            "下载服务器返回错误状态：{code}",
            "Download server returned HTTP {code}"
        ));
    }
    let total = resp.content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD_BYTES {
        return Err(tr!(
            "安装包体积超过 512 MB 上限",
            "Download exceeds 512 MB limit"
        ));
    }

    let mut file = File::create(&dl_file).map_err(|e| {
        tr!(
            "创建下载临时文件失败：{e}",
            "Failed to create temp file: {e}"
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut done: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| tr!("下载中断：{e}", "Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        done = done.saturating_add(n as u64);
        if done > MAX_DOWNLOAD_BYTES {
            return Err(tr!(
                "安装包体积超过 512 MB 上限",
                "Download exceeds 512 MB limit"
            ));
        }
        file.write_all(&buf[..n])
            .map_err(|e| tr!("写入临时文件失败：{e}", "Failed to write temp file: {e}"))?;
        hasher.update(&buf[..n]);
        if last_emit.elapsed() >= Duration::from_millis(120) {
            on_progress(Progress {
                step: "download".to_string(),
                text: tr!(
                    "正在下载 {name}…",
                    "Downloading {name}…",
                    name = target.name
                ),
                done,
                total,
            });
            last_emit = Instant::now();
        }
    }
    drop(file);
    on_progress(Progress {
        step: "download".to_string(),
        text: tr!(
            "下载完成：{name}",
            "Download complete: {name}",
            name = target.name
        ),
        done,
        total: if total > 0 { total } else { done },
    });

    // SHA-256 校验
    let actual_hex = bytes_to_lower_hex(&hasher.finalize());
    if let Some(expected) = expected_sha256 {
        on_progress(Progress {
            step: "check".to_string(),
            text: tr!("正在校验安装包完整性…", "Verifying package checksum…"),
            done: 0,
            total: 1,
        });
        verify_sha256(&actual_hex, expected)?;
        on_progress(Progress {
            step: "check".to_string(),
            text: tr!("校验通过", "Checksum verified"),
            done: 1,
            total: 1,
        });
    }

    on_progress(Progress {
        step: "unpack".to_string(),
        text: tr!("正在解压安装…", "Unpacking package…"),
        done: 0,
        total: 0,
    });
    let extract_dir = stage.join(".extract");
    fs::create_dir_all(&extract_dir)
        .map_err(|e| tr!("创建解压目录失败：{e}", "Failed to create unpack dir: {e}"))?;
    let kind = detect_binary_kind(&dl_file, url.path(), cmd_rel);
    match kind {
        BinaryKind::Zip => extract_zip_safe(&dl_file, &extract_dir)?,
        BinaryKind::TarGz => extract_tar_gz_safe(&dl_file, &extract_dir)?,
        BinaryKind::RawExe => {
            let rel = sanitize_rel_path(cmd_rel)?;
            let out_path = extract_dir.join(rel);
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| tr!("创建目录失败：{e}", "Failed to create dir: {e}"))?;
            }
            fs::rename(&dl_file, &out_path)
                .or_else(|_| fs::copy(&dl_file, &out_path).map(|_| ()))
                .map_err(|e| tr!("放置可执行文件失败：{e}", "Failed to place executable: {e}"))?;
        }
    }
    let _ = fs::remove_file(&dl_file);

    // 校验入口文件位于解压目录内，再将其中的内容平铺移入 stage
    let _ = safe_join_inside(&extract_dir, cmd_rel)?;
    for entry in fs::read_dir(&extract_dir)
        .map_err(|e| tr!("读取解压目录失败：{e}", "Failed to read unpack dir: {e}"))?
    {
        let entry =
            entry.map_err(|e| tr!("读取解压条目失败：{e}", "Failed to read unpack entry: {e}"))?;
        let dest = stage.join(entry.file_name());
        fs::rename(entry.path(), dest).map_err(|e| {
            tr!(
                "整理安装目录失败：{e}",
                "Failed to move unpacked entry: {e}"
            )
        })?;
    }
    let _ = fs::remove_dir_all(&extract_dir);
    let _ = safe_join_inside(stage, cmd_rel)?;

    Ok(InstallMeta {
        kind: "binary".to_string(),
        version: target.version.clone(),
        entry: cmd_rel.to_string(),
        package: String::new(),
        args: args.to_vec(),
        env: env.to_vec(),
    })
}

fn install_npx(
    target: &ValidRegistryAgent,
    package: &str,
    args: &[String],
    env: &[(String, String)],
    stage: &Path,
    on_progress: &(impl Fn(Progress) + Send + Sync),
) -> Result<InstallMeta, String> {
    let (node, _) = find_node_22().ok_or_else(|| {
        tr!(
            "安装此 Agent 需要 Node.js 22 或以上版本，请先安装 Node.js 后重试",
            "Node.js 22 or newer is required to install this agent"
        )
    })?;
    let npm = find_npm_for_node(&node).ok_or_else(|| {
        tr!(
            "找到了 Node.js，但没有找到配套的 npm，请检查 Node.js 安装",
            "Node.js was found, but npm is missing"
        )
    })?;

    let mut cmd = build_npm_install_command(&npm, stage, package)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    on_progress(Progress {
        step: "npm".to_string(),
        text: tr!(
            "正在通过 npm 安装 {package}…",
            "Installing {package} via npm…"
        ),
        done: 0,
        total: 0,
    });

    let mut child = cmd
        .spawn()
        .map_err(|e| tr!("启动 npm 失败：{e}", "Failed to spawn npm: {e}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let tx_out = tx.clone();
    let t_out = thread::spawn(move || {
        if let Some(s) = stdout {
            for line in BufReader::new(s).lines().map_while(Result::ok) {
                let _ = tx_out.send(line);
            }
        }
    });
    let tx_err = tx.clone();
    let t_err = thread::spawn(move || {
        if let Some(s) = stderr {
            for line in BufReader::new(s).lines().map_while(Result::ok) {
                let _ = tx_err.send(line);
            }
        }
    });
    drop(tx);

    let mut tail_lines = Vec::new();
    for line in rx {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            tail_lines.push(trimmed.to_string());
            if tail_lines.len() > 20 {
                tail_lines.remove(0);
            }
            on_progress(Progress {
                step: "npm".to_string(),
                text: trimmed.to_string(),
                done: 0,
                total: 0,
            });
        }
    }
    let _ = t_out.join();
    let _ = t_err.join();

    let status = child
        .wait()
        .map_err(|e| tr!("等待 npm 结束失败：{e}", "Failed to wait for npm: {e}"))?;
    if !status.success() {
        let detail = tail_lines.join("\n");
        let code = status.code().unwrap_or(-1);
        return Err(tr!(
            "npm 安装失败（退出码 {code}）：{detail}",
            "npm install failed (exit {code}): {detail}"
        ));
    }

    let pkg_name = npm_package_name(package);
    let rel_entry = find_npm_bin_entry(stage, &pkg_name)?;
    Ok(InstallMeta {
        kind: "npx".to_string(),
        version: target.version.clone(),
        entry: rel_entry,
        package: package.to_string(),
        args: args.to_vec(),
        env: env.to_vec(),
    })
}

fn install_uvx(
    target: &ValidRegistryAgent,
    package: &str,
    args: &[String],
    env: &[(String, String)],
    on_progress: &(impl Fn(Progress) + Send + Sync),
) -> Result<InstallMeta, String> {
    if find_uv().is_none() {
        return Err(tr!(
            "安装此 Agent 需要 uv，请先安装 uv 后再试",
            "uv is required for this agent; please install uv first"
        ));
    }
    on_progress(Progress {
        step: "check".to_string(),
        text: tr!(
            "已检测到 uv，将通过 uv tool run 启动",
            "Found uv; will launch with uv tool run"
        ),
        done: 1,
        total: 1,
    });
    Ok(InstallMeta {
        kind: "uvx".to_string(),
        version: target.version.clone(),
        entry: String::new(),
        package: package.to_string(),
        args: args.to_vec(),
        env: env.to_vec(),
    })
}

/// 从 `@scope/pkg@1.2.3` 或 `pkg@1.2.3` 提取包名（保留作用域前缀）。
pub fn npm_package_name(spec: &str) -> String {
    let s = spec.trim();
    if let Some(rest) = s.strip_prefix('@') {
        if let Some((scope_and_name, _ver)) = rest.split_once('@') {
            return format!("@{scope_and_name}");
        }
        s.to_string()
    } else if let Some((name, _ver)) = s.split_once('@') {
        name.to_string()
    } else {
        s.to_string()
    }
}

/// 读取 `node_modules/<pkg>/package.json` 的 `bin` 字段，返回相对安装目录的正斜杠脚本路径。
pub fn find_npm_bin_entry(install_root: &Path, pkg_name: &str) -> Result<String, String> {
    let pkg_rel = format!("node_modules/{pkg_name}");
    let pkg_dir = install_root.join(sanitize_rel_path(&pkg_rel)?);
    let pkg_json_path = safe_join_inside(&pkg_dir, "package.json")?;
    let text = fs::read_to_string(&pkg_json_path).map_err(|e| {
        tr!(
            "读取 package.json 失败：{e}",
            "Failed to read package.json: {e}"
        )
    })?;
    let v: Value = serde_json::from_str(&text).map_err(|e| {
        tr!(
            "解析 package.json 失败：{e}",
            "Failed to parse package.json: {e}"
        )
    })?;
    let bin_val = v.get("bin").ok_or_else(|| {
        tr!(
            "包 {pkg_name} 的 package.json 缺少 bin 入口",
            "Package {pkg_name} has no bin entry in package.json"
        )
    })?;
    let raw_bin = match bin_val {
        Value::String(s) => s.as_str(),
        Value::Object(map) => {
            let short = pkg_name.rsplit('/').next().unwrap_or(pkg_name);
            map.get(short)
                .or_else(|| map.values().next())
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    tr!(
                        "包 {pkg_name} 的 bin 字段无效",
                        "Package {pkg_name} has invalid bin entry"
                    )
                })?
        }
        _ => {
            return Err(tr!(
                "包 {pkg_name} 的 bin 字段格式不支持",
                "Package {pkg_name} has unsupported bin format"
            ));
        }
    };
    let clean_bin = sanitize_rel_path(raw_bin)?;
    let rel = format!(
        "{pkg_rel}/{}",
        clean_bin.to_string_lossy().replace('\\', "/")
    );
    let _ = safe_join_inside(install_root, &rel)?;
    Ok(rel)
}

pub fn verify_sha256(actual_hex: &str, expected_hex: &str) -> Result<(), String> {
    let exp = expected_hex.trim().to_ascii_lowercase();
    let act = actual_hex.trim().to_ascii_lowercase();
    if exp.len() != 64 || !exp.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(tr!(
            "清单里的 SHA-256 校验值格式无效",
            "Invalid SHA-256 checksum format in registry"
        ));
    }
    if act != exp {
        return Err(tr!(
            "安装包 SHA-256 校验不通过，已放弃安装（期望 {exp}，实际 {act}）",
            "SHA-256 mismatch; installation aborted (expected {exp}, got {act})"
        ));
    }
    Ok(())
}

fn bytes_to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinaryKind {
    Zip,
    TarGz,
    RawExe,
}

fn detect_binary_kind(file_path: &Path, url_path: &str, cmd_rel: &str) -> BinaryKind {
    let mut magic = [0u8; 4];
    if let Ok(mut f) = File::open(file_path) {
        if let Ok(n) = f.read(&mut magic) {
            if n >= 4 && (magic == [0x50, 0x4b, 0x03, 0x04] || magic == [0x50, 0x4b, 0x05, 0x06]) {
                return BinaryKind::Zip;
            }
            if n >= 2 && magic[0] == 0x1f && magic[1] == 0x8b {
                return BinaryKind::TarGz;
            }
            if n >= 2 && magic[0] == b'M' && magic[1] == b'Z' {
                return BinaryKind::RawExe;
            }
        }
    }
    let lower_path = url_path.to_ascii_lowercase();
    if lower_path.ends_with(".zip") {
        BinaryKind::Zip
    } else if lower_path.ends_with(".tar.gz") || lower_path.ends_with(".tgz") {
        BinaryKind::TarGz
    } else if lower_path.ends_with(".exe") || cmd_rel.to_ascii_lowercase().ends_with(".exe") {
        BinaryKind::RawExe
    } else {
        BinaryKind::Zip
    }
}

pub fn extract_zip_safe(zip_path: &Path, dest: &Path) -> Result<(), String> {
    extract_zip_safe_with_limits(
        zip_path,
        dest,
        MAX_EXTRACT_FILES,
        MAX_EXTRACT_FILE_BYTES,
        MAX_EXTRACT_TOTAL_BYTES,
    )
}

pub fn extract_zip_safe_with_limits(
    zip_path: &Path,
    dest: &Path,
    max_files: usize,
    max_file_bytes: u64,
    max_total_bytes: u64,
) -> Result<(), String> {
    let file = File::open(zip_path)
        .map_err(|e| tr!("无法打开压缩包：{e}", "Failed to open archive: {e}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| tr!("压缩包已损坏或格式无效：{e}", "Archive is invalid: {e}"))?;
    if archive.len() > max_files {
        return Err(tr!(
            "压缩包文件数量超过上限（最多 {max_files} 个）",
            "Archive contains too many entries (max {max_files})"
        ));
    }

    let mut total_written: u64 = 0;
    let mut file_count: usize = 0;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| tr!("读取压缩包条目失败：{e}", "Failed to read zip entry: {e}"))?;

        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170_000) == 0o120_000 {
                return Err(tr!(
                    "压缩包不允许包含符号链接：{name}",
                    "Archive must not contain symlinks: {name}",
                    name = entry.name()
                ));
            }
        }
        let Some(rel) = sanitize_archive_rel_path(entry.name())? else {
            continue;
        };
        let out_path = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| tr!("创建目录失败：{e}", "Failed to create dir: {e}"))?;
            continue;
        }
        file_count += 1;
        if file_count > max_files {
            return Err(tr!(
                "压缩包文件数量超过上限（最多 {max_files} 个）",
                "Archive contains too many files (max {max_files})"
            ));
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| tr!("创建目录失败：{e}", "Failed to create parent dir: {e}"))?;
        }
        let mut out = File::create(&out_path)
            .map_err(|e| tr!("写入解压文件失败：{e}", "Failed to create file: {e}"))?;
        let mut limited = entry.take(max_file_bytes + 1);
        let written = std::io::copy(&mut limited, &mut out)
            .map_err(|e| tr!("解压文件失败：{e}", "Failed to extract file: {e}"))?;
        if written > max_file_bytes {
            return Err(tr!(
                "压缩包单文件超过解压上限",
                "Archive entry exceeds single-file extraction limit"
            ));
        }
        total_written = total_written.saturating_add(written);
        if total_written > max_total_bytes {
            return Err(tr!(
                "压缩包解压总大小超过上限",
                "Archive exceeds total extraction size limit"
            ));
        }
    }
    Ok(())
}

pub fn extract_tar_gz_safe(tar_gz_path: &Path, dest: &Path) -> Result<(), String> {
    extract_tar_gz_safe_with_limits(
        tar_gz_path,
        dest,
        MAX_EXTRACT_FILES,
        MAX_EXTRACT_FILE_BYTES,
        MAX_EXTRACT_TOTAL_BYTES,
    )
}

pub fn extract_tar_gz_safe_with_limits(
    tar_gz_path: &Path,
    dest: &Path,
    max_files: usize,
    max_file_bytes: u64,
    max_total_bytes: u64,
) -> Result<(), String> {
    let file = File::open(tar_gz_path)
        .map_err(|e| tr!("无法打开压缩包：{e}", "Failed to open archive: {e}"))?;
    let gz = GzDecoder::new(file);
    let mut archive = Archive::new(gz);
    let entries = archive
        .entries()
        .map_err(|e| tr!("压缩包格式无效：{e}", "Invalid tar.gz archive: {e}"))?;

    let mut total_written: u64 = 0;
    let mut file_count: usize = 0;

    for entry in entries {
        let entry =
            entry.map_err(|e| tr!("读取压缩包条目失败：{e}", "Failed to read tar entry: {e}"))?;
        let etype = entry.header().entry_type();
        if etype.is_symlink() || etype.is_hard_link() {
            return Err(tr!(
                "压缩包不允许包含符号链接或硬链接",
                "Archive must not contain symlinks or hard links"
            ));
        }
        let raw_path = entry
            .path()
            .map_err(|e| tr!("解析条目路径失败：{e}", "Invalid entry path: {e}"))?
            .to_string_lossy()
            .into_owned();
        let Some(rel) = sanitize_archive_rel_path(&raw_path)? else {
            continue;
        };
        let out_path = dest.join(&rel);
        if etype.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| tr!("创建目录失败：{e}", "Failed to create dir: {e}"))?;
            continue;
        }
        if !etype.is_file() {
            continue;
        }
        file_count += 1;
        if file_count > max_files {
            return Err(tr!(
                "压缩包文件数量超过上限（最多 {max_files} 个）",
                "Archive contains too many files (max {max_files})"
            ));
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| tr!("创建目录失败：{e}", "Failed to create parent dir: {e}"))?;
        }
        let mut out = File::create(&out_path)
            .map_err(|e| tr!("写入解压文件失败：{e}", "Failed to create file: {e}"))?;
        let mut limited = entry.take(max_file_bytes + 1);
        let written = std::io::copy(&mut limited, &mut out)
            .map_err(|e| tr!("解压文件失败：{e}", "Failed to extract file: {e}"))?;
        if written > max_file_bytes {
            return Err(tr!(
                "压缩包单文件超过解压上限",
                "Archive entry exceeds single-file extraction limit"
            ));
        }
        total_written = total_written.saturating_add(written);
        if total_written > max_total_bytes {
            return Err(tr!(
                "压缩包解压总大小超过上限",
                "Archive exceeds total extraction size limit"
            ));
        }
    }
    Ok(())
}

fn is_dir_in_use(dir: &Path, in_use_dirs: &[PathBuf]) -> bool {
    let norm = canonical_lower(dir);
    in_use_dirs.iter().any(|u| canonical_lower(u) == norm)
}

fn canonical_lower(p: &Path) -> String {
    let resolved = fs::canonicalize(p)
        .map(strip_verbatim)
        .unwrap_or_else(|_| strip_verbatim(p.to_path_buf()));
    resolved.to_string_lossy().to_ascii_lowercase()
}

pub fn cleanup_old_versions(agent_root: &Path, keep_version: &str, in_use_dirs: &[PathBuf]) {
    let Ok(entries) = fs::read_dir(agent_root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == keep_version || name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() || is_dir_in_use(&path, in_use_dirs) {
            continue;
        }
        let _ = fs::remove_dir_all(&path);
    }
}
