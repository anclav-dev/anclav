use super::*;
use crate::tor::TorConfig;

const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

fn wireguard() -> Exit {
    let conf = format!(
        "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\n[Peer]\nPublicKey = {PUBLIC}\n\
         PresharedKey = {PUBLIC}\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
    );
    Exit::WireGuard(Box::new(WireGuard::from_conf(&conf).unwrap()))
}

#[test]
fn an_exit_splits_into_what_can_be_stored_and_its_secrets_and_joins_again() {
    let proxy: Exit = "socks5://alice:s3cret@127.0.0.1:1080".parse().unwrap();
    let tor = Exit::Tor(TorConfig::new(vec!["obfs4 192.0.2.1:443 cert=abc".into()]).unwrap());
    for exit in [
        proxy,
        wireguard(),
        Exit::System,
        Exit::None,
        Exit::Tor(TorConfig::default()),
        tor,
    ] {
        let (public, secrets) = exit.split();
        let stored = serde_json::to_string(&public).unwrap();
        assert!(
            !stored.contains("s3cret") && !stored.contains(PRIVATE),
            "{stored}"
        );
        let back: PublicExit = serde_json::from_str(&stored).unwrap();
        assert_eq!(back.join(secrets).unwrap(), exit);
    }
}

#[test]
fn tor_exit_serializes_cleanly_and_has_no_secrets_or_udp() {
    let bare = PublicExit::Tor(TorConfig::default());
    let json = serde_json::to_string(&bare).unwrap();
    assert_eq!(json, r#"{"kind":"tor"}"#);
    assert_eq!(serde_json::from_str::<PublicExit>(&json).unwrap(), bare);
    assert!(!bare.has_secrets());
    assert!(!bare.supports_udp());
    assert_eq!(bare.to_string(), "tor");

    let bridged = PublicExit::Tor(TorConfig::new(vec!["obfs4 192.0.2.1:443 cert=abc".into()]).unwrap());
    let bjson = serde_json::to_string(&bridged).unwrap();
    assert_eq!(
        bjson,
        r#"{"kind":"tor","bridges":["obfs4 192.0.2.1:443 cert=abc"]}"#
    );
    assert_eq!(serde_json::from_str::<PublicExit>(&bjson).unwrap(), bridged);
    assert_eq!(bridged.to_string(), "tor (1 bridge)");
}

#[test]
fn a_missing_secret_is_named_not_shown() {
    let (public, _) = wireguard().split();
    let err = public.join(ExitSecrets::default()).unwrap_err().to_string();
    assert!(err.contains("private key"), "{err}");
    let (public, _) = "http://bob:pw@h.example:3128".parse::<Exit>().unwrap().split();
    assert!(public.clone().join(ExitSecrets::default()).is_err());
    assert_eq!(public.to_string(), "http://bob:***@h.example:3128");
    assert_eq!(format!("{:?}", wireguard().split().1), "ExitSecrets(***)");
}

#[test]
fn profile_secrets_read_what_was_stored_before_keys() {
    let old = r#"{"proxy_password":"pw"}"#;
    let s: ProfileSecrets = serde_json::from_str(old).unwrap();
    assert_eq!(s.exit.proxy_password.as_deref(), Some("pw"));
    assert!(s.providers.is_empty());
    let mut s = s;
    let key = ApiKey::try_from("sk-test-12345678".to_owned()).unwrap();
    s.providers.insert(Provider::Anthropic, key);
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<ProfileSecrets>(&json).unwrap(), s);
    assert!(json.contains(r#""proxy_password":"pw""#));
    assert_eq!(format!("{s:?}"), "ProfileSecrets(***)");
}

#[test]
fn saved_exit_round_trips_and_requires_resolution() {
    let id = ProxyId::try_from("abcdef012345").unwrap();
    let saved = PublicExit::Saved { id: id.clone() };
    let json = serde_json::to_string(&saved).unwrap();
    assert_eq!(json, r#"{"kind":"saved","id":"abcdef012345"}"#);
    assert_eq!(serde_json::from_str::<PublicExit>(&json).unwrap(), saved);
    assert!(!saved.has_secrets());
    assert_eq!(saved.to_string(), format!("saved:{id}"));
    assert_eq!(
        saved.join(ExitSecrets::default()),
        Err(ExitError::SavedUnresolved)
    );
}

#[test]
fn disk_key_counts_in_is_empty_round_trips_and_is_redacted() {
    let mut s = ProfileSecrets::default();
    assert!(s.is_empty());
    let key = DiskKey::try_from("deadbeef0123456789abcdef").unwrap();
    s.disk_key = Some(key.clone());
    assert!(!s.is_empty());
    assert_eq!(format!("{s:?}"), "ProfileSecrets(***)");
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<ProfileSecrets>(&json).unwrap(), s);
    assert!(
        serde_json::from_str::<ProfileSecrets>("{}")
            .unwrap()
            .disk_key
            .is_none()
    );
}

#[test]
fn exit_secrets_are_wiped_on_drop() {
    fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
    let mut secrets = ExitSecrets::default();
    secrets.proxy_password = Some("s3cret".into());
    wiped_on_drop(&secrets);
    wiped_on_drop(&secrets.clone());
}
