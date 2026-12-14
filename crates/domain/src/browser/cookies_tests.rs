use super::*;

const EXTENSION: &str = r#"[
 {"domain": ".example.com", "hostOnly": false, "path": "/", "secure": true, "httpOnly": true,
  "sameSite": "lax", "session": false, "expirationDate": 1893456000.5, "name": "sid", "value": "a=b"},
 {"domain": "www.example.com", "hostOnly": true, "path": "/app", "secure": false, "httpOnly": false,
  "sameSite": "unspecified", "session": true, "name": "theme", "value": "dark"},
 {"domain": "bad host", "path": "/", "name": "x", "value": "y"},
 {"domain": "a.example", "path": "/", "name": "nl", "value": "line\nbreak"}
]"#;

const NETSCAPE: &str = "# Netscape HTTP Cookie File\n\
.example.com\tTRUE\t/\tTRUE\t1893456000\tsid\ta=b\n\
#HttpOnly_www.example.com\tFALSE\t/app\tFALSE\t0\ttheme\tdark\n\
example.org\tTRUE\t/\tFALSE\t1893456000\tdot\tadded\n\
broken line\n";

#[test]
fn an_extensions_export_is_read_and_what_cannot_be_is_counted() {
    let got = parse_cookies(EXTENSION).unwrap();
    assert_eq!((got.list.len(), got.dropped), (2, 2));
    let sid = &got.list[0];
    assert_eq!(
        (sid.host(), sid.name(), sid.value()),
        (".example.com", "sid", "a=b")
    );
    assert_eq!(
        (sid.expiry(), sid.secure(), sid.http_only()),
        (Some(1_893_456_000), true, true)
    );
    assert_eq!(sid.same_site(), SameSite::Lax);
    let theme = &got.list[1];
    assert_eq!(
        (theme.host(), theme.expiry(), theme.same_site()),
        ("www.example.com", None, SameSite::Unset)
    );
    let state = format!(r#"{{"cookies": {EXTENSION}, "origins": []}}"#);
    assert_eq!(
        parse_cookies(&state).unwrap().list.len(),
        2,
        "an automation's saved state"
    );
}

#[test]
fn a_netscape_file_is_read_with_its_http_only_lines() {
    let got = parse_cookies(NETSCAPE).unwrap();
    assert_eq!((got.list.len(), got.dropped), (3, 1));
    assert!(got.list[1].http_only() && got.list[1].expiry().is_none());
    assert_eq!(
        got.list[2].host(),
        ".example.org",
        "for the subdomains: a leading dot"
    );
}

#[test]
fn both_forms_round_trip() {
    let cookies = parse_cookies(EXTENSION).unwrap().list;
    for format in [CookieFormat::Json, CookieFormat::Netscape] {
        let again = parse_cookies(&cookie_file(&cookies, format)).unwrap();
        assert_eq!(again.dropped, 0);
        let key = |c: &Cookie| {
            (
                c.host().to_owned(),
                c.name().to_owned(),
                c.value().to_owned(),
                c.expiry(),
            )
        };
        assert_eq!(
            again.list.iter().map(key).collect::<Vec<_>>(),
            cookies.iter().map(key).collect::<Vec<_>>(),
            "{format:?}"
        );
    }
}

#[test]
fn a_file_too_large_or_of_nothing_is_refused_and_no_value_is_ever_shown() {
    assert_eq!(
        parse_cookies("not cookies").unwrap_err(),
        CookieFileError::NotCookies
    );
    assert_eq!(parse_cookies("[]").unwrap_err(), CookieFileError::NotCookies);
    assert_eq!(
        parse_cookies("{\"a\": 1}").unwrap_err(),
        CookieFileError::NotCookies
    );
    let big = " ".repeat(COOKIE_BYTES_MAX + 1);
    assert_eq!(parse_cookies(&big).unwrap_err(), CookieFileError::TooLarge);
    let many = "a.example\tFALSE\t/\tFALSE\t0\tn\tv\n".repeat(COOKIES_MAX + 1);
    assert_eq!(parse_cookies(&many).unwrap_err(), CookieFileError::TooMany);
    let c = &parse_cookies(EXTENSION).unwrap().list[0];
    assert_eq!(format!("{c:?}"), "Cookie(***)");
    let long = "v".repeat(VALUE_MAX);
    assert!(Cookie::new("a.example", "/", "n", &long, None, false, false, SameSite::Unset).is_err());
    assert!(Cookie::new("a.example", "/", "n=1", "v", None, false, false, SameSite::Unset).is_err());
    assert!(Cookie::new("a.example", "rel", "n", "v", None, false, false, SameSite::Unset).is_err());
}
