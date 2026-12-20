//! Headless WSL2 engine daemon binary (`anclav-daemon --stdio` and
//! `anclav-daemon --serve-vault-key`).
//! Serves all desktop commands over private stdio pipes using Tauri's `MockRuntime`.

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.as_slice() {
        [flag] if flag == "--stdio" => {
            anclav_vmm_protocol::disable_core_dumps();
            anclav_desktop::headless_daemon::run_stdio().await
        }
        [flag] if flag == "--serve-vault-key" => {
            anclav_vmm_protocol::disable_core_dumps();
            anclav_desktop::headless_daemon::serve_ephemeral_vault_key_stdin().await
        }
        _ => {
            eprintln!("usage: anclav-daemon [--stdio | --serve-vault-key]");
            return ExitCode::from(2);
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("anclav-daemon: {err}");
            ExitCode::FAILURE
        }
    }
}
