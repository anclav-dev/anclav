//! Real userspace browser data operations for `DirectHost` VPS profiles
//! (ADR 0032): WAL-safe live cookie export, cookie import, and profile data
//! clearing using the VPS's `sqlite3` CLI (zero `unsafe`, never stubs empty
//! results when `sqlite3` is missing or fails).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{ClearKind, Cookie, DataAnswer, DataRefusal, SameSite};
use serde_json::{Value, json};

use crate::machine::private_dir;

const COOKIES_SCHEMA: &str = "PRAGMA user_version = 17; CREATE TABLE IF NOT EXISTS moz_cookies (id INTEGER PRIMARY KEY, \
originAttributes TEXT NOT NULL DEFAULT '', name TEXT, value TEXT, host TEXT, path TEXT, expiry INTEGER, \
lastAccessed INTEGER, creationTime INTEGER, isSecure INTEGER, isHttpOnly INTEGER, inBrowserElement INTEGER \
DEFAULT 0, sameSite INTEGER DEFAULT 0, schemeMap INTEGER DEFAULT 0, isPartitionedAttributeSet INTEGER DEFAULT 0, \
updateTime INTEGER, CONSTRAINT moz_uniqueid UNIQUE (name, host, path, originAttributes));";

const EXPIRY_MS_SCHEMA: i64 = 16;
const SESSION_SECONDS: i64 = 7 * 24 * 3600;
const SCHEME_HTTP: i64 = 1;
const SCHEME_HTTPS: i64 = 2;

const EXPORT_SQL: &str = "PRAGMA query_only = ON;\n\
SELECT host, path, name, value, expiry, isSecure, isHttpOnly, sameSite \
FROM moz_cookies WHERE originAttributes = '';";

const IMPORT_HEAD: &str = "BEGIN; INSERT INTO moz_cookies (originAttributes, name, value, host, path, expiry, \
lastAccessed, creationTime, isSecure, isHttpOnly, inBrowserElement, sameSite, schemeMap, \
isPartitionedAttributeSet, updateTime) SELECT '', json_extract(j.value, '$.name'), json_extract(j.value, '$.value'), \
json_extract(j.value, '$.host'), json_extract(j.value, '$.path'), json_extract(j.value, '$.expiry'), \
json_extract(j.value, '$.now'), json_extract(j.value, '$.now'), json_extract(j.value, '$.secure'), \
json_extract(j.value, '$.http_only'), 0, json_extract(j.value, '$.same_site'), json_extract(j.value, '$.scheme'), \
0, json_extract(j.value, '$.now') FROM json_each(";

const IMPORT_TAIL: &str = ") AS j WHERE true ON CONFLICT (name, host, path, originAttributes) DO UPDATE SET value = excluded.value, \
expiry = excluded.expiry, isSecure = excluded.isSecure, isHttpOnly = excluded.isHttpOnly, \
sameSite = excluded.sameSite, schemeMap = excluded.schemeMap, updateTime = excluded.updateTime; COMMIT;";

const HISTORY_SQL: &str = "DELETE FROM moz_historyvisits; DELETE FROM moz_inputhistory; \
DELETE FROM moz_places_metadata; DELETE FROM moz_places_metadata_search_queries; \
DELETE FROM moz_places WHERE foreign_count = 0; \
UPDATE moz_places SET visit_count = 0, last_visit_date = NULL, frecency = -1, recalc_frecency = 1; \
DELETE FROM moz_origins WHERE id NOT IN (SELECT origin_id FROM moz_places WHERE origin_id IS NOT NULL);";

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Strictly read-only WAL-safe cookie export (works even while Camoufox is open).
pub(crate) fn export_cookies(profile_dir: &Path, run_dir: &Path) -> Result<DataAnswer, DataRefusal> {
    let src = profile_dir.join("cookies.sqlite");
    if !src.exists() {
        return Ok(DataAnswer::Cookies { cookies: Vec::new() });
    }
    let snap_path = run_dir.join(format!("cookies-snap-{}.sqlite", std::process::id()));
    let _ = fs::remove_file(&snap_path);
    let _guard = TempFileGuard(snap_path.clone());
    let backup_sql = format!(
        ".timeout 5000\n.backup {}\n",
        anclav_domain::sql_quote_literal(&snap_path.to_string_lossy()).map_err(|_| DataRefusal::Failed)?
    );
    run_sqlite(&src, &backup_sql, false).map_err(|()| DataRefusal::Failed)?;
    let _ = fs::set_permissions(&snap_path, fs::Permissions::from_mode(0o600));

    let ms = expiry_in_ms(&snap_path, true).map_err(|()| DataRefusal::Failed)?;
    let out = run_sqlite(&snap_path, EXPORT_SQL, true).map_err(|()| DataRefusal::Failed)?;
    if out.iter().all(u8::is_ascii_whitespace) {
        return Ok(DataAnswer::Cookies { cookies: Vec::new() });
    }
    let rows: Vec<Value> = serde_json::from_slice(&out).map_err(|_| DataRefusal::Failed)?;
    let cookies = rows.iter().filter_map(|r| parse_cookie(r, ms)).collect();
    Ok(DataAnswer::Cookies { cookies })
}

