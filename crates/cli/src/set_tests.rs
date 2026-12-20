//! Unit tests for `anclav set` and `anclav clone`.

use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

fn empty_args(id: String) -> SetArgs {
    SetArgs {
        id,
        hostname: None,
        user: None,
        cpu: None,
        midr: None,
        cores: None,
        memory: None,
        disk: None,
        timezone: None,
        locale: None,
        mac: None,
        machine_id: None,
        disk_serial: None,
        new_device: false,
        exit: ExitArgs::default(),
        exit_pin: None,
        persona: None,
        agents: None,
        vault: None,
        icon: None,
        color: None,
        notes: None,
        clear_notes: false,
        tags: None,
        clear_tags: false,
        presets: PresetArgs::default(),
    }
}

#[test]
fn set_exit_pin_persists_country_ip_and_off() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("PinBox", &mut StdRng::seed_from_u64(99))
        .unwrap();

    let mut args = empty_args(p.id.as_str().to_owned());
    args.exit = ExitArgs {
        exit: Some("system".into()),
        ..ExitArgs::default()
    };
    args.exit_pin = Some(ExitPinMode::Country);
    run(&ctx, args).unwrap();
    assert_eq!(
        ctx.profile_service().get(&p.id).unwrap().exit_pin,
        ExitPin::Country { expected: None }
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.exit_pin = Some(ExitPinMode::Ip);
    run(&ctx, args).unwrap();
    assert_eq!(
        ctx.profile_service().get(&p.id).unwrap().exit_pin,
        ExitPin::Ip { expected: None }
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.exit_pin = Some(ExitPinMode::Off);
    run(&ctx, args).unwrap();
    assert_eq!(ctx.profile_service().get(&p.id).unwrap().exit_pin, ExitPin::Off);
}

#[test]
fn set_persona_toggles_on_and_off() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("PersonaBox", &mut StdRng::seed_from_u64(101))
        .unwrap();
    assert!(!p.persona_enabled);

    let mut on = empty_args(p.id.as_str().to_owned());
    on.persona = Some(OnOff::On);
    run(&ctx, on).unwrap();
    assert!(ctx.profile_service().get(&p.id).unwrap().persona_enabled);

    let mut off = empty_args(p.id.as_str().to_owned());
    off.persona = Some(OnOff::Off);
    run(&ctx, off).unwrap();
    assert!(!ctx.profile_service().get(&p.id).unwrap().persona_enabled);
}

#[test]
fn set_agents_toggles_off_and_back_on() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("AgentsBox", &mut StdRng::seed_from_u64(102))
        .unwrap();
    assert!(p.agents_enabled);

    let mut off = empty_args(p.id.as_str().to_owned());
    off.agents = Some(OnOff::Off);
    run(&ctx, off).unwrap();
    assert!(!ctx.profile_service().get(&p.id).unwrap().agents_enabled);

    let mut on = empty_args(p.id.as_str().to_owned());
    on.agents = Some(OnOff::On);
    run(&ctx, on).unwrap();
    assert!(ctx.profile_service().get(&p.id).unwrap().agents_enabled);

    assert!(!ctx.profile_service().get(&p.id).unwrap().vault_enabled);
    let mut vault_on = empty_args(p.id.as_str().to_owned());
    vault_on.vault = Some(OnOff::On);
    run(&ctx, vault_on).unwrap();
    assert!(ctx.profile_service().get(&p.id).unwrap().vault_enabled);

    let mut vault_off = empty_args(p.id.as_str().to_owned());
    vault_off.vault = Some(OnOff::Off);
    run(&ctx, vault_off).unwrap();
    assert!(!ctx.profile_service().get(&p.id).unwrap().vault_enabled);
}

#[test]
fn set_icon_and_color_persists_independently_and_resets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("StyleBox", &mut StdRng::seed_from_u64(103))
        .unwrap();

    let mut args = empty_args(p.id.as_str().to_owned());
    args.icon = Some(ProfileIcon::Terminal);
    run(&ctx, args).unwrap();
    let after_icon = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(
        (after_icon.icon, after_icon.color),
        (Some(ProfileIcon::Terminal), None)
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.color = Some(ProfileColor::Copper);
    run(&ctx, args).unwrap();
    let after_color = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(
        (after_color.icon, after_color.color),
        (Some(ProfileIcon::Terminal), Some(ProfileColor::Copper))
    );

    let mut args = empty_args(p.id.as_str().to_owned());
    args.icon = Some(ProfileIcon::Box);
    args.color = Some(ProfileColor::Default);
    run(&ctx, args).unwrap();
    let reset = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!((reset.icon, reset.color), (None, None));
}

