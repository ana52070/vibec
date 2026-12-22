use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vibec_term::{
    build_ssh_command, conns_in, parse_ssh_config_file, remove_conn_in, save_conn_in, shells,
    tools_in, Conn, Manager, Open, SshTarget,
};

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{ts}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default)]
struct Capture {
    bytes: Mutex<Vec<u8>>,
    exited: AtomicBool,
    exit_code: Mutex<Option<i32>>,
    data_seen_before_exit: AtomicBool,
}

fn wait_until(timeout: Duration, cond: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}

fn is_pid_alive(pid: u32) -> bool {
    let out = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()),
        Err(_) => false,
    }
}

#[test]
fn shells_detects_real_windows_shells_and_excludes_system32_bash() {
    let list = shells();
    assert!(!list.is_empty());
    assert!(list
        .iter()
        .any(|s| s.id == "cmd" && PathBuf::from(&s.path).is_file()));
    assert!(list
        .iter()
        .any(|s| s.id == "powershell" && PathBuf::from(&s.path).is_file()));
    if let Some(gb) = list.iter().find(|s| s.id == "git-bash") {
        let lower = gb.path.to_ascii_lowercase().replace('/', "\\");
        assert!(!lower.contains(r"\system32\bash.exe"));
        assert!(!lower.contains(r"\syswow64\bash.exe"));
        assert!(PathBuf::from(&gb.path).is_file());
    }
}

#[test]
fn tools_finds_cli_files_without_executing() {
    let dir = unique_temp_dir("vibec-term-tools");
    fs::write(dir.join("claude.cmd"), b"@echo SHOULD_NOT_RUN\r\n").unwrap();
    fs::write(dir.join("codex.exe"), b"").unwrap();
    // 无扩展名文件不应被 Windows PATHEXT 命中
    fs::write(dir.join("gemini"), b"#!/bin/sh\n").unwrap();
    let found = tools_in(dir.as_os_str(), std::ffi::OsStr::new(".EXE;.CMD;.BAT"));
    let ids: Vec<&str> = found.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["claude", "codex"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn open_rejects_missing_cwd() {
    let mgr = Manager::new();
    let missing = std::env::temp_dir().join("vibec-definitely-missing-dir-123456");
    let err = mgr
        .open(
            Open {
                program: Some("cmd.exe".into()),
                args: vec![],
                cwd: Some(missing),
                cols: 80,
                rows: 24,
                env: vec![],
            },
            |_| {},
            |_| {},
        )
        .unwrap_err();
    assert!(!err.is_empty());
}

#[test]
fn cmd_echo_chinese_exit_code_and_output_before_exit() {
    let mgr = Arc::new(Manager::new());
    let cap = Arc::new(Capture::default());
    let cap_d = cap.clone();
    let cap_e = cap.clone();
    let mgr_ack = mgr.clone();
    let id_slot = Arc::new(Mutex::new(0u32));
    let id_for_d = id_slot.clone();

    let id = mgr
        .open(
            Open {
                program: Some("cmd.exe".into()),
                args: vec![
                    "/c".into(),
                    "chcp 65001>nul & echo HELLO_VIBEC_中文测试 & exit /b 42".into(),
                ],
                cwd: None,
                cols: 100,
                rows: 30,
                env: vec![],
            },
            move |chunk| {
                let id = *id_for_d.lock().unwrap();
                let _ = mgr_ack.ack(id, chunk.len());
                cap_d.bytes.lock().unwrap().extend_from_slice(&chunk);
            },
            move |code| {
                let text = String::from_utf8_lossy(&cap_e.bytes.lock().unwrap()).into_owned();
                if text.contains("HELLO_VIBEC_") {
                    cap_e.data_seen_before_exit.store(true, Ordering::SeqCst);
                }
                *cap_e.exit_code.lock().unwrap() = code;
                cap_e.exited.store(true, Ordering::SeqCst);
            },
        )
        .unwrap();
    *id_slot.lock().unwrap() = id;

    assert!(
        wait_until(Duration::from_secs(10), || {
            cap.exited.load(Ordering::SeqCst)
        }),
        "未退出，已收到字节数={}, 内容={:?}",
        cap.bytes.lock().unwrap().len(),
        String::from_utf8_lossy(&cap.bytes.lock().unwrap())
    );
    let output = String::from_utf8_lossy(&cap.bytes.lock().unwrap()).into_owned();
    assert!(output.contains("HELLO_VIBEC_"), "输出缺少标记: {output:?}");
    assert!(output.contains("中文测试"), "输出缺少中文: {output:?}");
    assert!(cap.data_seen_before_exit.load(Ordering::SeqCst));
    assert_eq!(*cap.exit_code.lock().unwrap(), Some(42));
}

#[test]
fn powershell_resize_changes_console_dimensions() {
    let mgr = Arc::new(Manager::new());
    let cap = Arc::new(Capture::default());
    let cap_d = cap.clone();
    let cap_e = cap.clone();
    let mgr_ack = mgr.clone();
    let id_slot = Arc::new(Mutex::new(0u32));
    let id_d = id_slot.clone();

    let id = mgr
        .open(
            Open {
                program: Some("powershell.exe".into()),
                args: vec![
                    "-NoLogo".into(),
                    "-NoProfile".into(),
                    "-Command".into(),
                    "Write-Output \"INIT=$($Host.UI.RawUI.WindowSize.Width)x$($Host.UI.RawUI.WindowSize.Height)\"; Start-Sleep -Milliseconds 1200; Write-Output \"AFTER=$($Host.UI.RawUI.WindowSize.Width)x$($Host.UI.RawUI.WindowSize.Height)\"".into(),
                ],
                cwd: None,
                cols: 80,
                rows: 24,
                env: vec![],
            },
            move |chunk| {
                let id = *id_d.lock().unwrap();
                let _ = mgr_ack.ack(id, chunk.len());
                cap_d.bytes.lock().unwrap().extend_from_slice(&chunk);
            },
            move |_| {
                cap_e.exited.store(true, Ordering::SeqCst);
            },
        )
        .unwrap();
    *id_slot.lock().unwrap() = id;

    assert!(wait_until(Duration::from_secs(6), || {
        String::from_utf8_lossy(&cap.bytes.lock().unwrap()).contains("INIT=")
    }));
    mgr.resize(id, 132, 41).unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || {
            cap.exited.load(Ordering::SeqCst)
        }),
        "未退出，已收到字节数={}, 内容={:?}",
        cap.bytes.lock().unwrap().len(),
        String::from_utf8_lossy(&cap.bytes.lock().unwrap())
    );
    let out = String::from_utf8_lossy(&cap.bytes.lock().unwrap()).into_owned();
    assert!(out.contains("INIT=80x24"), "缺少初始尺寸: {out}");
    assert!(out.contains("AFTER=132x41"), "尺寸未生效: {out}");
}

