use super::*;

#[test]
fn validate_open_url_allows_percent_and_ampersand() {
    assert!(
        validate_open_url("https://github.com/anclav-dev/anclav/releases?a=1&b=foo%20bar").is_ok()
    );
    assert!(validate_open_url("http://127.0.0.1:5173/path%2F1?x=1&y=2").is_ok());
}

#[test]
fn validate_open_url_rejects_backslash_quotes_whitespace_and_control() {
    assert!(validate_open_url(r"https://example.com/a\b").is_err());
    assert!(validate_open_url("https://example.com/a\"b").is_err());
    assert!(validate_open_url("https://example.com/a b").is_err());
    assert!(validate_open_url("https://example.com/a\nb").is_err());
    assert!(validate_open_url("file:///C:/Windows/win.ini").is_err());
}

#[test]
fn validate_release_url_requires_releases_prefix_and_rejects_traversal() {
    assert!(validate_release_url("https://github.com/anclav-dev/anclav/releases").is_ok());
    assert!(
        validate_release_url("https://github.com/anclav-dev/anclav/releases/tag/v1.0.0").is_ok()
    );
    assert!(validate_release_url("https://github.com/anclav-dev/anclav/releases?page=1").is_ok());
    assert!(
        validate_release_url("https://github.com/anclav-dev/anclav/releases/../../evil").is_err()
    );
    assert!(validate_release_url("https://github.com/anclav-dev/anclav/releases-fake").is_err());
    assert!(validate_release_url("https://github.com/anclav-dev/anclav/issues").is_err());
}

#[test]
fn format_ssh_command_validates_profile_id() {
    assert_eq!(
        format_ssh_command("work-1").expect("valid id"),
        "wsl.exe -d anclav-engine -u anclav -- /usr/bin/anclav ssh -- work-1"
    );
    assert!(format_ssh_command("-oProxyCommand=calc").is_err());
    assert!(format_ssh_command("../escape").is_err());
}

#[test]
fn reject_windows_reparse_accepts_regular_dir_and_rejects_ntfs_junction() {
    let dir = tempfile::tempdir().expect("tempdir");
    let child = dir.path().join("project");
    let nested = child.join("file.txt");
    let junction = dir.path().join("project-junction");
    std::fs::create_dir(&child).expect("mkdir");
    std::fs::write(&nested, b"ok").expect("write");
    assert!(reject_windows_reparse(&child).is_ok());
    assert!(reject_windows_reparse_save(&child.join("new-bundle.anclav")).is_ok());

    let status = Command::new(system32_exe("cmd.exe"))
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(&child)
        .status()
        .expect("spawn mklink /J");
    assert!(status.success(), "mklink /J failed");
    assert!(reject_windows_reparse(&junction).is_err());
    let junction_trailing = format!(r"{}\", junction.display());
    assert!(reject_windows_reparse(Path::new(&junction_trailing)).is_err());
    assert!(reject_windows_reparse_existing_ancestor(Path::new(&junction_trailing)).is_err());
    assert!(anclav_win_host::check_path_and_ancestors_safe(Path::new(&junction_trailing)).is_err());
    assert!(reject_windows_reparse(Path::new(&format!(r"{}\.", junction.display()))).is_err());
    assert!(reject_windows_reparse(Path::new(&format!(r"{}\. ", junction.display()))).is_err());
    assert!(reject_windows_reparse(Path::new(&format!("{}.", junction.display()))).is_err());
    assert!(reject_windows_reparse(Path::new(&format!("{} ", junction.display()))).is_err());
    assert!(reject_windows_reparse(&junction.join("file.txt")).is_err());
    assert!(reject_windows_reparse_save(&junction.join("new-bundle.anclav")).is_err());
    assert!(reject_windows_reparse(Path::new("C:")).is_err());
    let _mutex = win32_fs::VaultReadyMutex::acquire().expect("acquire vault-ready mutex");
}

#[test]
fn reparse_and_reveal_reject_unc_device_and_trailing_dot_or_space_before_os_calls() {
    for bad in [
        r"\\attacker.example\share\file",
        "//attacker.example/share/file",
        r"\/attacker/share",
        r"/\attacker/share",
        r"\\?\GLOBALROOT\Device",
        r"\\?\UNC\attacker.example\share\file",
        r"\\.\pipe\foo",
        r"C:\dir\junction\. ",
        r"C:\dir\junction\.. ",
        r"C:\dir\junction.",
        r"C:\dir\junction ",
        r"relative\path",
        r"\root\relative",
        "/root/relative",
    ] {
        let p = Path::new(bad);
        assert!(reject_windows_reparse(p).is_err(), "reparse must reject {bad:?}");
        assert!(reject_windows_reparse_save(p).is_err(), "save must reject {bad:?}");
        assert!(reject_windows_reparse_existing_ancestor(p).is_err(), "ancestor must reject {bad:?}");
        assert!(crate::win_app::ssh_config::reject_reparse_chain(p).is_err(), "ssh chain must reject {bad:?}");
        assert!(reveal_windows_path(bad).is_err(), "reveal must reject {bad:?}");
    }
}

#[test]
fn win32_ffi_guards_registry_build_nul_autostart_and_url_scheme() {
    let build = win32_ffi::reg_read_current_build().expect("CurrentBuildNumber in HKLM");
    assert!(build >= 10240, "unexpected Windows build number: {build}");
    assert!(win32_ffi::reg_set_autostart("anclav", Some("\"C:\\a\0b.exe\"")).is_err());
    assert!(win32_ffi::shell_open_url("file:///C:/Windows/win.ini").is_err());
    assert!(win32_ffi::shell_open_url("https://example.com/\0bad").is_err());
    assert!(win32_ffi::shell_open_url("https://example.com/\nbad").is_err());
    assert!(reveal_windows_path(r"\\.\pipe\foo").is_err());
}

#[test]
fn append_telemetry_env_forwards_valid_and_rejects_malformed_values() {
    let mut env = Vec::new();
    append_telemetry_env_with(&mut env, |k| match k {
        "DO_NOT_TRACK" => Some("  1  ".into()),
        "ANCLAV_NO_TELEMETRY" => Some("true".into()),
        "ANCLAV_TELEMETRY_ENDPOINT" => Some("https://telemetry.example/v1/ping".into()),
        _ => None,
    });
    assert_eq!(
        env,
        vec![
            ("DO_NOT_TRACK", "1".into()),
            ("ANCLAV_NO_TELEMETRY", "true".into()),
            (
                "ANCLAV_TELEMETRY_ENDPOINT",
                "https://telemetry.example/v1/ping".into(),
            ),
        ]
    );

    let max_ok = "a".repeat(256);
    let mut boundary = Vec::new();
    append_telemetry_env_with(&mut boundary, |k| {
        (k == "ANCLAV_TELEMETRY_ENDPOINT").then(|| max_ok.clone())
    });
    assert_eq!(boundary, vec![("ANCLAV_TELEMETRY_ENDPOINT", max_ok)]);

    for bad in [
        String::new(),
        "   ".to_owned(),
        "a".repeat(257),
        "https://example.com /bad".to_owned(),
        "1\t2".to_owned(),
        "1\n2".to_owned(),
        "1\0bad".to_owned(),
        "1\x1b[31m".to_owned(),
    ] {
        let mut rejected = Vec::new();
        append_telemetry_env_with(&mut rejected, |k| {
            (k == "DO_NOT_TRACK" || k == "ANCLAV_TELEMETRY_ENDPOINT").then(|| bad.clone())
        });
        assert!(rejected.is_empty(), "must reject malformed env value {bad:?}");
    }
}