#[test]
fn set_notes_and_tags_persists_independently_and_clears() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("MetaBox", &mut StdRng::seed_from_u64(104))
        .unwrap();

    let mut args = empty_args(p.id.as_str().to_owned());
    args.notes = Some("Staging runner".into());
    args.tags = Some("Work, rust, WORK".into());
    run(&ctx, args).unwrap();
    let saved = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(saved.notes.as_deref(), Some("Staging runner"));
    assert_eq!(saved.tags, vec!["work", "rust"]);

    // Updating only notes preserves tags.
    let mut only_clear_notes = empty_args(p.id.as_str().to_owned());
    only_clear_notes.clear_notes = true;
    run(&ctx, only_clear_notes).unwrap();
    let after_clear_notes = ctx.profile_service().get(&p.id).unwrap();
    assert_eq!(after_clear_notes.notes, None);
    assert_eq!(after_clear_notes.tags, vec!["work", "rust"]);

    // Clearing tags clears tags cleanly.
    let mut clear_tags = empty_args(p.id.as_str().to_owned());
    clear_tags.clear_tags = true;
    run(&ctx, clear_tags).unwrap();
    let after_clear_tags = ctx.profile_service().get(&p.id).unwrap();
    assert!(after_clear_tags.tags.is_empty());
}

#[test]
fn clone_profile_duplicates_local_profile_with_notes_tags_and_disk() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let src = ctx
        .profile_service()
        .create("Original", &mut StdRng::seed_from_u64(105))
        .unwrap();
    ctx.profile_service()
        .set_notes_and_tags(&src.id, Some("Keep me"), &["work".into()])
        .unwrap();
    let src_disk = ctx.layout.profile(&src.id).join("disk.raw");
    std::fs::write(&src_disk, b"fake-raw-disk").unwrap();

    let cloned = ctx.clone_profile(&src.id, None, false).unwrap();
    assert_eq!(cloned.name, "Original copy");
    assert_ne!(cloned.id, src.id);
    assert_ne!(cloned.device.mac, src.device.mac);
    assert_eq!(cloned.notes.as_deref(), Some("Keep me"));
    assert_eq!(cloned.tags, vec!["work"]);
    let dst_disk = ctx.layout.profile(&cloned.id).join("disk.raw");
    assert_eq!(std::fs::read(&dst_disk).unwrap(), b"fake-raw-disk");
}

#[test]
fn set_notes_tags_and_clone_parse() {
    use clap::Parser;

    assert!(matches!(
        crate::Cli::try_parse_from([
            "anclav", "set", "work", "--notes", "Staging env", "--tags", "work,rust"
        ])
        .unwrap()
        .cmd,
        crate::Cmd::Set(a) if a.id == "work"
            && a.notes.as_deref() == Some("Staging env")
            && a.tags.as_deref() == Some("work,rust")
            && !a.clear_notes
            && !a.clear_tags
    ));
    assert!(matches!(
        crate::Cli::try_parse_from(["anclav", "set", "work", "--clear-notes", "--clear-tags"])
            .unwrap()
            .cmd,
        crate::Cmd::Set(a) if a.id == "work" && a.clear_notes && a.clear_tags
    ));
    assert!(crate::Cli::try_parse_from(["anclav", "set", "work", "--notes", "x", "--clear-notes"]).is_err());
    assert!(crate::Cli::try_parse_from(["anclav", "set", "work", "--tags", "a", "--clear-tags"]).is_err());
    assert!(matches!(
        crate::Cli::try_parse_from(["anclav", "clone", "work"]).unwrap().cmd,
        crate::Cmd::Clone(a) if a.id == "work" && a.name.is_none() && !a.with_accounts
    ));
    assert!(matches!(
        crate::Cli::try_parse_from(["anclav", "clone", "work", "Work Staging"])
            .unwrap()
            .cmd,
        crate::Cmd::Clone(a) if a.id == "work" && a.name.as_deref() == Some("Work Staging") && !a.with_accounts
    ));
}

