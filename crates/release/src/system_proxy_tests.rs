use std::time::Duration;

use super::*;

#[test]
fn scutil_proxy_parser_handles_https_socks_http_enabled_disabled_and_ipv6() {
    let https_and_socks = "\
<dictionary> {
  ExceptionsList : <array> {
    0 : *.local
    1 : 169.254/16
  }
  HTTPEnable : 1
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 1
  HTTPSPort : 7890
  HTTPSProxy : 127.0.0.1
  SOCKSEnable : 1
  SOCKSPort : 7891
  SOCKSProxy : 127.0.0.1
}";
    assert_eq!(
        parse_url(https_and_socks).as_deref(),
        Some("http://127.0.0.1:7890")
    );

    let socks_only = "\
<dictionary> {
  HTTPEnable : 0
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 0
  HTTPSPort : 7890
  HTTPSProxy : 127.0.0.1
  SOCKSEnable : 1
  SOCKSPort : 1080
  SOCKSProxy : ::1
}";
    assert_eq!(parse_url(socks_only).as_deref(), Some("socks5h://[::1]:1080"));

    let http_only = "\
<dictionary> {
  HTTPEnable : 1
  HTTPPort : 8118
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 0
  SOCKSEnable : 0
}";
    assert_eq!(parse_url(http_only).as_deref(), Some("http://127.0.0.1:8118"));

    let all_disabled = "\
<dictionary> {
  HTTPEnable : 0
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 0
  HTTPSPort : 7890
  HTTPSProxy : 127.0.0.1
  SOCKSEnable : 0
  SOCKSPort : 7891
  SOCKSProxy : 127.0.0.1
}";
    assert_eq!(parse_url(all_disabled), None);

    // Zero port or missing host is rejected cleanly.
    let bad_port = "\
<dictionary> {
  HTTPSEnable : 1
  HTTPSPort : 0
  HTTPSProxy : 127.0.0.1
}";
    assert_eq!(parse_url(bad_port), None);
}

#[cfg(unix)]
#[test]
fn run_bounded_stdout_drains_over_64kib_without_pipe_deadlock() {
    use std::fmt::Write as _;

    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("big-scutil.txt");
    let mut payload = String::from("<dictionary> {\n  ExceptionsList : <array> {\n");
    for i in 0..2500 {
        let _ = writeln!(payload, "    {i} : host-{i:04}.corp.internal.example");
    }
    payload.push_str("  }\n  HTTPSEnable : 1\n  HTTPSPort : 7890\n  HTTPSProxy : 127.0.0.1\n}\n");
    assert!(payload.len() > 80 * 1024, "must exceed 64 KiB pipe buffer");
    std::fs::write(&sample, &payload).unwrap();

    let out = run_bounded_stdout(
        "/bin/cat",
        &[sample.to_str().unwrap()],
        Duration::from_secs(2),
        SCUTIL_MAX_OUTPUT_BYTES,
    )
    .expect("large output must drain without stalling");
    assert_eq!(parse_url(&out).as_deref(), Some("http://127.0.0.1:7890"));
}

#[test]
fn an_automatic_proxy_configuration_is_seen_without_a_proxy_named() {
    let pac_only = "\
<dictionary> {
  ExceptionsList : <array> {
    0 : *.local
  }
  HTTPEnable : 0
  HTTPSEnable : 0
  ProxyAutoConfigEnable : 1
  ProxyAutoConfigURLString : http://wpad.corp.example/proxy.pac
  SOCKSEnable : 0
}";
    assert_eq!(
        parse(pac_only),
        SystemProxy {
            url: None,
            automatic: true
        }
    );
    let wpad = "<dictionary> {\n  ProxyAutoDiscoveryEnable : 1\n}";
    assert!(parse(wpad).automatic);
    let none = "<dictionary> {\n  ProxyAutoConfigEnable : 0\n  HTTPEnable : 0\n}";
    assert_eq!(parse(none), SystemProxy::default());
}
