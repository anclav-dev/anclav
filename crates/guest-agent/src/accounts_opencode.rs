//! `OpenCode`'s sign-ins in the machine (ADR 0010): 2.x keeps every
//! integration's credentials in its database, `opencode.db` in its data folder
//! (`$XDG_DATA_HOME/opencode`, or the file `OPENCODE_DB` names); before 2.2 it
//! kept them in `auth.json` there, which 2.2 imports once and leaves behind.
//! So `auth.json` speaks only while there is no database with a `credential`
//! table yet: after that, a logout in `OpenCode` empties the table and the old
//! file must not bring the sign-in back. Read with the machine's `sqlite3`
//! when it has one, else from the file's own pages, read one at a time (its
//! sessions share the file, which grows large) with its write-ahead log over
//! them; only the integrations' names come out.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anclav_domain::{Harness, sqlite_has_table_in};
use serde_json::Value;

use crate::accounts::{forget, wait_child_bounded};
use crate::accounts_parse::{self as parse, Who};
use crate::accounts_places::{OPENCODE_DB, Places};
use crate::accounts_read::ReadStatus;
use crate::fd_files::{FilePages, FileRead, read_path_bounded, read_path_checked};

const LEGACY_MAX: u64 = 64 << 20;

/// Maximum stdout read from a guest `sqlite3` credential query.
const SQLITE_OUT_MAX: u64 = 64 * 1024;
/// Maximum wall time for guest `sqlite3`.
const SQLITE_TIMEOUT: Duration = Duration::from_secs(3);
/// The table `OpenCode` 2.2 keeps its credentials in.
const TABLE: &str = "credential";
/// The most of its write-ahead log read: `SQLite` folds it back into the
/// database at about 4 MiB; a larger one is left out, the database read as
/// it is.
const WAL_MAX: u64 = 64 << 20;

/// Its database (none: `OPENCODE_DB=:memory:` keeps nothing) and its old file.
struct Files {
    db: Option<PathBuf>,
    legacy: PathBuf,
}

/// What its database says.
#[derive(Debug, PartialEq, Eq)]
enum Db {
    /// No database, or one without its credentials yet: the old file speaks.
    NotYet,
    /// Its credentials, the only word on the sign-in.
    Read(Option<Who>),
    /// A database that could not be read: no sign-in is claimed, and its
    /// old file is not taken for one either.
    Unknown,
}

/// As `OpenCode` 2.2.5 picks them: its active account slot, or `OPENCODE_DB`
/// absolute / a name in its data folder. Legacy `auth.json` always sits beside
/// the chosen database, never falling back to slot 1's `~/.local/share/opencode`.
fn files(places: &Places) -> Option<Files> {
    let default_db = places.token(Harness::OpenCode)?;
    let data = default_db.parent()?.to_owned();
    let db = if places.slot_dir(Harness::OpenCode).is_some() {
        Some(default_db)
    } else {
        match places.var(OPENCODE_DB) {
            Some(":memory:") => None,
            Some(chosen) if !chosen.is_empty() => Some(data.join(chosen)),
            _ => Some(default_db),
        }
    };
    let legacy = db
        .as_deref()
        .and_then(Path::parent)
        .unwrap_or(&data)
        .join("auth.json");
    Some(Files { db, legacy })
}

pub(crate) fn read_status(places: &Places) -> ReadStatus {
    let Some(f) = files(places) else {
        return ReadStatus::SignedOut;
    };
    match f.db.as_deref().map_or(Db::NotYet, read_db) {
        Db::Read(Some(who)) => ReadStatus::SignedIn(who),
        Db::Read(None) => ReadStatus::SignedOut,
        Db::Unknown => ReadStatus::Unreadable,
        Db::NotYet => match read_path_checked(&f.legacy, LEGACY_MAX) {
            FileRead::Missing => ReadStatus::SignedOut,
            FileRead::Unreadable => ReadStatus::Unreadable,
            FileRead::Bytes(bytes) if bytes.is_empty() => ReadStatus::SignedOut,
            FileRead::Bytes(bytes) => match parse::opencode_checked(&bytes) {
                Ok(Some(who)) => ReadStatus::SignedIn(who),
                Ok(None) => ReadStatus::SignedOut,
                Err(()) => ReadStatus::Unreadable,
            },
        },
    }
}

