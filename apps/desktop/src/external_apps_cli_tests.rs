use super::cli;

#[cfg(unix)]
fn write_exec(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn folder_uri_and_open_uri_args_normalize_vscode_remote_uris() {
    for (input, expected) in [
        (
            "cursor://vscode-remote/ssh-remote+anclav-p1/home/dev",
            "vscode-remote://ssh-remote+anclav-p1/home/dev",
        ),
        (
            "vscodium://vscode-remote/ssh-remote+anclav-p1/home/dev",
            "vscode-remote://ssh-remote+anclav-p1/home/dev",
        ),
        (
            "vscode://vscode-remote/ssh-remote+anclav-p1/home/dev/my%20app",
            "vscode-remote://ssh-remote+anclav-p1/home/dev/my%20app",
        ),
        (
            "vscode-remote://ssh-remote+anclav-p1/home/dev",
            "vscode-remote://ssh-remote+anclav-p1/home/dev",
        ),
        ("zed://ssh/anclav-p1/home/dev", "zed://ssh/anclav-p1/home/dev"),
    ] {
        assert_eq!(cli::folder_uri(input), expected);
    }
    assert_eq!(
        cli::open_uri_args("vscodium://vscode-remote/ssh-remote+anclav-p1/home/dev"),
        vec!["--folder-uri", "vscode-remote://ssh-remote+anclav-p1/home/dev"]
    );
    assert_eq!(
        cli::open_uri_args("vscode-remote://ssh-remote+anclav-p1/home/dev"),
        vec!["--folder-uri", "vscode-remote://ssh-remote+anclav-p1/home/dev"]
    );
    assert_eq!(
        cli::open_uri_args("zed://ssh/anclav-p1/home/dev"),
        vec!["zed://ssh/anclav-p1/home/dev"]
    );
}

#[cfg(unix)]
#[test]
fn resolves_macos_bundle_cli_for_vscode_family_editors() {
    let cases = [
        ("vscodium", "Contents/Resources/app/bin/codium"),
        ("vscode", "Contents/Resources/app/bin/code"),
        ("cursor", "Contents/Resources/app/bin/cursor"),
        ("windsurf", "Contents/Resources/app/bin/windsurf"),
        ("kiro", "Contents/Resources/app/bin/kiro"),
        ("antigravity", "Contents/Resources/app/bin/antigravity"),
    ];
    for (id, rel) in cases {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = tmp.path().join("Editor.app");
        let bin = bundle.join(rel);
        assert!(cli::macos_bundle_cli(id, &bundle).is_none(), "missing id={id}");
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, "not executable").unwrap();
        assert!(cli::macos_bundle_cli(id, &bundle).is_none(), "non-exec id={id}");
        write_exec(&bin);
        assert_eq!(cli::macos_bundle_cli(id, &bundle), Some(bin), "id={id}");
    }
    let tmp = tempfile::tempdir().unwrap();
    assert!(cli::macos_bundle_cli("zed", tmp.path()).is_none());
    assert!(cli::macos_bundle_cli("claude", tmp.path()).is_none());
}
