//! Read-only queries on `OpenCode` v2.2+ `opencode.db` with the `SQLite` built
//! into the app (`rusqlite`, the same build arti uses), never a `sqlite3`
//! program from the system.
//!
//! The path must be a regular file, not a link to one (`O_NOFOLLOW`). It is
//! opened read-only through a `mode=ro` URI with
//! `trusted_schema = OFF` and `query_only = ON`, so nothing is ever written
//! to the person's database. Not `immutable=1`: `OpenCode` keeps it in WAL
//! mode, and an immutable open would skip what is still in `-wal` (recently
//! added keys); a WAL reader takes no lock a writer waits on. A lock held by
//! another program is waited out for at most 500 ms, and every query is cut
//! off after 3 seconds. Ids are bound as parameters and checked against an
//! ASCII allowlist; rows, models and field sizes are capped.

use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::time::{Duration, Instant};

use anclav_domain::ModelId;
use rusqlite::{Connection, OpenFlags, Row, params};
use rustix::fs::{Mode, OFlags, open as open_fd};
use serde_json::Value;
use zeroize::Zeroizing;

/// How long a lock held by another program (`OpenCode` writing) is waited out.
const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_millis(500);
/// Strict wall-clock deadline for a single read-only query.
const SQLITE_WALL_TIMEOUT: Duration = Duration::from_secs(3);
/// `SQLite` virtual-machine steps between deadline checks.
const DEADLINE_CHECK_STEPS: i32 = 10_000;
/// Maximum number of active credentials inspected from `opencode.db`.
const MAX_CREDENTIALS: usize = 64;
/// Maximum integration id length accepted in catalog lookups.
const MAX_INTEGRATION_ID_LEN: usize = 64;
/// Maximum model preview count per provider.
const MAX_MODELS_PREVIEW: usize = 64;
/// Largest text value taken from a row (a credential's JSON, a model list).
const MAX_FIELD_BYTES: usize = 64 * 1024;

#[derive(Debug, Default)]
pub(super) struct CatalogEntry {
    pub name: Option<String>,
    pub env: Vec<String>,
    pub api: Option<String>,
    pub models: Vec<String>,
}

pub(super) struct CredentialRow {
    pub integration_id: String,
    pub label: Option<String>,
    pub raw_key: Zeroizing<String>,
}

pub(super) fn is_valid_integration_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_INTEGRATION_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(super) fn extract_credential_key(val: &Value) -> Option<Zeroizing<String>> {
    let parsed_owned;
    let obj = match val {
        Value::Object(map) => map,
        Value::String(s) => {
            parsed_owned = serde_json::from_str::<Value>(s).ok()?;
            parsed_owned.as_object()?
        }
        _ => return None,
    };
    if let Some(kind) = obj.get("type").and_then(Value::as_str)
        && !matches!(kind, "key" | "api")
    {
        return None;
    }
    let raw = obj
        .get("key")
        .or_else(|| obj.get("apiKey"))
        .and_then(Value::as_str)?
        .trim();
    if raw.is_empty() || raw.starts_with("{env:") || raw.starts_with("${") || raw.starts_with('$') {
        return None;
    }
    Some(Zeroizing::new(raw.to_owned()))
}

pub(super) fn read_opencode_db_credentials(db_path: &Path) -> Vec<CredentialRow> {
    let Some(conn) = open_readonly(db_path) else {
        return Vec::new();
    };
    let limit = i64::try_from(MAX_CREDENTIALS).unwrap_or(i64::MAX);
    query_rows(
        &conn,
        "SELECT integration_id, label, value FROM credential WHERE active = 1 OR active IS NULL ORDER BY active DESC LIMIT ?1",
        params![limit],
        |row| {
            let integration_id = text_column(row, 0)?;
            if !is_valid_integration_id(&integration_id) {
                return None;
            }
            let value = Zeroizing::new(text_column(row, 2)?);
            let parsed = serde_json::from_str::<Value>(&value).ok()?;
            Some(CredentialRow {
                raw_key: extract_credential_key(&parsed)?,
                label: text_column(row, 1),
                integration_id,
            })
        },
    )
}

