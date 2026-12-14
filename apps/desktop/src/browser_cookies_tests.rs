use std::time::{Duration, Instant};

use anclav_app::{CookieImportPreview, PreparedCookieExport};
use anclav_domain::{
    BrowserDeviceSnapshot, Cookie, CookieDomainCount, CookieExportFormat, CookieImportFormat, ProfileId,
    SameSite,
};

use super::store::{MAX_PENDING, PENDING_TTL, PendingCookies};

fn profile_id(name: &str) -> ProfileId {
    ProfileId::try_from(name).unwrap()
}

fn sample_cookie(host: &str) -> Cookie {
    Cookie::new(
        host,
        "/",
        "sid",
        "super-secret-token",
        None,
        true,
        true,
        SameSite::Lax,
    )
    .unwrap()
}

fn sample_preview() -> CookieImportPreview {
    CookieImportPreview {
        format: CookieImportFormat::Json,
        cookies: vec![sample_cookie(".secret.example")],
        dropped_entries: 0,
        expired_count: 0,
        domains: vec![CookieDomainCount {
            domain: "secret.example".into(),
            count: 1,
        }],
        omitted_domains: 0,
        fingerprint: None,
    }
}

fn sample_export() -> PreparedCookieExport {
    PreparedCookieExport {
        cookies: vec![sample_cookie(".alpha.example"), sample_cookie(".beta.example")],
        domains: vec![
            CookieDomainCount {
                domain: "alpha.example".into(),
                count: 1,
            },
            CookieDomainCount {
                domain: "beta.example".into(),
                count: 1,
            },
        ],
        omitted_domains: 0,
        snapshot: BrowserDeviceSnapshot {
            os: "linux".into(),
            user_agent: "Mozilla/5.0".into(),
            screen: (1920, 1080),
            avail_screen: (1920, 1040),
            timezone: "UTC".into(),
            locale: "en-US".into(),
            languages: vec!["en-US".into()],
            cores: 4,
            webgl_vendor: None,
            webgl_renderer: None,
            hostname: "node-01".into(),
            arch: "x86_64".into(),
            exit_country: None,
        },
    }
}

#[test]
fn pending_cookies_evicts_fifo_redacts_debug_and_discards() {
    let pending = PendingCookies::default();
    let pid = profile_id("profile-a");
    let mut tokens = Vec::new();
    for _ in 0..(MAX_PENDING + 2) {
        tokens.push(pending.store_import(pid.clone(), sample_preview()));
    }
    assert!(!format!("{pending:?}").contains("super-secret-token"));
    assert!(pending.take_import(&pid, &tokens[0]).is_none());
    assert!(pending.take_import(&pid, &tokens[1]).is_none());
    pending.discard(&tokens[2]);
    assert!(pending.take_import(&pid, &tokens[2]).is_none());
    assert!(pending.take_import(&pid, &tokens[3]).is_some());
}

#[test]
fn pending_cookies_enforces_profile_scoping_and_ten_minute_ttl() {
    let pending = PendingCookies::default();
    let alpha = profile_id("profile-alpha");
    let beta = profile_id("profile-beta");
    let t0 = Instant::now();

    let import_tok = pending.store_import_at(alpha.clone(), sample_preview(), t0);
    // Cross-profile attempt must fail without consuming alpha's token.
    assert!(pending.take_import_at(&beta, &import_tok, t0).is_none());
    // Expired token at t0 + 10 min must be pruned.
    let expired = t0 + PENDING_TTL;
    assert!(pending.take_import_at(&alpha, &import_tok, expired).is_none());

    let import_tok2 = pending.store_import_at(alpha.clone(), sample_preview(), t0);
    let just_before_expiry = t0 + PENDING_TTL.saturating_sub(Duration::from_secs(1));
    assert!(
        pending
            .take_import_at(&alpha, &import_tok2, just_before_expiry)
            .is_some()
    );

    let export_tok = pending.store_export_at(alpha.clone(), sample_export(), t0);
    assert!(pending.has_export_at(&alpha, &export_tok, t0));
    assert!(!pending.has_export_at(&beta, &export_tok, t0));
    assert!(
        pending
            .render_export_at(
                &beta,
                &export_tok,
                CookieExportFormat::Json,
                None,
                None,
                false,
                t0
            )
            .is_none()
    );
    let (rendered, count) = pending
        .render_export_at(
            &alpha,
            &export_tok,
            CookieExportFormat::Json,
            None,
            Some(&["alpha.example".into()]),
            false,
            t0,
        )
        .unwrap();
    assert_eq!(count, 1);
    assert!(rendered.contains("beta.example"));
    assert!(!rendered.contains("alpha.example"));
    // Expired export token must not be usable.
    assert!(!pending.has_export_at(&alpha, &export_tok, expired));
    assert!(
        pending
            .render_export_at(
                &alpha,
                &export_tok,
                CookieExportFormat::Json,
                None,
                None,
                false,
                expired
            )
            .is_none()
    );
}

#[test]
fn pending_cookies_clear_all_drops_all_imports_and_exports() {
    let pending = PendingCookies::default();
    let alpha = profile_id("profile-alpha");
    let import_tok = pending.store_import(alpha.clone(), sample_preview());
    let export_tok = pending.store_export(alpha.clone(), sample_export());

    assert!(pending.has_export(&alpha, &export_tok));
    pending.clear_all();
    assert!(!pending.has_export(&alpha, &export_tok));
    assert!(pending.take_import(&alpha, &import_tok).is_none());
}
