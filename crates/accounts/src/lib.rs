//! Harness account inspection, sign-out, and account-slot management over a
//! user's `$HOME` (ADR 0010 / 0037), shared by `anclav-guest-agent` and
//! `anclav-remote-helper` (`DirectHost` VPS). Only each account's name and
//! plan come out; no token ever leaves this crate.

pub mod fd_files;
pub mod fd_wipe;
pub mod opencode;
pub mod parse;
pub mod places;
pub mod read;
pub mod sets;

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use anclav_domain::{Account, AccountAnswer, AccountAsk, Harness};

pub use places::Places;

use crate::fd_files::{
    FilePresence, OldCopy, check_file_presence, open_dir, read_path_bounded, replace_fd_file,
};
use crate::parse::COPILOT_SIGN_IN;
use crate::read::{ReadStatus, read};

/// The argument that makes the guest-agent binary answer one ask about accounts.
pub const ACCOUNTS_ARG: &str = "accounts";
/// The longest ask read: a list of harnesses.
const ASK_MAX: u64 = 4 * 1024;
/// The most of a tool's file read: Claude Code's `.claude.json` keeps its
/// projects' history too.
pub(crate) const FILE_MAX: u64 = 64 << 20;
/// What Claude Code keeps of an account (and its Console key) in its settings.
const CLAUDE_SIGN_IN: [&str; 2] = ["oauthAccount", "primaryApiKey"];
/// What Claude Code's own logout takes out of its credentials (`rsr` in
/// 2.1.332); the rest stays: MCP servers' sign-ins (`mcpOAuth`), plugins'
/// secrets. The file goes only when nothing is left in it.
const CLAUDE_CREDENTIALS: [&str; 12] = [
    "claudeAiOauth",
    "organizationUuid",
    "trustedDeviceToken",
    "trustedDeviceEnrolledAfterRefusalAtMs",
    "enterpriseGateway",
    "designOauth",
    "chatHistoryOauth",
    "cloudSessionsOauth",
    "cloudSessionsSignInEnded",
    "hybridOauth",
    "hybridGatewayAuth",
    "hybridGatewayIdp",
];
/// Beside Antigravity's token files from 1.5.30 on: there, it reads the
/// unified one.
pub(crate) const AGY_UNIFIED_SESSION: &str = "antigravity-oauth-token-unified-session";
const CHILD_POLL: Duration = Duration::from_millis(10);
/// Where the processes are read to tell whether a harness runs.
const PROC: &str = "/proc";

/// The child's side: one ask on stdin, its outcome on stdout. `on_made` is
/// invoked when new account slot directories are created during `Settle`.
pub fn serve_with_on_made(on_made: &dyn Fn(&Path)) -> anyhow::Result<()> {
    let mut line = Vec::new();
    io::stdin().take(ASK_MAX).read_to_end(&mut line)?;
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let outcome = match serde_json::from_slice::<AccountAsk>(&line) {
        Ok(ask) => answer_with_hooks(
            &Places::read(&home),
            ask,
            &|h| sets::running(Path::new(PROC)).contains(&h),
            on_made,
        ),
        Err(_) => Err("the ask could not be read".to_owned()),
    };
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &outcome)?;
    out.flush()?;
    Ok(())
}

/// The outcome in fixed words: nothing of the files goes into an error.
pub fn answer(home: &Path, ask: AccountAsk) -> Result<AccountAnswer, String> {
    answer_in(&Places::read(home), ask)
}

/// [`answer`] in `places`; a harness runs when a process of the user runs
/// from its folder.
pub fn answer_in(places: &Places, ask: AccountAsk) -> Result<AccountAnswer, String> {
    answer_with(places, ask, &|h| sets::running(Path::new(PROC)).contains(&h))
}

/// [`answer_in`], with `running` telling whether a session runs a harness.
pub fn answer_with(
    places: &Places,
    ask: AccountAsk,
    running: &dyn Fn(Harness) -> bool,
) -> Result<AccountAnswer, String> {
    answer_with_hooks(places, ask, running, &|_| {})
}

/// [`answer_with`], also invoking `on_made` after creating new slot directories.
pub fn answer_with_hooks(
    places: &Places,
    ask: AccountAsk,
    running: &dyn Fn(Harness) -> bool,
    on_made: &dyn Fn(&Path),
) -> Result<AccountAnswer, String> {
    match ask {
        AccountAsk::Read { harnesses } => {
            let mut accounts = Vec::new();
            let mut unreadable = Vec::new();
            for h in harnesses {
                match read(places, h) {
                    ReadStatus::SignedIn(who) => accounts.push(Account {
                        harness: h,
                        who: who.who,
                        plan: who.plan,
                    }),
                    ReadStatus::SignedOut => {}
                    ReadStatus::Unreadable => unreadable.push(h),
                }
            }
            Ok(AccountAnswer::Accounts { accounts, unreadable })
        }
        // Forgotten under a running tool, its sign-in could be written back.
        AccountAsk::SignOut { harness, .. } if running(harness) => Ok(AccountAnswer::InUse { harness }),
        AccountAsk::SignOut { harness, slot } => {
            // The account the host named, never the pointer's idea of it.
            let named = slot.map(|n| Places::read_with(places.home(), Some((harness, n))));
            sign_out(named.as_ref().unwrap_or(places), harness)
                .map(|()| AccountAnswer::SignedOut)
                .map_err(|_| "the sign-in could not be forgotten".to_owned())
        }
        AccountAsk::Settle { sets, forget } => sets::settle_with(places, &sets, forget, running, on_made)
            .map_err(|_| "the accounts could not be settled".to_owned()),
        AccountAsk::Sweep => {
            sets::sweep(places.home()).map_err(|_| "the accounts could not be swept".to_owned())
        }
    }
}

