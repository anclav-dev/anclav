//! Opt-in anonymous telemetry state persisted in `settings.json`.
//!
//! Strictly OFF by default (`enabled: false`): no network traffic is sent and
//! no `install_id` is generated unless the person explicitly opts in.
//! Every persisted categorical field passes through a strict allowlist
//! normalizer so arbitrary strings or personal data are never stored or emitted.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Persisted opt-in telemetry preferences (`telemetry` in `settings.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetrySettings {
    /// Whether daily anonymous usage heartbeats are enabled (`false` by default).
    pub enabled: bool,
    /// Whether the onboarding opt-in choice has already been presented.
    pub asked: bool,
    /// Random `UUIDv4` generated only after opting in; wiped immediately on opt-out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_id: Option<String>,
    /// Unix timestamp (seconds) of the last accepted heartbeat (`2xx`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_sent_unix: Option<u64>,
    /// Allowlisted set of host editors or terminals connected to anclav.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub connected_editors: BTreeSet<String>,
    /// Allowlisted set of onboarding milestones reached on this install.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub onboarding_milestones: BTreeSet<String>,
    /// Allowlisted first-run failure category; cleared once `vm_booted_ok` is recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_run_error: Option<String>,
    /// Whether the host-tools MCP bridge has ever been used.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub host_tools_mcp_used: bool,
}

/// Normalizes a raw host editor or terminal identifier into a fixed allowlist.
#[must_use]
pub fn normalize_connected_editor(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "orca" => "orca",
        "t3code" => "t3code",
        "vscode" | "vscodium" | "windsurf" | "code" => "vscode",
        "claude" | "claude_desktop" | "claude-desktop" => "claude_desktop",
        "cursor" => "cursor",
        "terminal" | "iterm" | "iterm2" | "ghostty" | "warp" | "wezterm" | "alacritty" | "cmux" => "terminal",
        _ => "other",
    }
}

/// Normalizes a raw onboarding milestone name against the strict allowlist.
#[must_use]
pub fn normalize_onboarding_milestone(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "image_ready" => Some("image_ready"),
        "profile_created" => Some("profile_created"),
        "vm_booted_ok" => Some("vm_booted_ok"),
        "exit_connected" => Some("exit_connected"),
        "first_browser_or_agent" => Some("first_browser_or_agent"),
        _ => None,
    }
}

/// Normalizes a raw first-run failure code into a fixed allowlist.
#[must_use]
pub fn normalize_first_run_error(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "image_download_failed" => "image_download_failed",
        "kvm_unavailable" => "kvm_unavailable",
        "exit_failed" => "exit_failed",
        "vm_boot_timeout" => "vm_boot_timeout",
        _ => "other",
    }
}

impl TelemetrySettings {
    /// Records a normalized host editor or terminal. Returns `true` if the set changed.
    pub fn record_editor(&mut self, raw: &str) -> bool {
        self.connected_editors
            .insert(normalize_connected_editor(raw).to_owned())
    }

    /// Records a normalized onboarding milestone.
    ///
    /// Recording `vm_booted_ok` also clears any stored `first_run_error`.
    /// Returns `true` if any persisted state changed.
    pub fn record_milestone(&mut self, raw: &str) -> bool {
        let Some(milestone) = normalize_onboarding_milestone(raw) else {
            return false;
        };
        let mut changed = self.onboarding_milestones.insert(milestone.to_owned());
        if milestone == "vm_booted_ok" && self.first_run_error.take().is_some() {
            changed = true;
        }
        changed
    }

    /// Records a normalized first-run error while `vm_booted_ok` has not yet been reached.
    ///
    /// Returns `true` if `first_run_error` changed.
    pub fn record_first_run_error(&mut self, raw: &str) -> bool {
        if self.onboarding_milestones.contains("vm_booted_ok") {
            return false;
        }
        let normalized = normalize_first_run_error(raw);
        if self.first_run_error.as_deref() == Some(normalized) {
            return false;
        }
        self.first_run_error = Some(normalized.to_owned());
        true
    }

    /// Marks the host-tools MCP bridge as used. Returns `true` on the first transition.
    pub fn mark_host_tools_mcp_used(&mut self) -> bool {
        if self.host_tools_mcp_used {
            return false;
        }
        self.host_tools_mcp_used = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_strictly_opt_in_with_no_identifier() {
        let d = TelemetrySettings::default();
        assert!(!d.enabled);
        assert!(!d.asked);
        assert_eq!(d.install_id, None);
        assert_eq!(d.last_sent_unix, None);
        assert!(d.connected_editors.is_empty());
        assert!(d.onboarding_milestones.is_empty());
        assert_eq!(d.first_run_error, None);
        assert!(!d.host_tools_mcp_used);

        let json = serde_json::to_string(&d).unwrap();
        for omitted in [
            "install_id",
            "last_sent_unix",
            "connected_editors",
            "onboarding_milestones",
            "first_run_error",
            "host_tools_mcp_used",
        ] {
            assert!(
                !json.contains(omitted),
                "default JSON unexpectedly contains {omitted}: {json}"
            );
        }

        let parsed: TelemetrySettings = serde_json::from_str("{}").unwrap();
        assert_eq!(parsed, d);
    }

    #[test]
    fn backward_compatible_with_legacy_settings_json() {
        let legacy = r#"{"enabled":true,"asked":true,"install_id":"12345678-1234-4123-8123-123456789abc","last_sent_unix":1700000000}"#;
        let parsed: TelemetrySettings = serde_json::from_str(legacy).unwrap();
        assert!(parsed.enabled);
        assert!(parsed.asked);
        assert_eq!(
            parsed.install_id.as_deref(),
            Some("12345678-1234-4123-8123-123456789abc")
        );
        assert_eq!(parsed.last_sent_unix, Some(1_700_000_000));
        assert!(parsed.connected_editors.is_empty());
        assert!(parsed.onboarding_milestones.is_empty());
        assert_eq!(parsed.first_run_error, None);
        assert!(!parsed.host_tools_mcp_used);
    }

    #[test]
    fn round_trips_populated_fields() {
        let val = TelemetrySettings {
            enabled: true,
            asked: true,
            install_id: Some("12345678-1234-4123-8123-123456789abc".into()),
            last_sent_unix: Some(1_700_000_000),
            connected_editors: BTreeSet::from(["cursor".into(), "vscode".into()]),
            onboarding_milestones: BTreeSet::from(["image_ready".into(), "vm_booted_ok".into()]),
            first_run_error: None,
            host_tools_mcp_used: true,
        };
        let json = serde_json::to_string(&val).unwrap();
        let parsed: TelemetrySettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, val);
    }

