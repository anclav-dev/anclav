use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

use super::*;
use crate::browser_plan::PROFILE_SUBDIR;
use crate::browser_rows::{
    COOKIES_SCHEMA, EXPORT_SQL, IMPORT_HEAD, IMPORT_TAIL, SCHEME_HTTPS, cookie, quoted,
};

fn me(path: &Path) -> (u32, u32) {
    let m = fs::metadata(path).unwrap();
    (m.uid(), m.gid())
}

fn run_sqlite(db: &Path, args: &[&str], sql: &str) -> Option<String> {
    let mut child = Command::new("sqlite3")
        .args(args)
        .arg(db)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(sql.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    assert!(
        out.status.success(),
        "sqlite3 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn export_from_snapshot(db: &Path) -> Option<Vec<anclav_domain::Cookie>> {
    let version = run_sqlite(db, &["-bail"], "PRAGMA query_only = ON;\nPRAGMA user_version;")?;
    assert_eq!(version.trim(), "17");
    let out = run_sqlite(
        db,
        &["-bail", "-json"],
        &format!("PRAGMA query_only = ON;\n{EXPORT_SQL}"),
    )?;
    let rows: Vec<Value> = serde_json::from_str(&out).unwrap();
    Some(rows.iter().filter_map(|r| cookie(r, true)).collect())
}

#[test]
fn live_wal_snapshot_reads_uncheckpointed_cookies_without_copying_shm_and_cleans_up() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    let profile = home.path().join(PROFILE_SUBDIR);
    fs::create_dir_all(&profile).unwrap();
    let db = profile.join(COOKIES_DB);

    let setup = format!(
        "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; {COOKIES_SCHEMA} \
         {IMPORT_HEAD}{}{IMPORT_TAIL}",
        quoted(
            &serde_json::json!([{
                "host": ".example.com", "path": "/", "name": "sid", "value": "live-val",
                "expiry": 1_893_456_000_000_i64, "secure": 1, "http_only": 1, "same_site": 1,
                "scheme": SCHEME_HTTPS, "now": 1
            }])
            .to_string()
        )
        .unwrap()
    );
    let Some(_) = run_sqlite(&db, &["-bail"], &setup) else {
        eprintln!("no sqlite3 here: skipped");
        return;
    };

    // Keep an active sqlite3 process holding the DB open in WAL mode with
    // an uncheckpointed write, simulating a live running browser.
    let mut live_writer = Command::new("sqlite3")
        .args(["-bail"])
        .arg(&db)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let writer_in = live_writer.stdin.as_mut().unwrap();
    let second = format!(
        "PRAGMA wal_autocheckpoint=0; {IMPORT_HEAD}{}{IMPORT_TAIL}\nSELECT 'ready';\n",
        quoted(
            &serde_json::json!([{
                "host": "app.example.org", "path": "/", "name": "token", "value": "wal-val",
                "expiry": 1_893_456_000_000_i64, "secure": 1, "http_only": 0, "same_site": 2,
                "scheme": SCHEME_HTTPS, "now": 2
            }])
            .to_string()
        )
        .unwrap()
    );
    writer_in.write_all(second.as_bytes()).unwrap();
    writer_in.flush().unwrap();

    let mut reader = io::BufReader::new(live_writer.stdout.take().unwrap());
    let mut saw_ready = false;
    let mut line = String::new();
    while io::BufRead::read_line(&mut reader, &mut line).unwrap() > 0 {
        if line.trim() == "ready" {
            saw_ready = true;
            break;
        }
        line.clear();
    }
    assert!(saw_ready, "live writer did not print ready sentinel");

    let snap = CookieSnapshot::take_in(home.path(), tmp.path(), uid, gid, SNAPSHOT_FILE_MAX_BYTES)
        .unwrap()
        .expect("snapshot created");
    let snap_dir = snap.dir.clone();
    let mode = fs::metadata(&snap_dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "snapshot directory must be 0700");
    assert!(
        !snap_dir.join("cookies.sqlite-shm").exists(),
        "live -shm must not be copied into snapshot"
    );
    assert!(
        !snap_dir.join(COOKIES_WAL).exists(),
        "sqlite3 .backup produces a self-contained database without needing a -wal sidecar"
    );

    let cookies = export_from_snapshot(snap.db_path()).unwrap();
    assert_eq!(cookies.len(), 2, "must include live WAL cookies: {cookies:?}");
    assert!(
        cookies
            .iter()
            .any(|c| c.host() == "app.example.org" && c.value() == "wal-val")
    );

    drop(snap);
    assert!(!snap_dir.exists(), "snapshot directory must be removed on drop");

    drop(live_writer.stdin.take());
    assert!(live_writer.wait().unwrap().success());
}

#[test]
fn wal_snapshot_succeeds_when_source_has_wal_but_no_shm() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    let profile = home.path().join(PROFILE_SUBDIR);
    fs::create_dir_all(&profile).unwrap();
    let db = profile.join(COOKIES_DB);

    let setup = format!(
        "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; {COOKIES_SCHEMA} \
         {IMPORT_HEAD}{}{IMPORT_TAIL}",
        quoted(
            &serde_json::json!([{
                "host": ".wal-only.example", "path": "/", "name": "k", "value": "v",
                "expiry": 1_893_456_000_000_i64, "secure": 1, "http_only": 1, "same_site": 1,
                "scheme": SCHEME_HTTPS, "now": 1
            }])
            .to_string()
        )
        .unwrap()
    );
    let Some(_) = run_sqlite(&db, &["-bail"], &setup) else {
        eprintln!("no sqlite3 here: skipped");
        return;
    };
    let home2 = tempfile::tempdir().unwrap();
    let profile2 = home2.path().join(PROFILE_SUBDIR);
    fs::create_dir_all(&profile2).unwrap();
    fs::copy(&db, profile2.join(COOKIES_DB)).unwrap();
    if profile.join(COOKIES_WAL).exists() {
        fs::copy(profile.join(COOKIES_WAL), profile2.join(COOKIES_WAL)).unwrap();
    }
    assert!(!profile2.join("cookies.sqlite-shm").exists());

    let snap = CookieSnapshot::take_in(home2.path(), tmp.path(), uid, gid, SNAPSHOT_FILE_MAX_BYTES)
        .unwrap()
        .expect("snapshot created");
    let cookies = export_from_snapshot(snap.db_path()).unwrap();
    assert_eq!(cookies.len(), 1);
    assert_eq!(cookies[0].host(), ".wal-only.example");
}

