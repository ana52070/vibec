//! 每个 PTY 会话绑定工程窗口，输出保留原始 UTF-8 字节。
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use std::{collections::HashMap, io::{Read, Write}, path::Path, sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}}};
use tauri::{Emitter, Manager, State, WebviewWindow};
use crate::{AppState, R, err, root_of};

struct Session {
    owner: String,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}
#[derive(Default, Clone)]
pub struct Terminals(Arc<Mutex<HashMap<String, Session>>>);
static NEXT: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Serialize)]
struct Data { id: String, data: Vec<u8> }
#[derive(Clone, Serialize)]
struct Exit { id: String, code: Option<u32>, error: Option<String> }
fn size(cols: u16, rows: u16) -> R<PtySize> {
    if cols == 0 || rows == 0 || cols > 1000 || rows > 1000 { return Err("终端尺寸需要在 1 至 1000 之间".into()); }
    Ok(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
}
fn command(root: &Path, shell: &str) -> CommandBuilder {
    let shell = if shell.trim().is_empty() {
        if cfg!(windows) { "powershell.exe".into() } else { std::env::var("SHELL").unwrap_or_else(|_| "bash".into()) }
    } else { shell.trim().to_string() };
    let mut cmd = CommandBuilder::new(&shell);
    let name = Path::new(&shell).file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    if name == "powershell" || name == "pwsh" {
        cmd.args(["-NoLogo", "-NoExit", "-Command", "[Console]::InputEncoding = [Console]::OutputEncoding = $OutputEncoding = [System.Text.UTF8Encoding]::new($false)"]);
    } else if cfg!(windows) && name == "cmd" { cmd.args(["/K", "chcp 65001 >nul"]); }
    cmd.cwd(root); cmd.env("TERM", "xterm-256color");
    cmd
}
impl Terminals {
    fn with_session<T>(&self, owner: &str, id: &str, f: impl FnOnce(&mut Session) -> R<T>) -> R<T> {
        let mut sessions = self.0.lock().map_err(err)?;
        let session = sessions.get_mut(id).filter(|s| s.owner == owner).ok_or("终端不存在或不属于当前窗口")?;
        f(session)
    }
    pub fn close_window(&self, owner: &str) {
        let removed: Vec<_> = {
            let mut sessions = self.0.lock().unwrap();
            let ids: Vec<_> = sessions.iter().filter(|(_, s)| s.owner == owner).map(|(id, _)| id.clone()).collect();
            ids.into_iter().filter_map(|id| sessions.remove(&id)).collect()
        };
        for mut session in removed { let _ = session.killer.kill(); }
    }
}
#[tauri::command]
pub async fn term_spawn(window: WebviewWindow, st: State<'_, AppState>, terminals: State<'_, Terminals>, cols: u16, rows: u16) -> R<String> {
    let root = root_of(&st, &window)?;
    let settings = crate::settings::get_settings(window.app_handle().clone()).await?;
    let shell = settings.get("terminal.shell").and_then(serde_json::Value::as_str).unwrap_or("");
    let dimensions = size(cols, rows)?;
    let cmd = command(&root, shell);
    let terminals = terminals.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let pair = native_pty_system().openpty(dimensions).map_err(err)?;
        let mut reader = pair.master.try_clone_reader().map_err(err)?;
        let writer = pair.master.take_writer().map_err(err)?;
        let mut child = pair.slave.spawn_command(cmd).map_err(err)?;
        drop(pair.slave);
        let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        terminals.0.lock().map_err(err)?.insert(id.clone(), Session { owner: window.label().into(), master: pair.master, writer, killer: child.clone_killer() });
        // 窗口若在启动期间关闭，不留下无人持有的会话。
        if window.app_handle().get_webview_window(window.label()).is_none() {
            terminals.close_window(window.label()); return Err("工程窗口已关闭".into());
        }
        let output_window = window.clone(); let output_id = id.clone();
        let output = std::thread::spawn(move || {
            let mut buffer = [0; 8192];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    // 即使窗口已销毁也继续排空，避免 Windows ClosePseudoConsole 等待输出管道。
                    Ok(n) => { let _ = output_window.emit_to(output_window.label(), "term-data", Data { id: output_id.clone(), data: buffer[..n].to_vec() }); }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        let exit_id = id.clone();
        std::thread::spawn(move || {
            let result = child.wait();
            // 先释放 master，使 ConPTY 的输出读取结束，再发送退出事件。
            let session = terminals.0.lock().unwrap().remove(&exit_id);
            drop(session);
            let _ = output.join();
            let (code, error) = match result { Ok(status) => (Some(status.exit_code()), None), Err(e) => (None, Some(e.to_string())) };
            let _ = window.emit_to(window.label(), "term-exit", Exit { id: exit_id, code, error });
        });
        Ok(id)
    }).await.map_err(err)?
}
#[tauri::command]
pub async fn term_write(window: WebviewWindow, terminals: State<'_, Terminals>, id: String, data: String) -> R<()> {
    let terminals = terminals.inner().clone();
    tauri::async_runtime::spawn_blocking(move || terminals.with_session(window.label(), &id, |s| { s.writer.write_all(data.as_bytes()).map_err(err)?; s.writer.flush().map_err(err) })).await.map_err(err)?
}
#[tauri::command]
pub fn term_resize(window: WebviewWindow, terminals: State<'_, Terminals>, id: String, cols: u16, rows: u16) -> R<()> {
    let dimensions = size(cols, rows)?;
    terminals.with_session(window.label(), &id, |s| s.master.resize(dimensions).map_err(err))
}
#[tauri::command]
pub async fn term_kill(window: WebviewWindow, terminals: State<'_, Terminals>, id: String) -> R<()> {
    let session = {
        let mut sessions = terminals.0.lock().map_err(err)?;
        match sessions.get(&id) {
            None => return Ok(()),
            Some(s) if s.owner != window.label() => return Err("终端不属于当前窗口".into()),
            _ => sessions.remove(&id),
        }
    };
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(mut session) = session { let _ = session.killer.kill(); }
        Ok(())
    }).await.map_err(err)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pty_roundtrip() {
        let pair = native_pty_system().openpty(size(100, 25).unwrap()).unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let mut writer = pair.master.take_writer().unwrap();
        let mut child = pair.slave.spawn_command(command(&std::env::temp_dir(), "")).unwrap();
        drop(pair.slave);
        let (tx, rx) = std::sync::mpsc::channel();
        let output = std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            loop { match reader.read(&mut bytes) {
                Ok(0) | Err(_) => break,
                Ok(n) => { let _ = tx.send(bytes[..n].to_vec()); }
            } }
        });
        // ConPTY 请求继承光标位置，测试承担 xterm 的 DSR 应答职责。
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut out = Vec::new(); let mut sent = false;
        while std::time::Instant::now() < deadline {
            let Ok(bytes) = rx.recv_timeout(std::time::Duration::from_secs(2)) else { continue; };
            out.extend_from_slice(&bytes);
            if !sent && (!cfg!(windows) || out.windows(4).any(|w| w == b"\x1b[6n")) {
                if cfg!(windows) { writer.write_all(b"\x1b[1;1R").unwrap(); }
                let input = if cfg!(windows) { "echo ('PTY_' + [char]0x4e2d + [char]0x6587 + '_hi')\r" } else { "printf 'PTY_\\344\\270\\255\\346\\226\\207_hi\\n'\n" };
                writer.write_all(input.as_bytes()).unwrap(); writer.flush().unwrap(); sent = true;
            }
            if String::from_utf8_lossy(&out).contains("PTY_中文_hi") { break; }
        }
        let _ = child.kill(); let _ = child.wait(); drop(writer); drop(pair.master);
        let _ = output.join();
        assert!(String::from_utf8(out).unwrap().contains("PTY_中文_hi"));
    }
    #[test]
    fn rejects_invalid_dimensions_and_unknown_sessions() {
        assert!(size(0, 10).is_err()); assert!(size(1001, 10).is_err());
        assert!(Terminals::default().with_session("other-window", "missing", |_| Ok(())).is_err());
    }
}
