#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::process::Command;

use tempfile::TempDir;

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn sync_creates_only_enabled_launchers_state_and_path_hook_and_cleans_up_when_empty() {
    let root = TempDir::new().unwrap();
    let r = root.path();

    let synced = sync_tools_in(r, &strings(&["xcodebuild", "swift", "xcodebuild"])).unwrap();
    assert_eq!(synced, strings(&["swift", "xcodebuild"]));

    assert_eq!(fs::read_to_string(r.join(HOOK_FILE)).unwrap(), hook_text());
    assert_eq!(
        fs::metadata(r.join(HOOK_FILE)).unwrap().permissions().mode() & 0o777,
        FILE_MODE
    );
    assert_eq!(
        fs::metadata(r.join(LAUNCHERS_DIR)).unwrap().permissions().mode() & 0o777,
        EXEC_MODE
    );
    assert_eq!(
        read_enabled_tools(&r.join(TOOLS_STATE_FILE)),
        strings(&["swift", "xcodebuild"])
    );
    assert_eq!(
        fs::metadata(r.join(TOOLS_STATE_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        FILE_MODE
    );
    assert_eq!(
        fs::metadata(r.join("run/guest-agent"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        TRAVERSE_MODE
    );
    for cli in CLI_LINKS {
        let link = r.join(cli.trim_start_matches('/'));
        assert!(
            fs::read_link(&link)
                .unwrap()
                .file_name()
                .is_some_and(|n| n == AGENT_NAME),
            "expected agent symlink at {cli}"
        );
    }

    for name in ["swift", "xcodebuild"] {
        let launcher = r.join(LAUNCHERS_DIR).join(name);
        assert_eq!(fs::read_to_string(&launcher).unwrap(), launcher_text(name));
        assert_eq!(
            fs::metadata(&launcher).unwrap().permissions().mode() & 0o777,
            EXEC_MODE
        );
    }

    // Live update removes stale launchers and adds newly enabled ones.
    let updated = sync_tools_in(r, &strings(&["blender"])).unwrap();
    assert_eq!(updated, strings(&["blender"]));
    assert!(!r.join(LAUNCHERS_DIR).join("xcodebuild").exists());
    assert!(!r.join(LAUNCHERS_DIR).join("swift").exists());
    assert!(r.join(LAUNCHERS_DIR).join("blender").is_file());
    assert_eq!(
        read_enabled_tools(&r.join(TOOLS_STATE_FILE)),
        strings(&["blender"])
    );

    // Turning everything off removes hook, launchers dir, state file, and agent CLI symlinks.
    let empty = sync_tools_in(r, &[]).unwrap();
    assert!(empty.is_empty());
    assert!(!r.join(HOOK_FILE).exists());
    assert!(!r.join(LAUNCHERS_DIR).exists());
    assert!(!r.join(TOOLS_STATE_FILE).exists());
    for cli in CLI_LINKS {
        assert!(fs::symlink_metadata(r.join(cli.trim_start_matches('/'))).is_err());
    }
    assert!(read_enabled_tools(&r.join(TOOLS_STATE_FILE)).is_empty());
}

#[test]
fn empty_sync_preserves_user_owned_files_and_non_agent_symlinks() {
    let root = TempDir::new().unwrap();
    let r = root.path();
    let bin = r.join("usr/local/bin");
    fs::create_dir_all(&bin).unwrap();
    let custom_file = bin.join("host-build");
    let custom_link = bin.join("host-tools-mcp");
    fs::write(&custom_file, "#!/bin/sh\necho user\n").unwrap();
    symlink("/opt/custom/mcp", &custom_link).unwrap();

    sync_tools_in(r, &[]).unwrap();
    assert!(custom_file.is_file());
    assert_eq!(fs::read_link(&custom_link).unwrap(), Path::new("/opt/custom/mcp"));

    sync_tools_in(r, &strings(&["xcodebuild"])).unwrap();
    assert_eq!(fs::read_to_string(&custom_file).unwrap(), "#!/bin/sh\necho user\n");
    assert_eq!(fs::read_link(&custom_link).unwrap(), Path::new("/opt/custom/mcp"));
}

#[test]
fn invalid_tool_names_are_filtered_out_and_shell_rc_files_are_never_touched() {
    let root = TempDir::new().unwrap();
    let r = root.path();
    fs::create_dir_all(r.join("etc/zsh")).unwrap();
    fs::write(r.join("etc/bash.bashrc"), "# original bashrc\n").unwrap();
    fs::write(r.join("etc/zsh/zshenv"), "# original zshenv\n").unwrap();

    let synced = sync_tools_in(
        r,
        &strings(&[
            "../evil",
            "/usr/bin/sh",
            "a;rm -rf /",
            "-rf",
            "a'b",
            "",
            "clang++",
            "python3.12",
        ]),
    )
    .unwrap();
    assert_eq!(synced, strings(&["clang++", "python3.12"]));
    assert_eq!(fs::read_dir(r.join(LAUNCHERS_DIR)).unwrap().count(), 2);

    // ADR 0030 shell rc patching and apt config are completely gone.
    assert_eq!(
        fs::read_to_string(r.join("etc/bash.bashrc")).unwrap(),
        "# original bashrc\n"
    );
    assert_eq!(
        fs::read_to_string(r.join("etc/zsh/zshenv")).unwrap(),
        "# original zshenv\n"
    );
    assert!(!r.join("etc/apt/apt.conf.d/90keep-changed-config").exists());
}

#[test]
fn unchanged_sync_does_not_rewrite_files() {
    use std::os::unix::fs::MetadataExt;

    let root = TempDir::new().unwrap();
    let r = root.path();
    sync_tools_in(r, &strings(&["xcodebuild"])).unwrap();
    let files = [HOOK_FILE, TOOLS_STATE_FILE, "var/lib/host-tools/bin/xcodebuild"];
    let stamp = |file: &str| {
        let m = fs::metadata(r.join(file)).unwrap();
        (m.ino(), m.mtime(), m.mtime_nsec())
    };
    let before: Vec<_> = files.iter().map(|f| stamp(f)).collect();
    std::thread::sleep(std::time::Duration::from_millis(20));
    sync_tools_in(r, &strings(&["xcodebuild"])).unwrap();
    let after: Vec<_> = files.iter().map(|f| stamp(f)).collect();
    assert_eq!(before, after);
}

#[test]
fn hook_only_appends_launchers_dir_to_end_of_path_once_and_has_no_cnf_handler() {
    let text = hook_text();
    assert!(!text.contains("command_not_found"));
    let script = format!("PATH=/usr/bin:/bin\n{text}\n{text}\necho \"$PATH\"\n");
    let out = Command::new("/bin/sh").arg("-c").arg(script).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout, format!("/usr/bin:/bin:{}\n", launchers_dir().display()));

    // An empty PATH must never gain a leading ':' (which shells treat as '.').
    let empty_script = format!("PATH=\n{text}\necho \"$PATH\"\n");
    let empty_out = Command::new("/bin/sh")
        .arg("-c")
        .arg(empty_script)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(empty_out.stdout).unwrap(),
        format!("{}\n", launchers_dir().display())
    );
}

#[test]
fn read_enabled_tools_handles_missing_and_corrupt_state_files() {
    let root = TempDir::new().unwrap();
    let missing = root.path().join("missing.json");
    assert!(read_enabled_tools(&missing).is_empty());

    let corrupt = root.path().join("corrupt.json");
    fs::write(&corrupt, b"{not json").unwrap();
    assert!(read_enabled_tools(&corrupt).is_empty());

    let filtered = root.path().join("filtered.json");
    fs::write(&filtered, br#"["swift","../bad","xcodebuild"]"#).unwrap();
    assert_eq!(read_enabled_tools(&filtered), strings(&["swift", "xcodebuild"]));
}
