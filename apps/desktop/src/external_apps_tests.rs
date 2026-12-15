use std::path::Path;

use super::*;

#[test]
fn catalog_lists_all_fifteen_allowlisted_apps() {
    let ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
    assert_eq!(
        ids,
        vec![
            "t3code",
            "orca",
            "herdr",
            "opencode",
            "claude",
            "codex",
            "cmux",
            "superset",
            "antigravity",
            "cursor",
            "windsurf",
            "kiro",
            "vscode",
            "vscodium",
            "zed",
        ]
    );
    for id in [
        "t3code", "orca", "herdr", "opencode", "claude", "codex", "cmux", "superset",
    ] {
        let app = find_app(id).unwrap();
        assert_eq!(app.kind, ExternalAppKind::Manager, "id={id}");
        assert!(!app.direct_remote, "id={id}");
    }
    for id in [
        "antigravity",
        "cursor",
        "windsurf",
        "kiro",
        "vscode",
        "vscodium",
        "zed",
    ] {
        let app = find_app(id).unwrap();
        assert_eq!(app.kind, ExternalAppKind::Editor, "id={id}");
        assert!(app.direct_remote, "id={id}");
    }
}

#[test]
fn rejects_unknown_app_id() {
    for bad in ["", "vim", "iterm", "/Applications/Cursor.app", "cursor;rm -rf /"] {
        let err = find_app(bad).unwrap_err();
        assert_eq!(err.code, Code::ExternalApp);
        assert_eq!(err.params.get("why").map(String::as_str), Some("unknown"));
    }
}

#[test]
fn resolves_and_normalizes_valid_guest_paths() {
    assert_eq!(resolve_guest_path(None, "dev").unwrap(), "/home/dev");
    assert_eq!(resolve_guest_path(Some(""), "alice").unwrap(), "/home/alice");
    assert_eq!(
        resolve_guest_path(Some("/home/dev/work/my app/"), "dev").unwrap(),
        "/home/dev/work/my app"
    );
    assert_eq!(
        resolve_guest_path(Some("/home/dev//work/./proj"), "dev").unwrap(),
        "/home/dev/work/proj"
    );
    assert_eq!(resolve_guest_path(Some("/"), "dev").unwrap(), "/");
}

#[test]
fn rejects_relative_traversal_and_control_char_paths() {
    let invalid = [
        "home/dev",
        "~/work/app",
        "../etc/passwd",
        "/home/dev/../etc/passwd",
        "/home/dev/work/..",
        "/..",
        "/home/dev/a\0b",
        "/home/dev/a\nb",
        "/home/dev/a\rb",
        "/home/dev/a\x1bb",
        "/home/dev/a\x7fb",
    ];
    for path in invalid {
        let err = resolve_guest_path(Some(path), "dev").unwrap_err();
        assert_eq!(err.code, Code::ExternalApp, "path={path:?}");
        assert_eq!(err.params.get("why").map(String::as_str), Some("invalidPath"));
    }

    let at_limit = format!("/{}", "a".repeat(MAX_GUEST_PATH_BYTES - 1));
    assert_eq!(resolve_guest_path(Some(&at_limit), "dev").unwrap(), at_limit);

    let over_limit = format!("/{}", "a".repeat(MAX_GUEST_PATH_BYTES));
    let err = resolve_guest_path(Some(&over_limit), "dev").unwrap_err();
    assert_eq!(err.code, Code::ExternalApp);
    assert_eq!(err.params.get("why").map(String::as_str), Some("invalidPath"));
}

#[test]
fn percent_encodes_spaces_reserved_chars_and_unicode_preserving_slashes() {
    assert_eq!(
        percent_encode_path("/home/dev/work/my app"),
        "/home/dev/work/my%20app"
    );
    assert_eq!(
        percent_encode_path("/home/dev/a#b?c%d/café"),
        "/home/dev/a%23b%3Fc%25d/caf%C3%A9"
    );
    assert_eq!(percent_encode_path("/home/dev/a-b_c.d~1"), "/home/dev/a-b_c.d~1");
}