    #[test]
    fn normalizes_connected_editors_strictly() {
        assert_eq!(normalize_connected_editor("orca"), "orca");
        assert_eq!(normalize_connected_editor(" ORCA "), "orca");
        assert_eq!(normalize_connected_editor("t3code"), "t3code");

        for alias in ["vscode", "vscodium", "windsurf", "code", " VSCode "] {
            assert_eq!(normalize_connected_editor(alias), "vscode");
        }
        for alias in ["claude", "claude_desktop", "claude-desktop", "Claude-Desktop"] {
            assert_eq!(normalize_connected_editor(alias), "claude_desktop");
        }
        assert_eq!(normalize_connected_editor("Cursor"), "cursor");
        for alias in [
            "terminal",
            "iterm",
            "iterm2",
            "ghostty",
            "warp",
            "wezterm",
            "alacritty",
            "cmux",
        ] {
            assert_eq!(normalize_connected_editor(alias), "terminal");
        }
        for unknown in ["", "   ", "zed", "neovim", "custom-editor-with-secret-path"] {
            assert_eq!(normalize_connected_editor(unknown), "other");
        }
    }

    #[test]
    fn normalizes_onboarding_milestones_strictly() {
        for valid in [
            "image_ready",
            "profile_created",
            "vm_booted_ok",
            "exit_connected",
            "first_browser_or_agent",
        ] {
            assert_eq!(normalize_onboarding_milestone(valid), Some(valid));
            assert_eq!(
                normalize_onboarding_milestone(&format!("  {}  ", valid.to_ascii_uppercase())),
                Some(valid)
            );
        }
        for invalid in ["", "   ", "vm_booted", "arbitrary_string", "first_browser"] {
            assert_eq!(normalize_onboarding_milestone(invalid), None);
        }
    }

    #[test]
    fn normalizes_first_run_errors_strictly() {
        for valid in [
            "image_download_failed",
            "kvm_unavailable",
            "exit_failed",
            "vm_boot_timeout",
            "other",
        ] {
            assert_eq!(normalize_first_run_error(valid), valid);
            assert_eq!(
                normalize_first_run_error(&format!(" {} ", valid.to_ascii_uppercase())),
                valid
            );
        }
        for unknown in [
            "",
            "dns timeout on private.internal",
            "permission denied: secret.key",
        ] {
            assert_eq!(normalize_first_run_error(unknown), "other");
        }
    }

    #[test]
    fn mutators_normalize_and_report_changes() {
        let mut s = TelemetrySettings::default();

        assert!(s.record_editor("VSCode"));
        assert!(!s.record_editor("code"));
        assert!(s.record_editor("iterm2"));
        assert!(s.record_editor("unknown-ide"));
        assert_eq!(
            s.connected_editors,
            BTreeSet::from(["other".into(), "terminal".into(), "vscode".into()])
        );

        assert!(s.mark_host_tools_mcp_used());
        assert!(s.host_tools_mcp_used);
        assert!(!s.mark_host_tools_mcp_used());
    }

    #[test]
    fn vm_booted_ok_clears_first_run_error_and_blocks_future_errors() {
        let mut s = TelemetrySettings::default();

        assert!(s.record_first_run_error("kvm_unavailable"));
        assert_eq!(s.first_run_error.as_deref(), Some("kvm_unavailable"));
        assert!(!s.record_first_run_error(" KVM_UNAVAILABLE "));

        assert!(s.record_first_run_error("unexpected raw error detail"));
        assert_eq!(s.first_run_error.as_deref(), Some("other"));

        assert!(!s.record_milestone("not_a_milestone"));
        assert!(s.record_milestone("profile_created"));
        assert_eq!(s.first_run_error.as_deref(), Some("other"));

        assert!(s.record_milestone(" VM_BOOTED_OK "));
        assert!(s.onboarding_milestones.contains("vm_booted_ok"));
        assert_eq!(s.first_run_error, None);
        assert!(!s.record_milestone("vm_booted_ok"));

        // Further first-run errors are ignored once vm_booted_ok has been recorded.
        assert!(!s.record_first_run_error("exit_failed"));
        assert_eq!(s.first_run_error, None);

        // Even if loaded with a stale error alongside vm_booted_ok, recording clears it.
        s.first_run_error = Some("vm_boot_timeout".into());
        assert!(s.record_milestone("vm_booted_ok"));
        assert_eq!(s.first_run_error, None);
    }
}
