//! What other programs keep of the command line's path and run later: the ssh
//! `Host` entries, the MCP clients' entries and the browsers' native host (and
//! the copy of the browser extension they load, kept at this build's). At
//! the app's start, off the main thread, each one that names a stale command
//! line is fixed: pointed at this run's lasting one, or, in a run that has
//! none, taken out (a path that died with its run may later be another
//! user's), and the page says so. Only a dead path is stale: a live one, even
//! another copy of anclav, is the person's choice and stays, so two copies of
//! the app never take the entries from each other.

use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use anclav_store_fs::{Layout, is_dead_cli, native_host};
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;
use crate::core::Core;

/// What the refresh does with a command line another program keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fix {
    Repoint(PathBuf),
    Remove,
}

/// The fix for `command` in a run whose lasting command line is `cli` (`None`:
/// the run has none): only a dead one ([`is_dead_cli`]) is fixed, and one that
/// names `cli` already is left as it is.
pub fn fix_for(command: &Path, cli: Option<&Path>) -> Option<Fix> {
    if !is_dead_cli(command) || cli == Some(command) {
        return None;
    }
    Some(cli.map_or(Fix::Remove, |cli| Fix::Repoint(cli.to_path_buf())))
}

pub fn refresh_soon(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("integrations".into())
        .spawn(move || refresh(&app.state::<Shared>().core, Layout::user_home().ok().as_deref()));
}

/// The refresh for `core`, with the MCP clients' configs under `home`.
pub fn refresh(core: &Core, home: Option<&Path>) {
    let lasting = core.ensure_lasting_cli().is_ok() && core.cli.exists();
    let cli = lasting.then_some(core.cli.as_path());
    let fix = |command: &Path| fix_for(command, cli);
    let mut taken_out = false;
    if lasting {
        crate::agent_ssh::refresh(core);
    } else {
        taken_out |= crate::agent_ssh::take_out_dead(core);
    }
    if let Some(home) = home {
        // An install made up to 0.3.7 lets in a Firefox id anyone could claim.
        if let Err(e) = native_host::retire_firefox_ids(home, core.layout.home()) {
            eprintln!("anclav: Firefox native host manifest not updated: {e}");
        }
        let mcp = crate::mcp_clients::refresh_in(home, &fix);
        taken_out |= mcp.changed && !lasting;
        *core
            .integrations_by_hand
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = mcp.by_hand;
    }
    taken_out |= fix_native_host(core.layout.home(), &fix);
    refresh_extension_copy(
        core.layout.home(),
        crate::browser_transfer::extension_dir().as_deref(),
    );
    if taken_out {
        core.integrations_off.store(true, Ordering::Release);
    }
}

/// After an update of the app, the copy of its extension (`source`) the person
/// loaded in a browser is brought to this build's version, in place (the
/// browser keeps it; the extension reloads itself when the native host names
/// a newer version). A copy never made is left unmade.
fn refresh_extension_copy(data_dir: &Path, source: Option<&Path>) {
    let Some(source) = source.filter(|_| data_dir.join(native_host::EXTENSION_COPY_DIR).is_dir()) else {
        return;
    };
    if let Err(e) = crate::browser_transfer::sync_copy_from(source, data_dir) {
        eprintln!("anclav: browser extension copy not updated: {e}");
    }
}

/// `true` when the wrapper was taken out.
fn fix_native_host(data_dir: &Path, fix: &dyn Fn(&Path) -> Option<Fix>) -> bool {
    let Some(target) = native_host::wrapper_target(data_dir) else {
        return false;
    };
    match fix(&target) {
        Some(Fix::Repoint(cli)) => {
            if let Err(e) = native_host::rewrite_wrapper(data_dir, &cli) {
                eprintln!("anclav: native host wrapper not refreshed: {e}");
            }
            false
        }
        Some(Fix::Remove) => native_host::remove_wrapper(data_dir).unwrap_or_else(|e| {
            eprintln!("anclav: native host wrapper naming a dead command line not removed: {e}");
            false
        }),
        None => false,
    }
}

#[cfg(test)]
#[path = "integrations_tests.rs"]
mod tests;
