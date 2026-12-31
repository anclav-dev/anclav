use super::*;
use crate::network::{Exit, ExitError};
use crate::secrets::{ExitSecrets, PublicExit};

const SAMPLE_ED25519: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
const SAMPLE_ED25519_FP: &str = "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU";
const SAMPLE_PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
    b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
    QyNTUxOQAAACBfakeSecretKeyMaterialDoNotLeak0123456789ABCDEF=\n\
    -----END OPENSSH PRIVATE KEY-----\n";

fn mk_ssh(host: &str, port: u16, user: &str, passphrase: Option<&str>) -> SshExit {
    let key = format!("{SAMPLE_ED25519} root@jumpbox");
    SshExit::new(
        host,
        port,
        user,
        &key,
        ProxyNames::Proxy,
        SAMPLE_PRIVATE_KEY.into(),
        passphrase.map(str::to_owned),
    )
    .unwrap()
}

fn sample_ssh(passphrase: Option<&str>) -> SshExit {
    mk_ssh("Jump.Example.COM", 2222, "deploy_1", passphrase)
}

#[test]
fn host_validation_accepts_ip_and_dns_and_rejects_injection() {
    for h in [
        "example.com",
        "sub-1.jump.example.org",
        "jumpbox",
        "203.0.113.10",
        "::1",
        "2001:db8::1",
        "Jump.Example.COM",
    ] {
        assert_eq!(validate_ssh_host(h), Ok(()), "{h}");
    }
    let overlong = format!("{}.example.com", "a".repeat(250));
    let long_label = format!("{}.com", "a".repeat(64));
    for bad in [
        "",
        " example.com",
        "-oProxyCommand=id",
        "bad host",
        "host%20name",
        "fe80::1%en0",
        "host;id",
        "host'quote",
        "host\"quote",
        "host/path",
        "host\\path",
        "user@host",
        "host\nevil",
        "host\revil",
        "[::1]",
        "-bad.example.com",
        "bad-.example.com",
        "bad..example.com",
        ".example.com",
        "example.com.",
        &overlong,
        &long_label,
    ] {
        assert_eq!(validate_ssh_host(bad), Err(SshExitError::InvalidHost), "{bad:?}");
    }
}

#[test]
fn port_and_user_validation_enforces_strict_bounds() {
    assert_eq!(validate_ssh_port(0), Err(SshExitError::InvalidPort));
    assert_eq!(validate_ssh_port(DEFAULT_SSH_PORT), Ok(()));
    assert_eq!(validate_ssh_port(65535), Ok(()));

    for u in ["root", "ubuntu", "ec2-user", "Deploy.User_01", "a"] {
        assert_eq!(validate_ssh_user(u), Ok(()), "{u}");
    }
    let too_long = "u".repeat(65);
    for u in [
        "",
        "-root",
        "-oProxyCommand=x",
        "alice@host",
        "alice bob",
        "alice/bob",
        "alice=1",
        "alice;id",
        "alice\nbob",
        &too_long,
    ] {
        assert_eq!(validate_ssh_user(u), Err(SshExitError::InvalidUser), "{u:?}");
    }
}

fn rfc4253_key(algo: &str) -> String {
    use base64::Engine as _;
    let mut blob = Vec::new();
    blob.extend_from_slice(&u32::try_from(algo.len()).unwrap().to_be_bytes());
    blob.extend_from_slice(algo.as_bytes());
    blob.extend_from_slice(&[1, 2, 3, 4]);
    format!("{algo} {}", base64::engine::general_purpose::STANDARD.encode(blob))
}

