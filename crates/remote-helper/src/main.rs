//! `anclav-remote`: the helper in a server's remote part (ADR 0019). The app
//! runs it over ssh from the version's own folder:
//!
//! - `install --data <folder>`: puts the version this binary came with in
//!   place (the machines' unit, lingering, `current`, old versions no machine
//!   runs removed);
//! - `uninstall --data <folder>`: takes the remote part off, the profiles'
//!   folders kept;
//! - `version`: the version this binary came with;
//! - `start|stop|status|forget <profile> --data <folder>`: a profile's machine
//!   (its spec and secrets on stdin for a start, see `machine`);
//! - `adopt <profile> --data <folder>`: hands the profile's folder to the
//!   asking install (see `owner`);
//! - `disk <profile> <image> <size MiB> --data <folder>`: its disk, made from
//!   the image's root once and grown.

mod crypt;
mod direct_browser;
mod direct_browser_addons;
mod direct_browser_data;
mod direct_browser_jail;
mod direct_browser_setup;
mod direct_browser_sleep;
mod direct_browser_x11;
mod direct_daemon;
mod direct_egress;
mod direct_egress_rules;
mod direct_endpoints;
mod direct_env;
mod direct_files;
mod direct_forget;
mod direct_harness;
mod direct_mcp;
mod direct_mcp_wiring;
mod direct_ports;
mod direct_proc;
mod direct_session;
mod direct_ssh_wrap;
mod direct_tagged;
mod direct_tools;
mod direct_watch;
mod machine;
mod owner;
mod place;
mod rootfs;
mod system;
mod unit;

#[cfg(test)]
mod direct_session_tests;
#[cfg(test)]
mod direct_tests;

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::place::{Layout, VERSION_FILE};

const USAGE: &str = "usage: anclav-remote install|uninstall --data <folder> | version \
                     | start|stop|status|adopt|forget|init-crypt|unlock|lock <profile> --data <folder> \
                     | disk <profile> <image> <size MiB> --data <folder>";

/// The data folder: absolute, as the app sends it.
fn data_arg(args: &[String]) -> Result<PathBuf> {
    match args {
        [flag, folder] if flag == "--data" && folder.starts_with('/') => Ok(PathBuf::from(folder)),
        _ => bail!("{USAGE}"),
    }
}

/// The user's unit folder (`$XDG_CONFIG_HOME/systemd/user`).
fn units() -> Result<PathBuf> {
    let config = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if Path::new(&dir).is_absolute() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").context("no HOME")?).join(".config"),
    };
    Ok(config.join("systemd/user"))
}

