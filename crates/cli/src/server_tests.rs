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
    let rendered = route_summary(&after_proxy.route);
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
    assert!(!route_summary(&after_wg.route).contains(priv_key));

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
    assert_eq!(route_summary(&after_direct.route), "direct");
}

#[test]
fn server_setup_user_refuses_non_root_without_connecting() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let sid = save_test_server(&ctx, 80, "deploy");
    assert!(setup_user(&ctx, sid.as_str()).is_err());
    assert_eq!(ctx.servers_service().get(&sid).unwrap().user.as_str(), "deploy");
}
