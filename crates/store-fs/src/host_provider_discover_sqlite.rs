//! Hardened read-only `sqlite3` queries for `OpenCode` v2.2+ `opencode.db`.
//!
//! Verifies the database path is a regular file with `O_NOFOLLOW`, opens it
//! via read-only `SQLite` URI (`?mode=ro`) with `PRAGMA trusted_schema = OFF;`,
//! `PRAGMA query_only = ON;`, and `.timeout 500`, enforces a strict 3-second
//! wall-clock deadline and 512 KiB stdout cap, wipes stdout buffers with
//! `Zeroizing`, and validates all integration IDs against a strict ASCII
//! allowlist before constructing any catalog lookup.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::ModelId;
use rustix::fs::{Mode, OFlags, open as open_fd};
use serde_json::Value;
use zeroize::Zeroizing;

/// Maximum stdout bytes accepted from a single read-only `sqlite3` query (512 KiB).
const MAX_SQLITE_STDOUT_BYTES: usize = 512 * 1024;
/// Strict wall-clock deadline for a single read-only `sqlite3` query.
const SQLITE_WALL_TIMEOUT: Duration = Duration::from_secs(3);
/// Poll interval while waiting for the child process to exit after stdout EOF.
const CHILD_WAIT_POLL: Duration = Duration::from_millis(10);
/// Maximum number of active credentials inspected from `opencode.db`.
const MAX_CREDENTIALS: usize = 64;
/// Maximum integration id length accepted in catalog lookups.
const MAX_INTEGRATION_ID_LEN: usize = 64;
/// Maximum model preview count per provider.
const MAX_MODELS_PREVIEW: usize = 64;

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
    let sql = format!(
        "SELECT integration_id, label, value FROM credential WHERE active = 1 LIMIT {MAX_CREDENTIALS};"
    );
    let Some(stdout) = run_sqlite_readonly_json(db_path, &sql) else {
        return Vec::new();
    };
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(stdout.trim()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in rows {
        let Some(obj) = row.as_object() else { continue };
        let Some(integration_id) = obj.get("integration_id").and_then(Value::as_str) else {
            continue;
        };
        if !is_valid_integration_id(integration_id) {
            continue;
        }
        let label = obj.get("label").and_then(Value::as_str).map(ToOwned::to_owned);
        let Some(raw_key) = obj.get("value").and_then(extract_credential_key) else {
            continue;
        };
        out.push(CredentialRow {
            integration_id: integration_id.to_owned(),
            label,
            raw_key,
        });
    }
    out
}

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
    let values_clause = valid_ids
        .iter()
        .map(|id| format!("('{id}')"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "WITH catalog(body) AS (\
           SELECT CASE \
             WHEN json_type(value, '$.body') = 'text' THEN json(json_extract(value, '$.body')) \
             ELSE json_extract(value, '$.body') \
           END \
           FROM kv WHERE key LIKE 'models-dev:%:catalog' ORDER BY key DESC LIMIT 1\
         ), \
         ids(id) AS (VALUES {values_clause}), \
         entries(id, p) AS (\
           SELECT ids.id, json_extract(catalog.body, '$.\"' || ids.id || '\"') \
           FROM ids, catalog\
         ) \
         SELECT \
           id, \
           json_extract(p, '$.name') AS name, \
           json_extract(p, '$.env') AS env, \
           json_extract(p, '$.api') AS api, \
           CASE \
             WHEN json_type(p, '$.models') = 'object' THEN (\
               SELECT json_group_array(key) FROM (SELECT key FROM json_each(p, '$.models') LIMIT {MAX_MODELS_PREVIEW})\
             ) \
             WHEN json_type(p, '$.models') = 'array' THEN (\
               SELECT json_group_array(value) FROM (SELECT value FROM json_each(p, '$.models') LIMIT {MAX_MODELS_PREVIEW})\
             ) \
             ELSE '[]' \
           END AS models \
         FROM entries WHERE p IS NOT NULL;"
    );
    let Some(stdout) = run_sqlite_readonly_json(db_path, &sql) else {
        return BTreeMap::new();
    };
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(stdout.trim()) else {
        return BTreeMap::new();
    };
    let mut map = BTreeMap::new();
    for row in rows {
        let Some(obj) = row.as_object() else { continue };
        let Some(id) = obj.get("id").and_then(Value::as_str) else {
            continue;
        };
        let name = obj.get("name").and_then(Value::as_str).map(ToOwned::to_owned);
        let api = obj.get("api").and_then(Value::as_str).map(ToOwned::to_owned);
        let env = parse_string_list_field(obj.get("env"));
        let models = parse_string_list_field(obj.get("models"))
            .into_iter()
            .filter_map(|m| ModelId::try_from(m.trim().to_owned()).ok())
            .map(|m| m.as_str().to_owned())
            .take(MAX_MODELS_PREVIEW)
            .collect();
        map.insert(
            id.to_owned(),
            CatalogEntry {
                name,
                env,
                api,
                models,
            },
        );
    }
    map
}