/// The newest models.dev catalog `OpenCode` cached, one row per known id.
const CATALOG_SQL: &str = "\
    WITH catalog(body) AS (\
      SELECT CASE \
        WHEN json_type(value, '$.body') = 'text' THEN json(json_extract(value, '$.body')) \
        ELSE json_extract(value, '$.body') \
      END \
      FROM kv WHERE key LIKE 'models-dev:%:catalog' ORDER BY key DESC LIMIT 1\
    ), \
    ids(id) AS (SELECT value FROM json_each(?1)), \
    entries(id, p) AS (\
      SELECT ids.id, json_extract(catalog.body, '$.\"' || ids.id || '\"') FROM ids, catalog\
    ) \
    SELECT id, \
      json_extract(p, '$.name'), \
      json_extract(p, '$.env'), \
      json_extract(p, '$.api'), \
      CASE \
        WHEN json_type(p, '$.models') = 'object' THEN (\
          SELECT json_group_array(key) FROM (SELECT key FROM json_each(p, '$.models') LIMIT ?2)) \
        WHEN json_type(p, '$.models') = 'array' THEN (\
          SELECT json_group_array(value) FROM (SELECT value FROM json_each(p, '$.models') LIMIT ?2)) \
        ELSE '[]' \
      END \
    FROM entries WHERE p IS NOT NULL";

pub(super) fn query_models_dev_catalog(db_path: &Path, ids: &[String]) -> BTreeMap<String, CatalogEntry> {
    let valid_ids: Vec<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|id| is_valid_integration_id(id))
        .take(MAX_CREDENTIALS)
        .collect();
    if valid_ids.is_empty() {
        return BTreeMap::new();
    }
    let Some(conn) = open_readonly(db_path) else {
        return BTreeMap::new();
    };
    let Ok(ids_json) = serde_json::to_string(&valid_ids) else {
        return BTreeMap::new();
    };
    let models_limit = i64::try_from(MAX_MODELS_PREVIEW).unwrap_or(i64::MAX);
    let rows = query_rows(&conn, CATALOG_SQL, params![ids_json, models_limit], |row| {
        let id = text_column(row, 0)?;
        let models = string_list(text_column(row, 4).as_deref())
            .into_iter()
            .filter_map(|m| ModelId::try_from(m.trim().to_owned()).ok())
            .map(|m| m.as_str().to_owned())
            .take(MAX_MODELS_PREVIEW)
            .collect();
        let entry = CatalogEntry {
            name: text_column(row, 1),
            env: string_list(text_column(row, 2).as_deref()),
            api: text_column(row, 3),
            models,
        };
        Some((id, entry))
    });
    rows.into_iter().collect()
}

/// A JSON array of strings (as `json_extract` returns one) as its strings.
fn string_list(json_text: Option<&str>) -> Vec<String> {
    let Some(Value::Array(items)) = json_text.and_then(|t| serde_json::from_str(t).ok()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(Value::as_str)
        .map(ToOwned::to_owned)
        .collect()
}

/// A text column, `None` when it is NULL, another type, or over the size cap.
fn text_column(row: &Row<'_>, idx: usize) -> Option<String> {
    let text = row.get_ref(idx).ok()?.as_str().ok()?;
    (text.len() <= MAX_FIELD_BYTES).then(|| text.to_owned())
}

/// Runs `sql` and keeps the rows `read` takes; a failed query reads as none.
fn query_rows<T>(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    mut read: impl FnMut(&Row<'_>) -> Option<T>,
) -> Vec<T> {
    let Ok(mut stmt) = conn.prepare(sql) else {
        return Vec::new();
    };
    let Ok(mut rows) = stmt.query(params) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Ok(Some(row)) = rows.next() {
        if let Some(item) = read(row) {
            out.push(item);
        }
    }
    out
}

/// Opens `db_path` read-only once it is known to be a regular file (refusing
/// symlinks and FIFOs), with the guards described in the module docs. `SQLite`
/// opens the path again, so the file there afterwards must still be the one
/// checked (same device and inode): a link swapped in meanwhile is refused.
fn open_readonly(db_path: &Path) -> Option<Connection> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let checked_file = File::from(open_fd(db_path, flags, Mode::empty()).ok()?);
    let checked = checked_file.metadata().ok()?;
    if !checked.is_file() {
        return None;
    }
    let uri = sqlite_readonly_uri(db_path)?;
    let open =
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(uri, open).ok()?;
    let now = std::fs::symlink_metadata(db_path).ok()?;
    drop(checked_file);
    if !now.is_file() || (now.dev(), now.ino()) != (checked.dev(), checked.ino()) {
        return None;
    }
    conn.busy_timeout(SQLITE_BUSY_TIMEOUT).ok()?;
    conn.pragma_update(None, "trusted_schema", false).ok()?;
    conn.pragma_update(None, "query_only", true).ok()?;
    let deadline = Instant::now() + SQLITE_WALL_TIMEOUT;
    conn.progress_handler(DEADLINE_CHECK_STEPS, Some(move || Instant::now() >= deadline))
        .ok()?;
    Some(conn)
}

pub(crate) fn sqlite_readonly_uri(path: &Path) -> Option<String> {
    let raw = path.to_str()?;
    if raw.contains('\0') {
        return None;
    }
    // Collapse multiple leading slashes so SQLite never parses a path segment as a URI authority.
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
