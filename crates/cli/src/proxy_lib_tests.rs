//! Unit tests for `anclav proxy-lib` commands.

use anclav_app::{SaveProxyInput, SecretVault};
use anclav_domain::{Exit, ProxyKind, ProxyNames, PublicExit, SshExit, TUNNEL_USER};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

#[test]
fn proxy_lib_add_list_bind_rm_end_to_end_never_leaks_passwords() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let pw_file = dir.path().join("pw.txt");
    std::fs::write(&pw_file, "super-secret-pw\n").unwrap();

    // Embedded password on CLI argument is refused without echoing it.
    let err = add_proxy(
        &ctx,
        "socks5://alice:super-secret-pw@10.0.0.1:1080",
        None,
        None,
        None,
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(!err.contains("super-secret-pw"), "{err}");

    // Add via --password-file succeeds and never exposes password in formatted row.
    let (saved, created) = add_proxy(
        &ctx,
        "socks5://alice@10.0.0.1:1080",
        Some("EU Exit".into()),
        None,
        Some(&pw_file),
        None,
    )
    .unwrap();
    assert!(created);
    let row = format_row(&saved, 0);
    assert!(row.contains("EU Exit") && row.contains("10.0.0.1:1080"), "{row}");
    assert!(!row.contains("super-secret-pw"), "{row}");

    // Bind to profile, verify rm without --force refuses, and rm --force detaches & deletes.
    let profile = ctx
        .profile_service()
        .create("Work", &mut StdRng::seed_from_u64(7))
        .unwrap();
    run(
        &ctx,
        ProxyLibCmd::Bind {
            profile: profile.id.as_str().into(),
            proxy_id: saved.id.as_str().into(),
        },
    )
    .unwrap();
    let bound = ctx.profile_service().get(&profile.id).unwrap();
    assert_eq!(bound.exit, PublicExit::Saved { id: saved.id.clone() });
    assert!(profile_counts(&ctx).unwrap().get(&saved.id) == Some(&1));

    assert!(
        run(
            &ctx,
            ProxyLibCmd::Rm {
                id: saved.id.as_str().into(),
                force: false,
            },
        )
        .is_err()
    );
    run(
        &ctx,
        ProxyLibCmd::Rm {
            id: saved.id.as_str().into(),
            force: true,
        },
    )
    .unwrap();
    assert!(ctx.proxy_library().list().unwrap().is_empty());
    let detached = ctx.profile_service().get(&profile.id).unwrap();
    assert!(matches!(detached.exit, PublicExit::Socks5(_)));
}

#[test]
fn bind_from_ssh_exit_snapshots_and_clears_ssh_exit_cleanly() {
    const HOST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    const PRIV_KEY: &str =
        "-----BEGIN OPENSSH PRIVATE KEY-----\nBIND-RETIRE-TEST-KEY\n-----END OPENSSH PRIVATE KEY-----\n";

    let dir = tempfile::tempdir().unwrap();
    let setup = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(42);
    let prof = setup.profile_service().create("SshBind", &mut rng).unwrap();
    let (saved_proxy, _) = setup
        .proxy_library()
        .save_or_find(
            SaveProxyInput {
                name: Some("Pool Proxy".into()),
                kind: ProxyKind::Socks5,
                host: "10.0.0.10".into(),
                port: 1080,
                user: None,
                password: None,
                names: ProxyNames::Proxy,
                last_check: None,
            },
            &mut rng,
        )
        .unwrap();
    let ssh = SshExit::new(
        "198.51.100.89",
        22,
        TUNNEL_USER,
        HOST_KEY,
        ProxyNames::Proxy,
        PRIV_KEY.to_owned(),
        None,
    )
    .unwrap();
    setup
        .profile_service()
        .set_exit(&prof.id, &Exit::Ssh(Box::new(ssh)))
        .unwrap();

    let ctx = Ctx::for_tests(dir.path());
    assert!(matches!(ctx.snapshot_ssh_exit(&prof.id), Some(Exit::Ssh(_))));
    run(
        &ctx,
        ProxyLibCmd::Bind {
            profile: prof.id.as_str().into(),
            proxy_id: saved_proxy.id.as_str().into(),
        },
    )
    .unwrap();
    assert!(ctx.secrets_prepared());
    let updated = ctx.profile_service().get(&prof.id).unwrap();
    assert_eq!(
        updated.exit,
        PublicExit::Saved {
            id: saved_proxy.id.clone()
        }
    );
    assert_eq!(ctx.snapshot_ssh_exit(&prof.id), None);
    if let Some(vid) = &updated.vault_id {
        assert!(SecretVault::get(&*ctx.vault, vid).unwrap().exit.is_empty());
    }
}
