use super::*;

fn parsed(kind: Option<ProxyKind>, host: &str, port: u16, login: Option<(&str, &str)>) -> ParsedProxy {
    ParsedProxy {
        kind,
        host: host.into(),
        port,
        user: login.map(|l| l.0.into()),
        password: login.map(|l| l.1.into()),
    }
}

fn ok(line: &str) -> ParsedProxy {
    ProxyLine::parse(line).expect(line)
}

fn bad(line: &str) -> ProxyLineError {
    ProxyLine::parse(line).expect_err(line)
}

#[test]
fn urls_with_a_scheme() {
    let login = Some(("user", "pass"));
    let cases = [
        ("socks5://user:pass@1.2.3.4:1080", ProxyKind::Socks5),
        ("socks5h://user:pass@1.2.3.4:1080", ProxyKind::Socks5),
        ("SOCKS://user:pass@1.2.3.4:1080", ProxyKind::Socks5),
        ("http://user:pass@1.2.3.4:1080", ProxyKind::Http),
        ("http://user:pass@1.2.3.4:1080/", ProxyKind::Http),
    ];
    for (line, kind) in cases {
        assert_eq!(ok(line), parsed(Some(kind), "1.2.3.4", 1080, login), "{line}");
    }
    assert_eq!(
        ok("socks5://Proxy.Example:9050"),
        parsed(Some(ProxyKind::Socks5), "proxy.example", 9050, None)
    );
}

#[test]
fn lines_without_a_scheme_leave_the_type_to_the_caller() {
    let login = Some(("user", "pass"));
    for line in [
        "user:pass@1.2.3.4:1080",
        "1.2.3.4:1080:user:pass",
        "1.2.3.4:1080@user:pass",
    ] {
        assert_eq!(ok(line), parsed(None, "1.2.3.4", 1080, login), "{line}");
    }
    assert_eq!(ok("1.2.3.4:1080"), parsed(None, "1.2.3.4", 1080, None));
    assert_eq!(
        ok("proxy.example:8080"),
        parsed(None, "proxy.example", 8080, None)
    );
}

#[test]
fn names_as_hosts_in_every_form() {
    let login = Some(("user", "pass"));
    for line in [
        "user:pass@proxy.example:1080",
        "proxy.example:1080:user:pass",
        "proxy.example:1080@user:pass",
    ] {
        assert_eq!(ok(line), parsed(None, "proxy.example", 1080, login), "{line}");
    }
}

#[test]
fn surrounding_whitespace_and_a_trailing_newline_go() {
    let want = parsed(None, "1.2.3.4", 1080, Some(("u", "p")));
    assert_eq!(ok("  u:p@1.2.3.4:1080 \r\n"), want);
    assert_eq!(ok("\t1.2.3.4:1080:u:p\n"), want);
    assert_eq!(ok("1.2.3.4:1080\n").user, None);
}

#[test]
fn ipv6_goes_in_brackets_in_every_form() {
    let login = Some(("u", "p"));
    assert_eq!(
        ok("socks5://u:p@[2001:db8::1]:1080"),
        parsed(Some(ProxyKind::Socks5), "2001:db8::1", 1080, login)
    );
    for line in [
        "u:p@[2001:db8::1]:1080",
        "[2001:db8::1]:1080:u:p",
        "[2001:db8::1]:1080@u:p",
    ] {
        assert_eq!(ok(line), parsed(None, "2001:db8::1", 1080, login), "{line}");
    }
    let plain = ok("[::1]:9050");
    assert_eq!(
        (plain.host.as_str(), plain.endpoint()),
        ("::1", "[::1]:9050".into())
    );
    assert_eq!(ok("1.2.3.4:80").endpoint(), "1.2.3.4:80");
}

#[test]
fn percent_encoding_carries_a_colon_or_an_at_in_the_login() {
    let want = parsed(None, "1.2.3.4", 1080, Some(("us@er", "pa:ss@%")));
    assert_eq!(ok("us%40er:pa%3Ass%40%25@1.2.3.4:1080"), want);
    assert_eq!(ok("1.2.3.4:1080@us%40er:pa%3Ass%40%25"), want);
    assert_eq!(
        ok("http://us%40er:pa%3Ass%40%25@1.2.3.4:1080"),
        parsed(Some(ProxyKind::Http), "1.2.3.4", 1080, Some(("us@er", "pa:ss@%")))
    );
}