/// Imports cookies into `cookies.sqlite` while the browser is closed.
pub(crate) fn import_cookies(profile_dir: &Path, cookies: &[Cookie]) -> Result<DataAnswer, DataRefusal> {
    private_dir(profile_dir).map_err(|_| DataRefusal::Failed)?;
    let db = profile_dir.join("cookies.sqlite");
    if fs::symlink_metadata(&db).is_err() {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&db)
            .map_err(|_| DataRefusal::Failed)?;
        run_sqlite(&db, COOKIES_SCHEMA, false).map_err(|()| DataRefusal::Failed)?;
    }
    let _ = fs::set_permissions(&db, fs::Permissions::from_mode(0o600));
    let unit = if expiry_in_ms(&db, false).map_err(|()| DataRefusal::Failed)? {
        1000
    } else {
        1
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| DataRefusal::Failed)?;
    let seconds = i64::try_from(now.as_secs()).map_err(|_| DataRefusal::Failed)?;
    let micros = i64::try_from(now.as_micros()).map_err(|_| DataRefusal::Failed)?;
    let rows: Vec<Value> = cookies
        .iter()
        .map(|c| {
            json!({
                "host": c.host(),
                "path": c.path(),
                "name": c.name(),
                "value": c.value(),
                "expiry": c.expiry().unwrap_or(seconds + SESSION_SECONDS).saturating_mul(unit),
                "secure": i64::from(c.secure()),
                "http_only": i64::from(c.http_only()),
                "same_site": same_site_code(c.same_site()),
                "scheme": if c.secure() { SCHEME_HTTPS } else { SCHEME_HTTP | SCHEME_HTTPS },
                "now": micros,
            })
        })
        .collect();
    let encoded = serde_json::to_string(&rows).map_err(|_| DataRefusal::Failed)?;
    let quoted_rows = anclav_domain::sql_quote_literal(&encoded).map_err(|_| DataRefusal::Failed)?;
    let sql = format!("{IMPORT_HEAD}{quoted_rows}{IMPORT_TAIL}");
    run_sqlite(&db, &sql, false).map_err(|()| DataRefusal::Failed)?;
    let _ = fs::set_permissions(&db, fs::Permissions::from_mode(0o600));
    let count = u32::try_from(cookies.len()).map_err(|_| DataRefusal::Failed)?;
    Ok(DataAnswer::Imported { count })
}

/// Clears selected browser data while the browser is closed.
pub(crate) fn clear_data(profile_dir: &Path, kinds: &[ClearKind]) -> Result<DataAnswer, DataRefusal> {
    for &kind in kinds {
        match kind {
            ClearKind::Cookies => {
                let db = profile_dir.join("cookies.sqlite");
                if db.exists() {
                    run_sqlite(&db, "DELETE FROM moz_cookies;", false).map_err(|()| DataRefusal::Failed)?;
                }
            }
            ClearKind::History => {
                let db = profile_dir.join("places.sqlite");
                if db.exists() {
                    run_sqlite(&db, HISTORY_SQL, false).map_err(|()| DataRefusal::Failed)?;
                }
                remove_paths(
                    profile_dir,
                    &[
                        "formhistory.sqlite",
                        "formhistory.sqlite-wal",
                        "formhistory.sqlite-shm",
                        "sessionstore.jsonlz4",
                        "sessionstore-backups",
                        "sessionCheckpoints.json",
                    ],
                );
            }
            ClearKind::Cache => {
                remove_paths(
                    profile_dir,
                    &["cache2", "startupCache", "thumbnails", "shader-cache"],
                );
            }
            ClearKind::SiteData => {
                remove_paths(
                    profile_dir,
                    &[
                        "storage/default",
                        "storage/temporary",
                        "storage/ls-archive.sqlite",
                        "storage.sqlite",
                        "webappsstore.sqlite",
                        "webappsstore.sqlite-wal",
                        "webappsstore.sqlite-shm",
                        "serviceworker.txt",
                    ],
                );
            }
        }
    }
    Ok(DataAnswer::Cleared)
}

