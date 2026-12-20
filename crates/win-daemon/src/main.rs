//! `anclav-daemon --stdio`: headless WSL2 backend for the Windows desktop shell.

use std::process::ExitCode;

#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::Arc;

#[cfg(unix)]
use anclav_win_daemon::{
    DaemonServer, NoopDirtySink, RpcRouter, RunDirSocketResolver, probe_local_capabilities,
};
#[cfg(unix)]
use serde_json::json;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 1 || args[0] != "--stdio" {
        eprintln!("usage: anclav-daemon --stdio");
        return ExitCode::from(2);
    }

    anclav_vmm_protocol::disable_core_dumps();

    #[cfg(unix)]
    {
        let caps = probe_local_capabilities();
        let caps_for_rpc = caps.clone();
        let mut router = RpcRouter::new();
        router.register("engine_capabilities", move |_req| {
            let c = caps_for_rpc.clone();
            async move { Ok(json!(c)) }
        });

        let run_root = std::env::var_os("ANCLAV_RUN_DIR")
            .map_or_else(|| PathBuf::from("/run/anclav"), PathBuf::from);
        let server = Arc::new(DaemonServer::new(
            router,
            RunDirSocketResolver::new(run_root),
            NoopDirtySink,
            caps,
        ));
        let (_ev_tx, ev_rx) = tokio::sync::mpsc::channel(64);
        if let Err(err) =
            anclav_win_bridge::serve(tokio::io::stdin(), tokio::io::stdout(), server, ev_rx).await
        {
            eprintln!("anclav-daemon: bridge stopped: {err}");
            return ExitCode::FAILURE;
        }
        ExitCode::SUCCESS
    }
    #[cfg(not(unix))]
    {
        eprintln!("anclav-daemon is only supported inside Linux/WSL2");
        ExitCode::FAILURE
    }
}
