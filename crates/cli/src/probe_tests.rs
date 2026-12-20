//! Unit tests for `anclav probe` formatting, terminal sanitization, and remote prep.

use std::collections::BTreeMap;

use anclav_app::{Finding, PrivacyReport};
use anclav_domain::{Location, ServerId};
use anclav_reach::{
    GeoConsistency, IpQualityFlags, IpQualityReport, IpQualityVerdict, NetworkType, ProviderId,
    ProviderObservation, ProviderStatus,
};
use clap::Parser;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::{EphemeralTorDir, format_privacy_lines, format_reputation_lines, run};
use crate::ctx::Ctx;
use crate::{Cli, Cmd};

#[test]
fn probe_parses_reputation_and_json_flags() {
    let plain = Cli::try_parse_from(["anclav", "probe", "work"]).unwrap();
    assert!(matches!(
        plain.cmd,
        Cmd::Probe(a) if a.id == "work" && !a.reputation && !a.json
    ));

    let rep = Cli::try_parse_from(["anclav", "probe", "work", "--reputation", "--json"]).unwrap();
    assert!(matches!(
        rep.cmd,
        Cmd::Probe(a) if a.id == "work" && a.reputation && a.json
    ));
}

#[test]
fn ephemeral_tor_dir_is_unique_0700_and_removed_on_drop() {
    use std::os::unix::fs::PermissionsExt as _;

    let a = EphemeralTorDir::create().unwrap();
    let b = EphemeralTorDir::create().unwrap();
    assert_ne!(a.path(), b.path());
    let mode = std::fs::metadata(a.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let path = a.path().to_path_buf();
    drop(a);
    assert!(!path.exists());
}

#[test]
fn format_privacy_lines_escapes_terminal_and_bidi_controls() {
    let mut facts = BTreeMap::new();
    facts.insert(
        "host\x1b[31mkey".to_owned(),
        "\x1b]52;c;ZGF0YQ==\x07\u{202e}evil\nnext".to_owned(),
    );
    let report = PrivacyReport {
        facts,
        findings: vec![Finding::Dmi("QEMU \x1b[2J\x1b]52;c;cHdu\x07\u{202e}injected".to_owned())],
        markers_checked: 4,
    };

    let joined = format_privacy_lines(&report).join("\n");
    assert!(!joined.contains('\x1b'), "raw ESC leaked: {joined:?}");
    assert!(!joined.contains('\x07'), "raw BEL leaked: {joined:?}");
    assert!(!joined.contains('\u{202e}'), "raw RLO leaked: {joined:?}");
    assert!(joined.contains("\\u{1b}"), "expected escaped ESC: {joined:?}");
    assert!(joined.contains("\\u{202e}"), "expected escaped RLO: {joined:?}");
    assert!(joined.contains("LEAK: DMI is present:"), "{joined}");
}

#[test]
fn format_reputation_lines_escapes_untrusted_provider_fields() {
    let report = IpQualityReport {
        ip: "198.51.100.1\x1b[31m".to_owned(),
        verdict: IpQualityVerdict::HighRisk,
        risk_score: 88,
        network_type: NetworkType::Datacenter,
        country: Some("US\x1b[2J".to_owned()),
        timezone: Some("America/New_York\u{202e}".to_owned()),
        asn: Some("AS64512\x1b]52;c;YWJj\x07".to_owned()),
        org: Some("Evil \x1b[31mISP\x1b[0m\u{2066}".to_owned()),
        flags: IpQualityFlags {
            datacenter: true,
            ..IpQualityFlags::default()
        },
        consistency: GeoConsistency {
            countries: vec!["US\x1b[1m".to_owned(), "DE\u{202e}".to_owned()],
            timezones: vec!["UTC\x1b]0;pwn\x07".to_owned(), "Europe/Berlin\x1b[32m".to_owned()],
            asns: Vec::new(),
            country_mismatch: true,
            timezone_mismatch: true,
        },
        providers: vec![ProviderObservation {
            id: ProviderId::IpApiIs,
            name: "ipapi.is".to_owned(),
            byok: false,
            status: ProviderStatus::Unavailable,
            ip: None,
            country: Some("NL\x1b[31m".to_owned()),
            timezone: None,
            asn: None,
            org: None,
            network_type: NetworkType::Unknown,
            risk_score: None,
            flags: IpQualityFlags::default(),
            error: Some("bad \x1b]52;c;ZGF0YQ==\x07\u{202e}body".to_owned()),
        }],
        checked_at: 0,
    };

    let joined = format_reputation_lines(&report).join("\n");
    assert!(!joined.contains('\x1b'), "raw ESC leaked: {joined:?}");
    assert!(!joined.contains('\x07'), "raw BEL leaked: {joined:?}");
    assert!(!joined.contains('\u{202e}'), "raw RLO leaked: {joined:?}");
    assert!(!joined.contains('\u{2066}'), "raw LRI leaked: {joined:?}");
    assert!(joined.contains("\\u{1b}"), "expected escaped ESC: {joined:?}");
    assert!(joined.contains("\\u{202e}"), "expected escaped RLO: {joined:?}");
}

#[test]
fn run_prepares_secrets_only_for_remote_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let local_ctx = Ctx::for_tests(dir.path());
    let local = local_ctx
        .profile_service()
        .create("ProbeLocal", &mut StdRng::seed_from_u64(41))
        .unwrap();
    assert!(run(&local_ctx, &local).is_err());
    assert!(
        !local_ctx.secrets_prepared(),
        "local probe must not trigger vault preparation"
    );

    let remote_ctx = Ctx::for_tests(dir.path());
    let mut remote = local;
    remote.location = Location::Server(ServerId::try_from("00000000000000aa").unwrap());
    assert!(run(&remote_ctx, &remote).is_err());
    assert!(
        remote_ctx.secrets_prepared(),
        "remote probe must prepare secrets before querying remote runtime/guest"
    );
}