#[test]
fn builds_remote_uris_for_direct_remote_editors() {
    for (id, scheme) in [
        ("antigravity", "antigravity"),
        ("cursor", "cursor"),
        ("windsurf", "windsurf"),
        ("kiro", "kiro"),
        ("vscode", "vscode"),
        ("vscodium", "vscodium"),
    ] {
        let app = find_app(id).unwrap();
        assert_eq!(
            build_remote_uri(app, "anclav-work", "/home/dev/work/my app").unwrap(),
            format!("{scheme}://vscode-remote/ssh-remote+anclav-work/home/dev/work/my%20app")
        );
    }

    let vscode = find_app("vscode").unwrap();
    let zed = find_app("zed").unwrap();
    let cursor = find_app("cursor").unwrap();

    assert_eq!(
        build_remote_uri(vscode, "anclav-work", "/home/dev/a#1?b=2%3").unwrap(),
        "vscode://vscode-remote/ssh-remote+anclav-work/home/dev/a%231%3Fb%3D2%253"
    );
    assert_eq!(
        build_remote_uri(zed, "anclav-work", "/home/dev/work/café").unwrap(),
        "zed://ssh/anclav-work/home/dev/work/caf%C3%A9"
    );

    for manager in [
        "t3code", "orca", "herdr", "opencode", "claude", "codex", "cmux", "superset",
    ] {
        assert!(build_remote_uri(find_app(manager).unwrap(), "anclav-work", "/home/dev").is_err());
    }
    assert!(build_remote_uri(cursor, "anclav-work;id", "/home/dev").is_err());
}

#[test]
fn detects_installed_bundles_across_system_and_user_roots() {
    let sys = tempfile::tempdir().unwrap();
    let user = tempfile::tempdir().unwrap();
    std::fs::create_dir(sys.path().join("Cursor.app")).unwrap();
    std::fs::create_dir(user.path().join("T3 Code (Beta).app")).unwrap();
    std::fs::create_dir(user.path().join("Herdr.app")).unwrap();
    std::fs::create_dir(sys.path().join("Claude.app")).unwrap();
    std::fs::create_dir(sys.path().join("Codex.app")).unwrap();
    std::fs::create_dir(sys.path().join("cmux.app")).unwrap();
    std::fs::create_dir(user.path().join("Paradev.app")).unwrap();
    std::fs::create_dir(sys.path().join("Antigravity.app")).unwrap();
    std::fs::create_dir(sys.path().join("Windsurf.app")).unwrap();
    std::fs::create_dir(sys.path().join("Kiro.app")).unwrap();
    std::fs::create_dir(sys.path().join("VSCodium.app")).unwrap();
    // A regular file named like a bundle is not an app bundle directory.
    std::fs::write(sys.path().join("Zed.app"), b"not a bundle").unwrap();

    let views = list_in(&cli::CliSearchRoots {
        app_roots: vec![sys.path().to_path_buf(), user.path().to_path_buf()],
        system_bins: Vec::new(),
        home: None,
    });
    let installed: Vec<&str> = views.iter().filter(|v| v.installed).map(|v| v.id).collect();
    assert_eq!(
        installed,
        vec![
            "t3code",
            "herdr",
            "claude",
            "codex",
            "cmux",
            "superset",
            "antigravity",
            "cursor",
            "windsurf",
            "kiro",
            "vscodium",
        ]
    );
    let agy = views.iter().find(|v| v.id == "antigravity").unwrap();
    assert_eq!(agy.kind, ExternalAppKind::Manager);
    assert!(!agy.direct_remote);
    assert!(views.iter().all(|v| v.icon_data_url.is_none()));
    assert!(views.iter().all(|v| !v.cli_available));
}

