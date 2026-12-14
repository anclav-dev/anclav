//! The browser's databases as the pinned Firefox keeps them (ADR 0013): the
//! SQL that reads, adds and clears, what each kind of «clear data» removes,
//! and a cookie row in and out.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use anclav_domain::{ClearKind, Cookie, SameSite};
use serde_json::Value;

/// Firefox's cookie database as the pinned browser makes it (schema 17); a
/// profile whose browser never ran gets it so.
pub const COOKIES_SCHEMA: &str = "PRAGMA user_version = 17; CREATE TABLE IF NOT EXISTS moz_cookies (id INTEGER PRIMARY KEY, \
originAttributes TEXT NOT NULL DEFAULT '', name TEXT, value TEXT, host TEXT, path TEXT, expiry INTEGER, \
lastAccessed INTEGER, creationTime INTEGER, isSecure INTEGER, isHttpOnly INTEGER, inBrowserElement INTEGER \
DEFAULT 0, sameSite INTEGER DEFAULT 0, schemeMap INTEGER DEFAULT 0, isPartitionedAttributeSet INTEGER DEFAULT 0, \
updateTime INTEGER, CONSTRAINT moz_uniqueid UNIQUE (name, host, path, originAttributes));";
/// From this schema on, a cookie's expiry is in milliseconds.
pub const EXPIRY_MS_SCHEMA: i64 = 16;
/// A session's cookie has no expiry; in the database it gets this long.
pub const SESSION_SECONDS: i64 = 7 * 24 * 3600;
/// `schemeMap`: the schemes that set it (http 1, https 2).
pub const SCHEME_HTTP: i64 = 1;
pub const SCHEME_HTTPS: i64 = 2;

/// Rows of a cookie that belongs to no container or partition.
pub const EXPORT_SQL: &str = "SELECT host, path, name, value, expiry, isSecure, isHttpOnly, sameSite \
FROM moz_cookies WHERE originAttributes = ''";
/// The cookies' JSON, one object per cookie (in `json_each(…)` between the
/// two), merged by Firefox's own key.
pub const IMPORT_HEAD: &str = "BEGIN; INSERT INTO moz_cookies (originAttributes, name, value, host, path, expiry, \
lastAccessed, creationTime, isSecure, isHttpOnly, inBrowserElement, sameSite, schemeMap, \
isPartitionedAttributeSet, updateTime) SELECT '', j.value->>'name', j.value->>'value', j.value->>'host', \
j.value->>'path', j.value->>'expiry', j.value->>'now', j.value->>'now', j.value->>'secure', \
j.value->>'http_only', 0, j.value->>'same_site', j.value->>'scheme', 0, j.value->>'now' FROM json_each(";
pub const IMPORT_TAIL: &str = ") AS j WHERE true ON CONFLICT (name, host, path, originAttributes) DO UPDATE SET value = excluded.value, \
expiry = excluded.expiry, isSecure = excluded.isSecure, isHttpOnly = excluded.isHttpOnly, \
sameSite = excluded.sameSite, schemeMap = excluded.schemeMap, updateTime = excluded.updateTime; COMMIT;";
/// History goes, bookmarks stay (a bookmarked page keeps its row).
pub const HISTORY_SQL: &str = "DELETE FROM moz_historyvisits; DELETE FROM moz_inputhistory; \
DELETE FROM moz_places_metadata; DELETE FROM moz_places_metadata_search_queries; \
DELETE FROM moz_places WHERE foreign_count = 0; \
UPDATE moz_places SET visit_count = 0, last_visit_date = NULL, frecency = -1, recalc_frecency = 1; \
DELETE FROM moz_origins WHERE id NOT IN (SELECT origin_id FROM moz_places WHERE origin_id IS NOT NULL);";

