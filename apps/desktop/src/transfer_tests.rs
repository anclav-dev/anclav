use anclav_app::{DeviceHints, StagedTransfer, TransferCookie, summarize_staged_domains};
use anclav_domain::{SameSite, profile_name};

use super::*;

#[test]
fn redacted_views_never_serialize_cookie_values_or_names() {
    let cookies = vec![TransferCookie {
        domain: ".claude.ai".to_owned(),
        host_only: false,
        path: "/".to_owned(),
        name: "superSecretSessionKey".to_owned(),
        value: "sk-ant-sid01-very-secret".to_owned(),
        expiry: None,
        session: true,
        secure: true,
        http_only: true,
        same_site: SameSite::Lax,
    }];
    let staged = StagedTransfer {
        id: "0".repeat(32),
        created_at_unix: 1_700_000_000,
        source_url: Some("https://claude.ai/chat".to_owned()),
        domains: summarize_staged_domains(&cookies),
        cookies,
        hints: DeviceHints {
            timezone: Some("Europe/Berlin".to_owned()),
            ..DeviceHints::default()
        },
        preferred_profile_id: None,
    };
    let summary_json = serde_json::to_string(&summary_view(&staged)).unwrap();
    let detail_json = serde_json::to_string(&detail_view(&staged, Vec::new())).unwrap();
    for payload in [&summary_json, &detail_json] {
        assert!(!payload.contains("sk-ant-sid01-very-secret"));
        assert!(!payload.contains("superSecretSessionKey"));
    }
    assert!(detail_json.contains("\"inferredCountry\":\"DE\""));
}

#[test]
fn suggest_profile_name_produces_valid_unique_name() {
    let name = suggest_profile_name(None, Some("claude.ai"), &[]);
    assert_eq!(name, "claude.ai");
    assert!(profile_name(&name).is_ok());
}

#[test]
fn sync_state_reconcile_announces_only_genuinely_new_transfers() {
    let make = |id: &str| PendingTransferSummaryView {
        id: id.to_owned(),
        source_url: None,
        primary_domain: None,
        cookie_count: 1,
        domain_count: 1,
        created_at_unix: 100,
        expires_at_unix: 1000,
        preferred_profile_id: None,
    };
    let mut state = SyncState::default();
    assert_eq!(state.reconcile(&[make("a")]), (true, None));
    assert_eq!(state.reconcile(&[make("a")]), (false, None));
    assert_eq!(
        state.reconcile(&[make("b"), make("a")]),
        (true, Some("b".to_owned()))
    );
    assert_eq!(state.reconcile(&[make("a")]), (true, None));
}
