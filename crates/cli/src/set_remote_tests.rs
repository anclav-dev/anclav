//! Unit tests for remote secret preparation in `anclav set`.

use anclav_app::NewProfileOptions;
use anclav_domain::{Location, ServerId};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

fn pin_args(id: String, mode: ExitPinMode) -> SetArgs {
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
        exit_pin: Some(mode),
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
fn set_exit_pin_prepares_secrets_only_for_remote_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(52);
    let local = setup.profile_service().create("PinLocal", &mut rng).unwrap();
    let svc = setup.profile_service();
    let device = svc.draw(&mut rng);
    let resources = svc.new_resources();
    let remote = svc
        .create_in_folder_with_options(
            "PinRemote",
            device,
            resources,
            Location::Server(ServerId::try_from("00000000000000ac").unwrap()),
            None,
            NewProfileOptions::default(),
        )
        .unwrap();

    let local_ctx = Ctx::for_tests(dir.path());
    run(&local_ctx, pin_args(local.id.as_str().into(), ExitPinMode::Country)).unwrap();
    assert!(!local_ctx.secrets_prepared());

    let remote_ctx = Ctx::for_tests(dir.path());
    let _ = run(
        &remote_ctx,
        pin_args(remote.id.as_str().into(), ExitPinMode::Country),
    );
    assert!(
        remote_ctx.secrets_prepared(),
        "remote --exit-pin must prepare secrets before calling runtime.set_exit_pin"
    );
}
