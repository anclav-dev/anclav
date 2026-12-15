//! `FreeDesktop` Secret Service CLI (`secret-tool`) subprocess helpers for Linux.

use std::io::Write;
use std::process::{Command, Stdio};

use zeroize::Zeroizing;

const SECRET_TOOL_BIN: &str = "secret-tool";

/// Returns whether a `FreeDesktop` Secret Service session appears usable.
pub(crate) fn available() -> bool {
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty());
    if !has_dbus {
        return false;
    }
    Command::new(SECRET_TOOL_BIN)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

pub(super) fn lookup(service: &str, account: &str) -> Option<Zeroizing<String>> {
    if !available() {
        return None;
    }
    let out = Command::new(SECRET_TOOL_BIN)
        .args(["lookup", "service", service, "account", account])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(Zeroizing::new(trimmed.to_owned()))
}

pub(super) fn store(service: &str, account: &str, encoded: &str) -> bool {
    if !available() {
        return false;
    }
    let Ok(mut child) = Command::new(SECRET_TOOL_BIN)
        .args([
            "store",
            "--label=anclav vault master key",
            "service",
            service,
            "account",
            account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(encoded.as_bytes()).is_ok());
    // Always reap `secret-tool` even when writing stdin failed.
    let exited_ok = child.wait().is_ok_and(|s| s.success());
    written && exited_ok
}

pub(super) fn clear(service: &str, account: &str) {
    if !available() {
        return;
    }
    let _ = Command::new(SECRET_TOOL_BIN)
        .args(["clear", "service", service, "account", account])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub(super) fn accounts(service: &str) -> Vec<String> {
    if !available() {
        return Vec::new();
    }
    let Ok(out) = Command::new(SECRET_TOOL_BIN)
        .args(["search", "--all", "service", service])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.trim().strip_prefix("attribute.account = "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
