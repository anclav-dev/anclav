#![allow(clippy::panic, reason = "a test fails by panicking")]

use std::time::Duration;

use anclav_domain::{BrowserOs, BrowserPage, CookieFormat, SameSite, Setting, Timezone};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::browser::tests::made;
use crate::browser::{BrowserRequest, BrowserService, BrowserStatus};
use crate::fakes::{FakeImages, FakeRuntime, FakeStore};
use crate::ports::ProfileStore;

fn sample_cookie(name: &str, value: &str) -> TransferCookie {
    TransferCookie {
        domain: "claude.ai".to_owned(),
        host_only: false,
        path: "/".to_owned(),
        name: name.to_owned(),
        value: value.to_owned(),
        expiry: Some(1_893_456_000),
        session: false,
        secure: true,
        http_only: true,
        same_site: SameSite::Lax,
    }
}

#[test]
fn transfers_cookies_closes_open_browser_aligns_fingerprint_and_opens_url() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
        tabs: 0,
    }));

    let svc = BrowserTransferService::new(BrowserService::new(&store, &runtime, &FakeImages));
    let mut rng = StdRng::seed_from_u64(42);
    let req = SessionTransferRequest {
        profile_id: p.id.clone(),
        url: Some("https://claude.ai/chat".to_owned()),
        cookies: vec![
            sample_cookie("sessionKey", "sk-secret-token"),
            TransferCookie {
                domain: "accounts.google.com".to_owned(),
                host_only: true,
                path: "/".to_owned(),
                name: "SID".to_owned(),
                value: "g-sid-val".to_owned(),
                expiry: None,
                session: true,
                secure: true,
                http_only: true,
                same_site: SameSite::None,
            },
        ],
        hints: Some(DeviceHints {
            language: Some("de_DE".to_owned()),
            timezone: Some("Europe/Berlin".to_owned()),
            screen: Some((1470, 956)),
            cores: Some(p.resources.cores + 8),
            ..DeviceHints::default()
        }),
        align_fingerprint: true,
    };

    let res = svc.transfer(&req, &mut rng).unwrap();
    assert_eq!(res.imported_cookies, 2);
    assert!(res.opened_url);
    assert_eq!(
        res.aligned_fields,
        vec!["timezone", "language", "screen", "cores"]
    );
    assert!(
        res.warnings.iter().any(|w| w == ENGINE_AND_EXIT_NOTE),
        "{:?}",
        res.warnings
    );

    // Verify cookies actually landed in the browser jar via BrowserService.
    let exported = BrowserService::new(&store, &runtime, &FakeImages)
        .export_cookies(&p.id, CookieFormat::Json)
        .unwrap();
    assert_eq!(exported.cookies, 2);
    assert!(exported.text.contains("sk-secret-token"));
    assert!(exported.text.contains(".claude.ai"));
    assert!(exported.text.contains("\"hostOnly\": true"));

    // Verify persona was aligned and cores clamped to machine limit.
    let updated = store.load(&p.id).unwrap().unwrap().browser.unwrap();
    assert_eq!(
        updated.timezone(),
        &Setting::Custom(Timezone::try_from("Europe/Berlin").unwrap())
    );
    assert_eq!(updated.screen(), (1440, 900));
    assert_eq!(updated.cores(), &Setting::Custom(p.resources.cores));
    let langs = updated.languages().custom().unwrap();
    assert_eq!(langs.tags()[0].as_str(), "de-DE");
    assert_eq!(langs.tags()[1].as_str(), "de");

    // Verify target URL was opened in the browser.
    let Some(BrowserRequest::Open {
        url: Some(BrowserPage::Web(opened)),
        ..
    }) = runtime.last_browser(&p.id)
    else {
        panic!("expected browser open with URL");
    };
    assert_eq!(opened.as_str(), "https://claude.ai/chat");
}