#[test]
fn distinguishes_antigravity_v2_from_vscode_ide_bundle() {
    let check = |rel_file: Option<&str>, installed: bool, kind: ExternalAppKind, direct: bool| {
        let dir = tempfile::tempdir().unwrap();
        if let Some(rel) = rel_file {
            let path = dir.path().join("Antigravity.app").join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"marker").unwrap();
        }
        let views = list_in(&cli::CliSearchRoots {
            app_roots: vec![dir.path().to_path_buf()],
            system_bins: Vec::new(),
            home: None,
        });
        let agy = views.iter().find(|v| v.id == "antigravity").unwrap();
        assert_eq!(
            (agy.installed, agy.kind, agy.direct_remote),
            (installed, kind, direct)
        );
    };
    check(None, false, ExternalAppKind::Manager, false);
    check(
        Some("Contents/Resources/app.asar"),
        true,
        ExternalAppKind::Manager,
        false,
    );
    check(
        Some("Contents/Resources/app/product.json"),
        true,
        ExternalAppKind::Editor,
        true,
    );
    check(
        Some("Contents/Resources/app/bin/antigravity"),
        true,
        ExternalAppKind::Editor,
        true,
    );
}

#[cfg(unix)]
fn write_exec_script(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
fn write_exec(path: &Path) {
    write_exec_script(path, "#!/bin/sh\nexit 0\n");
}

#[cfg(unix)]
#[test]
fn resolves_cmux_and_herdr_cli_binaries_across_fixed_locations_and_builds_args() {
    let tmp = tempfile::tempdir().unwrap();
    let homebrew = tmp.path().join("homebrew");
    let usr_local = tmp.path().join("usr_local");
    let sys_apps = tmp.path().join("Applications");
    let home = tmp.path().join("home");
    let user_apps = home.join("Applications");
    let roots = cli::CliSearchRoots {
        app_roots: vec![sys_apps.clone(), user_apps.clone()],
        system_bins: vec![homebrew.clone(), usr_local.clone()],
        home: Some(home.clone()),
    };

    // Initially none found.
    assert!(cli::find_cli("cmux", &roots).is_none());
    assert!(cli::find_cli("herdr", &roots).is_none());
    assert!(cli::find_cli("cursor", &roots).is_none());

    // Non-executable file is ignored.
    std::fs::create_dir_all(&homebrew).unwrap();
    std::fs::write(homebrew.join("cmux"), "not executable").unwrap();
    assert!(cli::find_cli("cmux", &roots).is_none());

    // Candidate list includes both lowercase and capitalized bundle paths.
    let cmux_cands = cli::cli_candidates("cmux", &roots);
    assert!(cmux_cands.contains(&user_apps.join("cmux.app/Contents/MacOS/cmux")));
    assert!(cmux_cands.contains(&user_apps.join("Cmux.app/Contents/MacOS/cmux")));

    // Bundle-embedded cmux binary under ~/Applications/cmux.app is found.
    let bundle_cmux = user_apps.join("cmux.app/Contents/MacOS/cmux");
    write_exec(&bundle_cmux);
    assert_eq!(cli::find_cli("cmux", &roots), Some(bundle_cmux));

    // Homebrew binary takes precedence once executable.
    let brew_cmux = homebrew.join("cmux");
    write_exec(&brew_cmux);
    assert_eq!(cli::find_cli("cmux", &roots), Some(brew_cmux));

    // Herdr `hc` found under ~/.herdr/bin/hc and ~/.local/bin/hc.
    let herdr_bin = home.join(".herdr/bin/hc");
    write_exec(&herdr_bin);
    assert_eq!(cli::find_cli("herdr", &roots), Some(herdr_bin));
    let local_hc = home.join(".local/bin/hc");
    write_exec(&local_hc);
    assert_eq!(cli::find_cli("herdr", &roots), Some(local_hc));

    // list_in reports cli_available and installed even without GUI .app bundles.
    let views = list_in(&roots);
    let cmux_view = views.iter().find(|v| v.id == "cmux").unwrap();
    let herdr_view = views.iter().find(|v| v.id == "herdr").unwrap();
    assert!(cmux_view.cli_available && cmux_view.installed);
    assert!(herdr_view.cli_available && herdr_view.installed);

    // Argument arrays and SSH alias validation.
    assert_eq!(
        cli::cli_args("cmux", "anclav-work").unwrap(),
        vec!["ssh", "anclav-work"]
    );
    assert_eq!(
        cli::cli_args("herdr", "anclav-work").unwrap(),
        vec!["machine", "add", "anclav-work"]
    );
    assert!(cli::cli_args("cmux", "anclav-work;rm -rf /").is_err());
    assert!(cli::cli_args("herdr", "").is_err());
    assert!(cli::cli_args("cursor", "anclav-work").is_err());

    // Herdr already-added output tolerance.
    assert!(cli::is_herdr_already_added(
        "Error: machine anclav-work already exists"
    ));
    assert!(cli::is_herdr_already_added("already added"));
    assert!(cli::is_herdr_already_added("Duplicate machine entry"));
    assert!(!cli::is_herdr_already_added("permission denied"));
}

#[test]
fn validate_ssh_alias_rejects_leading_dash_and_flag_injection() {
    assert!(validate_ssh_alias("anclav-work").is_ok());
    assert!(validate_ssh_alias("anclav_1").is_ok());
    for bad in [
        "",
        "-",
        "-v",
        "-oProxyCommand=...",
        "-oProxyCommand=id",
        "-oProxyCommand",
        "--help",
    ] {
        assert!(validate_ssh_alias(bad).is_err(), "expected err for {bad:?}");
    }
    assert!(cli::cli_args("cmux", "-oProxyCommand=...").is_err());
    assert!(cli::cli_args("herdr", "-oProxyCommand").is_err());
}

#[cfg(unix)]
#[test]
fn herdr_cli_handles_exit_statuses_and_kills_hung_child_on_timeout() {
    use std::time::{Duration, Instant};

    let tmp = tempfile::tempdir().unwrap();
    let args = vec!["machine".to_owned(), "add".to_owned(), "anclav-work".to_owned()];

    let ok_bin = tmp.path().join("hc-ok");
    write_exec_script(&ok_bin, "#!/bin/sh\nexit 0\n");
    assert!(cli::run_herdr_with_timeout(&ok_bin, &args, "herdr", Duration::from_secs(2)).is_ok());

    let dup_bin = tmp.path().join("hc-dup");
    write_exec_script(&dup_bin, "#!/bin/sh\necho 'machine already exists' >&2\nexit 1\n");
    assert!(cli::run_herdr_with_timeout(&dup_bin, &args, "herdr", Duration::from_secs(2)).is_ok());

    let fail_bin = tmp.path().join("hc-fail");
    write_exec_script(&fail_bin, "#!/bin/sh\necho 'permission denied' >&2\nexit 1\n");
    let err = cli::run_herdr_with_timeout(&fail_bin, &args, "herdr", Duration::from_secs(2)).unwrap_err();
    assert_eq!(err.code, Code::ExternalApp);

    let chatty_bin = tmp.path().join("hc-chatty");
    write_exec_script(
        &chatty_bin,
        "#!/bin/sh\ndd if=/dev/zero bs=4096 count=40 2>/dev/null\ndd if=/dev/zero bs=4096 count=40 1>&2 2>/dev/null\nexit 0\n",
    );
    assert!(cli::run_herdr_with_timeout(&chatty_bin, &args, "herdr", Duration::from_secs(2)).is_ok());

    let hang_bin = tmp.path().join("hc-hang");
    write_exec_script(&hang_bin, "#!/bin/sh\nexec sleep 30\n");
    let start = Instant::now();
    let err = cli::run_herdr_with_timeout(&hang_bin, &args, "herdr", Duration::from_millis(200)).unwrap_err();
    assert_eq!(err.code, Code::ExternalApp);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "hung hc process was not terminated promptly"
    );

    let cmux_bin = tmp.path().join("cmux");
    write_exec(&cmux_bin);
    assert!(cli::launch_cli("cmux", &cmux_bin, "anclav-work", "cmux").is_ok());
}
