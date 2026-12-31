use super::*;
use crate::error::ErrorKind;

fn socks(endpoint: &str, user: Option<&str>, password: Option<&str>) -> ExitInput {
    let mut input = ExitInput::default();
    input.kind = "socks5".into();
    input.endpoint = Some(endpoint.into());
    input.user = user.map(Into::into);
    input.password = password.map(Into::into);
    input
}

#[test]
fn an_empty_password_only_applies_to_the_same_proxy_and_user() {
    let saved: Exit = "socks5://alice:s3cret@proxy.example:1080".parse().unwrap();
    let mut same = socks("PROXY.example:1080", Some("alice"), Some(""));
    assert_eq!(exit_from(&same, &saved).unwrap(), saved);
    same.kind = "http".into();
    assert_eq!(exit_from(&same, &saved).unwrap_err().code, Code::ProxyPassword);
    for endpoint in ["other.example:1080", "proxy.example:1081"] {
        let moved = socks(endpoint, Some("alice"), None);
        assert_eq!(exit_from(&moved, &saved).unwrap_err().code, Code::ProxyPassword);
    }
    let explicit = socks("other.example:1081", Some("alice"), Some(" pw "));
    let Exit::Socks5(p) = exit_from(&explicit, &saved).unwrap() else {
        unreachable!()
    };
    assert_eq!(p.auth().unwrap().password, " pw ");
    let err = exit_from(&socks("proxy.example:1080", Some("bob"), None), &saved).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Invalid);
    let new = exit_from(&socks("proxy.example:1080", Some("bob"), Some("pw")), &saved).unwrap();
    assert_ne!(new, saved);
}

#[test]
fn a_pasted_line_fills_the_form_and_a_bad_one_gets_its_reason() {
    let view = ProxyLineView::from(ProxyLine::parse("socks5://u%40x:pw@[::1]:9050\n").unwrap());
    assert_eq!(
        serde_json::to_value(&view).unwrap(),
        serde_json::json!({"kind": "socks5", "endpoint": "[::1]:9050", "user": "u@x", "password": "pw"})
    );
    assert!(!format!("{view:?}").contains("\"pw\""));
    let bare = ProxyLineView::from(ProxyLine::parse("1.2.3.4:80").unwrap());
    assert_eq!(
        serde_json::to_value(&bare).unwrap()["kind"],
        serde_json::Value::Null
    );
    for (line, code) in [
        ("https://1.2.3.4:443", Code::ProxyLine),
        ("1.2.3.4:99999", Code::ProxyPort),
        ("bad host:1", Code::ProxyHost),
        (":p@1.2.3.4:80", Code::ProxyLogin),
    ] {
        let err = CommandError::from(ProxyLine::parse(line).unwrap_err());
        assert_eq!(err.code, code, "{line}");
    }
}

#[test]
fn a_number_that_is_no_port_is_told_as_the_port() {
    let saved = Exit::None;
    for (endpoint, code) in [
        ("proxy.example:99999", Code::ProxyPort),
        ("proxy.example:0", Code::ProxyPort),
        ("proxy.example:http", Code::ProxyAddress),
    ] {
        let err = exit_from(&socks(endpoint, None, None), &saved).unwrap_err();
        assert_eq!(err.code, code, "{endpoint}");
    }
}

#[test]
fn addresses_are_checked_and_names_follow_the_choice() {
    let none = Exit::None;
    assert!(exit_from(&socks("proxy.example", None, None), &none).is_err());
    assert!(exit_from(&socks("bad host:1", None, None), &none).is_err());
    let mut v6 = socks("[::1]:9050", None, None);
    v6.names = Some("host".into());
    let Exit::Socks5(p) = exit_from(&v6, &none).unwrap() else {
        unreachable!("a SOCKS5 exit")
    };
    assert_eq!((p.host(), p.names()), ("::1", ProxyNames::Host));
    let mut system = ExitInput::default();
    system.kind = "system".into();
    assert_eq!(exit_from(&system, &none).unwrap(), Exit::System);
}

#[test]
fn exit_input_debug_redacts_password() {
    let with_pw = socks("proxy.example:1080", Some("alice"), Some("super-secret-pw"));
    let formatted = format!("{with_pw:?}");
    assert!(!formatted.contains("super-secret-pw"), "{formatted}");
    assert!(formatted.contains("[redacted]"), "{formatted}");
    let without_pw = socks("proxy.example:1080", Some("alice"), None);
    let formatted_none = format!("{without_pw:?}");
    assert!(formatted_none.contains("password: None"), "{formatted_none}");
}

#[test]
fn exit_input_is_wiped_on_drop() {
    fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
    let input = socks("proxy.example:1080", Some("alice"), Some("super-secret-pw"));
    wiped_on_drop(&input);
    wiped_on_drop(&input.clone());
}
