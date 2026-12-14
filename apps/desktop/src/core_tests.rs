use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use anclav_app::{ProfileStore, ServerStore};
use anclav_domain::{
    KeyName, Location, PublicExit, Server, ServerHealth, ServerHost, ServerId, ServerKey, ServerName,
    ServerUser,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

#[test]
fn a_program_is_found_next_to_the_app_first() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("anclav-desktop");
    std::fs::write(dir.path().join("anclav"), "").unwrap();
    assert_eq!(locate(CLI, &exe), dir.path().join("anclav"));
}

#[test]
fn login_config_for_unreachable_server_profile_returns_immediately_without_ssh() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let cli = dir.path().join("anclav");
    std::fs::write(&cli, "").unwrap();
    let vault = Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    let core = Core::new(layout, vault, PathBuf::new(), cli);

    let mut rng = StdRng::seed_from_u64(42);
    let server_id = ServerId::generate(&mut rng);
    // Unroutable TEST-NET address: any synchronous SSH probe would hang/fail slowly.
    let server = Server {
        id: server_id.clone(),
        name: ServerName::try_from("Down".to_owned()).unwrap(),
        host: ServerHost::try_from("198.51.100.1".to_owned()).unwrap(),
        port: NonZeroU16::new(22).unwrap(),
        user: ServerUser::try_from("ubuntu".to_owned()).unwrap(),
        key: ServerKey::Own(KeyName::try_from("id_ed25519".to_owned()).unwrap()),
        route: PublicExit::System,
        arch: None,
        auto_start: false,
        health: ServerHealth::default(),
        folder: None,
    };
    core.servers.save(&server).unwrap();

    let mut profile = crate::views::tests::profile("remote-box");
    profile.location = Location::Server(server_id);
    core.profiles.save(&profile).unwrap();

    let start = Instant::now();
    let login = core.login_config(&profile).unwrap();
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(1),
        "login_config must never block on remote SSH, took {elapsed:?}"
    );
    let line = login.shell_line().unwrap();
    assert!(
        line.contains("proxy") && line.contains(profile.device.hostname.as_str()),
        "{line}"
    );
}