#[test]
fn a_password_may_hold_what_the_form_allows() {
    assert_eq!(ok("proxy.example:1080:user:pw/").password.as_deref(), Some("pw/"));
    assert_eq!(ok("proxy.example:1080@user:pw/").password.as_deref(), Some("pw/"));
    assert_eq!(ok("user:pw@proxy.example:1080/").password.as_deref(), Some("pw"));
    assert_eq!(ok("proxy.example:1080/").port, 1080);
    // The address follows the last @; a password may hold a colon after the first.
    assert_eq!(ok("user:p@ss:w@1.2.3.4:1080").password.as_deref(), Some("p@ss:w"));
    // In the colon form the password is everything after the third colon.
    assert_eq!(ok("1.2.3.4:1080:user:pa:ss").password.as_deref(), Some("pa:ss"));
    // The reversed form reads the address first, so a password may hold an @.
    assert_eq!(ok("1.2.3.4:1080@user:p@ss").password.as_deref(), Some("p@ss"));
}

#[test]
fn a_user_without_a_password_is_kept_for_the_caller() {
    let found = ok("socks5://alice@1.2.3.4:1080");
    assert_eq!((found.user.as_deref(), found.password), (Some("alice"), None));
}

#[test]
fn a_missing_port_is_told_as_such() {
    for line in [
        "1.2.3.4",
        "proxy.example",
        "socks5://1.2.3.4",
        "user:pass@1.2.3.4",
        "socks5://user:pass@proxy.example",
        "1.2.3.4:",
        "[::1]",
        "user:pass@[::1]",
    ] {
        assert_eq!(bad(line), ProxyLineError::PortMissing, "{line}");
    }
}

#[test]
fn wrong_ports_hosts_and_logins_are_told_apart() {
    assert_eq!(bad("1.2.3.4:0"), ProxyLineError::Port);
    assert_eq!(bad("1.2.3.4:99999"), ProxyLineError::Port);
    assert_eq!(bad("1.2.3.4:99999@u:p"), ProxyLineError::Port);
    assert_eq!(bad("u:p@1.2.3.4:70000"), ProxyLineError::Port);
    assert_eq!(bad("bad host:1080"), ProxyLineError::Host);
    assert_eq!(bad(":1080"), ProxyLineError::Host);
    assert_eq!(bad("u:p@bad_host!:1080"), ProxyLineError::Host);
    assert_eq!(bad(":p@1.2.3.4:1080"), ProxyLineError::Credentials);
    assert_eq!(bad("u:@1.2.3.4:1080"), ProxyLineError::Credentials);
    assert_eq!(bad("1.2.3.4:1080::p"), ProxyLineError::Credentials);
    assert_eq!(
        bad(&format!("{}:p@1.2.3.4:1080", "u".repeat(256))),
        ProxyLineError::Credentials
    );
}

#[test]
fn schemes_are_told_apart_and_https_is_refused_for_what_it_is() {
    assert_eq!(bad("https://u:p@1.2.3.4:443"), ProxyLineError::Https);
    assert_eq!(bad("ftp://1.2.3.4:21"), ProxyLineError::Scheme);
    assert_eq!(bad("socks4://1.2.3.4:1080"), ProxyLineError::Scheme);
}

#[test]
fn garbage_is_refused_without_echoing_the_input() {
    let cases = [
        ("", ProxyLineError::Empty),
        ("  \n", ProxyLineError::Empty),
        ("1.2.3.4:1080\n5.6.7.8:1080", ProxyLineError::SeveralLines),
        ("hello", ProxyLineError::PortMissing),
        ("1.2.3.4:abc", ProxyLineError::Shape),
        ("1.2.3.4:1080:user", ProxyLineError::Shape),
        ("u:p@h:1:2", ProxyLineError::Shape),
        ("[::1:1080", ProxyLineError::Shape),
        ("u:p%zz@1.2.3.4:1080", ProxyLineError::Escape),
        ("u:p%4@1.2.3.4:1080", ProxyLineError::Escape),
    ];
    for (line, why) in cases {
        let err = bad(line);
        assert_eq!(err, why, "{line:?}");
        for secret in ["%zz", "p%4", "1.2.3.4", "hello"] {
            assert!(!err.to_string().contains(secret), "{line:?}: {err}");
        }
    }
}

