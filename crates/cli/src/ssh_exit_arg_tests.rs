use std::io::Cursor;
use std::num::NonZeroU16;

use anclav_app::{ServerStore, ServerVault};
use anclav_domain::{
    KeyName, MAX_SSH_PRIVATE_KEY_BYTES, PrivateKey, ProxyNames, PublicExit, PublicKey, Server, ServerHost,
    ServerId, ServerKey, ServerName, ServerSecrets, ServerUser, ssh_host_key_fingerprint,
};
use clap::Parser;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::exit_arg::ExitArgs;
use crate::{Cli, Cmd};

pub(super) const SAMPLE_HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
pub(super) const SAMPLE_PRIV_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nSECRET-KEY-MATERIAL-NEVER-LEAK\n-----END OPENSSH PRIVATE KEY-----\n";

#[test]
fn cli_parses_ssh_exit_flags_on_set_and_new() {
    let parsed = Cli::try_parse_from([
        "anclav",
        "set",
        "work",
        "--exit",
        "ssh://ops@vps.example.com:2222",
        "--ssh-key",
        "/tmp/id_ed25519",
        "--ssh-passphrase-file",
        "/tmp/pass",
        "--ssh-host-key",
        SAMPLE_HOST_KEY,
        "--names",
        "host",
    ])
    .unwrap();
    assert!(matches!(parsed.cmd, Cmd::Set(_)));

    let standalone = Cli::try_parse_from([
        "anclav",
        "set",
        "work",
        "--ssh-server",
        "0123456789abcdef",
        "--names",
        "proxy",
    ])
    .unwrap();
    assert!(matches!(standalone.cmd, Cmd::Set(_)));

    let combined_new = Cli::try_parse_from([
        "anclav",
        "new",
        "SshBox",
        "--exit",
        "ssh://ops@vps.example.com",
        "--ssh-server",
        "0123456789abcdef",
        "--trust-host-key",
    ])
    .unwrap();
    assert!(matches!(combined_new.cmd, Cmd::New(_)));

    // Conflicting combinations are rejected by clap.
    assert!(
        Cli::try_parse_from([
            "anclav",
            "set",
            "work",
            "--exit",
            "ssh://ops@vps.example.com",
            "--ssh-host-key",
            SAMPLE_HOST_KEY,
            "--trust-host-key",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "anclav",
            "set",
            "work",
            "--proxy",
            "socks5://1.2.3.4:1080",
            "--ssh-server",
            "0123456789abcdef",
        ])
        .is_err()
    );
}

#[test]
fn explicit_ssh_exit_reads_key_and_passphrase_and_rejects_bad_combinations() {
    let dir = tempfile::tempdir().unwrap();
    let key_path = dir.path().join("id_ed25519");
    let pass_path = dir.path().join("pass");
    std::fs::write(&key_path, SAMPLE_PRIV_KEY).unwrap();
    std::fs::write(&pass_path, "my-secret-pass\r\n").unwrap();

    let args = ExitArgs {
        exit: Some("ssh://ops@VPS.Example.com:2222".into()),
        ssh_key: Some(key_path.clone()),
        ssh_passphrase_file: Some(pass_path),
        ssh_host_key: Some(format!("{SAMPLE_HOST_KEY} root@vps")),
        names: Some(ProxyNames::Host),
        ..ExitArgs::default()
    };
    let Some(Exit::Ssh(ssh)) = args.exit(&PublicExit::None).unwrap() else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(ssh.user, "ops");
    assert_eq!(ssh.host, "vps.example.com");
    assert_eq!(ssh.port, 2222);
    assert_eq!(ssh.host_key, SAMPLE_HOST_KEY);
    assert_eq!(ssh.names, ProxyNames::Host);
    assert_eq!(ssh.passphrase.as_deref(), Some("my-secret-pass"));
    let pub_text = Exit::Ssh(ssh).public().to_string();
    assert_eq!(pub_text, "ssh://ops@vps.example.com:2222");
    assert!(!pub_text.contains("SECRET-KEY-MATERIAL-NEVER-LEAK"));
    assert!(!pub_text.contains("my-secret-pass"));

    // Companion flags without ssh:// or --ssh-server are rejected.
    let bad = ExitArgs {
        exit: Some("system".into()),
        ssh_key: Some(key_path.clone()),
        ..ExitArgs::default()
    };
    assert!(bad.exit(&PublicExit::None).is_err());

    // Inline password in ssh:// URL is refused without echoing the password.
    let inline_pw = ExitArgs {
        exit: Some("ssh://ops:leaked-pw@vps.example.com:22".into()),
        ssh_key: Some(key_path),
        ssh_host_key: Some(SAMPLE_HOST_KEY.into()),
        ..ExitArgs::default()
    };
    let err = inline_pw.exit(&PublicExit::None).unwrap_err().to_string();
    assert!(!err.contains("leaked-pw"), "{err}");
}

