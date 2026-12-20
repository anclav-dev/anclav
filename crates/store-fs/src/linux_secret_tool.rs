//! `FreeDesktop` Secret Service CLI (`secret-tool`) subprocess helpers for Linux.
//! The program is found in absolute folders only and runs with a fixed `PATH`
//! and only the session's bus in its environment (ADR 0021); the master key goes
//! in on its stdin and comes out on `lookup`'s stdout (or `search`'s stderr in
//! `libsecret`), held in memory wiped on drop. Error output is never shown (it
//! may quote an item or unlocked secret).

use std::io::{self, Write};
use std::process::{Command, ExitStatus, Output, Stdio};

use zeroize::Zeroizing;

use crate::manager_program::host_command;

const SECRET_TOOL_BIN: &str = "secret-tool";
/// What `secret-tool` needs of the session: its bus.
const SESSION_ENV: [&str; 3] = ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "HOME"];

fn command() -> Option<Command> {
    host_command(SECRET_TOOL_BIN, &SESSION_ENV)
}

/// Whether `secret-tool` invoked with no arguments linked and ran cleanly.
/// `libsecret` does not support `--version` and exits with status 2 (usage) when
/// given no arguments; exit 126/127 or termination by signal indicates a broken
/// binary or missing shared library.
fn is_usable_status(status: ExitStatus) -> bool {
    status.code().is_some_and(|c| c != 126 && c != 127)
}

/// Returns whether a `FreeDesktop` Secret Service session appears usable.
pub(crate) fn available() -> bool {
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty());
    has_dbus
        && command().is_some_and(|mut c| {
            c.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(is_usable_status)
        })
}

fn run(args: &[&str]) -> io::Result<Output> {
    let mut command = command().ok_or_else(|| io::Error::other("secret-tool is not installed"))?;
    command.args(args).stdin(Stdio::null()).output()
}

fn failed() -> io::Error {
    io::Error::other("the Secret Service could not be asked for the vault master key")
}

/// The item stored for `account`. `Ok(None)` only when the keyring answered
/// that there is none, or when no keyring is reachable in this session at all;
/// any other failure (a locked keyring, a dismissed unlock prompt, D-Bus timing
/// out) is an error, so that no key is ever made anew over one that exists.
pub(super) fn lookup(service: &str, account: &str) -> io::Result<Option<Zeroizing<String>>> {
    if !available() {
        return Ok(None);
    }
    let out = run(&["lookup", "service", service, "account", account])?;
    read_lookup(out, || exists(service, account))
}

/// What `secret-tool lookup` answered; `exists` asks whether an item is
/// stored at all (locked or not) when nothing was printed.
fn read_lookup(
    out: Output,
    exists: impl FnOnce() -> io::Result<bool>,
) -> io::Result<Option<Zeroizing<String>>> {
    let stdout = Zeroizing::new(out.stdout);
    let stderr = Zeroizing::new(out.stderr);
    if out.status.success() {
        let text = std::str::from_utf8(&stdout).map_err(|_| failed())?.trim();
        return Ok((!text.is_empty()).then(|| Zeroizing::new(text.to_owned())));
    }
    // `secret-tool lookup` exits with 1 both when nothing matches and on an
    // error; only an error prints.
    if !stderr.is_empty() || out.status.code() != Some(1) {
        return Err(failed());
    }
    // Nothing printed: no unlocked item matches. A locked one would not be
    // returned either, so make sure there is none at all.
    if exists()? {
        return Err(io::Error::other(
            "the keyring holding the vault master key is locked",
        ));
    }
    Ok(None)
}

