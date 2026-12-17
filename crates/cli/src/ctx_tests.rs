use anclav_app::ProfileStore;
use anclav_domain::{Location, ServerId};
use anclav_remote::SshEntryTunnel;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

#[test]
fn constructs_with_remote_machines_and_entry_tunnel() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    // The context, the remote machines and the ssh adapter (for a server
    // reached through another one) share the vault.
    assert_eq!(Arc::strong_count(&ctx.vault), 4);

    let tunnel: SshEntryTunnel<FsServers, Arc<Vault>> = ctx.entry_tunnel();
    assert_eq!(Arc::strong_count(&ctx.vault), 5);
    drop(tunnel);
    assert_eq!(Arc::strong_count(&ctx.vault), 4);

    ctx.new_scope(&[], &[], &[]).unwrap();
    assert_eq!(Arc::strong_count(&ctx.vault), 4);
}

#[test]
fn login_on_server_profile_prepares_secrets_and_returns_login_config() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(19);
    let server_id = ServerId::generate(&mut rng);
    let mut profile = ctx.profile_service().create("remote-cli", &mut rng).unwrap();
    profile.location = Location::Server(server_id);
    ctx.profiles.save(&profile).unwrap();

    assert!(!ctx.secrets_ready.get());
    let login = ctx.login(&profile).unwrap();
    assert!(ctx.secrets_ready.get());
    let line = login.shell_line().unwrap();
    assert!(line.contains("proxy"), "{line}");
    assert!(line.contains(profile.device.hostname.as_str()), "{line}");
}

#[test]
fn stop_prepares_secrets_only_for_server_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(23);
    let local = ctx.profile_service().create("local-cli", &mut rng).unwrap();
    ctx.stop(&local.id).unwrap();
    assert!(!ctx.secrets_ready.get(), "local stop must not prepare secrets");

    let mut remote = ctx.profile_service().create("remote-stop", &mut rng).unwrap();
    remote.location = Location::Server(ServerId::generate(&mut rng));
    ctx.profiles.save(&remote).unwrap();
    let _ = ctx.stop(&remote.id);
    assert!(
        ctx.secrets_ready.get(),
        "server stop must prepare secrets before contacting the server"
    );
}

#[test]
fn delete_offline_ephemeral_skips_prepare_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(29);
    let (disp, _lease) = ctx.profile_service().create_ephemeral(None, &mut rng).unwrap();
    assert!(disp.vault_id.is_none());
    ctx.delete_profile(&disp.id, true).unwrap();
    assert!(
        !ctx.secrets_prepared(),
        "deleting a vault-less unencrypted local profile must not trigger prepare_secrets"
    );
}

#[cfg(unix)]
#[test]
fn canonical_exe_resolves_homebrew_symlink_for_vmm_and_server_parts() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("Applications/anclav.app");
    let macos = app.join("Contents/MacOS");
    let parts = app.join("Contents/Resources/server-parts");
    let brew_bin = tmp.path().join("opt/homebrew/bin");
    std::fs::create_dir_all(&macos).unwrap();
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::create_dir_all(&brew_bin).unwrap();

    let real_cli = macos.join("anclav");
    let real_vmm = macos.join(VMM_BINARY);
    std::fs::write(&real_cli, "").unwrap();
    std::fs::write(&real_vmm, "").unwrap();
    std::fs::write(parts.join(anclav_remote::MANIFEST), "{}").unwrap();

    let link = brew_bin.join("anclav");
    symlink(&real_cli, &link).unwrap();

    let resolved = canonical_exe(link);
    assert_eq!(resolved, std::fs::canonicalize(&real_cli).unwrap());
    assert_eq!(vmm_path_for(&resolved), std::fs::canonicalize(&real_vmm).unwrap());
    assert_eq!(parts_dir(&resolved), Some(std::fs::canonicalize(&parts).unwrap()));
}

#[test]
fn a_damaged_settings_file_starts_nothing_and_checks_no_route() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut rng = StdRng::seed_from_u64(31);
    let profile = ctx.profile_service().create("work", &mut rng).unwrap();
    // Written by a newer app (an entry hop kind this one does not know): its
    // defaults would have no entry hop, so the machine would leave directly.
    std::fs::write(ctx.settings.path(), r#"{"default_entry":{"kind":"future_kind"}}"#).unwrap();
    let err = ctx.start(&profile.id).unwrap_err();
    let said = format!("{err:#}");
    assert!(
        said.contains("settings file") && said.contains("refused"),
        "{said}"
    );
    assert!(!ctx.secrets_prepared(), "nothing was prepared for a start");
    let reach = ctx.check_reach(&profile.id).unwrap_err();
    assert!(reach.to_string().contains("settings"), "{reach}");
}