fn remove_paths(profile_dir: &Path, entries: &[&str]) {
    for rel in entries {
        let p = profile_dir.join(rel);
        if p.is_dir() {
            let _ = fs::remove_dir_all(p);
        } else {
            let _ = fs::remove_file(p);
        }
    }
}

fn expiry_in_ms(db: &Path, query_only: bool) -> Result<bool, ()> {
    let sql = if query_only {
        "PRAGMA query_only = ON;\nPRAGMA user_version;"
    } else {
        "PRAGMA user_version;"
    };
    let out = run_sqlite(db, sql, false)?;
    let version: i64 = String::from_utf8_lossy(&out).trim().parse().map_err(|_| ())?;
    Ok(version >= EXPIRY_MS_SCHEMA)
}

fn run_sqlite(db: &Path, sql: &str, json_out: bool) -> Result<Vec<u8>, ()> {
    let mut cmd = Command::new("sqlite3");
    cmd.arg("-bail");
    if json_out {
        cmd.arg("-json");
    }
    let mut child = cmd
        .arg(db)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ())?;
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(sql.as_bytes()).is_err()
    {
        drop(stdin);
        let _ = child.wait();
        return Err(());
    }
    let out = child.wait_with_output().map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    Ok(out.stdout)
}

const fn same_site_code(s: SameSite) -> i64 {
    match s {
        SameSite::None | SameSite::Unset => 0,
        SameSite::Lax => 1,
        SameSite::Strict => 2,
    }
}

fn parse_cookie(row: &Value, ms: bool) -> Option<Cookie> {
    let text = |k: &str| row.get(k).and_then(Value::as_str);
    let num = |k: &str| row.get(k).and_then(Value::as_i64).unwrap_or(0);
    let expiry = if ms { num("expiry") / 1000 } else { num("expiry") };
    let same_site = match num("sameSite") {
        0 => SameSite::None,
        1 => SameSite::Lax,
        2 => SameSite::Strict,
        _ => SameSite::Unset,
    };
    Cookie::new(
        text("host")?,
        text("path")?,
        text("name")?,
        text("value")?,
        Some(expiry),
        num("isSecure") != 0,
        num("isHttpOnly") != 0,
        same_site,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_and_export_cookies_roundtrip_with_sqlite3() {
        if Command::new("sqlite3").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile");
        let run = dir.path().join("run");
        fs::create_dir_all(&run).unwrap();

        let c = Cookie::new(
            ".example.com",
            "/",
            "sid",
            "abc'123",
            Some(2_000_000_000),
            true,
            true,
            SameSite::Lax,
        )
        .unwrap();
        let imported = import_cookies(&profile, std::slice::from_ref(&c)).unwrap();
        assert_eq!(imported, DataAnswer::Imported { count: 1 });

        let exported = export_cookies(&profile, &run).unwrap();
        assert_eq!(exported, DataAnswer::Cookies { cookies: vec![c] });

        // Clearing cookies empties the table cleanly.
        assert_eq!(
            clear_data(&profile, &[ClearKind::Cookies]).unwrap(),
            DataAnswer::Cleared
        );
        assert_eq!(
            export_cookies(&profile, &run).unwrap(),
            DataAnswer::Cookies { cookies: Vec::new() }
        );

        // Corrupt places.sqlite propagates sqlite3 failure instead of silently succeeding.
        fs::write(profile.join("places.sqlite"), b"not a sqlite db").unwrap();
        assert_eq!(
            clear_data(&profile, &[ClearKind::History]),
            Err(DataRefusal::Failed)
        );
    }
}