/// What each kind removes from the profile folder, besides what SQL does.
pub fn files(kind: ClearKind) -> &'static [&'static str] {
    match kind {
        ClearKind::Cookies => &[],
        ClearKind::Cache => &["cache2", "startupCache", "thumbnails", "shader-cache"],
        ClearKind::SiteData => &[
            "storage/default",
            "storage/temporary",
            "storage/ls-archive.sqlite",
            "storage.sqlite",
            "webappsstore.sqlite",
            "webappsstore.sqlite-wal",
            "webappsstore.sqlite-shm",
            "serviceworker.txt",
        ],
        ClearKind::History => &[
            "formhistory.sqlite",
            "formhistory.sqlite-wal",
            "formhistory.sqlite-shm",
            "sessionstore.jsonlz4",
            "sessionstore-backups",
            "sessionCheckpoints.json",
        ],
    }
}

/// `text` as one SQL string: quotes doubled, the only character a string
/// literal treats apart. JSON text has no raw line breaks, so it stays one line
/// and never reads as a shell command.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

pub const fn same_site_code(s: SameSite) -> i64 {
    match s {
        SameSite::None | SameSite::Unset => 0,
        SameSite::Lax => 1,
        SameSite::Strict => 2,
    }
}

pub fn cookie(row: &Value, ms: bool) -> Option<Cookie> {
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
    use serde_json::json;

    #[test]
    fn a_value_with_quotes_stays_one_sql_string_on_one_line() {
        let c = Cookie::new(
            "a.example",
            "/",
            "n",
            "it's') DROP TABLE x--''\\n",
            None,
            false,
            false,
            SameSite::Lax,
        )
        .unwrap();
        let json = serde_json::to_string(&json!([{"value": c.value()}])).unwrap();
        let q = quoted(&json);
        assert!(!q.contains('\n'));
        let inner = &q[1..q.len() - 1];
        assert!(
            inner.replace("''", "").find('\'').is_none(),
            "every quote doubled"
        );
    }

    /// `sqlite3` on `db` running `sql` from its input, as the agent runs it.
    fn sqlite(db: &std::path::Path, sql: &str) -> Option<String> {
        use std::io::Write;
        let mut child = std::process::Command::new("sqlite3")
            .args(["-bail", "-json"])
            .arg(db)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        child.stdin.take()?.write_all(sql.as_bytes()).ok()?;
        let out = child.wait_with_output().ok()?;
        assert!(out.status.success(), "{sql}");
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    #[test]
    fn a_new_cookie_database_takes_an_import_as_the_browser_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("cookies.sqlite");
        let Some(_) = sqlite(&db, COOKIES_SCHEMA) else {
            eprintln!("no sqlite3 here: skipped");
            return;
        };
        let version = sqlite(&db, "PRAGMA user_version;").unwrap();
        assert!(version.contains("17"), "{version}");
        let rows = json!([{"host": ".a.example", "path": "/", "name": "n", "value": "v",
            "expiry": 1_893_456_000_000_i64, "secure": 1, "http_only": 0, "same_site": 1,
            "scheme": SCHEME_HTTPS, "now": 1}]);
        let import = format!("{IMPORT_HEAD}{}{IMPORT_TAIL}", quoted(&rows.to_string()));
        sqlite(&db, &import).unwrap();
        sqlite(&db, &import).unwrap();
        let out: Vec<Value> = serde_json::from_str(&sqlite(&db, EXPORT_SQL).unwrap()).unwrap();
        assert_eq!(out.len(), 1, "merged by the browser's own key: {out:?}");
        let c = cookie(&out[0], true).unwrap();
        assert_eq!(
            (c.host(), c.value(), c.same_site()),
            (".a.example", "v", SameSite::Lax)
        );
    }

    #[test]
    fn rows_read_back_with_the_databases_unit() {
        let row = json!({"host": ".a.example", "path": "/", "name": "n", "value": "v", "expiry": 1_893_456_000_000_i64,
            "isSecure": 1, "isHttpOnly": 0, "sameSite": 2});
        let c = cookie(&row, true).unwrap();
        assert_eq!(
            (c.expiry(), c.secure(), c.same_site()),
            (Some(1_893_456_000), true, SameSite::Strict)
        );
        assert_eq!(same_site_code(SameSite::Unset), 0);
    }
}
