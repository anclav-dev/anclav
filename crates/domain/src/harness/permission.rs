//! Per-harness default permission mode inside the isolated VM:
//! `Ask` (conservative default), `Auto` (autonomous within project), or
//! `FullAccess` (unrestricted inside the VM). Applied by each harness's
//! launcher unless the user invokes a subcommand or passes an explicit flag.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

use super::Harness;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("unknown permission mode {0}; one of: ask, auto, full-access")]
pub struct PermissionModeError(pub String);

/// Default execution permission level for a coding harness inside its VM.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionMode {
    /// Conservative default: the harness prompts as configured by its vendor.
    #[default]
    Ask,
    /// Autonomous edits and project commands without repetitive confirmations.
    Auto,
    /// Unrestricted execution inside this isolated VM.
    FullAccess,
}

impl PermissionMode {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Auto, Self::FullAccess];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Auto => "auto",
            Self::FullAccess => "full-access",
        }
    }

    pub const fn is_ask(&self) -> bool {
        matches!(self, Self::Ask)
    }
}

impl FromStr for PermissionMode {
    type Err = PermissionModeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|m| m.id() == s)
            .ok_or_else(|| PermissionModeError(s.to_owned()))
    }
}

impl fmt::Display for PermissionMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Per-harness permission modes for a profile; absent harnesses default to [`PermissionMode::Ask`].
/// Unknown harness ids on disk are skipped so older/newer catalogs stay readable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarnessPermissions(BTreeMap<Harness, PermissionMode>);

impl HarnessPermissions {
    #[must_use]
    pub fn get(&self, harness: Harness) -> PermissionMode {
        self.0.get(&harness).copied().unwrap_or_default()
    }