#[test]
fn missing_profile_returns_none_and_symlinks_and_oversized_files_are_rejected() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());

    assert!(
        CookieSnapshot::take_in(home.path(), tmp.path(), uid, gid, SNAPSHOT_FILE_MAX_BYTES)
            .unwrap()
            .is_none()
    );

    let profile = home.path().join(PROFILE_SUBDIR);
    fs::create_dir_all(&profile).unwrap();
    let outside = home.path().join("secret.txt");
    fs::write(&outside, "outside").unwrap();
    symlink(&outside, profile.join(COOKIES_DB)).unwrap();
    assert!(CookieSnapshot::take_in(home.path(), tmp.path(), uid, gid, SNAPSHOT_FILE_MAX_BYTES).is_err());

    fs::remove_file(profile.join(COOKIES_DB)).unwrap();
    fs::write(profile.join(COOKIES_DB), vec![0u8; 64]).unwrap();
    assert!(CookieSnapshot::take_in(home.path(), tmp.path(), uid, gid, 32).is_err());
    assert_eq!(
        fs::read_dir(tmp.path()).unwrap().count(),
        0,
        "failed snapshot must not leak temp directories"
    );
}

#[test]
fn fallback_file_copy_works_when_sqlite3_is_unavailable() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    let profile = home.path().join(PROFILE_SUBDIR);
    fs::create_dir_all(&profile).unwrap();
    fs::write(profile.join(COOKIES_DB), b"db-bytes").unwrap();
    fs::write(profile.join(COOKIES_WAL), b"wal-bytes").unwrap();

    let snap = CookieSnapshot::take_in_with(
        home.path(),
        tmp.path(),
        uid,
        gid,
        SNAPSHOT_FILE_MAX_BYTES,
        |_, _| Ok(BackupAttempt::Unavailable),
    )
    .unwrap()
    .expect("fallback snapshot created");
    assert_eq!(fs::read(snap.db_path()).unwrap(), b"db-bytes");
    assert_eq!(fs::read(snap.dir.join(COOKIES_WAL)).unwrap(), b"wal-bytes");
}
