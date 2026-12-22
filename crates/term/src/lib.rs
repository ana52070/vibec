//! 真终端（ConPTY）与 SSH 管理库，不依赖 Tauri。

mod detect;
mod pty;
mod ssh;

pub use detect::{default_shell, resolve_program, shells, tools, tools_in, Shell, Tool};
pub use pty::{Manager, Open, TermInfo};
pub use ssh::{
    build_ssh_command, conns, conns_in, parse_ssh_config_file, remove_conn, remove_conn_in,
    save_conn, save_conn_in, ssh_hosts, Conn, SshHost, SshTarget,
};
