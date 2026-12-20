use super::*;
use anclav_domain::ServerId;
use anclav_store_fs::{Layout, ProgramDirs, Vault};
use rand::SeedableRng;
use rand::rngs::StdRng;

fn test_ctx(dir: &Path) -> Ctx {
    let layout = Layout::new(dir);
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    let cli = dir.join("anclav");
    std::fs::write(&cli, "").unwrap();
    let exe = cli.clone();
    Ctx::from_parts(layout, vault, dir.join("anclav-vmm"), &exe, cli)
}

#[test]
fn recover_proxy_rejects_mismatched_socket_for_server_and_local_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = test_ctx(dir.path());
    let mut rng = StdRng::seed_from_u64(31);

    let local_prof = ctx.profile_service().create("local-proxy", &mut rng).unwrap();
    let mut server_prof = ctx.profile_service().create("srv-proxy", &mut rng).unwrap();
    server_prof.location = Location::Server(ServerId::generate(&mut rng));
    ctx.profiles.save(&server_prof).unwrap();

    let sock_dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let rogue = sock_dir.path().join("rogue.sock");
    drop(std::os::unix::net::UnixListener::bind(&rogue).unwrap());

    for prof in [&server_prof, &local_prof] {
        let err = recover_proxy(&ctx, &rogue, prof.id.as_str(), io::ErrorKind::ConnectionRefused)
            .unwrap_err()
            .to_string();
        assert!(err.contains("does not match profile"), "{err}");
        assert!(rogue.exists(), "mismatched socket must not be removed");
    }
}

#[test]
fn wake_local_profile_reports_concise_error_when_no_guest_image_is_imported() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = test_ctx(dir.path());
    let mut rng = StdRng::seed_from_u64(32);
    let prof = ctx.profile_service().create("wake-me", &mut rng).unwrap();
    let sock = ctx.runtime.ssh_socket_for(&prof);

    let err = recover_proxy(&ctx, &sock, prof.id.as_str(), io::ErrorKind::NotFound)
        .unwrap_err()
        .to_string();
    let prefix = format!("anclav: machine '{}' could not start: ", prof.id);
    assert!(err.starts_with(&prefix), "{err}");
    assert!(err.contains("no guest image imported"), "{err}");
}

#[test]
fn wake_lock_serializes_concurrent_wakes_for_same_profile() {
    use std::sync::{Arc, mpsc};

    let dir = tempfile::tempdir().unwrap();
    let layout = Layout::new(dir.path());
    let ctx1 = test_ctx(dir.path());
    let mut rng = StdRng::seed_from_u64(33);
    let prof = ctx1.profile_service().create("concurrent", &mut rng).unwrap();
    let id = prof.id.clone();

    let held = acquire_wake_lock(&ctx1, &id).unwrap();
    let (tx, rx) = mpsc::channel();
    let dir_path = Arc::new(dir.path().to_path_buf());
    let id2 = id.clone();
    let handle = std::thread::spawn(move || {
        let ctx2 = test_ctx(&dir_path);
        let _lock = acquire_wake_lock(&ctx2, &id2).unwrap();
        let _ = tx.send(());
    });

    assert!(
        rx.recv_timeout(Duration::from_millis(80)).is_err(),
        "second wake must wait while first holds wake.lock"
    );
    drop(held);
    rx.recv_timeout(Duration::from_secs(2))
        .expect("second wake should proceed once lock is released");
    handle.join().unwrap();
    assert!(layout.locks().join(format!("{}.wake.lock", id.as_str())).exists());
}

#[test]
fn remove_stale_socket_removes_unix_socket_only_and_keeps_symlinks() {
    use std::os::unix::net::UnixListener;

    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let sock = dir.path().join("ssh.sock");
    let listener = UnixListener::bind(&sock).unwrap();
    drop(listener);
    assert!(sock.exists());
    remove_stale_socket(&sock);
    assert!(!sock.exists());

    let file = dir.path().join("regular");
    std::fs::write(&file, "keep").unwrap();
    let link = dir.path().join("link.sock");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    remove_stale_socket(&link);
    assert!(std::fs::symlink_metadata(&link).is_ok());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
}

#[test]
fn local_dir_is_ready_rejects_booting_applied_and_unlocked_states() {
    let dir = tempfile::tempdir().unwrap();
    let pid = std::process::id();
    std::fs::write(dir.path().join(PID_FILE), pid.to_string()).unwrap();
    let write_phase = |phase: Phase| {
        let status = VmStatus {
            version: anclav_vmm_protocol::CONTROL_VERSION,
            pid,
            phase,
            phase_at_ms: 0,
            applied_revision: None,
            error: None,
            fault: None,
            stopped_idle: false,
            memory_given_back: 0,
            network: None,
            exit_why: None,
            exit_hop: None,
            pin_mismatch: None,
            projects: vec![],
            browser: None,
            install: None,
            ports: vec![],
            idle: None,
            browser_tabs: 0,
            browser_unused_ms: None,
            tool_asks_seq: 0,
            tool_runs_seq: 0,
        };
        anclav_vmm_protocol::write_json_atomic(&dir.path().join(STATUS_FILE), &status).unwrap();
    };

    write_phase(Phase::Ready);
    assert!(!local_dir_is_ready(dir.path()), "unlocked run dir is not ready");

    let _lock = lock::lock_for_life(&dir.path().join(LOCK_FILE)).unwrap().unwrap();
    write_phase(Phase::Booting);
    assert!(!local_dir_is_ready(dir.path()), "Booting must not fast-path");
    write_phase(Phase::Applied);
    assert!(!local_dir_is_ready(dir.path()), "Applied must not fast-path");
    write_phase(Phase::Ready);
    assert!(local_dir_is_ready(dir.path()), "locked Ready VM may fast-path");
}

