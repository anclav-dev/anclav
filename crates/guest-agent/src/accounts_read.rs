//! Per-harness sign-in readers for the accounts child: distinguishes confirmed
//! sign-in, confirmed sign-out (missing or empty/logged-out file), and an
//! unreadable/corrupt file that must be reported honestly rather than mistaken
//! for signed out.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::path::{Path, PathBuf};

use anclav_domain::Harness;

use crate::accounts::{AGY_UNIFIED_SESSION, FILE_MAX, claude_config, copilot_configs, file};
use crate::accounts_opencode as opencode;
use crate::accounts_parse::{self as parse, Who};
use crate::accounts_places::{CURSOR_CONFIG_DIR, Places};
use crate::fd_files::{FilePresence, FileRead, check_file_presence, read_path_checked};

/// Outcome of checking whether one harness is signed in.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReadStatus {
    SignedIn(Who),
    SignedOut,
    Unreadable,
}

/// `harness`'s sign-in status: signed in, confirmed signed out, or unreadable.
pub(crate) fn read(places: &Places, harness: Harness) -> ReadStatus {
    let Some(token) = places.token(harness) else {
        return ReadStatus::SignedOut;
    };
    match harness {
        Harness::ClaudeCode => read_claude(places, &token),
        Harness::Codex => read_token_file(&token, parse::codex_signed_in_checked, parse::codex),
        Harness::Copilot => read_copilot(places, token),
        Harness::Cursor => read_token_file(&token, parse::cursor_signed_in_checked, |_| {
            parse::cursor(cursor_identity(places).as_deref())
        }),
        Harness::OpenCode => opencode::read_status(places),
        // Their files name no one the machine may pass on: only that they are there.
        Harness::Kimi => presence_status(check_file_presence(&token)),
        Harness::Antigravity => antigravity_status(places),
    }
}

fn read_token_file(
    path: &Path,
    check: fn(&[u8]) -> Result<bool, ()>,
    extract: impl FnOnce(&[u8]) -> Who,
) -> ReadStatus {
    match read_path_checked(path, FILE_MAX) {
        FileRead::Missing => ReadStatus::SignedOut,
        FileRead::Unreadable => ReadStatus::Unreadable,
        FileRead::Bytes(bytes) if bytes.is_empty() => ReadStatus::SignedOut,
        FileRead::Bytes(bytes) => match check(&bytes) {
            Ok(true) => ReadStatus::SignedIn(extract(&bytes)),
            Ok(false) => ReadStatus::SignedOut,
            Err(()) => ReadStatus::Unreadable,
        },
    }
}

fn presence_status(p: FilePresence) -> ReadStatus {
    match p {
        FilePresence::NonEmpty => ReadStatus::SignedIn(Who::default()),
        FilePresence::EmptyOrMissing => ReadStatus::SignedOut,
        FilePresence::Unreadable => ReadStatus::Unreadable,
    }
}

fn read_copilot(places: &Places, token: PathBuf) -> ReadStatus {
    let mut saw_unreadable = false;
    for path in copilot_configs(places, token) {
        match read_path_checked(&path, FILE_MAX) {
            FileRead::Missing => {}
            FileRead::Unreadable => saw_unreadable = true,
            FileRead::Bytes(bytes) if bytes.is_empty() => {}
            FileRead::Bytes(bytes) => match parse::copilot_checked(&bytes) {
                Ok(Some(who)) => return ReadStatus::SignedIn(who),
                Ok(None) => {}
                Err(()) => saw_unreadable = true,
            },
        }
    }
    if saw_unreadable {
        ReadStatus::Unreadable
    } else {
        ReadStatus::SignedOut
    }
}

/// Claude Code: an account's token in its credentials, or the Console's key
/// in its settings.
fn read_claude(places: &Places, credentials: &Path) -> ReadStatus {
    let (cred_bytes, cred_signed, cred_bad) = read_claude_part(credentials, parse::claude_has_token_checked);
    let (cfg_bytes, cfg_signed, cfg_bad) =
        read_claude_part(&claude_config(places), parse::claude_has_key_checked);
    if cred_signed || cfg_signed {
        return ReadStatus::SignedIn(parse::claude(cfg_bytes.as_deref(), cred_bytes.as_deref()));
    }
    if cred_bad || cfg_bad {
        ReadStatus::Unreadable
    } else {
        ReadStatus::SignedOut
    }
}

fn read_claude_part(path: &Path, check: fn(&[u8]) -> Result<bool, ()>) -> (Option<Vec<u8>>, bool, bool) {
    match read_path_checked(path, FILE_MAX) {
        FileRead::Missing => (None, false, false),
        FileRead::Unreadable => (None, false, true),
        FileRead::Bytes(bytes) if bytes.is_empty() => (None, false, false),
        FileRead::Bytes(bytes) => match check(&bytes) {
            Ok(yes) => (Some(bytes), yes, false),
            Err(()) => (None, false, true),
        },
    }
}

/// Cursor agent's `cli-config.json`, which names its account: in its account
/// slot (`<slot>/cursor`), or in `$CURSOR_CONFIG_DIR` / `$XDG_CONFIG_HOME/cursor`
/// when set (never falling back to slot 1's home folders), else `~/.cursor` or
/// `~/.config/cursor`.
fn cursor_identity(places: &Places) -> Option<Vec<u8>> {
    if let Some(slot_dir) = places.slot_dir(Harness::Cursor) {
        return file(&slot_dir.join("cursor/cli-config.json"));
    }
    let cursor_dir = places.dir(CURSOR_CONFIG_DIR).map(Path::to_owned);
    let xdg_dir = places.dir("XDG_CONFIG_HOME").map(|x| x.join("cursor"));
    if cursor_dir.is_some() || xdg_dir.is_some() {
        return [cursor_dir, xdg_dir]
            .into_iter()
            .flatten()
            .find_map(|dir| file(&dir.join("cli-config.json")));
    }
    let home = places.home();
    [home.join(".cursor"), home.join(".config/cursor")]
        .into_iter()
        .find_map(|dir| file(&dir.join("cli-config.json")))
}

/// Antigravity's token files: the legacy one and the unified one, and the
/// file that picks the unified one (Orca's `resolveActiveAntigravitySlot`).
/// 1.5.26 has no such file and reads the unified token only when told to, so
/// without it either token counts.
fn antigravity_status(places: &Places) -> ReadStatus {
    let files: Vec<PathBuf> = Harness::Antigravity
        .sign_in()
        .files()
        .map(|f| places.file(Harness::Antigravity, f))
        .collect();
    let [legacy, unified] = files.as_slice() else {
        return ReadStatus::SignedOut;
    };
    if unified.with_file_name(AGY_UNIFIED_SESSION).exists() {
        return presence_status(check_file_presence(unified));
    }
    match (check_file_presence(legacy), check_file_presence(unified)) {
        (FilePresence::NonEmpty, _) | (_, FilePresence::NonEmpty) => ReadStatus::SignedIn(Who::default()),
        (FilePresence::Unreadable, _) | (_, FilePresence::Unreadable) => ReadStatus::Unreadable,
        _ => ReadStatus::SignedOut,
    }
}
