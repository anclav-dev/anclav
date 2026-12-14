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
pub(crate) fn append_launcher_exec(
    script: &mut String,
    harness_id: &str,
    mode: PermissionMode,
    target: &str,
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
    let Some(rule) = flag_rule(harness_id, mode) else {
        let _ = writeln!(script, "exec {target} \"$@\"");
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
    let _ = writeln!(script, "  exec {target} {} \"$@\"", rule.flags);
    let _ = writeln!(script, "fi");
    let _ = writeln!(script, "exec {target} \"$@\"");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_mode_round_trips_and_defaults_to_ask() {
        assert_eq!(PermissionMode::default(), PermissionMode::Ask);
        for mode in PermissionMode::ALL {
            assert_eq!(mode.id().parse::<PermissionMode>(), Ok(mode));
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(json, format!("\"{}\"", mode.id()));
            assert_eq!(serde_json::from_str::<PermissionMode>(&json).unwrap(), mode);
        }
        assert!("yolo".parse::<PermissionMode>().is_err());
    }

    #[test]
    fn harness_permissions_skips_unknown_harnesses_and_omits_default_ask() {
        let parsed: HarnessPermissions =
            serde_json::from_str(r#"{"unknown-cli":"auto","claude-code":"auto","codex":"ask"}"#).unwrap();
        assert_eq!(parsed.get(Harness::ClaudeCode), PermissionMode::Auto);
        assert_eq!(parsed.get(Harness::Codex), PermissionMode::Ask);
        let written = serde_json::to_string(&parsed).unwrap();
        assert_eq!(written, r#"{"claude-code":"auto"}"#);

        let mut perms = parsed;
        perms.set(Harness::ClaudeCode, PermissionMode::Ask);
        assert!(perms.is_empty());
    }

    #[test]
    fn launcher_scripts_map_verified_flags_and_respect_user_overrides() {
        let mut s = String::new();
        append_launcher_exec(&mut s, "claude-code", PermissionMode::Auto, "/opt/bin/claude");
        assert!(s.contains("--permission-mode auto"));
        assert!(s.contains("--) break ;;"));
        assert!(s.contains("auth|"));
        assert!(s.contains("--dangerously-skip-permissions"));

        let mut kimi_auto = String::new();
        append_launcher_exec(&mut kimi_auto, "kimi", PermissionMode::Auto, "/opt/bin/kimi");
        assert!(kimi_auto.contains("exec /opt/bin/kimi --yolo \"$@\""));
        let mut kimi_full = String::new();
        append_launcher_exec(
            &mut kimi_full,
            "kimi",
            PermissionMode::FullAccess,
            "/opt/bin/kimi",
        );
        assert!(kimi_full.contains("exec /opt/bin/kimi --auto \"$@\""));

        let mut agy_auto = String::new();
        append_launcher_exec(&mut agy_auto, "antigravity", PermissionMode::Auto, "/opt/bin/agy");
        assert!(agy_auto.contains("exec /opt/bin/agy --mode auto \"$@\""));
        assert!(agy_auto.contains("--dangerously-skip-permissions"));
        let mut agy_full = String::new();
        append_launcher_exec(
            &mut agy_full,
            "antigravity",
            PermissionMode::FullAccess,
            "/opt/bin/agy",
        );
        assert!(agy_full.contains("exec /opt/bin/agy --dangerously-skip-permissions \"$@\""));

        let mut codex_auto = String::new();
        append_launcher_exec(&mut codex_auto, "codex", PermissionMode::Auto, "/opt/bin/codex");
        assert!(
            !codex_auto.contains("|resume|")
                && !codex_auto.contains("|fork|")
                && !codex_auto.contains("|review|")
        );
        assert!(codex_auto.contains("login|"));

        let mut cursor_auto = String::new();
        append_launcher_exec(
            &mut cursor_auto,
            "cursor",
            PermissionMode::Auto,
            "/opt/bin/cursor-agent",
        );
        assert!(cursor_auto.contains("exec /opt/bin/cursor-agent --trust \"$@\""));
        assert!(cursor_auto.contains("--trust|--yolo|"));
        assert!(!cursor_auto.contains("--auto-review"));
        assert!(!cursor_auto.contains("|resume|"));

        let mut cursor_full = String::new();
        append_launcher_exec(
            &mut cursor_full,
            "cursor",
            PermissionMode::FullAccess,
            "/opt/bin/cursor-agent",
        );
        assert!(cursor_full.contains("exec /opt/bin/cursor-agent --yolo \"$@\""));
        assert!(!cursor_full.contains("exec /opt/bin/cursor-agent --trust"));

        let mut opencode_ask = String::new();
        append_launcher_exec(
            &mut opencode_ask,
            "opencode",
            PermissionMode::Ask,
            "/opt/bin/opencode",
        );
        assert!(opencode_ask.contains("OPENCODE_PERMISSION+x"));
        assert!(opencode_ask.contains(
            r#"export OPENCODE_PERMISSION='{"edit":"ask","bash":"ask","webfetch":"ask","external_directory":"ask"}'"#
        ));

        let mut opencode = String::new();
        append_launcher_exec(
            &mut opencode,
            "opencode",
            PermissionMode::FullAccess,
            "/opt/bin/opencode",
        );
        assert!(opencode.contains("OPENCODE_PERMISSION+x"));
        assert!(opencode.contains(r#"export OPENCODE_PERMISSION='{"*":"allow"}'"#));

        for h in Harness::ALL {
            for mode in PermissionMode::ALL {
                let mut out = String::new();
                append_launcher_exec(&mut out, h.id(), mode, "/opt/bin/tool");
                assert!(out.contains("exec /opt/bin/tool"), "{h:?} {mode:?}");
                let lower = out.to_lowercase();
                assert!(!lower.contains("anclav") && !lower.contains("enclave"));
            }
        }
    }
}
