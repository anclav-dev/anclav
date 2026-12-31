//! The agent runs from the system layer (ADR 0012): a read-only disk the
//! machine's initrd mounts before its own system starts, with the agent and its
//! units. On every boot it settles the disk around it: what earlier images put
//! there goes, and the names programs open pages with point at this agent.
//! Nothing here is needed to answer the host, so a failure is only reported.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use anyhow::{Context, Result};

use crate::apply::harden_state_and_ssh_dirs;
use crate::browser_layer;
use crate::rules::{
    AGENT_NAME, AtOpener, LINK_DIR, MOTD, OLD_SOURCES_LIST, OLD_SYSTEM_FILES, OPENERS, SOURCES,
    SSHD_CONFIG_DIR, SSHD_DIR_MODE, SSHD_FILE_MODE, SSHD_LOGIN_FILE, SSHD_LOGIN_TEXT, SYSTEM_LAYER_DIR,
    UNAME_BANNER, banner_steps, drop_old_sources_list, is_agent_link, replace_opener, stale_link,
};
use crate::system::write_if_changed;

pub fn settle() {
    if let Err(e) = try_settle() {
        eprintln!("guest-agent: {e:#}");
    }
}

fn try_settle() -> Result<()> {
    let exe = std::env::current_exe().context("find the agent's binary")?;
    // An agent run from anywhere else (a test, a disk made before) leaves the
    // disk as it is: what it would remove may be what runs.
    if !exe.starts_with(SYSTEM_LAYER_DIR) {
        return Ok(());
    }
    for old in OLD_SYSTEM_FILES {
        match fs::remove_file(old) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                return Err(e).with_context(|| format!("remove {old}"));
            }
            _ => {}
        }
    }
    let read = |path: &str| fs::read_to_string(path).ok();
    if drop_old_sources_list(read(OLD_SOURCES_LIST).as_deref(), read(SOURCES).as_deref()) {
        fs::remove_file(OLD_SOURCES_LIST).with_context(|| format!("remove {OLD_SOURCES_LIST}"))?;
    }
    sync_browser_openers_with_exe(browser_layer::has_layer(), &exe)?;
    remove_stale_links()?;
    settle_login_banner(&read)?;
    harden_state_and_ssh_dirs()
}

/// Ensures `/usr/local/bin/{x-www-browser,xdg-open}` exist when the browser
/// layer is attached, and removes stale agent symlinks when it is absent.
pub fn sync_browser_openers(enable: bool) -> Result<()> {
    let exe = std::env::current_exe().context("find the agent's binary")?;
    if exe.file_name().is_none_or(|n| n != AGENT_NAME) {
        return Ok(());
    }
    sync_browser_openers_with_exe(enable, &exe)
}

fn sync_browser_openers_with_exe(enable: bool, exe: &Path) -> Result<()> {
    for name in OPENERS {
        let link = Path::new(name);
        let at = at_opener(link);
        if enable {
            if !replace_opener(&at, exe) {
                continue;
            }
            if let Some(parent) = link.parent() {
                fs::create_dir_all(parent)?;
            }
            let tmp = link.with_extension("guest-agent.tmp");
            let _ = fs::remove_file(&tmp);
            symlink(exe, &tmp).with_context(|| format!("link {name}"))?;
            fs::rename(&tmp, link).with_context(|| format!("link {name}"))?;
        } else if is_agent_link(&at) {
            match fs::remove_file(link) {
                Err(e) if e.kind() != ErrorKind::NotFound => {
                    return Err(e).with_context(|| format!("remove {name}"));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// Our links an earlier image left that are not today's ([`stale_link`]): with
/// them a tool's name would start this binary as something it is not.
fn remove_stale_links() -> Result<()> {
    let entries = match fs::read_dir(LINK_DIR) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        entries => entries.with_context(|| format!("list {LINK_DIR}"))?,
    };
    for entry in entries.flatten() {
        let link = entry.path();
        if let Ok(target) = fs::read_link(&link)
            && stale_link(&link, &target)
        {
            fs::remove_file(&link).with_context(|| format!("remove {}", link.display()))?;
        }
    }
    Ok(())
}

/// An ssh session opens with the terminal's own greeting only: sshd's motd is
/// off, `ForceCommand` routes through the session shell, and Debian's own
/// banner files go from a disk that still has them.
fn settle_login_banner(read: &impl Fn(&str) -> Option<String>) -> Result<()> {
    let sshd_dir = Path::new(SSHD_CONFIG_DIR);
    fs::create_dir_all(sshd_dir)?;
    fs::set_permissions(sshd_dir, fs::Permissions::from_mode(SSHD_DIR_MODE))?;
    let login_file = Path::new(SSHD_LOGIN_FILE);
    write_if_changed(login_file, SSHD_LOGIN_TEXT)?;
    fs::set_permissions(login_file, fs::Permissions::from_mode(SSHD_FILE_MODE))?;
    let steps = banner_steps(read(MOTD).as_deref(), read(UNAME_BANNER).as_deref());
    if steps.empty_motd {
        write_if_changed(Path::new(MOTD), "")?;
    }
    if steps.remove_uname {
        fs::remove_file(UNAME_BANNER).with_context(|| format!("remove {UNAME_BANNER}"))?;
    }
    Ok(())
}

/// What stands at an opener's path now.
fn at_opener(link: &Path) -> AtOpener {
    match fs::symlink_metadata(link) {
        Err(e) if e.kind() == ErrorKind::NotFound => AtOpener::Nothing,
        Ok(meta) if meta.file_type().is_symlink() => {
            fs::read_link(link).map_or(AtOpener::Other, AtOpener::Link)
        }
        _ => AtOpener::Other,
    }
}
