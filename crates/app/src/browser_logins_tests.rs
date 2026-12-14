use anclav_domain::{Component, VaultEntryInput, VaultSecret};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::fakes::{FakeHost, FakeRuntime, FakeStore, FakeVault};
use crate::profile_vault::{ProfileVaultService, vault_label_from_hostname};
use crate::profiles::ProfileService;

fn login(id: &str, hostname: &str, username: &str, pw: &str) -> BrowserLoginRevealed {
    BrowserLoginRevealed {
        id: id.to_owned(),
        hostname: hostname.to_owned(),
        username: username.to_owned(),
        password: VaultSecret::new(pw.to_owned()),
        time_password_changed: 1_765_564_000_000,
    }
}

#[test]
fn reports_no_browser_and_machine_stopped_gracefully() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let mut rng = StdRng::seed_from_u64(19);
    let p = ProfileService::new(&store, &host, &vault)
        .create("BrowserBox", &mut rng)
        .unwrap();
    let svc = BrowserLoginsService {
        store: &store,
        runtime: &runtime,
    };
    let vault_svc = ProfileVaultService {
        store: &store,
        vault: &vault,
    };
    assert_eq!(svc.list(&p.id).unwrap(), BrowserLoginsList::NoBrowser);
    assert!(matches!(
        svc.import_all_to_vault(&vault_svc, &p.id, 1_750_000_000),
        Err(AppError::BrowserNotInstalled(_))
    ));

    let mut updated = store.load(&p.id).unwrap().unwrap();
    updated.components.set(Component::Browser, true);
    store.save(&updated).unwrap();
    assert_eq!(svc.list(&p.id).unwrap(), BrowserLoginsList::MachineStopped);
    assert!(matches!(
        svc.import_all_to_vault(&vault_svc, &p.id, 1_750_000_000),
        Err(AppError::NotRunning(_))
    ));
}

#[test]
fn merge_deduplicates_by_id_and_hostname_username_pair() {
    let mut merged = vec![
        login("g1", "https://a.test", "alice", "from-db"),
        login("g2", "https://b.test", "bob", "from-db"),
    ];
    let extra = vec![
        login("g1", "https://other.test", "other", "dup-id"),
        login("g9", "https://b.test", "bob", "dup-pair"),
        login("g3", "https://c.test", "carol", "from-json"),
    ];
    merge_unique_logins(&mut merged, extra);
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0].password.as_str(), "from-db");
    assert_eq!(merged[1].password.as_str(), "from-db");
    assert_eq!(merged[2].id, "g3");
    assert_eq!(merged[2].password.as_str(), "from-json");
}

#[test]
fn running_machine_reads_optional_files_and_reports_primary_password_protected() {
    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let mut rng = StdRng::seed_from_u64(23);
    let p = ProfileService::new(&store, &host, &vault)
        .create("BrowserBox2", &mut rng)
        .unwrap();
    let mut updated = store.load(&p.id).unwrap().unwrap();
    updated.components.set(Component::Browser, true);
    store.save(&updated).unwrap();
    runtime.set_ready(&p.id);

    let svc = BrowserLoginsService {
        store: &store,
        runtime: &runtime,
    };
    let vault_svc = ProfileVaultService {
        store: &store,
        vault: &vault,
    };
    // No key4.db -> Ready(empty) and bulk import is a clean no-op.
    assert_eq!(svc.list(&p.id).unwrap(), BrowserLoginsList::Ready(Vec::new()));
    let empty_import = svc.import_all_to_vault(&vault_svc, &p.id, 1_750_000_000).unwrap();
    assert_eq!(empty_import.imported, 0);
    assert_eq!(empty_import.duplicates, 0);
    assert_eq!(empty_import.limit_reached, 0);
    assert!(!empty_import.primary_password_protected);
    assert!(empty_import.entries.is_empty());

    // key4.db present but neither logins.db nor logins.json -> Ready(empty).
    let base = format!("/home/dev/{BROWSER_DATA_DIR}");
    runtime
        .files
        .borrow_mut()
        .files
        .insert(format!("{base}/key4.db"), b"bad-key4".to_vec());
    assert_eq!(svc.list(&p.id).unwrap(), BrowserLoginsList::Ready(Vec::new()));

    // logins.json with an entry + bad key4.db -> PrimaryPasswordProtected.
    runtime.files.borrow_mut().files.insert(
        format!("{base}/logins.json"),
        br#"{"logins":[{"guid":"g1","hostname":"https://a.test","encryptedUsername":"AA==","encryptedPassword":"AA=="}]}"#.to_vec(),
    );
    assert_eq!(
        svc.list(&p.id).unwrap(),
        BrowserLoginsList::PrimaryPasswordProtected
    );
    let protected_import = svc.import_all_to_vault(&vault_svc, &p.id, 1_750_000_000).unwrap();
    assert_eq!(protected_import.imported, 0);
    assert_eq!(protected_import.duplicates, 0);
    assert_eq!(protected_import.limit_reached, 0);
    assert!(protected_import.primary_password_protected);
}