fn read_db(db: &Path) -> Db {
    match fs::symlink_metadata(db) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Db::NotYet,
        Ok(m) if m.is_file() => {}
        _ => return Db::Unknown,
    }
    // With no `sqlite3`, or when it could not answer, the file's own pages.
    read_db_cli(db).unwrap_or_else(|| read_db_file(db))
}

fn read_db_file(db: &Path) -> Db {
    let Some(pages) = FilePages::open(db) else {
        return Db::Unknown;
    };
    let wal = read_path_bounded(&wal_of(db), WAL_MAX);
    if pages.len() == 0 && wal.is_none() {
        // Made, not yet migrated.
        return Db::NotYet;
    }
    match sqlite_has_table_in(&pages, wal.as_deref(), TABLE) {
        Some(false) => Db::NotYet,
        Some(true) => parse::opencode_db_ids(&pages, wal.as_deref())
            .map_or(Db::Unknown, |ids| Db::Read(parse::opencode_ids(&ids))),
        // Nothing in the file and nothing usable in its log: as SQLite opens
        // it, a database with no tables yet.
        None if pages.len() == 0 => Db::NotYet,
        None => Db::Unknown,
    }
}

/// `opencode.db-wal` beside `opencode.db`.
fn wal_of(db: &Path) -> PathBuf {
    let mut name = db.file_name().unwrap_or_default().to_owned();
    name.push("-wal");
    db.with_file_name(name)
}

/// Signs `OpenCode` out: its database's provider credentials go (via
/// `sqlite3`) and its old `auth.json`.
pub fn forget_all(places: &Places) -> io::Result<()> {
    let f = files(places).ok_or(io::ErrorKind::NotFound)?;
    match forget(&f.legacy) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let Some(db) = f.db else { return Ok(()) };
    let meta = match fs::symlink_metadata(&db) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !meta.is_file() {
        return fs::remove_file(&db);
    }
    if clear_db_cli(&db).unwrap_or(false) || read_status(places) == ReadStatus::SignedOut {
        return Ok(());
    }
    Err(io::Error::other("could not clear opencode credentials"))
}

pub fn sqlite3_bin() -> &'static str {
    if Path::new("/usr/bin/sqlite3").is_file() {
        "/usr/bin/sqlite3"
    } else {
        "sqlite3"
    }
}

fn readonly_uri(path: &Path) -> Option<String> {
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

/// The database read with a read-only `sqlite3` (the write-ahead log seen
/// too): whether it has the table, then the credentials' `integration_id`s.
/// `None`: no `sqlite3`, or it gave no answer.
fn read_db_cli(db_path: &Path) -> Option<Db> {
    let uri = readonly_uri(db_path)?;
    let mut child = Command::new(sqlite3_bin())
        .args(["-bail", "-readonly", "-json"])
        .arg(&uri)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let script = format!(
        ".timeout 500\nPRAGMA trusted_schema = OFF;\nPRAGMA query_only = ON;\n\
         SELECT count(*) AS has FROM sqlite_master WHERE type = 'table' AND name = '{TABLE}';\n\
         SELECT DISTINCT integration_id FROM {TABLE} WHERE integration_id IS NOT NULL LIMIT 64;\n"
    );
    let stop = |child: &mut std::process::Child| {
        let _ = child.kill();
        let _ = child.wait();
    };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        stop(&mut child);
        return None;
    };
    if stdin.write_all(script.as_bytes()).is_err() {
        stop(&mut child);
        return None;
    }
    drop(stdin);
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let res = stdout.take(SQLITE_OUT_MAX + 1).read_to_end(&mut buf).map(|_| buf);
        let _ = tx.send(res);
    });
    let Ok(Ok(buf)) = rx.recv_timeout(SQLITE_TIMEOUT) else {
        stop(&mut child);
        let _ = reader.join();
        return None;
    };
    let _ = reader.join();
    let ok = wait_child_bounded(&mut child, SQLITE_TIMEOUT).is_some_and(|s| s.success());
    if buf.len() as u64 > SQLITE_OUT_MAX {
        return None;
    }
    said_by_cli(&buf, ok)
}

