use std::path::{Path, PathBuf};

use anclav_domain::{Harness, Location, ServerId, ServerMode};
use rand::SeedableRng;

use super::*;

pub(super) fn test_core(dir: &Path) -> Core {
    let layout = anclav_store_fs::Layout::new(dir);
    let vault = anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    Core::new(layout, vault, PathBuf::new(), PathBuf::new())
}

#[test]
fn default_is_strictly_off_and_env_vars_suppress_telemetry() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let s = core.settings().unwrap();
    assert!(!s.telemetry.enabled);
    assert!(!s.telemetry.asked);
    assert_eq!(s.telemetry.install_id, None);
    assert_eq!(s.telemetry.last_sent_unix, None);

    for val in ["1", "true", "TRUE", " yes ", "Yes"] {
        assert!(env_disabled_with(|k| (k == "DO_NOT_TRACK").then(|| val.into())));
        assert!(env_disabled_with(
            |k| (k == "ANCLAV_NO_TELEMETRY").then(|| val.into())
        ));
    }
    for val in ["", "0", "false", "no", "off"] {
        assert!(!env_disabled_with(|k| (k == "DO_NOT_TRACK").then(|| val.into())));
        assert!(!env_disabled_with(
            |k| (k == "ANCLAV_NO_TELEMETRY").then(|| val.into())
        ));
    }
    assert!(!env_disabled_with(|_| None));
}

#[test]
fn uuid_v4_generation_rotation_wipe_on_opt_out_and_env_guard() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());

    // Opt-in while DNT is active must not enable or allocate an install_id.
    let blocked = apply_telemetry_choice(&core, true, true, true).unwrap();
    assert!(!blocked.telemetry.enabled);
    assert!(blocked.telemetry.asked);
    assert_eq!(blocked.telemetry.install_id, None);

    let enabled = apply_telemetry_choice(&core, true, true, false).unwrap();
    assert!(enabled.telemetry.enabled);
    assert!(enabled.telemetry.asked);
    let id1 = enabled.telemetry.install_id.clone().expect("uuid generated");
    assert_eq!(id1.len(), 36);
    assert_eq!(id1.as_bytes()[14], b'4', "RFC 4122 version 4 nibble: {id1}");
    assert!(matches!(id1.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));

    // Enabling again preserves install_id.
    let kept = apply_telemetry_choice(&core, true, true, false).unwrap();
    assert_eq!(kept.telemetry.install_id.as_deref(), Some(id1.as_str()));

    // Rotating generates a fresh UUIDv4 and clears last_sent_unix.
    core.settings
        .update(|s| s.telemetry.last_sent_unix = Some(100_000))
        .unwrap();
    rotate_install_id(&core, false).unwrap();
    let rotated = core.settings().unwrap();
    let id2 = rotated.telemetry.install_id.expect("rotated uuid");
    assert_ne!(id1, id2);
    assert_eq!(rotated.telemetry.last_sent_unix, None);

    // Opting out wipes install_id and last_sent_unix immediately.
    let off = apply_telemetry_choice(&core, false, true, false).unwrap();
    assert!(!off.telemetry.enabled);
    assert!(off.telemetry.asked);
    assert_eq!(off.telemetry.install_id, None);
    assert_eq!(off.telemetry.last_sent_unix, None);
}

#[test]
fn heartbeat_throttle_and_session_buckets() {
    assert!(is_heartbeat_due(None, 0));
    assert!(!is_heartbeat_due(Some(100_000), 100_000));
    assert!(!is_heartbeat_due(Some(100_000), 100_000 + 86_399));
    assert!(is_heartbeat_due(Some(100_000), 100_000 + 86_400));

    assert_eq!(session_minutes_bucket(Duration::from_secs(0)), "<5m");
    assert_eq!(session_minutes_bucket(Duration::from_secs(299)), "<5m");
    assert_eq!(session_minutes_bucket(Duration::from_secs(300)), "5-30m");
    assert_eq!(session_minutes_bucket(Duration::from_secs(1799)), "5-30m");
    assert_eq!(session_minutes_bucket(Duration::from_secs(1800)), "30m-2h");
    assert_eq!(session_minutes_bucket(Duration::from_secs(7199)), "30m-2h");
    assert_eq!(session_minutes_bucket(Duration::from_secs(7200)), "2h+");
}