fn parse_string_list_field(val: Option<&Value>) -> Vec<String> {
    let parsed_owned;
    let arr = match val {
        Some(Value::Array(a)) => a,
        Some(Value::String(s)) => {
            let Ok(v) = serde_json::from_str::<Value>(s) else {
                return Vec::new();
            };
            parsed_owned = v;
            let Some(a) = parsed_owned.as_array() else {
                return Vec::new();
            };
            a
        }
        _ => return Vec::new(),
    };
    arr.iter()
        .filter_map(Value::as_str)
        .map(ToOwned::to_owned)
        .collect()
}

fn kill_and_reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Verifies `db_path` is a regular file (refusing symlinks/FIFOs via `O_NOFOLLOW`),
/// then spawns read-only `sqlite3` with WAL-safe URI mode, `trusted_schema = OFF`,
/// a 3-second wall-clock timeout, bounded stdout, and zeroized byte handling.
fn run_sqlite_readonly_json(db_path: &Path, sql: &str) -> Option<Zeroizing<String>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = open_fd(db_path, flags, Mode::empty()).ok()?;
    let file = File::from(fd);
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    drop(file);

    let uri = sqlite_readonly_uri(db_path)?;
    let bin = if Path::new("/usr/bin/sqlite3").is_file() {
        "/usr/bin/sqlite3"
    } else {
        "sqlite3"
    };
    let mut child = Command::new(bin)
        .args(["-bail", "-readonly", "-json"])
        .arg(&uri)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let script = format!(".timeout 500\nPRAGMA trusted_schema = OFF;\nPRAGMA query_only = ON;\n{sql}\n");
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(script.as_bytes()).is_err()
    {
        kill_and_reap(&mut child);
        return None;
    }

    let Some(stdout) = child.stdout.take() else {
        kill_and_reap(&mut child);
        return None;
    };
    let (tx, rx) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut buf = Zeroizing::new(Vec::new());
        let limit = (MAX_SQLITE_STDOUT_BYTES + 1) as u64;
        let res = stdout.take(limit).read_to_end(&mut buf).map(|_| buf);
        let _ = tx.send(res);
    });

    let deadline = Instant::now() + SQLITE_WALL_TIMEOUT;
    let Ok(Ok(mut buf)) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) else {
        kill_and_reap(&mut child);
        let _ = reader.join();
        return None;
    };
    let _ = reader.join();

    if buf.len() > MAX_SQLITE_STDOUT_BYTES {
        kill_and_reap(&mut child);
        return None;
    }
    let status = wait_child_until(&mut child, deadline)?;
    if !status.success() {
        return None;
    }

    let raw = std::mem::take(&mut *buf);
    match String::from_utf8(raw) {
        Ok(text) => Some(Zeroizing::new(text)),
        Err(err) => {
            let _wipe = Zeroizing::new(err.into_bytes());
            None
        }
    }
}

fn wait_child_until(child: &mut Child, deadline: Instant) -> Option<std::process::ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_and_reap(child);
                    return None;
                }
                thread::sleep(CHILD_WAIT_POLL);
            }
            Err(_) => {
                kill_and_reap(child);
                return None;
            }
        }
    }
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
