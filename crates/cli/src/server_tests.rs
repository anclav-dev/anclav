use anclav_app::{RebootCheck, ServerStore};
use anclav_domain::{KeyName, ProfileId, PublicExit, Server, ServerHost, ServerName, ServerUser};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

fn save_test_server(ctx: &Ctx, seed: u64, user: &str) -> ServerId {
    let mut r = StdRng::seed_from_u64(seed);
    let sid = ServerId::generate(&mut r);
    let srv = Server::new(
        sid.clone(),
        ServerName::try_from("box-test").unwrap(),
        ServerHost::try_from("192.0.2.30").unwrap(),
        std::num::NonZeroU16::new(22).unwrap(),
        ServerUser::try_from(user).unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    ctx.servers.save(&srv).unwrap();
    sid
}

#[test]
fn server_rm_forgets_persisted_autostart_state() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let sid = save_test_server(&ctx, 77, "root");
    let pid = ProfileId::try_from("stale-prof").unwrap();
    ctx.server_autostart.record_boot_id(&sid, "boot-1").unwrap();
    ctx.server_autostart.mark_running(&sid, &pid).unwrap();

    remove(&ctx, sid.as_str()).unwrap();
    assert!(ctx.servers.list().unwrap().is_empty());
    assert_eq!(
        ctx.server_autostart.record_boot_id(&sid, "boot-2").unwrap(),
        RebootCheck::FirstSeen,
        "forget_server must wipe persisted boot_id and wanted profiles"
    );
}

#[test]
fn server_auto_start_toggles_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let sid = save_test_server(&ctx, 78, "anclav");
    assert!(ctx.servers_service().get(&sid).unwrap().auto_start);

    auto_start(&ctx, sid.as_str(), OnOff::Off).unwrap();
    assert!(!ctx.servers_service().get(&sid).unwrap().auto_start);

    auto_start(&ctx, sid.as_str(), OnOff::On).unwrap();
    assert!(ctx.servers_service().get(&sid).unwrap().auto_start);
}

#[test]
fn server_route_updates_without_leaking_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let sid = save_test_server(&ctx, 79, "anclav");

    // Missing route args is refused cleanly.
    assert!(route(&ctx, sid.as_str(), &ExitArgs::default()).is_err());

    // Embedded password on CLI is refused without repeating the password.
    let err = route(
        &ctx,
        sid.as_str(),
        &ExitArgs {
            exit: Some("socks5://alice:top-secret-pw@192.0.2.5:1080".into()),
            ..ExitArgs::default()
        },
    )
    .unwrap_err()
    .to_string();
    assert!(!err.contains("top-secret-pw"), "{err}");

    // Proxy with password-file stores secret in vault and never prints it in route_summary.
    let pw_file = dir.path().join("pw");
    std::fs::write(&pw_file, "top-secret-pw\n").unwrap();
    route(
        &ctx,
        sid.as_str(),
        &ExitArgs {
            exit: Some("socks5://alice@192.0.2.5:1080".into()),
            password_file: Some(pw_file),
            ..ExitArgs::default()
        },
    )
    .unwrap();
    let after_proxy = ctx.servers_service().get(&sid).unwrap();
    assert!(matches!(after_proxy.route, PublicExit::Socks5(_)));
    let rendered = route_summary(&after_proxy);
    assert!(!rendered.contains("top-secret-pw"), "{rendered}");
    assert!(rendered.contains("alice:***@192.0.2.5:1080"), "{rendered}");

    // WireGuard conf file updates route without leaking private key.
    let priv_key = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    let pub_key = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";
    let wg_file = dir.path().join("wg0.conf");
    std::fs::write(
        &wg_file,
        format!(
            "[Interface]\nPrivateKey = {priv_key}\nAddress = 10.66.0.2/32\n\
             [Peer]\nPublicKey = {pub_key}\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
    )
    .unwrap();
    route(
        &ctx,
        sid.as_str(),
        &ExitArgs {
            wg: Some(wg_file),
            ..ExitArgs::default()
        },
    )
    .unwrap();
    let after_wg = ctx.servers_service().get(&sid).unwrap();
    assert!(matches!(after_wg.route, PublicExit::WireGuard(_)));
    assert!(!route_summary(&after_wg).contains(priv_key));

    // Direct restores System route.
    route(
        &ctx,
        sid.as_str(),
        &ExitArgs {
            exit: Some("direct".into()),
            ..ExitArgs::default()
        },
    )
    .unwrap();
    let after_direct = ctx.servers_service().get(&sid).unwrap();
    assert_eq!(after_direct.route, PublicExit::System);
    assert_eq!(route_summary(&after_direct), "direct");
}

#[test]
fn server_setup_user_refuses_non_root_without_connecting() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let sid = save_test_server(&ctx, 80, "deploy");
    assert!(setup_user(&ctx, sid.as_str()).is_err());
    assert_eq!(ctx.servers_service().get(&sid).unwrap().user.as_str(), "deploy");
}

