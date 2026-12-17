//! Workspace trust in each account folder of a harness (ADR 0037): a tool
//! pointed at an account of its own keeps its settings there, so a project is
//! trusted there as in the tool's own place. The folders are opened one level
//! at a time without following links, as the rest of the trust is written.

use std::fs;
use std::os::fd::OwnedFd;
use std::path::Path;

use anclav_domain::{Harness, SlotId};
use anyhow::{Context, Result};
use rustix::fs::{Mode, OFlags, openat};

use super::formats::{update_claude_json, update_codex_toml, update_copilot_json, update_kimi_toml};
use super::{CLAUDE_CONFIG_MAX, InstalledTrustTargets, SMALL_CONFIG_MAX, update_fd_file};

type Update = fn(Option<&[u8]>, &str) -> Result<Option<Vec<u8>>>;

/// Per harness: its trust flag, the file it keeps in its folder and how the
/// trust is written into it.
const PARTS: [(u8, Harness, &str, u64, Update); 4] = [
    (
        InstalledTrustTargets::CLAUDE,
        Harness::ClaudeCode,
        ".claude.json",
        CLAUDE_CONFIG_MAX,
        update_claude_json,
    ),
    (
        InstalledTrustTargets::CODEX,
        Harness::Codex,
        "config.toml",
        SMALL_CONFIG_MAX,
        update_codex_toml,
    ),
    (
        InstalledTrustTargets::KIMI,
        Harness::Kimi,
        "config.toml",
        SMALL_CONFIG_MAX,
        update_kimi_toml,
    ),
    (
        InstalledTrustTargets::COPILOT,
        Harness::Copilot,
        "config.json",
        SMALL_CONFIG_MAX,
        update_copilot_json,
    ),
];

/// Writes the trust of `project_path` into every account folder of the
/// installed harnesses; each failure goes to `record`.
pub(super) fn trust_in_accounts(
    home: &Path,
    home_fd: &OwnedFd,
    project_path: &str,
    owner: Option<(u32, u32)>,
    targets: InstalledTrustTargets,
    record: &mut dyn FnMut(&str, Result<()>),
) {
    for (flag, harness, name, max, update) in PARTS {
        if !targets.has(flag) {
            continue;
        }
        let rel = harness.accounts_dir();
        let Ok(entries) = fs::read_dir(home.join(&rel)) else {
            continue;
        };
        let Ok(root) = open_nofollow(home_fd, &rel) else {
            continue;
        };
        for entry in entries.flatten() {
            let folder = entry.file_name().to_string_lossy().into_owned();
            if SlotId::parse(&folder).is_none_or(SlotId::is_first) {
                continue;
            }
            let done = open_nofollow(&root, &folder)
                .and_then(|dir| update_fd_file(&dir, name, max, owner, |old| update(old, project_path)));
            record(harness.id(), done);
        }
    }
}

/// The folder `rel` under `base`, each step a directory, never a link.
fn open_nofollow(base: &OwnedFd, rel: &str) -> Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut parts = rel.split('/');
    let first = parts.next().unwrap_or(rel);
    let mut fd = openat(base, first, flags, Mode::empty()).with_context(|| format!("open {first}"))?;
    for part in parts {
        fd = openat(&fd, part, flags, Mode::empty()).with_context(|| format!("open {part}"))?;
    }
    Ok(fd)
}
