use serde_json::json;

use super::aggregate::aggregate;
use super::http::{FetchError, build_http_request, parse_http_response};
use super::providers::{
    clean_ip_str, parse_abuseipdb, parse_ipapi_is, parse_ipdata, parse_ipinfo, parse_ipqs, parse_ipwho_is,
    parse_proxycheck,
};
use super::*;
use crate::exit::Proxy;

#[test]
fn parses_all_providers_and_aggregates_clean_isp() {
    let p1 = parse_ipapi_is(&json!({
        "ip": "203.0.113.10",
        "is_datacenter": false,
        "is_vpn": false,
        "is_proxy": false,
        "is_tor": false,
        "is_abuser": false,
        "is_mobile": false,
        "asn": { "asn": 3320, "org": "Deutsche Telekom AG", "type": "isp" },
        "location": { "country_code": "DE", "timezone": "Europe/Berlin" }
    }));
    let p2 = parse_proxycheck(
        "203.0.113.10",
        &json!({
            "status": "ok",
            "203.0.113.10": {
                "asn": "AS3320",
                "provider": "Deutsche Telekom AG",
                "isocode": "DE",
                "timezone": "Europe/Berlin",
                "proxy": "no",
                "type": "Residential",
                "risk": 4
            }
        }),
    );
    let p3 = parse_ipinfo(&json!({
        "ip": "203.0.113.10",
        "country": "DE",
        "timezone": "Europe/Berlin",
        "org": "AS3320 Deutsche Telekom AG"
    }));
    let p4 = parse_ipwho_is(&json!({
        "success": true,
        "ip": "203.0.113.10",
        "country_code": "DE",
        "connection": { "asn": 3320, "isp": "Deutsche Telekom AG" },
        "timezone": { "id": "Europe/Berlin" }
    }));

    let report = aggregate("203.0.113.10".into(), vec![p1, p2, p3, p4], 1_700_000_000);
    assert_eq!(report.verdict, IpQualityVerdict::CleanIsp);
    assert_eq!(report.network_type, NetworkType::Isp);
    assert!(report.risk_score < 20);
    assert_eq!(report.country.as_deref(), Some("DE"));
    assert_eq!(report.timezone.as_deref(), Some("Europe/Berlin"));
    assert_eq!(report.asn.as_deref(), Some("AS3320"));
    assert!(!report.consistency.country_mismatch);
    assert!(!report.consistency.timezone_mismatch);
}

#[test]
fn detects_datacenter_and_broadcast_geo_mismatch() {
    let p1 = parse_ipapi_is(&json!({
        "ip": "198.51.100.42",
        "is_datacenter": true,
        "asn": { "asn": 24940, "org": "Hetzner Online GmbH", "type": "hosting" },
        "location": { "country_code": "DE", "timezone": "Europe/Berlin" }
    }));
    let p2 = parse_ipinfo(&json!({
        "ip": "198.51.100.42",
        "country": "US",
        "timezone": "America/New_York",
        "org": "AS24940 Hetzner Online GmbH"
    }));
    let p3 = parse_proxycheck(
        "198.51.100.42",
        &json!({ "status": "denied", "message": "Daily query limit exceeded." }),
    );
    assert_eq!(p3.status, ProviderStatus::RateLimited);

    // Gracefully degrades when proxycheck.io is rate-limited.
    let report = aggregate("198.51.100.42".into(), vec![p1, p2, p3], 1_700_000_000);
    assert_eq!(report.network_type, NetworkType::Datacenter);
    assert!(report.flags.datacenter);
    assert!(report.consistency.country_mismatch);
    assert!(report.consistency.timezone_mismatch);
    assert!(report.risk_score >= 60);
    assert_ne!(report.verdict, IpQualityVerdict::CleanIsp);
}

