//! Vibec 桌面客户端入口：初始化语言、日志、插件、自定义协议与主窗口生命周期。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acp;
mod commands;
mod log;
mod plugins;
mod term;
mod update;

use tauri::webview::PageLoadEvent;
use tauri::{Manager, PhysicalPosition, PhysicalSize, RunEvent, WindowEvent};
use tauri_plugin_window_state::{StateFlags, WindowExt};

fn main() {
    vibec_lang::init();
    log::init();

    let mut context = tauri::generate_context!();
    let has_debug_port = std::env::var_os("VIBEC_DEBUG_PORT").is_some();
    let has_custom_data_dir = std::env::var_os("VIBEC_DATA_DIR").is_some();
    let use_window_state = !has_debug_port && !has_custom_data_dir;

    // 自动检查要连进真窗口里操作，只有调试版开这个口子
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("VIBEC_DEBUG_PORT") {
        context.config_mut().app.windows[0].additional_browser_args = Some(format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
        ));
    }

    // 窗口自己建，才能允许右键菜单里的“粘贴”读剪贴板，并在恢复窗口状态前保持隐藏避免闪烁
    let mut window_cfg = context.config().app.windows[0].clone();
    if use_window_state {
        window_cfg.visible = false;
    }
    context.config_mut().app.windows.clear();

    let term_state = term::TermState::default();
    let term_for_exit = term_state.clone();
    let acp_state = acp::AcpState::default();
    let acp_for_exit = acp_state.clone();
    let pending_update = update::PendingUpdate::default();

    let mut builder = tauri::Builder::default();

    // 调试版设了 VIBEC_DEBUG_PORT 时不启用单开，便于自动检查并发启动
    if !has_debug_port {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }));
    }

    if use_window_state {
        builder = builder.plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .skip_initial_state("main")
                .build(),
        );
    }

    let term_for_setup = term_state.clone();
    let acp_for_setup = acp_state.clone();
    let app = builder
        .manage(term_state)
        .manage(acp_state)
        .manage(pending_update)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol("vibec-plugin", |_ctx, request| {
            plugins::handle_protocol(request)
        })
        .setup(move |app| {
            let term_on_load = term_for_setup.clone();
            let term_on_close = term_for_setup.clone();
            let acp_on_load = acp_for_setup.clone();
            let acp_on_close = acp_for_setup.clone();
            let win = tauri::WebviewWindowBuilder::from_config(app.handle(), &window_cfg)?
                .enable_clipboard_access()
                .on_navigation(|url| {
                    // 阻止顶层窗口跳转到插件协议或外部非受信任页面
                    commands::is_trusted_app_origin(url)
                })
                .on_page_load(move |_window, payload| {
                    // 主页面重新加载时清理旧终端与 Agent 进程，避免孤儿会话
                    if payload.event() == PageLoadEvent::Started
                        && commands::is_trusted_app_origin(payload.url())
                    {
                        term_on_load.kill_all();
                        acp_on_load.kill_all();
                    }
                })
                .build()?;

            win.on_window_event(move |event| {
                // 点关闭时界面还会问一句，用户可能反悔，所以等窗口真的没了再收终端与 Agent
                if matches!(event, WindowEvent::Destroyed) {
                    term_on_close.kill_all();
                    acp_on_close.kill_all();
                }
            });

            if use_window_state {
                let _ = win
                    .restore_state(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED);
                ensure_window_on_screen(&win);
                let _ = win.show();
                let _ = win.set_focus();
            }
            Ok(())
        })
        .invoke_handler(commands::handler())
        .build(context);

    let app = match app {
        Ok(a) => a,
        Err(e) => {
            let msg = vibec_lang::tr!("Vibec 启动失败：{e}", "Failed to start Vibec: {e}");
            log::write_line("FATAL", &msg);
            eprintln!("{msg}");
            std::process::exit(1);
        }
    };

    app.run(move |_handle, event| {
        if matches!(event, RunEvent::Exit | RunEvent::ExitRequested { .. }) {
            term_for_exit.kill_all();
            acp_for_exit.kill_all();
        }
    });
}

/// 若恢复后的窗口落在已拔掉的显示器外面，则重新居中到主屏幕。
fn ensure_window_on_screen(win: &tauri::WebviewWindow) {
    if win.is_maximized().unwrap_or(false) {
        return;
    }
    let (Ok(pos), Ok(size), Ok(monitors)) = (
        win.outer_position(),
        win.outer_size(),
        win.available_monitors(),
    ) else {
        return;
    };
    if monitors.is_empty() {
        return;
    }
    // 检查窗口标题栏区域是否至少有一部分落在某块当前显示器内
    let title_height = size.height.min(60);
    let visible = monitors.iter().any(|m| {
        rects_overlap(
            pos,
            PhysicalSize::new(size.width.max(1), title_height.max(1)),
            *m.position(),
            *m.size(),
        )
    });
    if !visible {
        let _ = win.center();
    }
}

fn rects_overlap(
    p1: PhysicalPosition<i32>,
    s1: PhysicalSize<u32>,
    p2: PhysicalPosition<i32>,
    s2: PhysicalSize<u32>,
) -> bool {
    let l1 = p1.x as i64;
    let t1 = p1.y as i64;
    let r1 = l1 + s1.width as i64;
    let b1 = t1 + s1.height as i64;

    let l2 = p2.x as i64;
    let t2 = p2.y as i64;
    let r2 = l2 + s2.width as i64;
    let b2 = t2 + s2.height as i64;

    l1 < r2 && r1 > l2 && t1 < b2 && b1 > t2
}
