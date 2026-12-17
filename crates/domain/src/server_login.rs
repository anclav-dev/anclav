//! A server that does not take the app's key yet (ADR 0019): why ssh was
//! refused, read from its own words, and the script that adds the app's key to
//! the login user's `authorized_keys` during one login with what the person
//! picks (one of their own ssh keys, or the account's password once).

use thiserror::Error;

/// Why ssh did not get in to a server, read from what it said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SshRefusal {
    /// The server turned the login away; `keys_only`: it said it takes keys
    /// alone for this account (no password, no typed answers).
    Denied { keys_only: bool },
    /// The server's host key is not the one pinned at its first connection.
    HostKeyChanged,
    /// Nothing answered there: a wrong address, port or name, or no network.
    NoAnswer,
}

/// ssh's words when nothing answered.
const NO_ANSWER: &[&str] = &[
    "connection refused",
    "connection timed out",
    "operation timed out",
    "no route to host",
    "network is unreachable",
    "could not resolve hostname",
    "name or service not known",
    "nodename nor servname",
];

impl SshRefusal {
    /// What `said` (ssh's error output) means; `None` for anything else.
    pub fn read(said: &str) -> Option<Self> {
        let lower = said.to_ascii_lowercase();
        if lower.contains("host key verification failed") || lower.contains("identification has changed") {
            return Some(Self::HostKeyChanged);
        }
        if let Some(rest) = lower.split("permission denied (").nth(1) {
            let methods = rest.split(')').next().unwrap_or_default();
            let keys_only = !methods
                .split(',')
                .any(|m| matches!(m.trim(), "password" | "keyboard-interactive"));
            return Some(Self::Denied { keys_only });
        }
        if lower.contains("too many authentication failures")
            || lower.contains("no more authentication methods")
        {
            return Some(Self::Denied { keys_only: false });
        }
        NO_ANSWER
            .iter()
            .any(|w| lower.contains(w))
            .then_some(Self::NoAnswer)
    }
}

/// Which of ssh's two ways to send a password a one-time login offers: one
/// only, so a password is never sent twice (once per way) for one try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordMethod {
    Password,
    KeyboardInteractive,
}

impl PasswordMethod {
    /// The way the server listed in `said` (ssh's «Permission denied (…)»):
    /// `password` when it takes it, else `keyboard-interactive` when it takes
    /// that; `password` when it listed neither.
    pub fn read(said: &str) -> Self {
        let lower = said.to_ascii_lowercase();
        let listed = lower
            .split("permission denied (")
            .nth(1)
            .and_then(|rest| rest.split(')').next())
            .unwrap_or_default();
        let takes = |name: &str| listed.split(',').any(|m| m.trim() == name);
        if !takes("password") && takes("keyboard-interactive") {
            Self::KeyboardInteractive
        } else {
            Self::Password
        }
    }

    /// Its name in ssh's options.
    pub const fn ssh_name(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::KeyboardInteractive => "keyboard-interactive",
        }
    }
}

/// What kept the app from adding its key to a server.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KeySetupError {
    #[error("the server did not take the password")]
    WrongPassword,
    #[error("the server takes no password for this account, only keys")]
    NoPasswords,
    #[error("the server's host key is not the one pinned at its first connection")]
    HostKeyChanged,
    #[error("nothing answers at the server's address")]
    NoAnswer,
    #[error("the server's route did not connect")]
    Route,
    #[error("the server still turns the app's key away after it was added")]
    StillRefused,
    #[error("a password is one line")]
    PasswordLine,
    #[error("the server's host key is not confirmed as the person's server")]
    HostKeyUnconfirmed,
    #[error("the server did not take this key")]
    KeyRefused,
    /// The picked key pair has a passphrase: the one-time login uses no agent
    /// and asks nothing, so it could never sign with it.
    #[error("this key has a passphrase, which a one-time login cannot use")]
    KeyHasPassphrase,
    #[error("logging in failed: {0}")]
    Other(String),
}

/// Pure POSIX `sh` script, run as the login user, that adds ONE public key
/// line (`<type> <base64>`) read from `stdin` to its `~/.ssh/authorized_keys`
/// unless a line that is not a comment has it already. It only appends: the
/// file is never rewritten and nothing in it is removed; a folder or file it
/// makes is the user's alone (0700, 0600). It has no single quote, so it runs
/// as `sh -c '<script>'` whatever the login shell is.
pub fn add_login_key_script() -> &'static str {
    concat!(
        "set -eu; umask 077; ",
        "KEY=\"\"; IFS= read -r KEY || true; ",
        "case \"$KEY\" in ssh-*\" \"?*|ecdsa-*\" \"?*|sk-*\" \"?*) ;; ",
        "*) echo \"not a public key\" >&2; exit 1 ;; esac; ",
        "EXTRA=\"\"; IFS= read -r EXTRA || true; ",
        "if [ -n \"$EXTRA\" ]; then echo \"unexpected extra input\" >&2; exit 1; fi; ",
        "case \"${HOME:-}\" in /*) ;; *) echo \"the user has no home folder\" >&2; exit 1 ;; esac; ",
        "SSH_DIR=\"$HOME/.ssh\"; ",
        "if [ -e \"$SSH_DIR\" ] && [ ! -d \"$SSH_DIR\" ]; then echo \".ssh is not a folder\" >&2; exit 1; fi; ",
        "[ -d \"$SSH_DIR\" ] || mkdir -m 700 \"$SSH_DIR\"; ",
        "AK=\"$SSH_DIR/authorized_keys\"; ",
        "if [ -e \"$AK\" ] && [ ! -f \"$AK\" ]; then echo \"authorized_keys is not a file\" >&2; exit 1; fi; ",
        "if [ -f \"$AK\" ] && grep -v \"^[[:space:]]*#\" \"$AK\" | grep -qF -- \"$KEY\"; then exit 0; fi; ",
        "if [ -s \"$AK\" ] && [ -n \"$(tail -c 1 \"$AK\")\" ]; then printf \"\\n\" >> \"$AK\"; fi; ",
        "printf \"%s\\n\" \"$KEY\" >> \"$AK\"; ",
        "if command -v restorecon >/dev/null 2>&1; then restorecon -R \"$SSH_DIR\" >/dev/null 2>&1 || true; fi",
    )
}

#[cfg(test)]
#[path = "server_login_tests.rs"]
mod tests;
