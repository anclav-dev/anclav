//! The harnesses' accounts as the machine's user sees them (ADR 0010): this
//! binary started as the profile's user by the agent, once per ask. It reads
//! the ask (JSON) on stdin and writes its outcome (JSON) on stdout. Only an
//! account's name and plan come out (`accounts_parse`); a sign-out forgets the
//! tool's sign-in the way its own logout does, by its file.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anclav_domain::{Account, AccountAnswer, AccountAsk, Harness};

use crate::accounts_parse::{self as parse, Who};

/// The argument that makes this binary answer one ask about accounts.
pub const ACCOUNTS_ARG: &str = "accounts";
/// The longest ask read: a list of harnesses.
const ASK_MAX: u64 = 4 * 1024;
/// The most of a tool's file read: Claude Code's `.claude.json` keeps its
/// projects' history too.
const FILE_MAX: u64 = 64 << 20;
/// Where Claude Code keeps the account it signed in to.
const CLAUDE_CONFIG: &str = ".claude.json";
/// Where Cursor agent keeps the account it signed in to.
const CURSOR_CONFIG: &str = ".cursor/cli-config.json";
/// Legacy `OpenCode` sign-in file before v2.2 `SQLite` `opencode.db`.
const OPENCODE_LEGACY_AUTH: &str = ".local/share/opencode/auth.json";
/// Maximum stdout read from a guest `sqlite3` credential query.
const SQLITE_OUT_MAX: u64 = 64 * 1024;
/// Maximum wall time for guest `sqlite3` or `opencode auth logout`.
const OPENCODE_CMD_TIMEOUT: Duration = Duration::from_secs(3);
const CHILD_POLL: Duration = Duration::from_millis(10);
/// What Copilot CLI keeps of a sign-in among its settings.
const COPILOT_SIGN_IN: [&str; 3] = ["last_logged_in_user", "logged_in_users", "copilot_tokens"];

/// The child's side: one ask on stdin, its outcome on stdout.
pub fn serve() -> anyhow::Result<()> {
    let mut line = Vec::new();
    io::stdin().take(ASK_MAX).read_to_end(&mut line)?;
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let outcome = match serde_json::from_slice::<AccountAsk>(&line) {
        Ok(ask) => answer(&home, ask),
        Err(_) => Err("the ask could not be read".to_owned()),
    };
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &outcome)?;
    out.flush()?;
    Ok(())
}

/// The outcome in fixed words: nothing of the files goes into an error.
pub fn answer(home: &Path, ask: AccountAsk) -> Result<AccountAnswer, String> {
    match ask {
        AccountAsk::Read { harnesses } => Ok(AccountAnswer::Accounts {
            accounts: harnesses.into_iter().filter_map(|h| read(home, h)).collect(),
        }),
        AccountAsk::SignOut { harness } => sign_out(home, harness)
            .map(|()| AccountAnswer::SignedOut)
            .map_err(|_| "the sign-in could not be forgotten".to_owned()),
    }
}

/// `harness`'s account when it is signed in: its token's file is there (and,
/// for the tools that keep more in it, names a sign-in).
fn read(home: &Path, harness: Harness) -> Option<Account> {
    let token = home.join(harness.sign_in().token?);
    let who = match harness {
        Harness::ClaudeCode => parse::claude(file(&home.join(CLAUDE_CONFIG)).as_deref(), &file(&token)?),
        Harness::Codex => parse::codex(&file(&token)?),
        Harness::Copilot => parse::copilot(&file(&token)?)?,
        Harness::Cursor => {
            fs::metadata(&token).ok()?;
            parse::cursor(file(&home.join(CURSOR_CONFIG)).as_deref())
        }
        Harness::OpenCode => read_opencode(home, &token)?,
        Harness::Kimi | Harness::Antigravity => {
            fs::metadata(&token).ok()?;
            Who::default()
        }
    };
    Some(Account {
        harness,
        who: who.who,
        plan: who.plan,
    })
}