#[test]
fn the_side_that_looks_like_a_host_is_the_host() {
    // Both sides fit host:port; the IP address wins over a plain word.
    assert_eq!(ok("1.2.3.4:1080@user:5555").host, "1.2.3.4");
    assert_eq!(ok("user:5555@1.2.3.4:1080").host, "1.2.3.4");
    assert_eq!(ok("proxy.example:1080@user:5555").host, "proxy.example");
    // With nothing to tell them apart the usual form wins.
    let usual = ok("alpha:1000@beta:2000");
    assert_eq!((usual.host.as_str(), usual.port), ("beta", 2000));
}

#[test]
fn debug_hides_the_password() {
    let shown = format!("{:?}", ok("socks5://alice:s3cret@1.2.3.4:1080"));
    assert!(shown.contains("alice") && !shown.contains("s3cret"), "{shown}");
}

#[test]
fn parse_many_skips_comments_dedups_and_hides_passwords_in_errors() {
    let input = "\n# residential list\n\
        socks5://alice:s3cret@1.2.3.4:1080\n\
        1.2.3.4:1080:alice:otherpw\n\
        http://Proxy.Example:8080\n\
        2.3.4.5:9050\n\
        https://u:topsecretpw@9.9.9.9:443\n";
    let res = ProxyLine::parse_many(input, ProxyKind::Socks5);
    assert_eq!(res.entries.len(), 3);
    assert_eq!(res.duplicates, 1);
    assert_eq!(res.truncated, 0);
    assert_eq!(res.entries[0].kind, ProxyKind::Socks5);
    assert_eq!(res.entries[1].kind, ProxyKind::Http);
    assert_eq!(res.entries[2].kind, ProxyKind::Socks5);
    assert_eq!(res.invalid.len(), 1);
    assert_eq!(res.invalid[0].line_number, 7);
    assert_eq!(res.invalid[0].error, ProxyLineError::Https);
    assert!(!res.invalid[0].error.to_string().contains("topsecretpw"));
}

#[test]
fn parse_many_caps_at_bulk_max_lines() {
    use std::fmt::Write as _;
    let mut lines = String::new();
    for i in 1..=(BULK_MAX_LINES + 15) {
        let _ = writeln!(lines, "10.0.{}.{}:1080", i / 256, i % 256);
    }
    let res = ProxyLine::parse_many(&lines, ProxyKind::Http);
    assert_eq!(res.entries.len(), BULK_MAX_LINES);
    assert_eq!(res.truncated, 15);
    assert!(res.invalid.is_empty());
}

#[test]
fn parse_many_rejects_user_without_password() {
    let res = ProxyLine::parse_many(
        "socks5://alice@1.2.3.4:1080\nsocks5://bob:pw@2.3.4.5:1080\n",
        ProxyKind::Socks5,
    );
    assert_eq!(res.entries.len(), 1);
    assert_eq!(res.invalid.len(), 1);
    assert_eq!(res.invalid[0].line_number, 1);
    assert_eq!(res.invalid[0].error, ProxyLineError::PasswordMissing);
    assert!(!res.invalid[0].error.to_string().contains("alice"));
}

#[test]
fn explicit_urls_never_guess_which_side_is_the_server() {
    assert_eq!(
        ok("socks5h://192.0.2.1:1234@proxy.example:1080"),
        parsed(
            Some(ProxyKind::Socks5),
            "proxy.example",
            1080,
            Some(("192.0.2.1", "1234"))
        )
    );
    for delimiter in ['#', '/', '?'] {
        assert_eq!(
            bad(&format!("socks5h://alex:123{delimiter}rest@proxy.example:1080")),
            ProxyLineError::Escape
        );
    }
    assert_eq!(
        ok("socks5h://alex:%20%23%2F%3F%25%20@proxy.example:1080")
            .password
            .as_deref(),
        Some(" #/?% ")
    );
}