#[test]
fn set_ssh_exit_persists_public_metadata_and_keeps_secrets_in_vault() {
    use anclav_app::SecretVault;
    use anclav_domain::{ProxyNames, PublicExit};

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let p = ctx
        .profile_service()
        .create("SshBox", &mut StdRng::seed_from_u64(106))
        .unwrap();

    let key_file = dir.path().join("id_ed25519");
    let pass_file = dir.path().join("pass");
    let priv_key =
        "-----BEGIN OPENSSH PRIVATE KEY-----\nSET-TEST-KEY-SECRET\n-----END OPENSSH PRIVATE KEY-----\n";
    let host_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    std::fs::write(&key_file, priv_key).unwrap();
    std::fs::write(&pass_file, "set-test-pass\n").unwrap();

    let mut args = empty_args(p.id.as_str().to_owned());
    args.exit = ExitArgs {
        exit: Some("ssh://ops@vps.example.com:2222".into()),
        ssh_key: Some(key_file),
        ssh_passphrase_file: Some(pass_file),
        ssh_host_key: Some(host_key.into()),
        names: Some(ProxyNames::Proxy),
        ..ExitArgs::default()
    };
    run(&ctx, args).unwrap();

    let saved = ctx.profile_service().get(&p.id).unwrap();
    let PublicExit::Ssh(ssh) = &saved.exit else {
        unreachable!("expected PublicExit::Ssh, got {:?}", saved.exit);
    };
    assert_eq!(ssh.host, "vps.example.com");
    assert_eq!(ssh.port, 2222);
    assert_eq!(ssh.user, "ops");
    assert_eq!(ssh.host_key, host_key);
    assert!(ssh.has_passphrase);

    // profile.json must never contain private key or passphrase.
    let profile_json = std::fs::read_to_string(ctx.layout.profile(&p.id).join("profile.json")).unwrap();
    assert!(!profile_json.contains("SET-TEST-KEY-SECRET"));
    assert!(!profile_json.contains("set-test-pass"));

    // Secrets live strictly in the vault.
    let vid = saved.vault_id.as_ref().unwrap();
    let vault_secrets = SecretVault::get(&*ctx.vault, vid).unwrap();
    assert_eq!(vault_secrets.exit.ssh_private_key.as_deref(), Some(priv_key));
    assert_eq!(
        vault_secrets.exit.ssh_passphrase.as_deref(),
        Some("set-test-pass")
    );
}

#[test]
fn set_saved_proxy_from_ssh_exit_snapshots_and_clears_ssh_secrets() {
    use anclav_app::{SaveProxyInput, SecretVault};
    use anclav_domain::{ProxyKind, ProxyNames, PublicExit, SshExit, TUNNEL_USER};

    const HOST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    const PRIV_KEY: &str =
        "-----BEGIN OPENSSH PRIVATE KEY-----\nSAVED-PROXY-RETIRE-KEY\n-----END OPENSSH PRIVATE KEY-----\n";

    let dir = tempfile::tempdir().unwrap();
    let setup = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(107);
    let ssh_prof = setup.profile_service().create("SshToSaved", &mut rng).unwrap();
    let plain_prof = setup.profile_service().create("PlainToSaved", &mut rng).unwrap();
    let (saved_proxy, _) = setup
        .proxy_library()
        .save_or_find(
            SaveProxyInput {
                name: Some("Pool Proxy".into()),
                kind: ProxyKind::Socks5,
                host: "10.0.0.9".into(),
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
        "198.51.100.88",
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
        .set_exit(&ssh_prof.id, &Exit::Ssh(Box::new(ssh)))
        .unwrap();

    // Switching from PublicExit::Ssh -> --saved-proxy must prepare secrets to snapshot the old SSH exit.
    let ctx = Ctx::for_tests(dir.path());
    assert!(matches!(ctx.snapshot_ssh_exit(&ssh_prof.id), Some(Exit::Ssh(_))));
    let mut args = empty_args(ssh_prof.id.as_str().to_owned());
    args.exit = ExitArgs {
        saved_proxy: Some(saved_proxy.id.as_str().to_owned()),
        ..ExitArgs::default()
    };
    run(&ctx, args).unwrap();
    assert!(
        ctx.secrets_prepared(),
        "replacing an SSH exit with --saved-proxy must prepare secrets for key retirement"
    );
    let updated = ctx.profile_service().get(&ssh_prof.id).unwrap();
    assert_eq!(
        updated.exit,
        PublicExit::Saved {
            id: saved_proxy.id.clone()
        }
    );
    assert_eq!(ctx.snapshot_ssh_exit(&ssh_prof.id), None);
    if let Some(vid) = &updated.vault_id {
        assert!(SecretVault::get(&*ctx.vault, vid).unwrap().exit.is_empty());
    }

    // Switching from PublicExit::None -> --saved-proxy must not trigger prepare_secrets.
    let plain_ctx = Ctx::for_tests(dir.path());
    let mut plain_args = empty_args(plain_prof.id.as_str().to_owned());
    plain_args.exit = ExitArgs {
        saved_proxy: Some(saved_proxy.id.as_str().to_owned()),
        ..ExitArgs::default()
    };
    run(&plain_ctx, plain_args).unwrap();
    assert!(!plain_ctx.secrets_prepared());
}