/// Claude Code's settings: `.claude.json` in the home (in
/// `$CLAUDE_CONFIG_DIR` or its account slot when set), or its older
/// `.config.json` in its folder while that is there and not empty.
pub(crate) fn claude_config(places: &Places) -> PathBuf {
    let dir = places
        .slot_dir(Harness::ClaudeCode)
        .or_else(|| places.dir("CLAUDE_CONFIG_DIR"));
    let folder = dir.map_or_else(|| places.home().join(".claude"), Path::to_owned);
    let legacy = folder.join(".config.json");
    if holds_something(&legacy) {
        return legacy;
    }
    dir.unwrap_or(places.home()).join(".claude.json")
}

/// Copilot CLI's settings: `$COPILOT_HOME/config.json` (or its account slot),
/// else `~/.copilot/config.json` and `$XDG_CONFIG_HOME/copilot/config.json`.
pub(crate) fn copilot_configs(places: &Places, token: PathBuf) -> Vec<PathBuf> {
    let mut all = vec![token];
    if places.slot_dir(Harness::Copilot).is_none()
        && places.dir("COPILOT_HOME").is_none()
        && let Some(xdg) = places.dir("XDG_CONFIG_HOME")
    {
        all.push(xdg.join("copilot/config.json"));
    }
    all
}

/// A token's file is there and not empty: used for legacy `.config.json` checks.
fn holds_something(path: &Path) -> bool {
    check_file_presence(path) == FilePresence::NonEmpty
}

/// A regular file's bytes, at most [`FILE_MAX`]; `None` when it is not there
/// (or not a regular file: a pipe never holds the read up).
pub fn file(path: &Path) -> Option<Vec<u8>> {
    read_path_bounded(path, FILE_MAX)
}

/// Forgets `harness`'s sign-in: its token's files go, overwritten first, as
/// its own logout removes them. Claude Code and Copilot keep more in a file
/// of their sign-in, so only the sign-in leaves it. Antigravity's
/// `…-unified-session` only picks a login and stays. Not being signed in is
/// done already.
fn sign_out(places: &Places, harness: Harness) -> io::Result<()> {
    let token = places.token(harness).ok_or(io::ErrorKind::Unsupported)?;
    match harness {
        Harness::ClaudeCode => {
            gone(forget_keys(&token, &CLAUDE_CREDENTIALS, Kept::Json, Empty::Goes))?;
            let config = claude_config(places);
            gone(forget_keys(&config, &CLAUDE_SIGN_IN, Kept::Json, Empty::Stays))
        }
        Harness::Copilot => copilot_configs(places, token)
            .iter()
            .try_for_each(|c| gone(forget_keys(c, &COPILOT_SIGN_IN, Kept::Jsonc, Empty::Stays))),
        Harness::OpenCode => opencode::forget_all(places),
        Harness::Antigravity => harness
            .sign_in()
            .files()
            .try_for_each(|f| gone(forget(&places.file(harness, f)))),
        Harness::Codex | Harness::Cursor | Harness::Kimi => gone(forget(&token)),
    }
}

/// A file that is not there is forgotten already.
fn gone(done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Unlinks the file, then zeros over its bytes only when no other hardlink
/// remains (`fd_wipe`); a link goes, never what it leads to, and `0400` sole
/// token files are cleaned up safely.
pub fn forget(path: &Path) -> io::Result<()> {
    fd_wipe::wipe_file(path)
}

/// How a tool writes its settings file.
#[derive(Clone, Copy)]
enum Kept {
    Json,
    /// With comments and trailing commas (Copilot's).
    Jsonc,
}

/// Whether a file left with nothing in it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Empty {
    Goes,
    Stays,
}

/// A tool's settings without `keys`, put in place whole by the writer that
/// never follows a link in the file's own place (`fd_files`; its folder may
/// be one): such a link is refused and the sign-out fails rather than leave
/// the keys in what it leads to. The old copy, which held them, is
/// overwritten. Untouched when it holds none of them.
fn forget_keys(path: &Path, keys: &[&str], kept: Kept, empty: Empty) -> io::Result<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    fs::symlink_metadata(path)?;
    let dir = open_dir(dir).map_err(io::Error::other)?;
    let mut left_empty = false;
    replace_fd_file(&dir, name, FILE_MAX, None, OldCopy::Wipe, |old| {
        let Some(old) = old else { return Ok(None) };
        let mut settings = parse::json_settings(old, matches!(kept, Kept::Jsonc))
            .ok_or_else(|| anyhow::anyhow!("not the settings it should be"))?;
        if !keys.iter().any(|k| settings.contains_key(*k)) {
            return Ok(None);
        }
        for key in keys {
            settings.remove(*key);
        }
        if empty == Empty::Goes && settings.is_empty() {
            left_empty = true;
            return Ok(None);
        }
        Ok(Some(serde_json::to_vec_pretty(&settings)?))
    })
    .map_err(io::Error::other)?;
    if left_empty {
        return forget(path);
    }
    Ok(())
}

pub fn wait_child_bounded(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(CHILD_POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "accounts_tools_tests.rs"]
mod tools_tests;
