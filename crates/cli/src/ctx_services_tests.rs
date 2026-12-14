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
