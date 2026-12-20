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
        via: None,
        arch: None,
        auto_start: false,
        health: ServerHealth::default(),
        folder: None,
        host_key_confirmed: None,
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

#[test]
fn a_damaged_settings_file_starts_no_machine_and_checks_no_route() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let cli = dir.path().join("anclav");
    std::fs::write(&cli, "").unwrap();
    let vault = Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    let core = Core::new(layout, vault, PathBuf::new(), cli);
    let profile = crate::views::tests::profile("work");
    core.profiles.save(&profile).unwrap();
    // A crash left it empty: its defaults would have no entry hop.
    std::fs::write(core.settings.path(), "").unwrap();
    for err in [
        core.start_machine(&profile.id, false).unwrap_err(),
        core.restart_machine(&profile.id, false).unwrap_err(),
        core.check_reach(&profile.id).unwrap_err(),
    ] {
        assert!(
            matches!(
                &err,
                anclav_app::AppError::Adapter {
                    step: "read the settings",
                    ..
                }
            ),
            "{err:?}"
        );
    }
    assert!(core.settings().is_err());
    assert_eq!(
        std::fs::read(core.settings.path()).unwrap(),
        b"",
        "left as it was"
    );
}

#[test]
fn a_temporary_cli_refuses_what_other_programs_keep() {
    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let vault = Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    let mut core = Core::new(layout, vault, PathBuf::new(), dir.path().join("anclav"));
    assert!(core.ensure_lasting_cli().is_ok());
    for (place, why) in [
        (TemporaryPlace::Translocated, "appTranslocated"),
        (
            TemporaryPlace::AppImage(TemporaryCause::SharedFolder),
            "appImageShared",
        ),
        (
            TemporaryPlace::AppImage(TemporaryCause::NoAppImage),
            "appImageMissing",
        ),
        (
            TemporaryPlace::AppImage(TemporaryCause::LauncherNotWritten),
            "cliLauncherNotWritten",
        ),
    ] {
        core.temporary = Some(place);
        let err = core.ensure_lasting_cli().unwrap_err();
        assert_eq!(err.code, crate::error::Code::ExternalApp);
        assert_eq!(err.params.get("why").map(String::as_str), Some(why));
    }
}

#[test]
fn resolve_win_wsl_dir_accepts_existing_abs_dir_and_rejects_unsafe_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("not-a-dir");
    std::fs::write(&file, "x").unwrap();

    assert_eq!(resolve_win_wsl_dir(Some(dir.path().as_os_str().to_os_string())), Some(dir.path().to_path_buf()));
    assert_eq!(resolve_win_wsl_dir(None), None);
    assert_eq!(resolve_win_wsl_dir(Some(std::ffi::OsString::new())), None);
    assert_eq!(resolve_win_wsl_dir(Some(std::ffi::OsString::from("relative/path"))), None);
    assert_eq!(resolve_win_wsl_dir(Some(file.as_os_str().to_os_string())), None);
    assert_eq!(resolve_win_wsl_dir(Some(dir.path().join("missing").as_os_str().to_os_string())), None);
    let traversal = dir.path().join("sub").join("..");
    assert_eq!(resolve_win_wsl_dir(Some(traversal.as_os_str().to_os_string())), None);
    assert_eq!(
        resolve_win_wsl_dir(Some(std::ffi::OsString::from(format!("{}\0x", dir.path().display())))),
        None
    );
}
