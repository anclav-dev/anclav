//! Agent inside the guest. Started by systemd on every boot (`guest-agent.service`).
//!
//! It connects to the host over vsock, applies the profile's device when asked to
//! (then powers the machine off, because systemd reads the machine-id only at boot),
//! and otherwise reports that logins are accepted, serves the projects' sync,
//! installs harnesses and hands the providers' keys to the user's sessions. Run
//! as `session-shell` it is the user's login shell (`session`); with `ssh-relay`
//! it carries one ssh connection to sshd (`ssh_relay`); with `files`,
//! `files-out` or `files-in` it works on the machine's files as the user
//! (`files_user`, `files_stream`); with `accounts` it reads who is signed in
//! to the harnesses, signs one out or settles their several accounts, as the
//! user (`accounts`, `account_sets`); started by the browser as its tab
//! list's host it carries the list to the agent (`browser_tab_host`).

pub(crate) use anclav_accounts::fd_files;

mod accounts;
#[cfg(target_os = "linux")]
mod accounts_ask;
#[cfg(target_os = "linux")]
mod activity;
#[cfg(target_os = "linux")]
mod apply;
#[cfg(target_os = "linux")]
mod as_user;
#[cfg(target_os = "linux")]
mod browser;
mod browser_addons;
mod browser_cache;
mod browser_check;
#[cfg(target_os = "linux")]
mod browser_data;
mod browser_fit;
mod browser_fit_conn;
mod browser_fit_proto;
#[cfg(target_os = "linux")]
mod browser_layer;
mod browser_limits;
mod browser_outcome;
mod browser_override;
mod browser_plan;
mod browser_profile;
mod browser_rows;
mod browser_screen;
mod browser_snapshot;
mod browser_tab_host;
mod browser_view;
mod browser_wm;
mod clock;
#[cfg(target_os = "linux")]
mod endpoints;
#[cfg(target_os = "linux")]
mod files;
#[cfg(any(target_os = "linux", test))]
mod files_stream;
#[cfg(target_os = "linux")]
mod files_transfer;
mod files_user;
#[cfg(target_os = "linux")]
mod harness;
mod harness_stage;
mod host_build;
mod host_build_hook;
mod host_build_project;
mod mcp_tools;
mod mcp_wiring;
#[cfg(target_os = "linux")]
mod network;
mod pipe;
#[cfg(any(target_os = "linux", test))]
mod ports;
#[cfg(any(target_os = "linux", test))]
mod ports_scan;
#[cfg(any(target_os = "linux", test))]
mod processes;
#[cfg(any(target_os = "linux", test))]
mod procfs;
#[cfg(any(target_os = "linux", test))]
mod reclaim;
mod rules;
#[cfg(target_os = "linux")]
mod run;
#[cfg(target_os = "linux")]
mod session;
#[cfg(target_os = "linux")]
mod session_env;
#[cfg(target_os = "linux")]
mod ssh_relay;
#[cfg(target_os = "linux")]
mod sync;
#[cfg(target_os = "linux")]
mod system;
#[cfg(target_os = "linux")]
mod system_layer;
#[cfg(target_os = "linux")]
mod trust;
#[cfg(target_os = "linux")]
mod user_asks;
mod work;
mod workspace_trust;
#[cfg(any(target_os = "linux", test))]
mod zram;

/// Prints the guest protocol this agent speaks.
#[cfg(target_os = "linux")]
const PROTOCOL_ARG: &str = "--protocol";

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    // Installed as `x-www-browser` and `xdg-open` too: programs hand it a page.
    let name = std::env::args().next().unwrap_or_default();
    // The browser's tab list starts it as its host (`browser_tab_host`).
    if browser_tab_host::is_host(&name) {
        return browser_tab_host::serve_host();
    }
    if name.ends_with("x-www-browser") || name.ends_with("xdg-open") {
        let url = std::env::args().nth(1).unwrap_or_default();
        return browser::ask_to_open(&url);
    }
    if host_build::is_invoked_as_cli(&name) {
        std::process::exit(host_build::cli_main());
    }
    if mcp_tools::is_invoked_as_mcp(&name) {
        return mcp_tools::serve_stdio();
    }
    let shell = name
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_start_matches('-');
    if shell == session::SHELL_NAME {
        return Err(session::shell());
    }
    match std::env::args().nth(1).as_deref() {
        Some(sync::SERVE_ARG) => return sync::serve(),
        Some(ssh_relay::RELAY_ARG) => return ssh_relay::serve(),
        Some(files_user::FILES_ARG) => return files_user::serve(),
        Some(accounts::ACCOUNTS_ARG) => return accounts::serve(),
        Some(browser_addons::ADDON_UNPACK_ARG) => return browser_addons::serve_unpack(&arg(2)),
        Some(browser_addons::ADDON_REMOVE_ARG) => return browser_addons::serve_remove(&arg(2)),
        Some(browser_fit::FIT_DISPLAY_ARG) => return browser_fit::serve(&arg(2)),
        Some(files_stream::OUT_ARG) => return files_stream::serve_out(&arg(2)),
        Some(files_stream::IN_ARG) => return files_stream::serve_in(&arg(2), &arg(3), &arg(4)),
        Some(mcp_tools::MCP_ARG) => return mcp_tools::serve_stdio(),
        // The image builder writes it into the image's manifest (ADR 0012).
        Some(PROTOCOL_ARG) => {
            let line = format!("{}\n", anclav_guest_protocol::PROTOCOL_VERSION);
            return std::io::Write::write_all(&mut std::io::stdout(), line.as_bytes()).map_err(Into::into);
        }
        _ => {}
    }
    // Only the agent's own name starts the agent: any other (a link an earlier
    // image left) is not a command of this machine.
    if !rules::starts_agent(&name) {
        eprintln!("{name}: not a command of this machine");
        std::process::exit(2);
    }
    system_layer::settle();
    reclaim::report_small_pieces();
    run::run()
}

/// The program's argument at `n`, empty when there is none.
#[cfg(target_os = "linux")]
fn arg(n: usize) -> String {
    std::env::args().nth(n).unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("guest-agent runs only inside the Linux guest");
    std::process::exit(2);
}
