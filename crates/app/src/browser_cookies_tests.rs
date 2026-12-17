use anclav_domain::{ClearKind, CookieExportFormat, CookieImportFormat};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::browser::BrowserStatus;
use crate::browser::tests::made;
use crate::fakes::{FakeImages, FakeRuntime, FakeStore};

#[test]
fn prepare_export_and_device_snapshot_work_while_browser_is_open_or_vm_stopped() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let mut rng = StdRng::seed_from_u64(19);

    // Device snapshot works even when VM is stopped.
    let stopped_snap = svc.device_snapshot(&p.id, &mut rng).unwrap();
    assert_eq!(stopped_snap.hostname, p.device.hostname.as_str());
    assert!(svc.prepare_cookie_export(&p.id, &mut rng).is_err());

    runtime.set_ready(&p.id);
    let file = ".alpha.example\tTRUE\t/\tTRUE\t1900000000\ta\t1\n\
                beta.example\tFALSE\t/\tTRUE\t1900000000\tb\t2\n";
    svc.import_cookies(&p.id, file).unwrap();

    // Browser is OPEN -> live read-only export MUST still succeed!
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 1,
        run: 1,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    let prepared = svc.prepare_cookie_export(&p.id, &mut rng).unwrap();
    assert_eq!(prepared.cookies.len(), 2);
    assert_eq!(prepared.domains.len(), 2);
    assert!(!format!("{prepared:?}").contains("alpha"));

    let (bundle_text, count) = prepared.render(
        CookieExportFormat::Bundle,
        Some(&["alpha.example".into()]),
        None,
        true,
    );
    assert_eq!(count, 1);
    assert!(bundle_text.contains("\"browser\""));
    assert!(bundle_text.contains("\"device\""));
    assert!(bundle_text.contains("alpha.example"));
    assert!(!bundle_text.contains("beta.example"));

    let (excluded_text, excluded_count) = prepared.render(
        CookieExportFormat::Json,
        None,
        Some(&["alpha.example".into()]),
        false,
    );
    assert_eq!(excluded_count, 1);
    assert!(excluded_text.contains("beta.example"));
    assert!(!excluded_text.contains("alpha.example"));
}

#[test]
fn preview_and_commit_filter_domains_and_apply_fingerprint_and_close_browser() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let mut rng = StdRng::seed_from_u64(21);

    let bundle = r#"{
        "version": 1,
        "cookies": [
            {"domain": ".keep.example", "name": "s", "value": "topsecret", "path": "/", "expirationDate": 2000000000},
            {"domain": ".drop.example", "name": "old", "value": "expired", "path": "/", "expirationDate": 100}
        ],
        "browser": {
            "os": "linux",
            "timezone": "Europe/Berlin",
            "locale": "de-DE",
            "screen": [1440, 900],
            "cores": 2
        }
    }"#;
    let preview =
        BrowserService::<FakeStore, FakeRuntime, FakeImages>::preview_cookies_at(bundle, 1_700_000_000)
            .unwrap();
    assert_eq!(preview.format, CookieImportFormat::SessionBundle);
    assert_eq!(preview.cookies.len(), 2);
    assert_eq!(preview.expired_count, 1);
    assert_eq!(preview.domains.len(), 2);
    assert!(!format!("{preview:?}").contains("topsecret"));

    runtime.set_ready(&p.id);
    // Simulate open browser; FakeRuntime::browser(Close) transitions browser_status -> Stopped.
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    let outcome = svc
        .commit_cookie_import(
            &p.id,
            &preview,
            Some(&["keep.example".into()]),
            None,
            true,
            true,
            &mut rng,
        )
        .unwrap();
    assert_eq!(outcome.cookies, 1);
    assert!(outcome.aligned_fields.contains(&"timezone".to_owned()));
    assert!(outcome.aligned_fields.contains(&"locale".to_owned()));
    assert!(outcome.aligned_fields.contains(&"screen".to_owned()));

    let exported = svc.export_raw_cookies(&p.id).unwrap();
    assert_eq!(exported.len(), 1);
    assert_eq!(exported[0].host(), ".keep.example");

    // Clear with close_if_open works even when browser is open.
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 2,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    svc.clear_data_with_close(&p.id, &[ClearKind::Cookies], true)
        .unwrap();
    assert!(svc.export_raw_cookies(&p.id).unwrap().is_empty());
}
