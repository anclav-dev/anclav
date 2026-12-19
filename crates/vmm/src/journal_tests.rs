use std::fs;
use std::io::Write as _;
use std::time::{Duration, SystemTime};

use anclav_domain::{JournalBody, JournalRow};
use anclav_net::{Exchange, Head};

use super::*;

fn row(text_len: usize) -> JournalEntry {
    JournalEntry {
        row: JournalRow {
            id: 0,
            at_ms: 1,
            duration_ms: 2,
            tool: "t".into(),
            provider: "p".into(),
            host: "h".into(),
            method: "POST".into(),
            path: "/".into(),
            model: None,
            usage: anclav_domain::Usage::default(),
            outcome: Outcome::Done,
            status: Some(200),
            stream: false,
            stop: None,
            note: None,
            sent: 0,
            received: 0,
        },
        request: JournalBody {
            text: "x".repeat(text_len),
            ..JournalBody::default()
        },
        response: JournalBody::default(),
    }
}

#[test]
fn the_ring_keeps_the_last_rows_and_drops_old_bodies_first() {
    let mut ring = Ring::default();
    for _ in 0..JOURNAL_ROWS + 100 {
        ring.push(row(10));
    }
    assert_eq!(ring.rows.len(), JOURNAL_ROWS);
    assert_eq!(ring.rows.front().map(|e| e.row.id), Some(101));
    let big = BODIES / 4 + 1;
    for _ in 0..4 {
        ring.push(row(big));
    }
    assert!(ring.bodies <= BODIES);
    assert_eq!(ring.rows.back().map(|e| e.request.text.len()), Some(big));
    assert!(ring.rows.iter().any(|e| e.request.text.is_empty()));
}

fn exchange() -> Record {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(br#"{"model":"claude-opus-5","usage":{"input_tokens":3,"output_tokens":9}}"#)
        .unwrap();
    let headers = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    Record {
        host: "api.anthropic.com".into(),
        at: SystemTime::now(),
        duration: Duration::from_millis(1500),
        sent: 2,
        received: 40,
        kind: Kind::Exchange(Box::new(Exchange {
            request: Head {
                method: "POST".into(),
                path: "/v1/messages".into(),
                headers: headers(&[
                    ("x-api-key", "sk-ant-api03-SECRET"),
                    ("user-agent", "claude-cli/2.1.337"),
                ]),
                status: 0,
            },
            request_body: br#"{"model":"claude-opus-5"}"#.to_vec(),
            response: Some(Head {
                status: 200,
                headers: headers(&[("content-encoding", "gzip"), ("content-type", "application/json")]),
                ..Head::default()
            }),
            response_body: gz.finish().unwrap(),
            complete: true,
            ..Exchange::default()
        })),
    }
}

#[test]
fn an_exchange_becomes_a_row_with_its_model_and_tokens_and_no_key() {
    let e = entry(&exchange(), &[], &Redactor::default());
    assert_eq!(e.row.provider, "Anthropic");
    assert_eq!(e.row.tool, "Claude Code");
    assert_eq!(e.row.model.as_deref(), Some("claude-opus-5"));
    assert_eq!(e.row.usage.output, Some(9));
    assert_eq!(e.row.duration_ms, 1500);
    assert!(!serde_json::to_string(&e).unwrap().contains("SECRET"));
}

#[test]
fn a_kept_journal_is_read_back_and_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let j = Journal::new(dir.path(), true, &[]);
    j.add(entry(&exchange(), &[], &Redactor::default()));
    j.add(entry(
        &Record {
            kind: Kind::Passed(Passed::ByList),
            ..exchange()
        },
        &[],
        &Redactor::default(),
    ));
    let kept = read_kept(&dir.path().join(JOURNAL_FILE));
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1].row.outcome, Outcome::Passed);
    assert_eq!(kept[1].row.note.as_deref(), Some("listed"));
    let again = Journal::new(dir.path(), true, &[]);
    assert_eq!(rows(&again).iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2]);
    let after = again.answer(&ControlRequest::Journal { after: 1 });
    assert!(matches!(after, ControlResponse::Journal { rows, .. } if rows.len() == 1));
    again.answer(&ControlRequest::JournalClear);
    assert!(read_kept(&dir.path().join(JOURNAL_FILE)).is_empty());
}