#[test]
fn check_server_status_returns_actionable_error_when_stopped() {
    let id = ProfileId::try_from("srv-box").unwrap();
    let stopped = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    let err = check_server_status(&id, &stopped).unwrap_err().to_string();
    assert_eq!(
        err,
        "anclav: server machine 'srv-box' is stopped — start it in anclav or run 'anclav start srv-box'"
    );
}

#[test]
fn wake_err_from_anyhow_formats_keychain_interaction_not_allowed_actionably() {
    let id = ProfileId::try_from("dev-vm").unwrap();
    let app_err = anclav_app::AppError::at(
        "read the profile's secrets",
        Box::new(KeychainInteractionNotAllowed),
    );
    assert!(is_keychain_interaction_error(&app_err));

    let anyhow_err = anyhow::Error::new(app_err);
    let formatted = wake_err_from_anyhow(&id, &anyhow_err).to_string();
    assert_eq!(
        formatted,
        "anclav: machine 'dev-vm' is stopped and cannot read its vault in the background — start it in \
         anclav.app or run 'anclav start dev-vm'"
    );

    let other = anyhow::anyhow!("disk missing");
    assert!(!is_keychain_interaction_error(other.as_ref()));
    assert_eq!(
        wake_err_from_anyhow(&id, &other).to_string(),
        "anclav: machine 'dev-vm' could not start: disk missing"
    );
}

#[test]
fn wake_local_profile_skips_secrets_for_offline_unencrypted_profile_when_store_unavailable() {
    use anclav_app::StoreKind;
    use anclav_domain::{Exit, IMAGE_FILES, IMAGE_MANIFEST};
    use anclav_store_fs::ImageManifest;

    let dir = tempfile::tempdir().unwrap();
    let ctx = test_ctx(dir.path());

    // Import a minimal manifest matching the host's guest protocol so wake proceeds into `start_noninteractive`.
    let build = tempfile::tempdir().unwrap();
    for file in IMAGE_FILES {
        std::fs::write(build.path().join(file), b"test").unwrap();
    }
    let manifest = ImageManifest {
        os: "debian".into(),
        kernel_release: "6.12".into(),
        kernel_format: "raw".into(),
        root_partition: 1,
        base_fs_uuid: "00000000-0000-0000-0000-000000000001".into(),
        base_part_uuid: "00000000-0000-0000-0000-000000000002".into(),
        built_at: "2026-01-01T00:00:00Z".into(),
        packages: 1,
        guest_protocol: Some(ctx.runtime.guest_protocol()),
        browser_version: None,
    };
    std::fs::write(
        build.path().join(IMAGE_MANIFEST),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    ctx.images.import(build.path()).unwrap();

    let mut rng = StdRng::seed_from_u64(34);
    let offline = ctx.profile_service().create("offline-wake", &mut rng).unwrap();
    let authed_prof = ctx.profile_service().create("authed-wake", &mut rng).unwrap();
    ctx.profile_service()
        .set_exit(
            &authed_prof.id,
            &Exit::Socks5(
                anclav_domain::Proxy::new(
                    "198.51.100.10",
                    1080,
                    Some(anclav_domain::Credentials {
                        user: "alice".into(),
                        password: "secret-pass".into(),
                    }),
                )
                .unwrap(),
            ),
        )
        .unwrap();

    // Switch settings to an unavailable external secret store (Bitwarden with empty ProgramDirs).
    ctx.settings
        .update(|s| s.secrets.kind = StoreKind::Bitwarden)
        .unwrap();

    let sock = ctx.runtime.ssh_socket_for(&offline);
    let err = recover_proxy(&ctx, &sock, offline.id.as_str(), io::ErrorKind::NotFound)
        .unwrap_err()
        .to_string();
    assert!(
        !err.contains("Bitwarden"),
        "offline unencrypted local wake must not fail on locked/unavailable external secret store: {err}"
    );
    assert!(!ctx.secrets_prepared());

    // A local profile requiring vault secrets still checks the secret store via `start_noninteractive`.
    let authed_sock = ctx.runtime.ssh_socket_for(&authed_prof);
    let authed_err = recover_proxy(&ctx, &authed_sock, authed_prof.id.as_str(), io::ErrorKind::NotFound)
        .unwrap_err()
        .to_string();
    assert!(
        authed_err.contains("Bitwarden"),
        "profile requiring secrets must still fail cleanly when external store is unavailable: {authed_err}"
    );
}

#[test]
fn resolve_profile_socket_returns_local_and_server_canonical_sockets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = test_ctx(dir.path());
    let mut rng = StdRng::seed_from_u64(34);

    let local = ctx.profile_service().create("local-box", &mut rng).unwrap();
    let mut server = ctx.profile_service().create("remote-box", &mut rng).unwrap();
    server.location = Location::Server(ServerId::generate(&mut rng));
    ctx.profiles.save(&server).unwrap();

    assert_eq!(
        resolve_profile_socket(&ctx, local.id.as_str()).unwrap(),
        ctx.layout.run(&local.id).join("ssh.sock")
    );
    let server_sock = resolve_profile_socket(&ctx, server.id.as_str()).unwrap();
    assert_eq!(server_sock, ctx.runtime.ssh_socket_for(&server));
    assert_ne!(server_sock, ctx.layout.run(&server.id).join("ssh.sock"));
    assert!(server_sock.ends_with("ssh.sock"));
    assert!(resolve_profile_socket(&ctx, "missing-profile").is_err());
}
