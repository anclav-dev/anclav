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

#[test]
fn parts_dir_resolves_macos_app_appimage_and_deb_layouts() {
    // macOS .app: <app>/Contents/MacOS/anclav -> <app>/Contents/Resources/server-parts
    let mac = tempfile::tempdir().unwrap();
    let mac_exe = mac.path().join("anclav.app/Contents/MacOS/anclav");
    let mac_parts = mac.path().join("anclav.app/Contents/Resources/server-parts");
    std::fs::create_dir_all(mac_exe.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&mac_parts).unwrap();
    std::fs::write(&mac_exe, "").unwrap();
    std::fs::write(mac_parts.join(anclav_remote::MANIFEST), "{}").unwrap();
    assert_eq!(parts_dir(&mac_exe), Some(mac_parts));

    // Linux AppImage: $APPDIR/usr/bin/anclav -> $APPDIR/usr/share/anclav/server-parts
    let appimage = tempfile::tempdir().unwrap();
    let ai_exe = appimage.path().join("appdir/usr/bin/anclav");
    let ai_parts = appimage.path().join("appdir/usr/share/anclav/server-parts");
    std::fs::create_dir_all(ai_exe.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&ai_parts).unwrap();
    std::fs::write(&ai_exe, "").unwrap();
    std::fs::write(ai_parts.join(anclav_remote::MANIFEST), "{}").unwrap();
    assert_eq!(parts_dir(&ai_exe), Some(ai_parts));

    // Linux .deb: /usr/lib/anclav/anclav -> /usr/share/anclav/server-parts
    let deb = tempfile::tempdir().unwrap();
    let deb_exe = deb.path().join("usr/lib/anclav/anclav");
    let deb_parts = deb.path().join("usr/share/anclav/server-parts");
    std::fs::create_dir_all(deb_exe.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&deb_parts).unwrap();
    std::fs::write(&deb_exe, "").unwrap();
    std::fs::write(deb_parts.join(anclav_remote::MANIFEST), "{}").unwrap();
    assert_eq!(parts_dir(&deb_exe), Some(deb_parts));

    // No manifest present anywhere -> None.
    let empty = tempfile::tempdir().unwrap();
    let empty_exe = empty.path().join("usr/lib/anclav/anclav");
    std::fs::create_dir_all(empty_exe.parent().unwrap()).unwrap();
    std::fs::write(&empty_exe, "").unwrap();
    assert_eq!(parts_dir(&empty_exe), None);
}

#[cfg(unix)]
#[test]
fn canonical_exe_resolves_deb_symlink_to_usr_share_server_parts() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let real_exe = tmp.path().join("usr/lib/anclav/anclav");
    let parts = tmp.path().join("usr/share/anclav/server-parts");
    let usr_bin = tmp.path().join("usr/bin");
    std::fs::create_dir_all(real_exe.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::create_dir_all(&usr_bin).unwrap();
    std::fs::write(&real_exe, "").unwrap();
    std::fs::write(parts.join(anclav_remote::MANIFEST), "{}").unwrap();

    let link = usr_bin.join("anclav");
    symlink(&real_exe, &link).unwrap();

    let resolved = canonical_exe(link);
    assert_eq!(resolved, std::fs::canonicalize(&real_exe).unwrap());
    assert_eq!(parts_dir(&resolved), Some(std::fs::canonicalize(&parts).unwrap()));
}

#[test]
fn prepare_secrets_for_profile_skips_local_and_prepares_server_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let local = ctx
        .profile_service()
        .create("local", &mut StdRng::seed_from_u64(11))
        .unwrap();
    ctx.prepare_secrets_for_profile(&local);
    assert!(
        !ctx.secrets_prepared(),
        "local profile must not trigger vault prepare"
    );

    let mut remote = local;
    remote.location = Location::Server(ServerId::try_from("0123456789abcdef").unwrap());
    ctx.prepare_secrets_for_profile(&remote);
    assert!(
        ctx.secrets_prepared(),
        "server profile must trigger vault prepare"
    );
}

#[test]
fn new_readonly_never_mutates_empty_or_existing_data_directory() {
    let empty = tempfile::tempdir().unwrap();
    let _ctx = Ctx::new_readonly(Layout::new(empty.path())).unwrap();
    let entries: Vec<_> = std::fs::read_dir(empty.path()).unwrap().collect();
    assert!(
        entries.is_empty(),
        "new_readonly must not create any files in an empty dir: {entries:?}"
    );

    let existing = tempfile::tempdir().unwrap();
    std::fs::write(existing.path().join(".backup-exclusions"), "").unwrap();
    std::fs::write(existing.path().join("settings.json"), "{}").unwrap();
    let ctx = Ctx::new_readonly(Layout::new(existing.path())).unwrap();
    assert!(ctx.profile_service().list().unwrap().is_empty());
    let mut names: Vec<String> = std::fs::read_dir(existing.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![".backup-exclusions", "settings.json"],
        "new_readonly must skip vault-scope, server-owner, done/, and backup exclusions"
    );
    assert_ne!(
        ctx.vault.local_backend_label(),
        "file vault (test)",
        "new_readonly must not fall back to test file-vault mode"
    );
}

#[test]
fn new_readonly_handles_absent_home_missing_origin_and_moved_dir_without_writes() {
    use anclav_app::{SecretStore, StoreKind};

    let root = tempfile::tempdir().unwrap();

    // Absent data directory is never created.
    let absent = root.path().join("absent");
    let ctx = Ctx::new_readonly(Layout::new(&absent)).unwrap();
    assert!(!absent.exists());
    assert_ne!(ctx.vault.local_backend_label(), "file vault (test)");

    // `vault-scope` without `vault-scope.origin` keeps real external store and writes nothing.
    let no_origin = root.path().join("no-origin");
    std::fs::create_dir_all(&no_origin).unwrap();
    let no_origin_layout = Layout::new(&no_origin);
    FsSettings::new(no_origin_layout.clone())
        .update(|s| s.secrets.kind = StoreKind::OnePassword)
        .unwrap();
    std::fs::write(no_origin.join("vault-scope"), "aabbccddeeff0011").unwrap();
    let ctx = Ctx::new_readonly(no_origin_layout).unwrap();
    assert!(!no_origin.join("vault-scope.origin").exists());
    assert_ne!(ctx.vault.local_backend_label(), "file vault (test)");
    assert_eq!(ctx.vault.current().unwrap().kind(), StoreKind::OnePassword);

    // Moved directory never rewrites `vault-scope.origin`.
    let orig = root.path().join("orig");
    std::fs::create_dir_all(&orig).unwrap();
    let _ = Vault::from_env(&Layout::new(&orig)).unwrap();
    let origin_before = std::fs::read_to_string(orig.join("vault-scope.origin")).unwrap();
    let moved = root.path().join("moved");
    std::fs::rename(&orig, &moved).unwrap();
    let ctx = Ctx::new_readonly(Layout::new(&moved)).unwrap();
    assert_eq!(ctx.vault.copied_from(), None);
    assert_eq!(
        std::fs::read_to_string(moved.join("vault-scope.origin")).unwrap(),
        origin_before,
        "new_readonly must not rewrite vault-scope.origin on a moved dir"
    );
}
