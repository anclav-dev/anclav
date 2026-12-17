use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::device::Device;
use crate::exit_address::ExitAddress;
use crate::resources::Resources;

fn sample_cookie(host: &str, name: &str, expiry: Option<i64>) -> Cookie {
    Cookie::new(
        host,
        "/",
        name,
        "secret-value",
        expiry,
        true,
        true,
        super::super::SameSite::Lax,
    )
    .unwrap()
}

#[test]
fn bundle_round_trip_preserves_cookies_and_fingerprint_and_redacts_debug() {
    let mut rng = StdRng::seed_from_u64(42);
    let device = Device::generate(&mut rng, "");
    let persona = BrowserPersona::generate(&mut rng);
    let resources = Resources::default();
    let exit = ExitAddress::Found {
        ip: "198.51.100.10".parse().unwrap(),
        country: Some("DE".into()),
        city: None,
        timezone: None,
        coords: None,
    };
    let snap = BrowserDeviceSnapshot::from_profile(&persona, &device, &resources, Some(&exit));
    assert_eq!(snap.exit_country.as_deref(), Some("DE"));
    assert_eq!(snap.hostname, device.hostname.as_str());
    assert!(!snap.user_agent.is_empty());

    let cookies = vec![
        sample_cookie(".example.com", "sid", Some(1_900_000_000)),
        sample_cookie("example.com", "pref", Some(100)),
        sample_cookie("other.org", "tok", None),
    ];
    let exported = format_cookie_export(&cookies, CookieExportFormat::Bundle, Some(&snap));
    let parsed = parse_cookie_import(&exported).unwrap();
    assert_eq!(parsed.format, CookieImportFormat::SessionBundle);
    assert_eq!(parsed.cookies.len(), 3);
    assert_eq!(parsed.dropped, 0);
    let fp = parsed.fingerprint.as_ref().expect("fingerprint present");
    assert_eq!(fp.os.as_deref(), Some(snap.os.as_str()));
    assert_eq!(fp.screen, Some(snap.screen));
    assert_eq!(fp.timezone.as_deref(), Some(snap.timezone.as_str()));
    assert_eq!(fp.exit_country.as_deref(), Some("DE"));

    let dbg = format!("{parsed:?}");
    assert!(!dbg.contains("secret-value"), "raw values must stay redacted");
    assert_eq!(count_expired_cookies(&parsed.cookies, 1_700_000_000), 1);

    let domains = summarize_cookie_domains(&parsed.cookies, COOKIE_DOMAINS_SUMMARY_MAX);
    assert_eq!(
        domains[0],
        CookieDomainCount {
            domain: "example.com".into(),
            count: 2
        }
    );
    assert_eq!(
        domains[1],
        CookieDomainCount {
            domain: "other.org".into(),
            count: 1
        }
    );

    let filtered = filter_cookies_by_domains(&parsed.cookies, &["example.com".into()]);
    assert_eq!(filtered.len(), 2);
}

#[test]
fn parses_extension_hints_and_plain_json_and_netscape() {
    let ext = r#"{
        "cookies": [{"domain": ".app.test", "name": "k", "value": "v", "path": "/"}],
        "hints": {
            "os": "macos",
            "language": "en-US",
            "timezone": "America/New_York",
            "screen": {"width": 1440, "height": 900},
            "cores": 8,
            "userAgent": "Mozilla/5.0"
        }
    }"#;
    let parsed = parse_cookie_import(ext).unwrap();
    assert_eq!(parsed.format, CookieImportFormat::SessionBundle);
    let fp = parsed.fingerprint.unwrap();
    assert_eq!(fp.os.as_deref(), Some("macos"));
    assert_eq!(fp.screen, Some((1440, 900)));
    assert_eq!(fp.locale.as_deref(), Some("en-US"));
    assert_eq!(fp.cores, Some(8));

    let plain = parse_cookie_import(r#"[{"domain": "a.test", "name": "k", "value": "v"}]"#).unwrap();
    assert_eq!(plain.format, CookieImportFormat::Json);
    assert!(plain.fingerprint.is_none());

    let netscape = parse_cookie_import(".a.test\tTRUE\t/\tTRUE\t1893456000\tk\tv\n").unwrap();
    assert_eq!(netscape.format, CookieImportFormat::Netscape);
    assert!(netscape.fingerprint.is_none());
}

#[test]
fn device_snapshot_json_contains_no_cookies_field() {
    let mut rng = StdRng::seed_from_u64(7);
    let snap = BrowserDeviceSnapshot::from_profile(
        &BrowserPersona::generate(&mut rng),
        &Device::generate(&mut rng, ""),
        &Resources::default(),
        None,
    );
    let json_text = format_device_snapshot_json(&snap);
    let parsed: Value = serde_json::from_str(&json_text).unwrap();
    assert!(parsed.get("browser").is_some());
    assert!(parsed.get("device").is_some());
    assert!(parsed.get("cookies").is_none());
}

#[test]
fn exclude_filter_preserves_omitted_domains_past_summary_cap() {
    let cookies: Vec<Cookie> = (0..5)
        .map(|i| sample_cookie(&format!(".d{i}.example"), "k", None))
        .collect();
    let (listed, omitted) = summarize_cookie_domains_full(&cookies, 2);
    assert_eq!(listed.len(), 2);
    assert_eq!(omitted, 3);

    let kept = exclude_cookies_by_domains(&cookies, &["d0.example".into()]);
    assert_eq!(kept.len(), 4);
    assert!(!kept.iter().any(|c| c.host() == ".d0.example"));
    assert!(kept.iter().any(|c| c.host() == ".d4.example"));
}