#[test]
fn private_key_file_enforces_size_cap_and_rejects_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big_key");
    let mut oversized = String::from("-----BEGIN OPENSSH PRIVATE KEY-----\n");
    oversized.push_str(&"A".repeat(MAX_SSH_PRIVATE_KEY_BYTES));
    oversized.push_str("\n-----END OPENSSH PRIVATE KEY-----\n");
    std::fs::write(&big, oversized).unwrap();
    let err = read_private_key_file(&big).unwrap_err().to_string();
    assert!(err.contains("exceeds"), "{err}");
    assert!(!err.contains("AAAA"), "{err}");

    #[cfg(unix)]
    {
        let target = dir.path().join("real_key");
        let link = dir.path().join("sym_key");
        std::fs::write(&target, SAMPLE_PRIV_KEY).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let err = read_private_key_file(&link).unwrap_err().to_string();
        assert!(err.contains("symlink"), "{err}");
    }
}

#[test]
fn confirm_probed_host_key_requires_explicit_tty_yes_or_trust_flag() {
    let fp = ssh_host_key_fingerprint(SAMPLE_HOST_KEY).unwrap();
    let probed = ProbedHostKey {
        key_type: "ssh-ed25519".into(),
        host_key: SAMPLE_HOST_KEY.into(),
        fingerprint: fp.clone(),
    };

    // Non-TTY without --trust-host-key refuses and prints fingerprint.
    let mut err_buf = Vec::new();
    let res = confirm_probed_host_key(
        "vps.example",
        22,
        &probed,
        false,
        false,
        Cursor::new(""),
        &mut err_buf,
    );
    let err = res.unwrap_err().to_string();
    assert!(err.contains("non-interactively"), "{err}");
    let stderr_text = String::from_utf8(err_buf).unwrap();
    assert!(stderr_text.contains(&fp), "{stderr_text}");

    // --trust-host-key accepts non-interactively and logs fingerprint.
    let mut err_buf = Vec::new();
    let trusted = confirm_probed_host_key(
        "vps.example",
        22,
        &probed,
        true,
        false,
        Cursor::new(""),
        &mut err_buf,
    )
    .unwrap();
    assert_eq!(trusted, SAMPLE_HOST_KEY);
    assert!(String::from_utf8(err_buf).unwrap().contains(&fp));

    // Interactive TTY accepts y / yes and refuses n / empty.
    for answer in ["y\n", "YES\n"] {
        let mut out = Vec::new();
        let ok = confirm_probed_host_key(
            "vps.example",
            22,
            &probed,
            false,
            true,
            Cursor::new(answer),
            &mut out,
        )
        .unwrap();
        assert_eq!(ok, SAMPLE_HOST_KEY);
    }
    for answer in ["", "\n", "n\n", "no\n"] {
        let mut out = Vec::new();
        assert!(
            confirm_probed_host_key(
                "vps.example",
                22,
                &probed,
                false,
                true,
                Cursor::new(answer),
                &mut out
            )
            .is_err()
        );
    }
}

const EXIT_KEY: &str =
    "-----BEGIN OPENSSH PRIVATE KEY-----\nEXIT-ONLY-KEY\n-----END OPENSSH PRIVATE KEY-----\n";

/// Stands in for the server allowing a tunnel-only key.
const FAKE_EXIT_KEY: ExitKeyMaker<'static> = &|_, _, _| {
    Ok(ExitKey {
        user: anclav_domain::TUNNEL_USER.to_owned(),
        key: PrivateKey(EXIT_KEY.to_owned()),
    })
};