#[test]
fn incorporates_byok_providers_and_flags_high_risk() {
    let ipqs = parse_ipqs(
        "192.0.2.99",
        &json!({
            "success": true,
            "country_code": "NL",
            "timezone": "Europe/Amsterdam",
            "ASN": 60781,
            "ISP": "LeaseWeb",
            "fraud_score": 88,
            "proxy": true,
            "vpn": true,
            "recent_abuse": true
        }),
    );
    let ipdata = parse_ipdata(
        "192.0.2.99",
        &json!({
            "ip": "192.0.2.99",
            "country_code": "NL",
            "time_zone": { "name": "Europe/Amsterdam" },
            "asn": { "asn": "AS60781", "name": "LeaseWeb", "type": "hosting" },
            "threat": { "is_datacenter": true, "is_proxy": true, "is_known_abuser": true }
        }),
    );
    let abuse = parse_abuseipdb(
        "192.0.2.99",
        &json!({
            "data": {
                "ipAddress": "192.0.2.99",
                "countryCode": "NL",
                "isp": "LeaseWeb",
                "usageType": "Data Center/Web Hosting/Transit",
                "abuseConfidenceScore": 92,
                "isTor": false
            }
        }),
    );
    let report = aggregate("192.0.2.99".into(), vec![ipqs, ipdata, abuse], 1_700_000_000);
    assert_eq!(report.verdict, IpQualityVerdict::HighRisk);
    assert!(report.risk_score >= 85);
    assert!(report.flags.abuser);
    assert!(report.flags.proxy);
    assert!(report.flags.vpn);
    assert!(report.flags.datacenter);
}

#[test]
fn decodes_chunked_http_responses_and_redacts_api_keys_in_debug() {
    let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n7\r\n{\"ip\":\"\r\n9\r\n1.2.3.4\"}\r\n0\r\n\r\n";
    let (status, body) = parse_http_response(raw).unwrap();
    assert_eq!(status, 200);
    assert_eq!(body, br#"{"ip":"1.2.3.4"}"#);

    let keys = ReputationApiKeys {
        ipqs: Some(Zeroizing::new("super-secret-ipqs-key".into())),
        ipdata: Some(Zeroizing::new("super-secret-ipdata-key".into())),
        abuseipdb: Some(Zeroizing::new("super-secret-abuse-key".into())),
    };
    let dbg = format!("{keys:?}");
    assert!(!dbg.contains("super-secret"));
    assert!(dbg.contains("***"));
}

#[tokio::test]
async fn fails_closed_on_no_exit_and_dead_proxy_without_host_fallback() {
    let no_exit = Box::pin(check_ip_quality(
        &Entry::Direct,
        &Exit::None,
        &ReputationApiKeys::default(),
    ))
    .await;
    assert_eq!(no_exit, Err(IpQualityError::NoExit));

    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let dead = Exit::Socks5(Proxy::new("127.0.0.1", port, None).unwrap());
    let err = Box::pin(check_ip_quality(
        &Entry::Direct,
        &dead,
        &ReputationApiKeys::default(),
    ))
    .await
    .unwrap_err();
    assert!(
        matches!(err, IpQualityError::ExitUnreachable { .. }),
        "expected fail-closed ExitUnreachable, got {err:?}"
    );
}

#[test]
fn rejects_malicious_phase1_ip_and_crlf_api_keys() {
    let evil_ip = "1.2.3.4/../../key?x=1";
    assert_eq!(clean_ip_str(evil_ip), None);
    assert_eq!(clean_ip_str("1.2.3.4 HTTP/1.1\r\nHost: evil"), None);
    assert_eq!(clean_ip_str("203.0.113.10").as_deref(), Some("203.0.113.10"));
    assert_eq!(clean_ip_str("2001:db8::1").as_deref(), Some("2001:db8::1"));

    for obs in [
        parse_ipapi_is(&json!({ "ip": evil_ip })),
        parse_ipinfo(&json!({ "ip": evil_ip })),
        parse_ipwho_is(&json!({ "success": true, "ip": evil_ip })),
    ] {
        assert_eq!(obs.ip, None, "{obs:?}");
        assert_eq!(obs.status, ProviderStatus::Unavailable, "{obs:?}");
    }

    for bad_key in [
        "",
        "key\r\nX-Injected: 1",
        "key\nEvil: 1",
        "key\0null",
        "key with space",
        "key/slash",
        "key?query",
        "key#frag",
        "key&amp",
        "key%20pct",
    ] {
        assert!(
            matches!(validate_api_key(bad_key), Err(FetchError::InvalidKey)),
            "must reject API key {bad_key:?}"
        );
    }
    assert!(validate_api_key("valid-key_123.ABC").is_ok());

    assert!(build_http_request("api.abuseipdb.com", "/ok\r\nEvil: 1", &[]).is_err());
    assert!(build_http_request("api.abuseipdb.com", "/ok", &[("Key", "abc\r\nX: 1")]).is_err());
    assert!(build_http_request("api.abuseipdb.com", "/ok", &[("Key\0", "abc")]).is_err());
    assert!(build_http_request("api.abuseipdb.com", "/api/v2/check", &[("Key", "abc123")]).is_ok());
}
