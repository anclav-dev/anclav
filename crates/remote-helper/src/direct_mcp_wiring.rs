//! User-level harness MCP server registration for `DirectHost` VPS computer tools (ADR 0038).
//!
//! Registers or cleanly removes ONLY the `"computer-tools"` stdio MCP server
//! (`<home>/.local/bin/host-tools-mcp`) in non-root `$HOME` configs without
//! touching any other user settings:
//! - Claude Code: `~/.claude.json` (+ existing slot dirs under
//!   `~/.config/claude-accounts/<slot>/.claude.json` and
//!   `~/.local/state/agent-accounts/claude-code/<slot>/.claude.json`)
//! - Codex: `~/.codex/config.toml` (via `toml_edit`)
//! - `OpenCode`: `~/.config/opencode/opencode.json`
//! - Kimi: `~/.kimi-code/config.toml` (via `toml_edit`)
//!
//! Only creates or updates a harness config when that harness is installed or
//! its config already exists.

#[path = "direct_mcp_wiring_formats.rs"]
mod formats;

use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anclav_domain::{DIRECT_HARNESS_DIR, Harness, LEGACY_DIRECT_HARNESS_DIR, SlotId};
use anyhow::{Context, Result, bail};
use rustix::fs::{Mode, OFlags, open};

use crate::direct_tools::{HOST_TOOLS_MCP_BIN_NAME, LOCAL_BIN_REL, remove_if_present, write_if_changed};

pub use formats::{FileAction, update_claude_json, update_opencode_json, update_toml_mcp};

/// Registered MCP server name across all harnesses.
pub const SERVER_NAME: &str = "computer-tools";

const CLAUDE_CONFIG_MAX: u64 = 4 << 20;
const USER_CONFIG_MAX: u64 = 256 * 1024;
const NEW_FILE_MODE: u32 = 0o600;
const SYSTEM_BIN_DIRS: &[&str] = &["/usr/local/bin", "/usr/bin"];
const CLAUDE_CONFIG_ACCOUNTS_REL: &str = ".config/claude-accounts";

/// Registers or removes `"computer-tools"` across installed harnesses in `home`.
pub fn sync_direct_mcp_wiring(home: &Path, enabled: bool) -> Result<()> {
    sync_direct_mcp_wiring_in(home, enabled, SYSTEM_BIN_DIRS)
}

/// Removes ONLY `"computer-tools"` from any existing harness configs in `home`.
pub fn remove_direct_mcp_wiring(home: &Path) {
    let _ = sync_direct_mcp_wiring_in(home, false, &[]);
}