/// Extracts `attribute.account = <value>` entries from `secret-tool search`
/// output across both `stderr` (where real `libsecret` writes via `g_printerr`)
/// and `stdout` (variants), borrowing lines directly from `Zeroizing` buffers so
/// `secret = ...` values are never copied into unzeroized memory.
fn parse_search_accounts<'a>(stdout: &'a [u8], stderr: &'a [u8]) -> impl Iterator<Item = &'a str> {
    [stderr, stdout]
        .into_iter()
        .flat_map(|bytes| bytes.split(|&b| b == b'\n'))
        .filter_map(|line| std::str::from_utf8(line).ok())
        .filter_map(|line| line.trim().strip_prefix("attribute.account = "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Whether any item (locked or not) is stored for `account`.
fn exists(service: &str, account: &str) -> io::Result<bool> {
    let out = run(&["search", "--all", "service", service, "account", account])?;
    read_search(out, account)
}

/// Whether `secret-tool search --all` listed an item of `account`.
fn read_search(out: Output, account: &str) -> io::Result<bool> {
    // `search` prints unlocked secrets on stderr (`libsecret`) or stdout:
    // wipe both buffers on drop and never include output in errors.
    let stdout = Zeroizing::new(out.stdout);
    let stderr = Zeroizing::new(out.stderr);
    if !out.status.success() {
        if stderr.is_empty() && stdout.is_empty() && out.status.code() == Some(1) {
            return Ok(false);
        }
        return Err(failed());
    }
    Ok(parse_search_accounts(&stdout, &stderr).any(|found| found == account))
}

pub(super) fn store(service: &str, account: &str, encoded: &str) -> bool {
    if !available() {
        return false;
    }
    let Some(Ok(mut child)) = command().map(|mut c| {
        c.args([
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
    }) else {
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
    if let Some(mut c) = command() {
        let _ = c
            .args(["clear", "service", service, "account", account])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn read_accounts(out: Output) -> Vec<String> {
    // `search` prints unlocked secrets on stderr (`libsecret`) or stdout:
    // wipe both buffers on drop.
    let stdout = Zeroizing::new(out.stdout);
    let stderr = Zeroizing::new(out.stderr);
    if !out.status.success() {
        return Vec::new();
    }
    let mut found: Vec<String> = Vec::new();
    for account in parse_search_accounts(&stdout, &stderr) {
        if !found.iter().any(|existing| existing.as_str() == account) {
            found.push(account.to_owned());
        }
    }
    found
}

pub(super) fn accounts(service: &str) -> Vec<String> {
    if !available() {
        return Vec::new();
    }
    let Ok(out) = run(&["search", "--all", "service", service]) else {
        return Vec::new();
    };
    read_accounts(out)
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    const ACCOUNT: &str = "0123456789abcdef.master";

    fn said(code: i32, stdout: &str, stderr: &str) -> Output {
        Output {
            status: ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: stderr.as_bytes().to_vec(),
        }
    }

    fn listed_locked(account: &str) -> String {
        format!(
            "[/org/freedesktop/secrets/collection/login/1]\n\
             label = anclav vault master key\n\
             schema = org.freedesktop.Secret.Generic\n\
             attribute.service = anclav.vault\n\
             attribute.account = {account}\n"
        )
    }

    fn listed_unlocked(account: &str, secret: &str) -> String {
        format!(
            "[/org/freedesktop/secrets/collection/login/1]\n\
             label = anclav vault master key\n\
             secret = {secret}\n\
             created = 2026-01-01 00:00:00\n\
             modified = 2026-01-01 00:00:00\n\
             schema = org.freedesktop.Secret.Generic\n\
             attribute.service = anclav.vault\n\
             attribute.account = {account}\n"
        )
    }

    #[test]
    fn a_missing_key_is_told_from_a_locked_one_and_from_a_failure() {
        let unasked = || -> io::Result<bool> { unreachable!("a printed answer settles it") };
        // Found.
        let found = read_lookup(said(0, "a2V5\n", ""), unasked).unwrap();
        assert_eq!(found.as_deref().map(String::as_str), Some("a2V5"));
        // An error is printed: a failure, never "none", and stderr is never echoed.
        let err = read_lookup(said(1, "", "Cannot autolaunch D-Bus"), unasked).unwrap_err();
        assert!(!err.to_string().contains("D-Bus"), "{err}");
        // Real libsecret writes `search --all` results (including unlocked `secret = ...`)
        // to stderr: another account means none for `ACCOUNT`.
        let other = listed_unlocked("another.master", "super-secret-value");
        let none = read_search(said(0, "", &other), ACCOUNT).unwrap();
        assert!(!none);
        assert!(read_lookup(said(1, "", ""), || Ok(none)).unwrap().is_none());
        // Silent exit 1 with a locked item listed on stderr: an error, never a new key.
        let locked = read_search(said(0, "", &listed_locked(ACCOUNT)), ACCOUNT).unwrap();
        assert!(locked);
        let err = read_lookup(said(1, "", ""), || Ok(locked)).unwrap_err();
        assert!(err.to_string().contains("locked"), "{err}");
        // Unlocked item on stderr and variant output on stdout both match.
        assert!(
            read_search(said(0, "", &listed_unlocked(ACCOUNT, "unlocked-secret")), ACCOUNT).unwrap()
        );
        assert!(read_search(said(0, &listed_locked(ACCOUNT), ""), ACCOUNT).unwrap());
        // A failing search is a failure and never leaks stderr/secret content.
        let err = read_search(
            said(1, "", "secret = do-not-leak\nNo such interface"),
            ACCOUNT,
        )
        .unwrap_err();
        assert!(!err.to_string().contains("do-not-leak"), "{err}");
        assert!(!err.to_string().contains("No such interface"), "{err}");
        // Empty output with exit 0 or 1 means nothing stored; other exit codes fail.
        assert!(!read_search(said(0, "", ""), ACCOUNT).unwrap(), "nothing stored");
        assert!(!read_search(said(1, "", ""), ACCOUNT).unwrap(), "nothing stored");
        assert!(read_search(said(2, "", ""), ACCOUNT).is_err());
    }

    #[test]
    fn accounts_parses_libsecret_stderr_and_stdout_without_leaking_secrets() {
        let mut stderr = listed_unlocked(ACCOUNT, "top-secret-base64");
        stderr.push_str(&listed_locked("fedcba9876543210.master"));
        assert_eq!(
            read_accounts(said(0, "", &stderr)),
            vec![ACCOUNT.to_owned(), "fedcba9876543210.master".to_owned()]
        );
        // Variant printing to stdout is also parsed.
        assert_eq!(
            read_accounts(said(0, &listed_locked(ACCOUNT), "")),
            vec![ACCOUNT.to_owned()]
        );
        // Failed search returns empty.
        assert!(read_accounts(said(1, "", &stderr)).is_empty());
        // Non-UTF-8 bytes in a binary `secret = ...` line do not hide account attributes.
        let mut binary_stderr = b"[/org/freedesktop/secrets/collection/login/1]\nsecret = \xff\xfe\n".to_vec();
        binary_stderr.extend_from_slice(format!("attribute.account = {ACCOUNT}\n").as_bytes());
        let out = Output {
            status: ExitStatus::from_raw(0),
            stdout: Vec::new(),
            stderr: binary_stderr,
        };
        assert_eq!(read_accounts(out), vec![ACCOUNT.to_owned()]);
    }

    #[test]
    fn usable_status_rejects_broken_binary_and_signals() {
        assert!(is_usable_status(ExitStatus::from_raw(0)));
        assert!(is_usable_status(ExitStatus::from_raw(2 << 8)));
        assert!(!is_usable_status(ExitStatus::from_raw(126 << 8)));
        assert!(!is_usable_status(ExitStatus::from_raw(127 << 8)));
        assert!(!is_usable_status(ExitStatus::from_raw(libc::SIGKILL)));
    }
}