/// The folder this binary is in: its version's.
fn own_version() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("find this program")?;
    exe.parent()
        .map(Path::to_path_buf)
        .context("this program has no folder")
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        bail!("{USAGE}");
    };
    match command.as_str() {
        "host-build" => std::process::exit(direct_tools::run_host_build_cli(rest)),
        "host-tools-mcp" => {
            return direct_mcp::run_host_tools_mcp(rest).map_err(|msg| anyhow::anyhow!("{msg}"));
        }
        "direct-exec" => return direct_session::run_direct_exec(rest),
        "direct-ssh-wrap" => return direct_ssh_wrap::run_direct_ssh_wrap(rest),
        _ => {}
    }
    let sys = system::Linux;
    let mut out = std::io::stdout().lock();
    match command.as_str() {
        "version" => {
            let named = std::fs::read_to_string(own_version()?.join(VERSION_FILE))?;
            writeln!(out, "{}", named.trim_end())?;
        }
        "install" => {
            let layout = Layout {
                data: data_arg(rest)?,
                units: units()?,
            };
            let placed = place::install(&layout, &own_version()?, &sys)?;
            writeln!(out, "installed={}", placed.version)?;
            writeln!(out, "linger_turned_on={}", placed.linger_turned_on)?;
            writeln!(out, "removed={}", placed.removed.join(","))?;
        }
        "uninstall" => {
            let layout = Layout {
                data: data_arg(rest)?,
                units: units()?,
            };
            place::uninstall(&layout, &sys)?;
            writeln!(out, "uninstalled")?;
        }
        cmd if is_machine_command(cmd) => {
            machine_command(cmd, rest, &mut out)?;
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

fn is_machine_command(command: &str) -> bool {
    matches!(
        command,
        "start"
            | "start-direct"
            | "stop"
            | "status"
            | "adopt"
            | "forget"
            | "forget-direct"
            | "direct-daemon"
            | "disk"
            | "init-crypt"
            | "unlock"
            | "lock"
            | "lock-unit"
    )
}

/// Checks `ANCLAV_OWNER` for SSH-invoked profile commands; skips internal
/// systemd unit subcommands (`direct-daemon`, `lock-unit`) that run without SSH.
fn check_command_owner(
    command: &str,
    places: &machine::Places,
    id: &str,
    owner_raw: Option<&str>,
    used_before: Option<&str>,
) -> Result<()> {
    if matches!(command, "direct-daemon" | "lock-unit") {
        return Ok(());
    }
    let how = owner::Claim::of(command, used_before);
    owner::claim(places, id, owner::token(owner_raw)?, how)
}

/// A profile's machine: `<profile> [args…] --data <folder>`.
fn machine_command(command: &str, rest: &[String], out: &mut impl Write) -> Result<()> {
    let [id, args @ .., flag, folder] = rest else {
        bail!("{USAGE}");
    };
    let id = machine::profile_id(id)?;
    let places = machine::Places {
        data: data_arg(&[flag.clone(), folder.clone()])?,
        runs: system::runtime_dir()?.join("anclav/run"),
    };
    let sys = system::Linux;
    let owner = std::env::var(owner::OWNER_VAR).ok();
    let used_before = std::env::var(owner::USED_BEFORE_VAR).ok();
    check_command_owner(command, &places, id, owner.as_deref(), used_before.as_deref())?;
    match (command, args) {
        ("start", []) => machine::start(&places, id, &sys, &sys, &mut std::io::stdin().lock())?,
        ("start-direct", []) => {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            machine::start_direct(&places, id, &sys, &mut std::io::stdin().lock(), home.as_deref())?;
        }
        ("direct-daemon", []) => return direct_daemon::run(&places, id),
        ("stop", []) => machine::stop(&places, id, &sys, &sys)?,
        ("status" | "adopt", []) => {}
        ("forget", []) => {
            machine::forget(&places, id, &sys, &sys)?;
            owner::release(&places, id)?;
        }
        ("forget-direct", []) => {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            direct_forget::forget_direct(&places, id, &sys, home.as_deref())?;
            owner::release(&places, id)?;
        }
        ("disk", [image, size]) => {
            let size = size.parse().context("a size in MiB")?;
            machine::disk(&places, id, image, size, &sys)?;
        }
        ("init-crypt", []) => crypt::init_crypt(&places, id, &sys, &sys, &mut std::io::stdin().lock())?,
        ("unlock", []) => crypt::unlock(&places, id, &sys, &sys, &mut std::io::stdin().lock())?,
        ("lock" | "lock-unit", []) => crypt::lock(&places, id, &sys, &sys)?,
        _ => bail!("{USAGE}"),
    }
    machine::report(&places, id, &sys, &sys, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "0123456789abcdef0123456789abcdef";
    const OTHER: &str = "fedcba9876543210fedcba9876543210";

    #[test]
    fn lock_unit_skips_owner_check_while_ssh_lock_enforces_owner() {
        assert!(is_machine_command("lock-unit"));
        assert!(is_machine_command("lock"));

        let dir = tempfile::tempdir().unwrap();
        let places = machine::Places {
            data: dir.path().join("data"),
            runs: dir.path().join("run"),
        };
        owner::claim(
            &places,
            "work",
            Some(OWNER),
            owner::Claim::Make { used_before: false },
        )
        .unwrap();

        // Systemd unit subcommands run outside SSH without ANCLAV_OWNER.
        check_command_owner("lock-unit", &places, "work", None, None).unwrap();
        check_command_owner("direct-daemon", &places, "work", None, None).unwrap();

        // SSH-invoked `lock` strictly enforces ANCLAV_OWNER on owned profiles.
        assert!(check_command_owner("lock", &places, "work", None, None).is_err());
        assert!(check_command_owner("lock", &places, "work", Some(OTHER), None).is_err());
        check_command_owner("lock", &places, "work", Some(OWNER), None).unwrap();
    }
}