#[test]
fn the_persons_own_key_in_a_body_never_reaches_the_file_which_is_theirs_only() {
    use std::os::unix::fs::PermissionsExt;
    const OWN: &str = "own-endpoint-key-5555";
    let dir = tempfile::tempdir().unwrap();
    let run = dir.path().join("run-1");
    fs::create_dir(&run).unwrap();
    let own = SecretVar {
        name: "TINY_API_KEY".into(),
        value: anclav_domain::SecretValue::try_from(OWN.to_owned()).unwrap(),
    };
    let j = Journal::new(&run, true, std::slice::from_ref(&own));
    let mut r = exchange();
    if let Kind::Exchange(ex) = &mut r.kind {
        ex.request_body = format!("not json: KEY={OWN}").into_bytes();
    }
    j.add(entry(&r, &[], &j.redactor()));
    let file = run.join(JOURNAL_FILE);
    let text = fs::read_to_string(&file).unwrap();
    assert!(!text.contains(OWN) && text.contains("KEY=[redacted]"), "{text}");
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    // A run that does not keep it takes the last one's file away.
    let _ = Journal::new(&run, false, &[]);
    assert!(!file.exists());
}

#[test]
fn repeated_overflow_and_eviction_keeps_body_accounting_exact() {
    let mut ring = Ring::default();
    // Large enough that BODIES overflows every ~65 rows while crossing JOURNAL_ROWS.
    let chunk = BODIES / 64;
    for _ in 0..JOURNAL_ROWS + 200 {
        ring.push(row(chunk));
        let exact: usize = ring.rows.iter().map(JournalEntry::body_bytes).sum();
        assert_eq!(ring.bodies, exact);
        assert!(ring.bodies <= BODIES);
    }
    assert_eq!(ring.rows.len(), JOURNAL_ROWS);
    assert_eq!(ring.rows.back().map(|e| e.request.text.len()), Some(chunk));
}