#[test]
fn kill_terminates_child_and_grandchild_process() {
    let dir = unique_temp_dir("vibec-term-kill");
    let pid_file = dir.join("grandchild.pid");
    let ps_cmd = format!(
        "$p = Start-Process -FilePath powershell.exe -ArgumentList '-NoLogo','-NoProfile','-Command','Start-Sleep -Seconds 60' -PassThru -WindowStyle Hidden; Set-Content -Path '{}' -Value $p.Id; Write-Output \"PID_READY\"; Start-Sleep -Seconds 60",
        pid_file.display().to_string().replace('\'', "''")
    );

    let mgr = Arc::new(Manager::new());
    let cap = Arc::new(Capture::default());
    let cap_d = cap.clone();
    let cap_e = cap.clone();
    let id = mgr
        .open(
            Open {
                program: Some("powershell.exe".into()),
                args: vec![
                    "-NoLogo".into(),
                    "-NoProfile".into(),
                    "-Command".into(),
                    ps_cmd,
                ],
                cwd: None,
                cols: 100,
                rows: 24,
                env: vec![],
            },
            move |chunk| cap_d.bytes.lock().unwrap().extend_from_slice(&chunk),
            move |_| cap_e.exited.store(true, Ordering::SeqCst),
        )
        .unwrap();

    assert!(wait_until(Duration::from_secs(8), || pid_file.is_file()));
    let grandchild_pid: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(is_pid_alive(grandchild_pid), "孙进程应当正在运行");

    mgr.kill(id);
    assert!(
        wait_until(Duration::from_secs(5), || { !is_pid_alive(grandchild_pid) }),
        "kill 后孙进程 {grandchild_pid} 仍然存活"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backpressure_pauses_without_ack_and_resumes_without_loss() {
    let dir = unique_temp_dir("vibec-term-bp");
    let big_file = dir.join("big.txt");
    let line_count = 16_000usize; // 约 1.0 MB，明显超过 512 KB 背压高水位
    let mut content = String::with_capacity(line_count * 64);
    for i in 0..line_count {
        content.push_str(&format!(
            "LINE_{i:06}_XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX\r\n"
        ));
    }
    content.push_str("VIBEC_BP_END\r\n");
    fs::write(&big_file, content.as_bytes()).unwrap();

    let mgr = Arc::new(Manager::new());
    let cap = Arc::new(Capture::default());
    let cap_d = cap.clone();
    let cap_e = cap.clone();
    let ack_enabled = Arc::new(AtomicBool::new(false));
    let ack_flag = ack_enabled.clone();
    let mgr_d = mgr.clone();
    let id_slot = Arc::new(Mutex::new(0u32));
    let id_d = id_slot.clone();

    let id = mgr
        .open(
            Open {
                program: Some("cmd.exe".into()),
                args: vec!["/c".into(), "type".into(), big_file.display().to_string()],
                cwd: None,
                cols: 120,
                rows: 30,
                env: vec![],
            },
            move |chunk| {
                let len = chunk.len();
                cap_d.bytes.lock().unwrap().extend_from_slice(&chunk);
                if ack_flag.load(Ordering::SeqCst) {
                    let id = *id_d.lock().unwrap();
                    let _ = mgr_d.ack(id, len);
                }
            },
            move |_| {
                cap_e.exited.store(true, Ordering::SeqCst);
            },
        )
        .unwrap();
    *id_slot.lock().unwrap() = id;

    // 不 ack 时应当在高水位处暂停，不会读完 1 MB
    assert!(
        wait_until(Duration::from_secs(5), || {
            cap.bytes.lock().unwrap().len() >= 512 * 1024
        }),
        "5 秒内未达到 512 KB，实际收到={} 字节，exited={}",
        cap.bytes.lock().unwrap().len(),
        cap.exited.load(Ordering::SeqCst)
    );
    std::thread::sleep(Duration::from_millis(300));
    let paused_len = cap.bytes.lock().unwrap().len();
    assert!(
        paused_len < content.len(),
        "未 ack 时不应读完全部内容：paused_len={paused_len}, total={}",
        content.len()
    );
    assert!(
        paused_len <= 512 * 1024 + 128 * 1024,
        "未 ack 时内存不应失控增长：{paused_len}"
    );

    // 放开 ack 并确认已收字节
    ack_enabled.store(true, Ordering::SeqCst);
    mgr.ack(id, paused_len).unwrap();

    assert!(wait_until(Duration::from_secs(15), || {
        cap.exited.load(Ordering::SeqCst)
    }));
    let out = String::from_utf8_lossy(&cap.bytes.lock().unwrap()).into_owned();
    assert!(out.contains("LINE_000000_"), "缺少首行");
    assert!(out.contains("VIBEC_BP_END"), "缺少结束标记，可能丢数据");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cmd_shim_passes_spaces_and_special_chars_without_injection() {
    let dir = unique_temp_dir("vibec shim dir");
    let marker = dir.join("pwned.txt");
    let shim = dir.join("fake tool.cmd");
    // 模拟 npm 生成的 .cmd 垫片：用 %* 转发给 node
    let node = std::process::Command::new("where.exe")
        .arg("node.exe")
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(str::to_string)
        })
        .expect("本机需要 node.exe 来验证 npm 垫片参数");
    let script = format!(
        "@echo off\r\n\"{node}\" -e \"console.log('ARGV=' + JSON.stringify(process.argv.slice(1)))\" %*\r\n"
    );
    fs::write(&shim, script).unwrap();

    let test_args = vec![
        "hello world".to_string(),
        format!("a&echo PWNED>\"{}\"", marker.display()),
        "foo|bar>nul".to_string(),
        "%OS%".to_string(),
        "!PATH!".to_string(),
        "a(b)^c".to_string(),
        "say \"hi\"".to_string(),
        "a\\\"b".to_string(),
        "trail\\".to_string(),
    ];

    let mgr = Arc::new(Manager::new());
    let cap = Arc::new(Capture::default());
    let cap_d = cap.clone();
    let cap_e = cap.clone();
    let mgr_d = mgr.clone();
    let id_slot = Arc::new(Mutex::new(0u32));
    let id_d = id_slot.clone();

    let id = mgr
        .open(
            Open {
                program: Some(shim.to_string_lossy().into_owned()),
                args: test_args.clone(),
                cwd: Some(dir.clone()),
                cols: 200,
                rows: 30,
                env: vec![],
            },
            move |chunk| {
                let id = *id_d.lock().unwrap();
                let _ = mgr_d.ack(id, chunk.len());
                cap_d.bytes.lock().unwrap().extend_from_slice(&chunk);
            },
            move |code| {
                *cap_e.exit_code.lock().unwrap() = code;
                cap_e.exited.store(true, Ordering::SeqCst);
            },
        )
        .unwrap();
    *id_slot.lock().unwrap() = id;

    assert!(
        wait_until(Duration::from_secs(10), || {
            cap.exited.load(Ordering::SeqCst)
        }),
        "未退出，已收到字节数={}, 内容={:?}",
        cap.bytes.lock().unwrap().len(),
        String::from_utf8_lossy(&cap.bytes.lock().unwrap())
    );
    assert!(!marker.exists(), "检测到命令注入！marker 文件被创建");

    let raw = String::from_utf8_lossy(&cap.bytes.lock().unwrap()).into_owned();
    // ConPTY 可能按窗口宽度插入 CRLF 折行，提取 ARGV= 之后到下一个空行前的 JSON
    let json_part = raw
        .split("ARGV=")
        .nth(1)
        .expect("输出缺少 ARGV=")
        .lines()
        .map(str::trim_end)
        .take_while(|l| !l.is_empty() && !l.starts_with("\x1b"))
        .collect::<String>();
    // 去掉可能混入的 ANSI 控制序列
    let cleaned = strip_ansi(&json_part);
    let parsed: Vec<String> = serde_json::from_str(&cleaned)
        .unwrap_or_else(|e| panic!("JSON 解析失败: {e}; cleaned={cleaned:?}; raw={raw:?}"));
    assert_eq!(parsed, test_args);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ssh_config_parsing_handles_include_aliases_wildcards_and_kv() {
    let dir = unique_temp_dir("vibec-ssh-cfg");
    let conf_d = dir.join("conf.d");
    fs::create_dir_all(&conf_d).unwrap();
    fs::write(
        conf_d.join("work.conf"),
        r#"
Host web1 web2
  HostName=10.0.0.10
  user "alice"
  PORT=2222
  IdentityFile=~/.ssh/id_work
"#,
    )
    .unwrap();
    let cfg = dir.join("config");
    fs::write(
        &cfg,
        r#"
Include conf.d/*.conf
Include config

Host *
  User defaultuser
  Port 2200

Host prod-*.example.com !prod-bad.example.com
  User ignored

Host solo
  HostName solo.example.com # inline comment

Match host solo
  User should-not-leak
"#,
    )
    .unwrap();

    let hosts = parse_ssh_config_file(&cfg, &dir);
    let names: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
    assert_eq!(names, vec!["web1", "web2", "solo"]);
    assert_eq!(hosts[0].host, "10.0.0.10");
    assert_eq!(hosts[0].user.as_deref(), Some("alice"));
    assert_eq!(hosts[0].port, Some(2222));
    assert_eq!(hosts[0].key.as_deref(), Some("~/.ssh/id_work"));
    assert_eq!(hosts[2].host, "solo.example.com");
    assert_eq!(hosts[2].user.as_deref(), Some("defaultuser"));
    assert_eq!(hosts[2].port, Some(2200));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ssh_conns_and_command_validation_prevent_injection() {
    let data = unique_temp_dir("vibec-ssh-data");
    let conn = Conn {
        id: "c1".into(),
        name: "Dev Box".into(),
        host: "dev.example.com".into(),
        user: Some("bob".into()),
        port: Some(2201),
        key: Some(r"C:\keys\dev_ed25519".into()),
        dir: Some("/srv/it's my app".into()),
        start: Some("ls -la".into()),
    };
    let saved = save_conn_in(&data, conn.clone()).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(conns_in(&data)[0].host, "dev.example.com");

    let (_exe, args) = build_ssh_command(&SshTarget {
        alias: None,
        conn: Some(conn),
    })
    .unwrap();
    assert!(args.contains(&"-t".to_string()));
    assert!(args.contains(&"--".to_string()));
    assert!(args.contains(&"bob@dev.example.com".to_string()));
    let remote = args.last().unwrap();
    assert!(
        remote.contains("cd -- '/srv/it'\\''s my app' && ls -la; exec \"${SHELL:-/bin/sh}\" -l")
    );

    // 参数注入反例
    for bad_alias in [
        "-oProxyCommand=calc",
        "host name",
        "host\ncalc",
        "*.com",
        "",
    ] {
        assert!(
            build_ssh_command(&SshTarget {
                alias: Some(bad_alias.into()),
                conn: None,
            })
            .is_err(),
            "应当拒绝恶意 alias: {bad_alias:?}"
        );
    }
    for bad_host in ["-L123:a:1", "a b", "user@host", "a\tb"] {
        let bad_conn = Conn {
            id: "x".into(),
            name: "x".into(),
            host: bad_host.into(),
            user: None,
            port: None,
            key: None,
            dir: None,
            start: None,
        };
        assert!(build_ssh_command(&SshTarget {
            alias: None,
            conn: Some(bad_conn),
        })
        .is_err());
    }

    let left = remove_conn_in(&data, "c1").unwrap();
    assert!(left.is_empty());
    let _ = fs::remove_dir_all(&data);
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ch.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}