#[test]
fn host_key_validation_normalizes_and_computes_exact_openssh_fingerprint() {
    let with_comment = format!("  {SAMPLE_ED25519}  root@example.com extra  ");
    let (canonical, fp) = validate_ssh_host_key(&with_comment).unwrap();
    assert_eq!(canonical, SAMPLE_ED25519);
    assert_eq!(fp, SAMPLE_ED25519_FP);
    assert_eq!(
        ssh_host_key_fingerprint(SAMPLE_ED25519),
        Ok(SAMPLE_ED25519_FP.to_owned())
    );

    for algo in [
        "ssh-ed25519",
        "ecdsa-sha2-nistp256",
        "ecdsa-sha2-nistp384",
        "ecdsa-sha2-nistp521",
        "ssh-rsa",
        "sk-ssh-ed25519@openssh.com",
        "sk-ecdsa-sha2-nistp256@openssh.com",
    ] {
        let key = rfc4253_key(algo);
        let (norm, digest) = validate_ssh_host_key(&key).unwrap();
        assert_eq!(norm, key);
        assert!(digest.starts_with("SHA256:") && !digest.ends_with('='));
    }

    let rsa_blob = rfc4253_key("ssh-rsa").split_once(' ').unwrap().1.to_owned();
    let mismatched = format!("ssh-ed25519 {rsa_blob}");
    let nl_inj = format!("{SAMPLE_ED25519}\ninjected.host ssh-ed25519 AQIDBA==");
    let cr_inj = format!("{SAMPLE_ED25519}\r");
    for bad in [
        "",
        "ssh-ed25519",
        "ssh-ed25519 AQIDBA==",
        &mismatched,
        "ssh-dss AQIDBA==",
        "unknown-algo AQIDBA==",
        "ssh-ed25519 not!base64",
        "ssh-ed25519 ===",
        &nl_inj,
        &cr_inj,
        "ssh-ed25519\tAQIDBA==",
    ] {
        assert_eq!(
            validate_ssh_host_key(bad),
            Err(SshExitError::InvalidHostKey),
            "{bad:?}"
        );
    }
}

#[test]
fn private_key_and_passphrase_validation_enforces_format_and_limits() {
    assert_eq!(validate_ssh_private_key(SAMPLE_PRIVATE_KEY), Ok(()));
    let rsa = "-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----";
    assert_eq!(validate_ssh_private_key(rsa), Ok(()));
    let oversized = format!(
        "-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n-----END OPENSSH PRIVATE KEY-----",
        "A".repeat(MAX_SSH_PRIVATE_KEY_BYTES)
    );
    let with_nul = format!("{SAMPLE_PRIVATE_KEY}\0");
    let bad_keys = [
        "",
        "   ",
        "not a pem key",
        "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----",
        "-----END OPENSSH PRIVATE KEY-----\n-----BEGIN OPENSSH PRIVATE KEY-----",
        &with_nul,
        &oversized,
    ];
    for bad in bad_keys {
        assert_eq!(
            validate_ssh_private_key(bad),
            Err(SshExitError::InvalidPrivateKey)
        );
    }

    assert_eq!(validate_ssh_passphrase(""), Ok(()));
    assert_eq!(validate_ssh_passphrase("correct horse battery staple"), Ok(()));
    let too_long = "p".repeat(MAX_SSH_PASSPHRASE_BYTES + 1);
    assert_eq!(
        validate_ssh_passphrase(&too_long),
        Err(SshExitError::InvalidPassphrase)
    );
    for bad_pass in [
        "pass\0word",
        "pass\nword",
        "pass\rword",
        "pass\r\nword",
        "pass\tword",
        "pass\x1bword",
    ] {
        assert_eq!(
            validate_ssh_passphrase(bad_pass),
            Err(SshExitError::InvalidPassphrase),
            "{bad_pass:?}"
        );
    }
}