#[test]
fn check_asks_for_the_password_only_when_told() {
    use clap::Parser;

    #[derive(Parser)]
    struct Wrap {
        #[command(subcommand)]
        cmd: ServerCmd,
    }
    let parse = |args: &[&str]| Wrap::try_parse_from(args).unwrap().cmd;
    assert!(matches!(
        parse(&["server", "check", "0123456789abcdef"]),
        ServerCmd::Check { add_key, .. } if !add_key.password
    ));
    assert!(matches!(
        parse(&["server", "check", "0123456789abcdef", "--password"]),
        ServerCmd::Check { add_key, .. } if add_key.password
    ));
}

#[test]
fn server_route_reads_via() {
    use clap::Parser;
    let parsed = crate::Cli::try_parse_from([
        "anclav",
        "server",
        "route",
        "0123456789abcdef",
        "--via",
        "00112233445566aa",
    ]);
    assert!(matches!(
        parsed.unwrap().cmd,
        crate::Cmd::Server(ServerCmd::Route { id, via: Some(via), .. })
            if id == "0123456789abcdef" && via == "00112233445566aa"
    ));
    let both = [
        "anclav",
        "server",
        "route",
        "0123456789abcdef",
        "--via",
        "00112233445566aa",
        "--exit",
        "tor",
    ];
    assert!(
        crate::Cli::try_parse_from(both).is_err(),
        "one or the other, before anything runs"
    );
}

#[test]
fn server_route_goes_through_another_server_and_tor() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let (far, near) = (
        save_test_server(&ctx, 81, "anclav"),
        save_test_server(&ctx, 82, "anclav"),
    );
    let tor = ExitArgs {
        exit: Some("tor".into()),
        ..ExitArgs::default()
    };
    route_via(&ctx, far.as_str(), near.as_str()).unwrap();
    let kept = ctx.servers_service().get(&far).unwrap();
    assert_eq!(kept.via.as_ref(), Some(&near));
    assert_eq!(kept.route, PublicExit::None);
    assert_eq!(route_summary(&kept), format!("through server {near}"));
    assert!(route_via(&ctx, near.as_str(), far.as_str()).is_err(), "no loop");

    route(&ctx, far.as_str(), &tor).unwrap();
    let kept = ctx.servers_service().get(&far).unwrap();
    assert!(matches!(kept.route, PublicExit::Tor(_)), "{:?}", kept.route);
    assert_eq!(kept.via, None);
}

#[test]
fn server_route_takes_a_proxy_of_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let sid = save_test_server(&ctx, 83, "anclav");
    let (saved, _) = ctx
        .proxy_library()
        .save_or_find(
            anclav_app::SaveProxyInput {
                name: None,
                kind: anclav_domain::ProxyKind::Socks5,
                host: "192.0.2.9".into(),
                port: 1080,
                user: None,
                password: None,
                names: anclav_domain::ProxyNames::Proxy,
                last_check: None,
            },
            &mut StdRng::seed_from_u64(84),
        )
        .unwrap();
    let pick = ExitArgs {
        saved_proxy: Some(saved.id.to_string()),
        ..ExitArgs::default()
    };
    route(&ctx, sid.as_str(), &pick).unwrap();
    let kept = ctx.servers_service().get(&sid).unwrap();
    assert!(
        matches!(&kept.route, PublicExit::Socks5(p) if p.host == "192.0.2.9" && p.port == 1080),
        "{:?}",
        kept.route
    );
    let missing = ExitArgs {
        saved_proxy: Some("abcdef012345".into()),
        ..ExitArgs::default()
    };
    assert!(route(&ctx, sid.as_str(), &missing).is_err());
}

#[test]
fn server_add_and_route_reject_ssh_exit_and_jump_before_probing() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let sid = save_test_server(&ctx, 85, "anclav");
    let ssh_url = ExitArgs {
        exit: Some("ssh://ops@198.51.100.9:2222".into()),
        ..ExitArgs::default()
    };
    let mut with_jump = ExitArgs {
        exit: Some("ssh://ops@198.51.100.9:22".into()),
        ..ExitArgs::default()
    };
    with_jump.jump.endpoint = Some("ssh://bastion@198.51.100.10:22".into());
    let ssh_server = ExitArgs {
        ssh_server: Some(sid.to_string()),
        ..ExitArgs::default()
    };
    for bad in [&ssh_url, &with_jump, &ssh_server] {
        let add_err = add(
            &ctx,
            "new-box".into(),
            "192.0.2.31".into(),
            "anclav".into(),
            22,
            None,
            bad,
        )
        .unwrap_err()
        .to_string();
        assert!(add_err.contains("SSH exit"), "{add_err}");
        let route_err = route(&ctx, sid.as_str(), bad).unwrap_err().to_string();
        assert!(route_err.contains("SSH exit"), "{route_err}");
    }
}
