//! The commands that run before the data directory is opened: ssh's
//! `ProxyCommand`, the uninstaller and the native host (which opens the rest
//! of the app only for a request that needs it).

use std::process::ExitCode;

use anyhow::Result;

use crate::{
    Cmd, browser_clipboard_hold, native_host, native_host_install, proxy_cmd, server_link_cmd, uninstall,
};

/// The commands that run before (or without) the data directory: `Some` with
/// their exit code, `None` for every other.
pub(crate) fn run(cmd: &Cmd) -> Result<Option<ExitCode>> {
    // Background RFB Extended Clipboard owner for `anclav browser clipboard-set`:
    // needs only `<run_dir>/view.sock` and stdin, never Vault/Keychain.
    if let Cmd::Browser(args) = cmd
        && let Some(socket) = args.clipboard_hold_socket()
    {
        if let Err(err) = browser_clipboard_hold::run_holder(socket) {
            eprintln!("{err:#}");
            return Ok(Some(ExitCode::FAILURE));
        }
        return Ok(Some(ExitCode::SUCCESS));
    }
    // ssh's ProxyCommand: a pipe to the socket, nothing of the data directory on the fast path.
    if let Cmd::Proxy { socket, profile } = cmd {
        if let Err(err) = proxy_cmd::run(socket.as_deref(), profile.as_deref()) {
            eprintln!("{err}");
            return Ok(Some(ExitCode::FAILURE));
        }
        return Ok(Some(ExitCode::SUCCESS));
    }
    // A machine's server link: the data it needs, and only the secrets given
    // to it, never the secret store.
    if let Cmd::ServerLink(args) = cmd {
        if let Err(err) = server_link_cmd::run(args) {
            eprintln!("{err:#}");
            return Ok(Some(ExitCode::FAILURE));
        }
        return Ok(Some(ExitCode::SUCCESS));
    }
    // Nothing of a data directory is made before it is known to be Anclav's.
    if let Cmd::Uninstall(args) = cmd {
        uninstall::run(args)?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if let Cmd::NativeHost(native_host::NativeHostArgs { cmd: Some(cmd), .. }) = cmd {
        native_host_install::run_manage(cmd)?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    if let Cmd::NativeHost(native_host::NativeHostArgs { cmd: None, .. }) = cmd {
        native_host::serve_stdio()?;
        return Ok(Some(ExitCode::SUCCESS));
    }
    Ok(None)
}
