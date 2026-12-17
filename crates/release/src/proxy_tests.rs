use std::collections::HashMap;

use super::*;

fn map_env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key| map.get(key).cloned()
}

#[test]
fn env_precedence_honours_explicit_then_anclav_then_https_then_all_then_http_then_system() {
    let env = map_env(&[
        (HOST_PROXY_ENV, "socks5h://127.0.0.1:7891"),
        ("HTTPS_PROXY", "http://127.0.0.1:7890"),
        ("ALL_PROXY", "socks5://127.0.0.1:1080"),
        ("HTTP_PROXY", "http://127.0.0.1:8080"),
    ]);

    // Explicit setting beats all env vars and system proxy.
    assert_eq!(
        resolve_proxy_url_with(Some("https://corp.example:8443"), &env, || Some(
            "http://127.0.0.1:9999".into()
        ))
        .unwrap()
        .as_deref(),
        Some("https://corp.example:8443")
    );

    // ANCLAV_HOST_PROXY beats HTTPS_PROXY and ALL_PROXY.
    assert_eq!(
        resolve_proxy_url_with(None, &env, || Some("http://127.0.0.1:9999".into()))
            .unwrap()
            .as_deref(),
        Some("socks5h://127.0.0.1:7891")
    );

    // HTTPS_PROXY beats ALL_PROXY and HTTP_PROXY.
    let https_and_all = map_env(&[
        ("HTTPS_PROXY", "http://127.0.0.1:7890"),
        ("ALL_PROXY", "socks5://127.0.0.1:1080"),
        ("HTTP_PROXY", "http://127.0.0.1:8080"),
    ]);
    assert_eq!(
        resolve_proxy_url_with(None, &https_and_all, || None)
            .unwrap()
            .as_deref(),
        Some("http://127.0.0.1:7890")
    );

    // ALL_PROXY beats HTTP_PROXY and system proxy.
    let all_and_http = map_env(&[
        ("ALL_PROXY", "socks5://127.0.0.1:1080"),
        ("HTTP_PROXY", "http://127.0.0.1:8080"),
    ]);
    assert_eq!(
        resolve_proxy_url_with(None, &all_and_http, || Some("http://127.0.0.1:9999".into()))
            .unwrap()
            .as_deref(),
        Some("socks5://127.0.0.1:1080")
    );

    // System proxy used when no env var is set; None falls back to direct.
    let empty = map_env(&[]);
    assert_eq!(
        resolve_proxy_url_with(None, &empty, || Some("http://127.0.0.1:7890".into()))
            .unwrap()
            .as_deref(),
        Some("http://127.0.0.1:7890")
    );
    assert_eq!(resolve_proxy_url_with(None, &empty, || None).unwrap(), None);
}

#[test]
fn accepts_all_allowed_schemes_and_rejects_malformed_without_leaking_credentials() {
    for good in [
        "http://127.0.0.1:7890",
        "https://proxy.example.com:8443",
        "socks4://127.0.0.1:1080",
        "socks5://127.0.0.1:1080",
        "socks5h://127.0.0.1:1080",
        "HTTP://alice:secret-pass@127.0.0.1:8080",
        "socks5://[::1]:1080",
    ] {
        assert!(parse_proxy_url(good).is_ok(), "must accept {good}");
    }

    let secret_user = "alice-super-user";
    let secret_pass = "s3cr3t-p4ssw0rd-never-leak";
    let bad_cases = [
        (
            format!("ftp://{secret_user}:{secret_pass}@proxy.example:21"),
            ProxyConfigError::UnsupportedScheme,
        ),
        (
            format!("file://{secret_user}:{secret_pass}@/etc/passwd"),
            ProxyConfigError::UnsupportedScheme,
        ),
        (
            format!("http://{secret_user}:{secret_pass}@:8080"),
            ProxyConfigError::Malformed,
        ),
        (
            format!("http://{secret_user}:{secret_pass}@127.0.0.1:0"),
            ProxyConfigError::Malformed,
        ),
        (
            format!("http://{secret_user}:{secret_pass}@127.0.0.1:8080/path"),
            ProxyConfigError::Malformed,
        ),
        (
            format!("http://{secret_user}:{secret_pass}@127.0.0.1:8080?q=1"),
            ProxyConfigError::Malformed,
        ),
        (
            format!("{secret_user}:{secret_pass}@127.0.0.1:8080"),
            ProxyConfigError::Malformed,
        ),
    ];

    for (raw, expected) in &bad_cases {
        let err = parse_proxy_url(raw).unwrap_err();
        assert_eq!(err, *expected, "case {raw}");
        let display = err.to_string();
        let debug = format!("{err:?}");
        assert!(
            !display.contains(secret_user),
            "leaked user in display: {display}"
        );
        assert!(
            !display.contains(secret_pass),
            "leaked pass in display: {display}"
        );
        assert!(!debug.contains(secret_user), "leaked user in debug: {debug}");
        assert!(!debug.contains(secret_pass), "leaked pass in debug: {debug}");
    }
}