#[test]
fn browser_login_to_vault_input_normalizes_hostname_consistently() {
    assert_eq!(
        vault_label_from_hostname("https://www.GitHub.com/login"),
        "GitHub.com"
    );
    assert_eq!(
        vault_label_from_hostname("HTTP://EXAMPLE.ORG/path"),
        "EXAMPLE.ORG"
    );
    assert_eq!(vault_label_from_hostname("   "), "Browser login");

    let input: VaultEntryInput = browser_login_to_vault_input(login(
        "id-1",
        "https://www.example.org/sign-in",
        "alice",
        "s3cr3t",
    ));
    assert_eq!(input.label, "example.org");
    assert_eq!(input.username, "alice");
    assert_eq!(input.url.as_deref(), Some("https://www.example.org/sign-in"));
    assert_eq!(input.secret.as_str(), "s3cr3t");
    assert!(input.totp_secret.is_none());
    assert!(input.notes.is_none());
}

#[test]
fn read_sqlite_file_merges_optional_wal_sidecar_for_running_browser() {
    use std::io::{self, BufRead, Write};
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let dir = std::env::temp_dir().join(format!("anclav-app-wal-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let _guard = Cleanup(dir.clone());
    let db_path = dir.join("logins.db");
    let wal_path = dir.join("logins.db-wal");

    let Ok(mut init) = Command::new("sqlite3")
        .arg("-bail")
        .arg(&db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
    else {
        return;
    };
    init.stdin
        .take()
        .unwrap()
        .write_all(b"PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE t (v TEXT);")
        .unwrap();
    assert!(init.wait().unwrap().success());

    let mut writer = Command::new("sqlite3")
        .arg("-bail")
        .arg(&db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writer
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"PRAGMA wal_autocheckpoint=0;\nINSERT INTO t VALUES ('live-wal-row');\nSELECT 'ready';\n")
        .unwrap();
    writer.stdin.as_mut().unwrap().flush().unwrap();
    let mut reader = io::BufReader::new(writer.stdout.take().unwrap());
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap() > 0 {
        if line.trim() == "ready" {
            break;
        }
        line.clear();
    }

    let store = FakeStore::default();
    let host = FakeHost;
    let vault = FakeVault::default();
    let runtime = FakeRuntime::default();
    let mut rng = StdRng::seed_from_u64(29);
    let p = ProfileService::new(&store, &host, &vault)
        .create("WalBox", &mut rng)
        .unwrap();
    runtime.set_ready(&p.id);
    let base = format!("/home/dev/{BROWSER_DATA_DIR}");
    {
        let mut files = runtime.files.borrow_mut();
        files
            .files
            .insert(format!("{base}/logins.db"), std::fs::read(&db_path).unwrap());
        files
            .files
            .insert(format!("{base}/logins.db-wal"), std::fs::read(&wal_path).unwrap());
    }

    let svc = BrowserLoginsService {
        store: &store,
        runtime: &runtime,
    };
    let merged = svc
        .read_sqlite_file(&p.id, &format!("{base}/logins.db"), MAX_LOGINS_DB_BYTES)
        .unwrap()
        .unwrap();
    let table = anclav_domain::read_sqlite_table(&merged, "t").unwrap();
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0][0].as_text(), Some("live-wal-row"));

    drop(writer.stdin.take());
    assert!(writer.wait().unwrap().success());
}