    pub fn set(&mut self, harness: Harness, mode: PermissionMode) {
        if mode.is_ask() {
            self.0.remove(&harness);
        } else {
            self.0.insert(harness, mode);
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for HarnessPermissions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let non_default: BTreeMap<Harness, PermissionMode> = self
            .0
            .iter()
            .filter(|(_, m)| !m.is_ask())
            .map(|(h, m)| (*h, *m))
            .collect();
        non_default.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for HarnessPermissions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = BTreeMap::<String, PermissionMode>::deserialize(deserializer)?;
        let map = raw
            .into_iter()
            .filter_map(|(id, mode)| {
                let h = Harness::from_id(&id)?;
                (!mode.is_ask()).then_some((h, mode))
            })
            .collect();
        Ok(Self(map))
    }
}

struct FlagRule {
    flags: &'static str,
    subcommands: &'static str,
    overrides: &'static str,
}

fn flag_rule(harness_id: &str, mode: PermissionMode) -> Option<FlagRule> {
    if mode.is_ask() {
        return None;
    }
    match harness_id {
        "claude-code" => Some(FlagRule {
            flags: match mode {
                PermissionMode::Auto => "--permission-mode auto",
                PermissionMode::FullAccess => "--dangerously-skip-permissions",
                PermissionMode::Ask => return None,
            },
            subcommands: "auth|mcp|config|update|doctor|setup-token|migrate-installer|plugin|install",
            overrides: "--permission-mode|--permission-mode=*|--dangerously-skip-permissions|--allow-dangerously-skip-permissions",
        }),
        "codex" => Some(FlagRule {
            flags: match mode {
                PermissionMode::Auto => "--approve-for-me",
                PermissionMode::FullAccess => "--dangerously-bypass-approvals-and-sandbox",
                PermissionMode::Ask => return None,
            },
            subcommands: "login|logout|mcp|mcp-server|app-server|completion|sandbox|features|cloud|apply|help",
            overrides: "--approve-for-me|--dangerously-bypass-approvals-and-sandbox|--full-auto|-a|--ask-for-approval|--ask-for-approval=*|-s|--sandbox|--sandbox=*",
        }),
        "kimi" => Some(FlagRule {
            flags: match mode {
                PermissionMode::Auto => "--yolo",
                PermissionMode::FullAccess => "--auto",
                PermissionMode::Ask => return None,
            },
            subcommands: "login|logout|info|mcp|acp|web|term|vis|help",
            overrides: "--auto|--yolo|-y|--yes|--auto-approve",
        }),
        // cursor-agent 2026.12.04 has no middle auto-approval mode; `--trust` trusts
        // the workspace without full command bypass (`--yolo` / `--force`).
        "cursor" => Some(FlagRule {
            flags: match mode {
                PermissionMode::Auto => "--trust",
                PermissionMode::FullAccess => "--yolo",
                PermissionMode::Ask => return None,
            },
            subcommands: "login|logout|status|whoami|about|ls|create-chat|mcp|models|update|upgrade|help",
            overrides: "--trust|--yolo|-f|--force|--mode|--mode=*",
        }),
        "copilot" => Some(FlagRule {
            flags: match mode {
                PermissionMode::Auto => "--allow-all-tools",
                PermissionMode::FullAccess => "--yolo",
                PermissionMode::Ask => return None,
            },
            subcommands: "login|logout|auth|config|help|version",
            overrides: "--yolo|--allow-all|--allow-all-tools|--allow-all-paths|--allow-all-urls",
        }),
        "antigravity" => Some(FlagRule {
            flags: match mode {
                PermissionMode::Auto => "--mode auto",
                PermissionMode::FullAccess => "--dangerously-skip-permissions",
                PermissionMode::Ask => return None,
            },
            subcommands: "login|logout|auth|config|update|help|version",
            overrides: "--mode|--mode=*|--dangerously-skip-permissions",
        }),
        _ => None,
    }
}

/// Whether `harness_id` needs a launcher script even without env overrides.
/// `OpenCode` always needs a launcher so `Ask` mode sets `OPENCODE_PERMISSION`.
pub(crate) fn needs_launcher(harness_id: &str, mode: PermissionMode) -> bool {
    harness_id == "opencode" || !mode.is_ask()
}

/// Appends the POSIX `/bin/sh` permission setup and `exec` lines for `harness_id` to `script`.
#[cfg(test)]
pub(crate) fn append_launcher_exec(
    script: &mut String,
    harness_id: &str,
    mode: PermissionMode,
    target: &str,
) {
    append_launcher_exec_with_account(script, harness_id, mode, target, false);
}

/// Appends the POSIX `/bin/sh` permission setup and `exec` lines for `harness_id`
/// to `script`, prepending `--gemini-dir "$_agy_dir"` right after `target` when
/// `agy_account` is set and `$_agy_dir` is non-empty.
pub(crate) fn append_launcher_exec_with_account(
    script: &mut String,
    harness_id: &str,
    mode: PermissionMode,
    target: &str,
    agy_account: bool,
) {
    if harness_id == "opencode" {
        let json = match mode {
            PermissionMode::Ask => {
                r#"{"edit":"ask","bash":"ask","webfetch":"ask","external_directory":"ask"}"#
            }
            PermissionMode::Auto => {
                r#"{"edit":"allow","bash":"allow","webfetch":"allow","external_directory":"ask"}"#
            }
            PermissionMode::FullAccess => r#"{"*":"allow"}"#,
        };
        let _ = writeln!(script, "if [ -z \"${{OPENCODE_PERMISSION+x}}\" ]; then");
        let _ = writeln!(script, "  export OPENCODE_PERMISSION='{json}'");
        let _ = writeln!(script, "fi");
        let _ = writeln!(script, "exec {target} \"$@\"");
        return;
    }
    let write_exec = |script: &mut String, indent: &str, extra: Option<&str>| {
        if agy_account {
            let _ = writeln!(script, "{indent}if [ -n \"$_agy_dir\" ]; then");
            match extra {
                Some(flags) => {
                    let _ = writeln!(
                        script,
                        "{indent}  exec {target} --gemini-dir \"$_agy_dir\" {flags} \"$@\""
                    );
                }
                None => {
                    let _ = writeln!(
                        script,
                        "{indent}  exec {target} --gemini-dir \"$_agy_dir\" \"$@\""
                    );
                }
            }
            let _ = writeln!(script, "{indent}fi");
        }
        match extra {
            Some(flags) => {
                let _ = writeln!(script, "{indent}exec {target} {flags} \"$@\"");
            }
            None => {
                let _ = writeln!(script, "{indent}exec {target} \"$@\"");
            }
        }
    };
    let Some(rule) = flag_rule(harness_id, mode) else {
        write_exec(script, "", None);
        return;
    };
    let _ = writeln!(script, "_skip=0");
    let _ = writeln!(script, "for _arg in \"$@\"; do");
    let _ = writeln!(script, "  case \"$_arg\" in");
    let _ = writeln!(script, "    --) break ;;");
    let _ = writeln!(
        script,
        "    {}|-h|--help|-v|-V|--version|{}) _skip=1; break ;;",
        rule.subcommands, rule.overrides
    );
    let _ = writeln!(script, "  esac");
    let _ = writeln!(script, "done");
    let _ = writeln!(script, "if [ \"$_skip\" -eq 0 ]; then");
    write_exec(script, "  ", Some(rule.flags));
    let _ = writeln!(script, "fi");
    write_exec(script, "", None);
}

#[cfg(test)]
#[path = "permission_tests.rs"]
mod tests;