fn saved_server_opts(sid: &str) -> SshExitResolve<'_> {
    SshExitResolve {
        jump: None,
        endpoint_override: None,
        ssh_server: Some(sid),
        ssh_key: None,
        ssh_passphrase_file: None,
        ssh_host_key: None,
        trust_host_key: false,
        names: ProxyNames::Proxy,
        interactive: false,
        for_profile: ForProfile::HERE,
        exit_key: FAKE_EXIT_KEY,
        probe_for: None,
    }
}

#[test]
fn an_exit_via_a_saved_server_gets_its_own_key_never_the_servers_login_key() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(71);

    // 1. Saved server with Keychain private key + pinned known_hosts.
    let sid = ServerId::generate(&mut rng);
    let pub_key = PublicKey::try_from(SAMPLE_HOST_KEY).unwrap();
    let srv = Server::new(
        sid.clone(),
        ServerName::try_from("exit-vps").unwrap(),
        ServerHost::try_from("198.51.100.10").unwrap(),
        NonZeroU16::new(2222).unwrap(),
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Keychain(pub_key),
    );
    ctx.servers.save(&srv).unwrap();
    ServerVault::set(
        &*ctx.vault,
        &sid,
        &ServerSecrets {
            key: Some(PrivateKey(SAMPLE_PRIV_KEY.to_owned())),
            ..ServerSecrets::default()
        },
    )
    .unwrap();
    std::fs::write(
        ctx.servers.known_hosts(&sid),
        format!("# comment\n[198.51.100.10]:2222 {SAMPLE_HOST_KEY}\n"),
    )
    .unwrap();

    let Exit::Ssh(ssh) = resolve_ssh_exit(Some(&ctx), &saved_server_opts(sid.as_str())).unwrap() else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(ssh.host, "198.51.100.10");
    assert_eq!(ssh.port, 2222);
    assert_eq!(
        ssh.user,
        anclav_domain::TUNNEL_USER,
        "the exit key's own user, not the login"
    );
    assert_eq!(ssh.host_key, SAMPLE_HOST_KEY);
    assert_eq!(ssh.private_key, EXIT_KEY);
    assert_ne!(ssh.private_key, SAMPLE_PRIV_KEY, "never the Keychain login key");
    assert_eq!(
        ssh.server.as_ref(),
        Some(&sid),
        "the exit names its server, so its route is used"
    );

    // 2. A saved server with the person's own key: ~/.ssh is never read.
    let sid_own = ServerId::generate(&mut rng);
    let srv_own = Server::new(
        sid_own.clone(),
        ServerName::try_from("own-vps").unwrap(),
        ServerHost::try_from("198.51.100.20").unwrap(),
        NonZeroU16::new(22).unwrap(),
        ServerUser::try_from("deploy").unwrap(),
        ServerKey::Own(KeyName::try_from("id_custom").unwrap()),
    );
    ctx.servers.save(&srv_own).unwrap();
    std::fs::write(
        ctx.servers.known_hosts(&sid_own),
        format!("198.51.100.20 {SAMPLE_HOST_KEY}\n"),
    )
    .unwrap();
    let Exit::Ssh(own_ssh) = resolve_ssh_exit(Some(&ctx), &saved_server_opts(sid_own.as_str())).unwrap()
    else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(own_ssh.host, "198.51.100.20");
    assert_eq!(own_ssh.port, 22);
    assert_eq!(own_ssh.user, anclav_domain::TUNNEL_USER);
    assert_eq!(own_ssh.host_key, SAMPLE_HOST_KEY);
    assert_eq!(own_ssh.private_key, EXIT_KEY);

    // 3. The exit's key is allowed on the saved server only: another endpoint needs a key.
    let mut elsewhere = saved_server_opts(sid_own.as_str());
    elsewhere.endpoint_override = Some(("deploy".into(), "203.0.113.9".into(), 22));
    elsewhere.ssh_host_key = Some(SAMPLE_HOST_KEY);
    let err = resolve_ssh_exit(Some(&ctx), &elsewhere).unwrap_err().to_string();
    assert!(err.contains("--ssh-key"), "{err}");
}