#[test]
fn payload_excludes_profile_and_server_names_and_validates_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = rand::rngs::StdRng::seed_from_u64(42);
    let mut p1 = core
        .profile_service()
        .create("secret-client-alpha", &mut rng)
        .unwrap();
    p1.harnesses.insert(Harness::ClaudeCode, "1.0.0".into());

    let mut p2 = core
        .profile_service()
        .create("private-vps-beta", &mut rng)
        .unwrap();
    p2.location = Location::Server(ServerId::generate(&mut rng));
    p2.runtime_mode = ServerMode::DirectHost;
    p2.harnesses.insert(Harness::Codex, "0.2.0".into());

    let mut p3 = core
        .profile_service()
        .create("remote-kvm-gamma", &mut rng)
        .unwrap();
    p3.location = Location::Server(ServerId::generate(&mut rng));
    p3.runtime_mode = ServerMode::MicroVm;
    p3.harnesses.insert(Harness::ClaudeCode, "1.0.0".into());

    let settings = Settings {
        language: Some(Language::Ru),
        ..Settings::default()
    };
    let payload = build_payload(PayloadInput {
        settings: &settings,
        profiles: &[p1, p2, p3],
        proxies: &[],
        has_image: false,
        install_channel: "dmg",
        env_off: false,
        uptime: Duration::from_secs(600),
    });
    let json = serde_json::to_string(&payload).unwrap();
    for forbidden in ["secret-client-alpha", "private-vps-beta", "remote-kvm-gamma"] {
        assert!(!json.contains(forbidden), "leaked {forbidden} in {json}");
    }
    assert_eq!(payload.schema_version, 1);
    assert_eq!(payload.event, "heartbeat");
    assert_eq!(payload.locale, "ru");
    assert_eq!(payload.profile_count, 3);
    assert_eq!(payload.location_types, vec!["direct", "kvm", "local"]);
    assert_eq!(payload.installed_harnesses, vec!["claude-code", "codex"]);
    assert_eq!(payload.session_minutes_bucket, "5-30m");
    assert_eq!(payload.install_id, PREVIEW_INSTALL_ID_PLACEHOLDER);

    assert_eq!(
        resolve_endpoint_with(TELEMETRY_PING_URL, "/v1/ping", |_| Some(
            "http://evil.test".into()
        )),
        TELEMETRY_PING_URL
    );
    assert_eq!(
        resolve_endpoint_with(TELEMETRY_PING_URL, "/v1/ping", |_| Some(
            "https://self.example/".into()
        )),
        "https://self.example/v1/ping"
    );
    assert_eq!(
        resolve_endpoint_with(ERROR_REPORT_URL, "/v1/error-report", |_| Some(
            "http://127.0.0.1:9999/v1/ping".into()
        )),
        "http://127.0.0.1:9999/v1/error-report"
    );
}

#[test]
fn error_report_builder_redacts_and_validator_enforces_limits() {
    let preview = build_error_report(
        Some("Failed".into()),
        "open /Users/alice/x failed from 10.0.0.8".into(),
        Some("token sk-secret123456 by alice@example.com".into()),
    )
    .unwrap();
    for leaked in ["alice", "10.0.0.8", "sk-secret123456", "alice@example.com"] {
        assert!(
            !preview.json.contains(leaked),
            "leaked {leaked} in {}",
            preview.json
        );
    }
    assert!(validate_error_report_json(&preview.json).is_ok());
    assert!(validate_error_report_json("[1,2,3]").is_err());
    assert!(validate_error_report_json("not json").is_err());
    let oversized = format!(r#"{{"m":"{}"}}"#, "x".repeat(MAX_TELEMETRY_BODY_BYTES));
    assert!(validate_error_report_json(&oversized).is_err());
}

#[test]
fn empty_initial_ping_deferral_and_next_heartbeat_sleep() {
    let never_sent_on = TelemetrySettings {
        enabled: true,
        asked: true,
        install_id: Some("00000000-0000-4000-8000-000000000001".into()),
        last_sent_unix: None,
        ..TelemetrySettings::default()
    };
    let already_sent = TelemetrySettings {
        last_sent_unix: Some(100_000),
        ..never_sent_on.clone()
    };
    let disabled = TelemetrySettings::default();

    // Defer only when never sent, 0 profiles, and uptime < INITIAL_EMPTY_DEFER (5m).
    assert!(should_defer_empty_initial_ping(
        &never_sent_on,
        0,
        Duration::from_secs(0)
    ));
    assert!(should_defer_empty_initial_ping(
        &never_sent_on,
        0,
        INITIAL_EMPTY_DEFER - Duration::from_secs(1)
    ));
    assert!(!should_defer_empty_initial_ping(
        &never_sent_on,
        0,
        INITIAL_EMPTY_DEFER
    ));
    assert!(!should_defer_empty_initial_ping(
        &never_sent_on,
        0,
        INITIAL_EMPTY_DEFER + Duration::from_secs(60)
    ));
    assert!(!should_defer_empty_initial_ping(
        &never_sent_on,
        1,
        Duration::from_secs(0)
    ));
    assert!(!should_defer_empty_initial_ping(
        &already_sent,
        0,
        Duration::from_secs(0)
    ));
    assert!(!should_defer_empty_initial_ping(
        &already_sent,
        2,
        Duration::from_secs(10)
    ));

    // Loop sleep uses remaining defer window (or INITIAL_EMPTY_DEFER retry) while
    // opted in with last_sent_unix == None, and 6h steady-state otherwise.
    assert_eq!(
        next_heartbeat_sleep(&never_sent_on, 0, Duration::from_secs(0)),
        INITIAL_EMPTY_DEFER
    );
    assert_eq!(
        next_heartbeat_sleep(&never_sent_on, 0, Duration::from_secs(15)),
        INITIAL_EMPTY_DEFER - Duration::from_secs(15)
    );
    assert_eq!(
        next_heartbeat_sleep(&never_sent_on, 0, INITIAL_EMPTY_DEFER - Duration::from_millis(50)),
        Duration::from_secs(1)
    );
    assert_eq!(
        next_heartbeat_sleep(&never_sent_on, 0, INITIAL_EMPTY_DEFER),
        INITIAL_EMPTY_DEFER
    );
    assert_eq!(
        next_heartbeat_sleep(&never_sent_on, 1, Duration::from_secs(15)),
        INITIAL_EMPTY_DEFER
    );
    assert_eq!(
        next_heartbeat_sleep(&already_sent, 0, Duration::from_secs(15)),
        HEARTBEAT_CHECK_INTERVAL
    );
    assert_eq!(
        next_heartbeat_sleep(&disabled, 0, Duration::from_secs(15)),
        HEARTBEAT_CHECK_INTERVAL
    );
}