/// Testable core accepting custom global binary search directories.
pub(crate) fn sync_direct_mcp_wiring_in(home: &Path, enabled: bool, system_bins: &[&str]) -> Result<()> {
    if !home.is_dir() {
        return Ok(());
    }
    let command = home.join(LOCAL_BIN_REL).join(HOST_TOOLS_MCP_BIN_NAME);
    let command_str = command.to_string_lossy();
    let mut first_err: Option<anyhow::Error> = None;
    let mut record = |label: &str, res: Result<()>| {
        if let Err(e) = res {
            eprintln!("anclav-remote: computer tools MCP wiring ({label}): {e:#}");
            if first_err.is_none() {
                first_err = Some(e);
            }
        }
    };

    let codex_path = home.join(".codex/config.toml");
    if !enabled || harness_present(home, Harness::Codex, "codex", &codex_path, system_bins) {
        record(
            "codex",
            apply_user_file(&codex_path, USER_CONFIG_MAX, |old| {
                update_toml_mcp(old, &command_str, enabled, "codex")
            }),
        );
    }

    let kimi_path = home.join(".kimi-code/config.toml");
    if !enabled || harness_present(home, Harness::Kimi, "kimi", &kimi_path, system_bins) {
        record(
            "kimi",
            apply_user_file(&kimi_path, USER_CONFIG_MAX, |old| {
                update_toml_mcp(old, &command_str, enabled, "kimi")
            }),
        );
    }

    let opencode_path = home.join(".config/opencode/opencode.json");
    if !enabled || harness_present(home, Harness::OpenCode, "opencode", &opencode_path, system_bins) {
        record(
            "opencode",
            apply_user_file(&opencode_path, USER_CONFIG_MAX, |old| {
                update_opencode_json(old, &command_str, enabled)
            }),
        );
    }

    let claude_path = home.join(".claude.json");
    let claude_present = harness_present(home, Harness::ClaudeCode, "claude", &claude_path, system_bins)
        || home.join(".claude").is_dir();
    if !enabled || claude_present {
        record(
            "claude",
            apply_user_file(&claude_path, CLAUDE_CONFIG_MAX, |old| {
                update_claude_json(old, &command_str, enabled)
            }),
        );
    }
    sync_claude_slots(home, &command_str, enabled, &mut record);

    match first_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn sync_claude_slots(home: &Path, command: &str, enabled: bool, record: &mut impl FnMut(&str, Result<()>)) {
    let account_roots = [
        home.join(CLAUDE_CONFIG_ACCOUNTS_REL),
        home.join(Harness::ClaudeCode.accounts_dir()),
    ];
    for root in account_roots {
        if fs::symlink_metadata(&root).is_ok_and(|m| m.file_type().is_symlink()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let folder = entry.file_name().to_string_lossy().into_owned();
            let numeric_only = root.ends_with(Harness::ClaudeCode.id());
            if folder.starts_with('.')
                || (numeric_only && SlotId::parse(&folder).is_none_or(SlotId::is_first))
            {
                continue;
            }
            let slot_dir = entry.path();
            if !fs::symlink_metadata(&slot_dir).is_ok_and(|m| m.file_type().is_dir()) {
                continue;
            }
            let target = slot_dir.join(".claude.json");
            record(
                "claude slot",
                apply_user_file(&target, CLAUDE_CONFIG_MAX, |old| {
                    update_claude_json(old, command, enabled)
                }),
            );
        }
    }
}

fn harness_present(
    home: &Path,
    harness: Harness,
    cmd: &str,
    config_path: &Path,
    system_bins: &[&str],
) -> bool {
    let config_dir_exists = config_path.parent().is_some_and(|p| p != home && p.is_dir());
    config_path.exists()
        || config_dir_exists
        || home.join(DIRECT_HARNESS_DIR).join(harness.id()).is_dir()
        || home.join(LEGACY_DIRECT_HARNESS_DIR).join(harness.id()).is_dir()
        || home.join(LOCAL_BIN_REL).join(cmd).exists()
        || system_bins.iter().any(|dir| Path::new(dir).join(cmd).exists())
}

fn apply_user_file(
    path: &Path,
    max_bytes: u64,
    transform: impl FnOnce(Option<&[u8]>) -> Result<FileAction>,
) -> Result<()> {
    let (existing, mode) = match open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    ) {
        Ok(fd) => {
            let file = File::from(fd);
            let meta = file
                .metadata()
                .with_context(|| format!("stat {}", path.display()))?;
            if !meta.file_type().is_file() {
                bail!("refusing non-regular file at {}", path.display());
            }
            if meta.len() > max_bytes {
                bail!("{} exceeds size limit", path.display());
            }
            let mut bytes = Vec::new();
            file.take(max_bytes.saturating_add(1))
                .read_to_end(&mut bytes)
                .with_context(|| format!("read {}", path.display()))?;
            if bytes.len() as u64 > max_bytes {
                bail!("{} exceeds size limit", path.display());
            }
            (Some(bytes), meta.permissions().mode() & 0o7777)
        }
        Err(rustix::io::Errno::NOENT) => (None, NEW_FILE_MODE),
        Err(rustix::io::Errno::LOOP) => bail!("refusing symlink at {}", path.display()),
        Err(e) => {
            let err = std::io::Error::from(e);
            if err.kind() == ErrorKind::NotFound {
                (None, NEW_FILE_MODE)
            } else {
                return Err(err).with_context(|| format!("open {}", path.display()));
            }
        }
    };
    match transform(existing.as_deref())? {
        FileAction::Unchanged => Ok(()),
        FileAction::Remove => remove_if_present(path).with_context(|| format!("remove {}", path.display())),
        FileAction::Write(bytes) => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
            }
            write_if_changed(path, &bytes, mode).with_context(|| format!("write {}", path.display()))
        }
    }
}

#[cfg(test)]
#[path = "direct_mcp_tests.rs"]
mod tests;
