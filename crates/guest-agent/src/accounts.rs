//! The harnesses' accounts as the machine's user sees them (ADR 0010): delegates
//! to [`anclav_accounts`] while hooking project workspace-trust updates when new
//! account slot directories are created inside the guest VM.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::path::Path;

/// The argument that makes this binary answer one ask about accounts.
pub const ACCOUNTS_ARG: &str = anclav_accounts::ACCOUNTS_ARG;

/// The child's side: one ask on stdin, its outcome on stdout.
pub fn serve() -> anyhow::Result<()> {
    anclav_accounts::serve_with_on_made(&trust_projects)
}

/// The projects trusted in the new folders too, as in the tool's own place.
#[cfg(target_os = "linux")]
fn trust_projects(home: &Path) {
    let Ok(entries) = std::fs::read_dir(home.join("work")) else {
        return;
    };
    for entry in entries.flatten() {
        // A project that is no plain folder is refused there; nothing else to do.
        let _ = crate::workspace_trust::trust_synced_dir(home, &entry.path());
    }
}

#[cfg(not(target_os = "linux"))]
fn trust_projects(_: &Path) {}
