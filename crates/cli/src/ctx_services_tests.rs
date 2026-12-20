use anclav_app::{ProfileStore, RebootCheck, ServerAutoStartStore};
use anclav_domain::{Location, ServerId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::ctx::Ctx;

#[test]
fn sync_server_autostart_tracks_server_profiles_and_ignores_local_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(71);

    let local = ctx.profile_service().create("LocalBox", &mut rng).unwrap();
    let remote = ctx.profile_service().create("RemoteBox", &mut rng).unwrap();
    let sid = ServerId::try_from("00112233aabbccdd").unwrap();

    let mut remote_saved = ctx.profiles.load(&remote.id).unwrap().unwrap();
    remote_saved.location = Location::Server(sid.clone());
    ctx.profiles.save(&remote_saved).unwrap();

    // Seed an initial boot id so subsequent reboot detection reports wanted profiles.
    assert_eq!(
        ctx.server_autostart.record_boot_id(&sid, "boot-1").unwrap(),
        RebootCheck::FirstSeen
    );

    // Local profiles must not affect server_autostart.
    ctx.sync_server_autostart(&local.id, true);
    assert_eq!(
        ctx.server_autostart.record_boot_id(&sid, "boot-2").unwrap(),
        RebootCheck::Rebooted { wanted: Vec::new() }
    );

    // Starting a server profile marks it wanted_running.
    ctx.sync_server_autostart(&remote.id, true);
    assert_eq!(
        ctx.server_autostart.record_boot_id(&sid, "boot-3").unwrap(),
        RebootCheck::Rebooted {
            wanted: vec![remote.id.clone()]
        }
    );

    // Stopping a server profile removes it from wanted_running.
    ctx.sync_server_autostart(&remote.id, false);
    assert_eq!(
        ctx.server_autostart.record_boot_id(&sid, "boot-4").unwrap(),
        RebootCheck::Rebooted { wanted: Vec::new() }
    );
}

#[test]
fn snapshot_ssh_exit_and_delete_profile_with_ssh_exit() {
    use std::num::NonZeroU16;

    use anclav_app::ServerStore;
    use anclav_domain::{
        Exit, ProxyNames, PublicKey, Server, ServerHost, ServerKey, ServerName, ServerUser, SshExit,
        TUNNEL_USER, TorConfig,
    };

    const HOST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    const PRIV_KEY: &str =
        "-----BEGIN OPENSSH PRIVATE KEY-----\nDELETE-TEST-SSH-KEY\n-----END OPENSSH PRIVATE KEY-----\n";

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(73);

    let profile = ctx.profile_service().create("SshDel", &mut rng).unwrap();
    assert_eq!(ctx.snapshot_ssh_exit(&profile.id), None);

    ctx.profile_service()
        .set_exit(&profile.id, &Exit::Tor(TorConfig::default()))
        .unwrap();
    assert_eq!(ctx.snapshot_ssh_exit(&profile.id), None);

    let ssh = SshExit::new(
        "198.51.100.77",
        22,
        TUNNEL_USER,
        HOST_KEY,
        ProxyNames::Proxy,
        PRIV_KEY.to_owned(),
        None,
    )
    .unwrap();
    let ssh_exit = Exit::Ssh(Box::new(ssh));
    ctx.profile_service().set_exit(&profile.id, &ssh_exit).unwrap();

    // Register a saved server matching the SSH exit so delete_profile exercises retire_exit_key.
    let sid = ServerId::generate(&mut rng);
    let srv = Server::new(
        sid,
        ServerName::try_from("exit-retire").unwrap(),
        ServerHost::try_from("198.51.100.77").unwrap(),
        NonZeroU16::new(22).unwrap(),
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Keychain(PublicKey::try_from(HOST_KEY).unwrap()),
    );
    ctx.servers.save(&srv).unwrap();

    // Fresh Ctx verifies delete_profile prepares secrets and snapshots the SSH exit before deleting.
    let fresh = Ctx::for_tests(dir.path());
    let snap = fresh.snapshot_ssh_exit(&profile.id);
    assert!(
        matches!(&snap, Some(Exit::Ssh(s)) if s.private_key == PRIV_KEY && s.host == "198.51.100.77"),
        "expected snapshot of SSH exit with secret key, got {snap:?}"
    );
    assert!(!fresh.secrets_prepared());

    fresh.delete_profile(&profile.id, true).unwrap();
    assert!(
        fresh.secrets_prepared(),
        "deleting a profile with an SSH exit must prepare secrets before retiring its key"
    );
    assert!(fresh.profiles.load(&profile.id).unwrap().is_none());
    assert_eq!(fresh.snapshot_ssh_exit(&profile.id), None);
}