#[test]
fn parse_ssh_exit_url_handles_ipv4_dns_ipv6_and_rejects_unsafe_forms() {
    let ok = [
        ("ssh://ubuntu@203.0.113.10", "ubuntu", "203.0.113.10", 22),
        ("SSH://u@Jump.Example.COM:2222", "u", "jump.example.com", 2222),
        ("ssh://root@[::1]:2222", "root", "::1", 2222),
        ("ssh://root@[2001:db8::1]", "root", "2001:db8::1", 22),
        ("ssh://root@[2001:0db8::1]:2222", "root", "2001:db8::1", 2222),
        ("ssh://root@[::ffff:198.51.100.10]:22", "root", "198.51.100.10", 22),
    ];
    for (url, user, host, port) in ok {
        assert_eq!(parse_ssh_exit_url(url), Ok((user.into(), host.into(), port)));
    }
    for bad in [
        "",
        "http://user@host:22",
        "ssh://host:22",
        "ssh://user:secret@host:22",
        "ssh://user@host/path",
        "ssh://user@host?foo=bar",
        "ssh://user@host#frag",
        "ssh://-oProxyCommand=id@host",
        "ssh://user@-oProxyCommand=id",
        "ssh://user@host:0",
        "ssh://user@host:99999",
        "ssh://user@::1",
        "ssh://user@[not-ipv6]:22",
        "ssh://user@[::1]extra",
    ] {
        assert!(parse_ssh_exit_url(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn known_hosts_line_and_endpoint_label_format_ports_and_ipv6_correctly() {
    let check = |host, port, kh_host, label_host| {
        let ssh = mk_ssh(host, port, "ops", None);
        assert_eq!(ssh.known_hosts_line(), format!("{kh_host} {SAMPLE_ED25519}"));
        assert_eq!(ssh.endpoint_label(), format!("ssh://ops@{label_host}"));
        assert_eq!(ssh.fingerprint(), SAMPLE_ED25519_FP);
    };
    check("jump.example.com", 22, "jump.example.com", "jump.example.com");
    check(
        "Jump.Example.COM",
        2222,
        "[jump.example.com]:2222",
        "jump.example.com:2222",
    );
    check("2001:db8::1", 22, "2001:db8::1", "[2001:db8::1]");
    check("2001:0db8::1", 22, "2001:db8::1", "[2001:db8::1]");
    check("2001:db8::1", 2200, "[2001:db8::1]:2200", "[2001:db8::1]:2200");
    check("::ffff:198.51.100.10", 22, "198.51.100.10", "198.51.100.10");
}

#[test]
fn exit_ssh_split_join_roundtrip_redacts_secrets_and_rejects_missing_secrets() {
    let pass = "ultra-secret-passphrase-99";
    let exit = Exit::Ssh(Box::new(sample_ssh(Some(pass))));
    let debug_exit = format!("{exit:?}");
    assert!(!debug_exit.contains("fakeSecretKeyMaterial") && !debug_exit.contains(pass));
    assert!(debug_exit.contains(SAMPLE_ED25519_FP));

    let (public, secrets) = exit.split();
    assert!(public.has_secrets() && !public.supports_udp());
    assert_eq!(public.to_string(), "ssh://deploy_1@jump.example.com:2222");
    assert_eq!(format!("{secrets:?}"), "ExitSecrets(***)");

    let json = serde_json::to_string(&public).unwrap();
    assert!(!json.contains("fakeSecretKeyMaterial") && !json.contains(pass));
    assert!(json.contains(r#""kind":"ssh""#) && json.contains(r#""has_passphrase":true"#));

    let decoded: PublicExit = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.clone().join(secrets.clone()).unwrap(), exit);
    assert_eq!(
        decoded.clone().join(ExitSecrets::default()),
        Err(ExitError::SecretMissing("the SSH exit's private key"))
    );
    let mut no_pass = ExitSecrets::default();
    no_pass.ssh_private_key.clone_from(&secrets.ssh_private_key);
    assert_eq!(
        decoded.join(no_pass),
        Err(ExitError::SecretMissing("the SSH exit's passphrase"))
    );

    // Empty passphrase normalizes to None and roundtrips.
    let empty_pass = Exit::Ssh(Box::new(sample_ssh(Some(""))));
    let (pub_np, sec_np) = empty_pass.split();
    assert!(sec_np.ssh_passphrase.is_none());
    assert_eq!(pub_np.join(sec_np).unwrap(), empty_pass);

    // Serde defaults port=22 and names=proxy when omitted in JSON.
    let min = format!(r#"{{"kind":"ssh","host":"10.0.0.5","user":"ops","host_key":"{SAMPLE_ED25519}"}}"#);
    let parsed: PublicExit = serde_json::from_str(&min).unwrap();
    let expected = PublicSshExit {
        host: "10.0.0.5".into(),
        port: DEFAULT_SSH_PORT,
        user: "ops".into(),
        host_key: SAMPLE_ED25519.into(),
        names: ProxyNames::Proxy,
        has_passphrase: false,
        jump: None,
        server: None,
    };
    assert!(expected.is_local());
    assert_eq!(parsed, PublicExit::Ssh(Box::new(expected)));
    let preview = ("ssh".into(), Some("ssh://deploy_1@jump.example.com:2222".into()));
    assert_eq!(crate::bundle::exit_preview(&public), preview);
    let tor = crate::EntryRoute::Tor { port: 9050 };
    assert_eq!(
        crate::entry::validate_entry_for_exit(&tor, &public),
        Err(crate::EntryError::IncompatibleWithSshExit)
    );
    assert_eq!(
        crate::server_secrets::check_route(&public),
        Err(crate::ServerError::Route)
    );
}

#[test]
fn an_exit_keeps_its_server_and_never_a_way_to_reach_it() {
    let id = ServerId::try_from("00112233445566aa").unwrap();
    let ssh = sample_ssh(None).at_server(Some(id.clone()));
    let (public, secrets) = Exit::Ssh(Box::new(ssh)).split();
    let PublicExit::Ssh(kept) = &public else {
        unreachable!("an SSH exit splits to an SSH exit")
    };
    assert_eq!(kept.server.as_ref(), Some(&id));
    let Exit::Ssh(back) = public.clone().join(secrets).unwrap() else {
        unreachable!("an SSH exit joins to an SSH exit")
    };
    assert_eq!(back.server.as_ref(), Some(&id));
    let text = serde_json::to_string(&public).unwrap();
    assert!(
        text.contains("00112233445566aa") && !text.contains("route"),
        "{text}"
    );
    // A program to run, slipped into a profile or a bundle, is not read.
    let planted = format!(
        r#"{{"kind":"ssh","host":"10.0.0.5","user":"ops","host_key":"{SAMPLE_ED25519}","route":{{"pipe":"/tmp/x","socket":"/tmp/s"}}}}"#
    );
    let PublicExit::Ssh(read) = serde_json::from_str::<PublicExit>(&planted).unwrap() else {
        unreachable!("an SSH exit")
    };
    assert!(!serde_json::to_string(&read).unwrap().contains("/tmp/x"));
    let old = format!(r#"{{"kind":"ssh","host":"10.0.0.5","user":"ops","host_key":"{SAMPLE_ED25519}"}}"#);
    let PublicExit::Ssh(old) = serde_json::from_str::<PublicExit>(&old).unwrap() else {
        unreachable!("an old SSH exit still loads")
    };
    assert_eq!(old.server, None);
}

#[test]
fn an_exit_on_this_computer_is_accepted() {
    for host in ["127.0.0.1", "localhost", "::1"] {
        let ssh = SshExit::new(
            host,
            2222,
            "ops",
            SAMPLE_ED25519,
            ProxyNames::Proxy,
            SAMPLE_PRIVATE_KEY.into(),
            None,
        );
        assert!(ssh.is_ok(), "{host}: {ssh:?}");
    }
    for line in [
        "socks5://127.0.0.1:1080",
        "http://localhost:3128",
        "socks5://[::1]:1080",
    ] {
        assert!(line.parse::<Exit>().is_ok(), "{line}");
    }
}

#[path = "ssh_jump_tests.rs"]
mod jump_tests;