#[test]
fn rejects_non_http_and_malformed_urls_before_touching_profile() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserTransferService::new(BrowserService::new(&store, &runtime, &FakeImages));
    let mut rng = StdRng::seed_from_u64(3);

    for bad in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "chrome://settings",
        "about:blank",
        "data:text/html,hi",
        "https://claude.ai/a b",
        "https://",
        "",
    ] {
        let req = SessionTransferRequest {
            profile_id: p.id.clone(),
            url: Some(bad.to_owned()),
            cookies: vec![sample_cookie("sid", "v")],
            hints: None,
            align_fingerprint: false,
        };
        assert!(
            matches!(
                svc.transfer(&req, &mut rng),
                Err(AppError::Transfer(TransferError::InvalidUrl))
            ),
            "expected InvalidUrl for {bad:?}"
        );
    }
    assert!(runtime.cookies.borrow().is_empty());
}

#[test]
fn enforces_cookie_count_and_payload_size_bounds() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserTransferService::new(BrowserService::new(&store, &runtime, &FakeImages));
    let mut rng = StdRng::seed_from_u64(4);

    let too_many = (0..=TRANSFER_COOKIES_MAX)
        .map(|i| sample_cookie(&format!("c{i}"), "v"))
        .collect();
    let req_many = SessionTransferRequest {
        profile_id: p.id.clone(),
        url: None,
        cookies: too_many,
        hints: None,
        align_fingerprint: false,
    };
    assert!(matches!(
        svc.transfer(&req_many, &mut rng),
        Err(AppError::Transfer(TransferError::TooManyCookies))
    ));

    // 300 cookies * 4000 bytes each > 1 MiB payload cap, even though count <= 500.
    let big_val = "x".repeat(4000);
    let oversized = (0..300)
        .map(|i| sample_cookie(&format!("c{i}"), &big_val))
        .collect();
    let req_big = SessionTransferRequest {
        profile_id: p.id.clone(),
        url: None,
        cookies: oversized,
        hints: None,
        align_fingerprint: false,
    };
    assert!(matches!(
        svc.transfer(&req_big, &mut rng),
        Err(AppError::Transfer(TransferError::PayloadTooLarge))
    ));
}

#[test]
fn rejects_cookies_with_control_chars_nul_bytes_or_bad_domains_and_redacts_debug() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserTransferService::new(BrowserService::new(&store, &runtime, &FakeImages));
    let mut rng = StdRng::seed_from_u64(5);

    let secret = sample_cookie("session", "super-secret-value");
    assert!(!format!("{secret:?}").contains("super-secret-value"));

    let bad_cookies = [
        TransferCookie {
            value: "abc\0def".to_owned(),
            ..sample_cookie("s", "v")
        },
        TransferCookie {
            name: "bad\nname".to_owned(),
            ..sample_cookie("s", "v")
        },
        TransferCookie {
            domain: "..example.com".to_owned(),
            ..sample_cookie("s", "v")
        },
        TransferCookie {
            domain: "example.com.".to_owned(),
            ..sample_cookie("s", "v")
        },
        TransferCookie {
            domain: "bad..example.com".to_owned(),
            ..sample_cookie("s", "v")
        },
        TransferCookie {
            domain: "evil\r.com".to_owned(),
            ..sample_cookie("s", "v")
        },
        TransferCookie {
            path: "no-leading-slash".to_owned(),
            ..sample_cookie("s", "v")
        },
        TransferCookie {
            name: String::new(),
            value: String::new(),
            ..sample_cookie("s", "v")
        },
    ];
    for bad in bad_cookies {
        let req = SessionTransferRequest {
            profile_id: p.id.clone(),
            url: None,
            cookies: vec![bad],
            hints: None,
            align_fingerprint: false,
        };
        assert!(matches!(
            svc.transfer(&req, &mut rng),
            Err(AppError::Transfer(TransferError::InvalidCookie))
        ));
    }
}