/// `sqlite3 -json`'s answers, one array per statement (none for no rows):
/// the table's count first, then the ids. Without the table the second
/// statement fails, which is the answer too.
fn said_by_cli(out: &[u8], ok: bool) -> Option<Db> {
    let mut arrays = serde_json::Deserializer::from_slice(out).into_iter::<Vec<Value>>();
    let has = arrays.next()?.ok()?.first()?.get("has")?.as_i64()?;
    if has == 0 {
        return Some(Db::NotYet);
    }
    if !ok {
        return None;
    }
    let rows = match arrays.next() {
        Some(rows) => rows.ok()?,
        None => Vec::new(),
    };
    let ids: Vec<String> = rows
        .iter()
        .filter_map(|r| r.get("integration_id")?.as_str().map(ToOwned::to_owned))
        .collect();
    Some(Db::Read(parse::opencode_ids(&ids)))
}

/// Takes out the credentials of its integrations (the ones read as its
/// sign-ins); a row of no integration is not ours to take.
fn clear_db_cli(db_path: &Path) -> io::Result<bool> {
    let mut child = Command::new(sqlite3_bin())
        .arg("-bail")
        .arg(db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let script = format!(
        ".timeout 500\nPRAGMA trusted_schema = OFF;\n\
         DELETE FROM {TABLE} WHERE integration_id IS NOT NULL;\n"
    );
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(script.as_bytes()).is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(false);
    }
    Ok(wait_child_bounded(&mut child, SQLITE_TIMEOUT).is_some_and(|s| s.success()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite3_s_answers_tell_no_table_from_no_rows() {
        assert_eq!(
            said_by_cli(b"[{\"has\":0}]\n", false),
            Some(Db::NotYet),
            "not migrated"
        );
        assert_eq!(said_by_cli(b"[{\"has\":1}]\n", true), Some(Db::Read(None)));
        let rows = b"[{\"has\":1}]\n[{\"integration_id\":\"openai\"}]\n";
        assert!(matches!(said_by_cli(rows, true), Some(Db::Read(Some(_)))));
        assert_eq!(said_by_cli(b"[{\"has\":1}]\n", false), None, "it failed");
        assert_eq!(said_by_cli(b"", true), None);
    }

    #[test]
    fn its_own_pages_tell_no_table_from_no_rows() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("opencode.db");
        let run = |sql: &str| {
            let done = Command::new(sqlite3_bin()).arg(&db).arg(sql).status().unwrap();
            assert!(done.success());
        };
        run("CREATE TABLE session (id TEXT PRIMARY KEY);");
        assert_eq!(read_db_file(&db), Db::NotYet, "not migrated yet");
        run("CREATE TABLE `credential` (`id` text PRIMARY KEY, `integration_id` text);");
        assert_eq!(read_db_file(&db), Db::Read(None), "migrated, signed out");
        run("INSERT INTO credential VALUES ('1', 'openai');");
        assert!(matches!(read_db_file(&db), Db::Read(Some(_))));
        // Its sessions make it large: read a page at a time, size is no limit.
        let big = fs::OpenOptions::new().write(true).open(&db).unwrap();
        big.set_len(WAL_MAX * 2).unwrap();
        drop(big);
        assert!(matches!(read_db_file(&db), Db::Read(Some(_))), "a large database");
        fs::write(&db, b"not a database, nor empty").unwrap();
        assert_eq!(read_db_file(&db), Db::Unknown, "unreadable is not «no rows»");
        fs::write(&db, b"").unwrap();
        assert_eq!(read_db_file(&db), Db::NotYet, "made, not migrated");
        fs::write(wal_of(&db), b"not a write-ahead log").unwrap();
        assert_eq!(read_db_file(&db), Db::NotYet, "an unusable log changes nothing");
    }

    #[test]
    fn the_wal_sits_beside_its_database() {
        assert_eq!(
            wal_of(Path::new("/d/opencode.db")),
            PathBuf::from("/d/opencode.db-wal")
        );
    }
}