/// A regular file's bytes, at most [`FILE_MAX`]; `None` when it is not there.
fn file(path: &Path) -> Option<Vec<u8>> {
    let f = File::open(path).ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    f.take(FILE_MAX).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Forgets `harness`'s sign-in: its token's file goes, overwritten first, as
/// its own logout removes it. Copilot keeps its settings in that file, so only
/// the sign-in leaves it. Not being signed in is done already.
fn sign_out(home: &Path, harness: Harness) -> io::Result<()> {
    let Some(token) = harness.sign_in().token else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    let path = home.join(token);
    let done = match harness {
        Harness::Copilot => forget_copilot(&path),
        Harness::OpenCode => forget_opencode(home, &path),
        _ => forget(&path),
    };
    match done {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Zeros over the file's bytes, then the file goes; a link goes, never what it
/// leads to.
fn forget(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_file() {
        let mut f = OpenOptions::new().write(true).open(path)?;
        let zeros = vec![0u8; usize::try_from(meta.len()).unwrap_or(0).min(1 << 20)];
        f.write_all(&zeros)?;
        f.sync_all()?;
    }
    fs::remove_file(path)
}

/// Copilot's settings without its sign-in, put in place whole.
fn forget_copilot(path: &Path) -> io::Result<()> {
    let bytes = file(path).ok_or(io::ErrorKind::NotFound)?;
    let mut config: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
    for key in COPILOT_SIGN_IN {
        config.remove(key);
    }
    let next = path.with_extension("json.new");
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&next)
        .or_else(|_| {
            fs::remove_file(&next)?;
            OpenOptions::new().write(true).create_new(true).open(&next)
        })?;
    f.set_permissions(fs::metadata(path)?.permissions())?;
    serde_json::to_writer_pretty(&mut f, &config).map_err(io::Error::other)?;
    f.sync_all()?;
    fs::rename(&next, path)
}

fn sqlite3_bin() -> &'static str {
    if Path::new("/usr/bin/sqlite3").is_file() {
        "/usr/bin/sqlite3"
    } else {
        "sqlite3"
    }
}

fn sqlite_readonly_uri(path: &Path) -> Option<String> {
    let raw = path.to_str()?;
    if raw.contains('\0') {
        return None;
    }
    let normalized = if raw.starts_with("//") {
        format!("/{}", raw.trim_start_matches('/'))
    } else {
        raw.to_owned()
    };
    let mut encoded = String::with_capacity(normalized.len() + 16);
    encoded.push_str("file:");
    for ch in normalized.chars() {
        match ch {
            '%' => encoded.push_str("%25"),
            '?' => encoded.push_str("%3F"),
            '#' => encoded.push_str("%23"),
            _ => encoded.push(ch),
        }
    }
    encoded.push_str("?mode=ro");
    Some(encoded)
}

fn wait_child_bounded(child: &mut Child, timeout: Duration) -> Option<std::process::ExitStatus> {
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

/// Reads active `integration_id` rows from `opencode.db` via read-only `sqlite3`
/// (WAL-safe); returns `Err(NotFound)` when `sqlite3` is absent so the caller
/// can fall back to the pure-Rust in-memory `SQLite` reader.
fn read_opencode_db_cli(db_path: &Path) -> io::Result<Option<Who>> {
    let meta = fs::symlink_metadata(db_path)?;
    if !meta.is_file() {
        return Ok(None);
    }
    let Some(uri) = sqlite_readonly_uri(db_path) else {
        return Ok(None);
    };
    let mut child = Command::new(sqlite3_bin())
        .args(["-bail", "-readonly", "-json"])
        .arg(&uri)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let script = ".timeout 500\nPRAGMA trusted_schema = OFF;\nPRAGMA query_only = ON;\n\
                  SELECT integration_id FROM credential WHERE active = 1 LIMIT 64;\n";
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(script.as_bytes()).is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(None);
    }
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(None);
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let res = stdout.take(SQLITE_OUT_MAX + 1).read_to_end(&mut buf).map(|_| buf);
        let _ = tx.send(res);
    });
    let Ok(Ok(buf)) = rx.recv_timeout(OPENCODE_CMD_TIMEOUT) else {
        let _ = child.kill();
        let _ = child.wait();
        let _ = reader.join();
        return Ok(None);
    };
    let _ = reader.join();
    if buf.len() as u64 > SQLITE_OUT_MAX {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(None);
    }
    let Some(status) = wait_child_bounded(&mut child, OPENCODE_CMD_TIMEOUT) else {
        return Ok(None);
    };
    if !status.success() {
        return Ok(None);
    }
    let rows = serde_json::from_slice::<Vec<serde_json::Value>>(&buf).unwrap_or_default();
    let ids: Vec<String> = rows
        .iter()
        .filter_map(|r| r.get("integration_id")?.as_str().map(ToOwned::to_owned))
        .collect();
    Ok(parse::opencode_ids(&ids))
}

fn read_opencode(home: &Path, db_path: &Path) -> Option<Who> {
    let from_db = match read_opencode_db_cli(db_path) {
        Ok(found) => found,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            file(db_path).and_then(|bytes| parse::opencode_db_bytes(&bytes))
        }
        Err(_) => None,
    };
    from_db.or_else(|| parse::opencode(&file(&home.join(OPENCODE_LEGACY_AUTH))?))
}

fn clear_opencode_db_cli(db_path: &Path) -> io::Result<bool> {
    let mut child = Command::new(sqlite3_bin())
        .arg("-bail")
        .arg(db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take()
        && stdin
            .write_all(b".timeout 500\nDELETE FROM credential;\n")
            .is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(false);
    }
    Ok(wait_child_bounded(&mut child, OPENCODE_CMD_TIMEOUT).is_some_and(|s| s.success()))
}

fn run_opencode_logout(home: &Path) -> bool {
    let candidates = [
        home.join(".local/bin/opencode"),
        PathBuf::from("/usr/local/bin/opencode"),
        PathBuf::from("opencode"),
    ];
    for bin in candidates {
        let Ok(mut child) = Command::new(&bin)
            .args(["auth", "logout"])
            .env("HOME", home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if wait_child_bounded(&mut child, OPENCODE_CMD_TIMEOUT).is_some_and(|s| s.success()) {
            return true;
        }
    }
    false
}

/// Signs `OpenCode` out by clearing `credential` rows in `opencode.db` (via
/// `sqlite3` or `opencode auth logout`) and removing legacy `auth.json`.
fn forget_opencode(home: &Path, db_path: &Path) -> io::Result<()> {
    let legacy = home.join(OPENCODE_LEGACY_AUTH);
    match forget(&legacy) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let meta = match fs::symlink_metadata(db_path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !meta.is_file() {
        return fs::remove_file(db_path);
    }
    let cleared = clear_opencode_db_cli(db_path).unwrap_or(false) || run_opencode_logout(home);
    if cleared || read_opencode(home, db_path).is_none() {
        return Ok(());
    }
    Err(io::Error::other("could not clear opencode credentials"))
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