#[test]
fn fingerprint_snapping_handles_aliases_bcp47_screens_and_invalid_hints() {
    assert_eq!(snap_timezone("Europe/Kiev").unwrap().as_str(), "Europe/Kyiv");
    assert_eq!(
        snap_timezone("US/Pacific").unwrap().as_str(),
        "America/Los_Angeles"
    );
    assert!(snap_timezone("Mars/Olympus").is_none());

    let zh = snap_language("zh-Hans-CN").unwrap();
    assert_eq!(zh.tags()[0].as_str(), "zh-CN");
    let en = snap_language("en-us").unwrap();
    assert_eq!(en.tags()[0].as_str(), "en-US");
    assert_eq!(en.tags()[1].as_str(), "en");
    assert!(snap_language("xx-ZZ").is_none());

    assert_eq!(snap_screen(BrowserOs::Linux, (1470, 956)), Some((1440, 900)));
    assert_eq!(snap_screen(BrowserOs::Linux, (2550, 1430)), Some((2560, 1440)));
    assert_eq!(snap_screen(BrowserOs::Linux, (0, 1080)), None);

    // Unknown hints produce warnings without failing the transfer; align_fingerprint=false skips all.
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserTransferService::new(BrowserService::new(&store, &runtime, &FakeImages));
    let mut rng = StdRng::seed_from_u64(6);

    let req = SessionTransferRequest {
        profile_id: p.id.clone(),
        url: None,
        cookies: vec![sample_cookie("sid", "ok")],
        hints: Some(DeviceHints {
            language: Some("zz-ZZ".to_owned()),
            timezone: Some("Nowhere/City".to_owned()),
            screen: Some((0, 0)),
            cores: Some(0),
            ..DeviceHints::default()
        }),
        align_fingerprint: true,
    };
    let res = svc.transfer(&req, &mut rng).unwrap();
    assert!(res.aligned_fields.is_empty());
    assert!(!res.opened_url);
    assert_eq!(res.imported_cookies, 1);
    assert!(res.warnings.len() >= 5, "{:?}", res.warnings);

    // align_fingerprint=false ignores even valid hints.
    let before = store.load(&p.id).unwrap().unwrap().browser;
    let req_off = SessionTransferRequest {
        profile_id: p.id.clone(),
        url: None,
        cookies: vec![sample_cookie("sid2", "ok2")],
        hints: Some(DeviceHints {
            timezone: Some("America/New_York".to_owned()),
            ..DeviceHints::default()
        }),
        align_fingerprint: false,
    };
    let outcome = svc.transfer(&req_off, &mut rng).unwrap();
    assert!(outcome.aligned_fields.is_empty());
    assert_eq!(store.load(&p.id).unwrap().unwrap().browser, before);
}

#[test]
fn times_out_when_open_browser_refuses_to_close_without_mutating_persona() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let before = store.load(&p.id).unwrap().unwrap().browser;
    runtime.set_ready(&p.id);
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    *runtime.ignore_browser_close.borrow_mut() = true;

    let svc = BrowserTransferService::new(BrowserService::new(&store, &runtime, &FakeImages))
        .with_close_timing(Duration::from_millis(20), Duration::from_millis(5));
    let mut rng = StdRng::seed_from_u64(7);
    let req = SessionTransferRequest {
        profile_id: p.id.clone(),
        url: None,
        cookies: vec![sample_cookie("sid", "v")],
        hints: Some(DeviceHints {
            timezone: Some("Europe/Berlin".to_owned()),
            language: Some("de-DE".to_owned()),
            screen: Some((1440, 900)),
            cores: None,
            ..DeviceHints::default()
        }),
        align_fingerprint: true,
    };
    assert!(matches!(
        svc.transfer(&req, &mut rng),
        Err(AppError::Transfer(TransferError::BrowserCloseTimedOut))
    ));
    assert_eq!(
        store.load(&p.id).unwrap().unwrap().browser,
        before,
        "persona must remain untouched if browser close fails"
    );
}

#[test]
fn refuses_transfer_when_profile_machine_is_stopped() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    let svc = BrowserTransferService::new(BrowserService::new(&store, &runtime, &FakeImages));
    let mut rng = StdRng::seed_from_u64(8);
    let req = SessionTransferRequest {
        profile_id: p.id,
        url: Some("https://claude.ai".to_owned()),
        cookies: vec![sample_cookie("sid", "v")],
        hints: None,
        align_fingerprint: false,
    };
    assert!(matches!(
        svc.transfer(&req, &mut rng),
        Err(AppError::NotRunning(_))
    ));
}