#[test]
fn a_provisioning_boot_preserves_a_kept_journal_on_disk() {
    use anclav_domain::{GuestAddressing, Hostname, Locale, MachineId, PublicExit, Timezone, UserName, Uuid};
    use anclav_guest_protocol::{BootMode, GuestDevice};
    use anclav_vmm_protocol::{IdlePolicy, JournalSpec, KernelFormat, KernelSpec, NetworkSpec, VmSpec};
    let dir = tempfile::tempdir().unwrap();
    let j = Journal::new(dir.path(), true, &[]);
    j.add(entry(&exchange(), &[], &Redactor::default()));
    let file = dir.path().join(JOURNAL_FILE);
    let older = older_journal(&file);
    fs::write(&older, "old\n").unwrap();
    let spec = VmSpec {
        name: "p".into(),
        cpus: 2,
        memory_mib: 1024,
        kernel: KernelSpec {
            path: dir.path().join("vmlinuz"),
            format: KernelFormat::Raw,
            initrd: None,
            cmdline: String::new(),
        },
        disks: Vec::new(),
        mac: [0; 6],
        midr: Some(0),
        id_caps: Some([0; 6]),
        boot: BootMode::Provision,
        device: GuestDevice {
            revision: 1,
            hostname: Hostname::try_from("dev-1").unwrap(),
            user: UserName::try_from("dev").unwrap(),
            authorized_keys: Vec::new(),
            machine_id: MachineId::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap(),
            fs_uuid: Uuid::try_from("01234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
            part_uuid: Uuid::try_from("11234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
            timezone: Timezone::try_from("UTC").unwrap(),
            locale: Locale::try_from("en_US.UTF-8").unwrap(),
        },
        network: NetworkSpec {
            exit: PublicExit::None,
            exit_link: false,
            entry: anclav_vmm_protocol::NetworkEntrySpec::Direct,
            exit_pin: anclav_domain::ExitPin::Off,
            addressing: GuestAddressing::QEMU_USER,
            log_keep_days: 7,
            log_file_mib: 5,
            blocked: Vec::new(),
        },
        projects: Vec::new(),
        host_markers: Vec::new(),
        environment: Vec::new(),
        endpoints: Vec::new(),
        idle: IdlePolicy::default(),
        journal: JournalSpec {
            on: false,
            keep: false,
        },
        host_build: None,
        host_build_relay: None,
        pinned_ports: vec![],
        accounts: anclav_domain::BootAccounts::default(),
        records: None,
    };
    let prov = Journal::of(dir.path(), &spec, &[]);
    assert!(rows(&prov).is_empty());
    assert!(file.exists(), "kept journal.jsonl must stay across provisioning");
    assert!(
        older.exists(),
        "kept journal.jsonl.1 must stay across provisioning"
    );
    assert_eq!(read_kept(&file).len(), 1);
}

#[test]
fn redactor_is_cached_and_rebuilt_only_when_new_secrets_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let first_secret = SecretVar {
        name: "KEY_A".into(),
        value: anclav_domain::SecretValue::try_from("secret-alpha-12345".to_owned()).unwrap(),
    };
    let second_secret = SecretVar {
        name: "KEY_B".into(),
        value: anclav_domain::SecretValue::try_from("secret-beta-67890".to_owned()).unwrap(),
    };
    let j = Journal::new(dir.path(), false, std::slice::from_ref(&first_secret));
    let r1 = j.redactor();
    let r2 = j.redactor();
    assert!(Arc::ptr_eq(&r1, &r2), "repeated reads reuse the same Arc");

    // Re-adding an already known secret does not rebuild the redactor.
    j.add_own(std::slice::from_ref(&first_secret));
    let r3 = j.redactor();
    assert!(Arc::ptr_eq(&r1, &r3), "duplicate secret keeps cached Arc");

    // Adding a brand-new secret rebuilds and redacts both values.
    j.add_own(std::slice::from_ref(&second_secret));
    let r4 = j.redactor();
    assert!(!Arc::ptr_eq(&r1, &r4), "new secret rebuilds redactor");
    assert_eq!(
        r4.text("a=secret-alpha-12345 b=secret-beta-67890"),
        "a=[redacted] b=[redacted]"
    );
}

#[test]
fn kept_journal_reuses_open_handle_rotates_at_limit_and_reopens_after_clear() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let j = Journal::with_rotate_at(dir.path(), true, &[], 800);
    let file = dir.path().join(JOURNAL_FILE);
    let older = older_journal(&file);

    j.add(row(300));
    assert!(file.exists() && !older.exists());
    let first_ino = fs::metadata(&file).unwrap().ino();
    // Second write uses the same open file and pushes total size over 800 bytes.
    j.add(row(300));
    assert!(!older.exists());
    assert_eq!(fs::metadata(&file).unwrap().ino(), first_ino);
    // Third write rotates journal.jsonl -> journal.jsonl.1 and reopens a fresh file.
    j.add(row(300));
    assert!(older.exists(), "rotated file must be written to journal.jsonl.1");
    assert!(
        file.exists(),
        "fresh journal.jsonl must be reopened after rotation"
    );
    assert_eq!(fs::metadata(&older).unwrap().ino(), first_ino);
    assert_ne!(fs::metadata(&file).unwrap().ino(), first_ino);
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(read_kept(&file).len(), 3, "older + active lines both read back");

    // Clearing drops the cached file handle so the next write lands on a new file.
    j.answer(&ControlRequest::JournalClear);
    assert!(!file.exists() && !older.exists());
    j.add(row(40));
    assert!(
        file.exists(),
        "new append after clear must recreate journal.jsonl"
    );
    assert_eq!(read_kept(&file).len(), 1);
}

#[test]
fn kept_journal_reopens_when_file_is_externally_unlinked() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let j = Journal::new(dir.path(), true, &[]);
    let file = dir.path().join(JOURNAL_FILE);

    j.add(row(40));
    assert_eq!(read_kept(&file).len(), 1);

    // Simulate external deletion while the journal holds an open file handle.
    fs::remove_file(&file).unwrap();
    assert!(!file.exists());

    j.add(row(40));
    assert!(file.exists(), "append must detect unlinked handle and reopen");
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(read_kept(&file).len(), 1);
}
