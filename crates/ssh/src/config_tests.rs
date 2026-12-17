use std::os::unix::fs::MetadataExt;

use super::*;

fn include(dir: &Path) -> IncludeLine {
    let entries = HostEntries {
        path: dir.join("Application Support/Anclav/ssh_config"),
    };
    IncludeLine::new(dir.join(".ssh/config"), &entries).unwrap()
}

#[test]
fn the_line_goes_on_top_once_and_comes_out_leaving_the_rest_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let inc = include(dir.path());
    let own = "Host work\n  HostName work.example\n";
    let added = inc.added_to(own);
    assert!(added.starts_with(MARKER), "{added}");
    assert!(added.contains("Include \""), "{added}");
    assert_eq!(inc.added_to(&added), added, "added once");
    assert_eq!(inc.removed_from(&added), own);
    assert_eq!(inc.removed_from(own), own, "nothing of ours: nothing changes");
}

#[test]
fn the_same_entries_are_not_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let entries = HostEntries {
        path: dir.path().join("ssh_config"),
    };
    entries.write(&[]).unwrap();
    let first = fs::metadata(&entries.path).unwrap().ino();
    entries.write(&[]).unwrap();
    assert_eq!(
        fs::metadata(&entries.path).unwrap().ino(),
        first,
        "left as it was"
    );
    fs::write(&entries.path, "stale").unwrap();
    entries.write(&[]).unwrap();
    assert_eq!(
        fs::read_to_string(&entries.path).unwrap(),
        HostEntries::render(&[]).unwrap()
    );
}

#[test]
fn install_and_uninstall_keep_the_persons_config() {
    let dir = tempfile::tempdir().unwrap();
    let inc = include(dir.path());
    assert!(!inc.installed().unwrap());
    inc.install().unwrap();
    assert!(inc.installed().unwrap(), "made the file when there was none");
    let mode = fs::metadata(&inc.config).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, PRIVATE_FILE);
    fs::write(
        &inc.config,
        format!("{}Host a\n", fs::read_to_string(&inc.config).unwrap()),
    )
    .unwrap();
    inc.uninstall().unwrap();
    assert_eq!(fs::read_to_string(&inc.config).unwrap(), "Host a\n");
}

#[test]
fn write_private_tightens_existing_parent_dir_and_rejects_symlink_dir() {
    let dir = tempfile::tempdir().unwrap();
    let ssh_dir = dir.path().join(".ssh");
    fs::create_dir(&ssh_dir).unwrap();
    fs::set_permissions(&ssh_dir, fs::Permissions::from_mode(0o755)).unwrap();

    let cfg = ssh_dir.join("config");
    write_private(&cfg, "Host a\n").unwrap();
    assert_eq!(
        fs::symlink_metadata(&ssh_dir).unwrap().permissions().mode() & 0o777,
        PRIVATE_DIR
    );
    assert_eq!(
        fs::symlink_metadata(&cfg).unwrap().permissions().mode() & 0o777,
        PRIVATE_FILE
    );

    let link_dir = dir.path().join("ssh-link");
    std::os::unix::fs::symlink(&ssh_dir, &link_dir).unwrap();
    assert!(write_private(&link_dir.join("config"), "Host b\n").is_err());

    // Anclav-owned `ssh_config` rejects symlinks.
    let outside = dir.path().join("outside");
    fs::write(&outside, "untouched").unwrap();
    let link_entries = HostEntries {
        path: dir.path().join("ssh_config_link"),
    };
    std::os::unix::fs::symlink(&outside, &link_entries.path).unwrap();
    assert!(link_entries.write(&[]).is_err());
    assert_eq!(fs::read_to_string(&outside).unwrap(), "untouched");
}

#[test]
fn legacy_enclave_includes_are_replaced_while_preserving_user_config() {
    let dir = tempfile::tempdir().unwrap();
    let inc = include(dir.path());
    let user_tail = concat!(
        "Include ~/.orbstack/ssh/config\n",
        "Include ~/.colima/ssh_config\n",
        "\n",
        "Host work\n",
        "  HostName work.example\n",
        "  User alice\n",
    );
    let legacy = format!(
        "# Enclave: profiles as ssh hosts (Settings -> SSH for agent apps)\n\
         Include \"/Users/alice/Library/Application Support/Enclave/ssh_config\"\n\
         \n\
         {user_tail}"
    );
    fs::create_dir_all(inc.config.parent().unwrap()).unwrap();
    fs::write(&inc.config, &legacy).unwrap();

    assert!(
        !inc.installed().unwrap(),
        "legacy Enclave include must not report as installed"
    );

    inc.install().unwrap();
    assert!(inc.installed().unwrap());
    let mode = fs::metadata(&inc.config).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, PRIVATE_FILE);

    let migrated = fs::read_to_string(&inc.config).unwrap();
    assert_eq!(migrated, format!("{MARKER}\n{}\n\n{user_tail}", inc.line()));
    assert!(!migrated.contains("Enclave"), "{migrated}");
    assert!(migrated.contains("Include ~/.orbstack/ssh/config"));
    assert!(migrated.contains("Include ~/.colima/ssh_config"));
    assert!(migrated.contains("Host work\n  HostName work.example\n  User alice\n"));

    // Idempotent second install does not rewrite the file.
    let ino = fs::metadata(&inc.config).unwrap().ino();
    inc.install().unwrap();
    assert_eq!(fs::metadata(&inc.config).unwrap().ino(), ino);

    // Uninstall removes Anclav and leaves user config intact.
    inc.uninstall().unwrap();
    assert_eq!(fs::read_to_string(&inc.config).unwrap(), user_tail);
}

#[test]
fn uninstall_strips_legacy_blocks_even_when_anclav_line_is_absent() {
    let dir = tempfile::tempdir().unwrap();
    let inc = include(dir.path());
    let user_before = "Include ~/.orbstack/ssh/config\n\n";
    let user_after = "Host prod\n  HostName prod.example\n";
    let legacy = format!(
        "{user_before}\
         # Enclave: profiles as ssh hosts\n\
         Include /Users/bob/Library/Application Support/Enclave/ssh_config\n\
         \n\
         {user_after}"
    );
    fs::create_dir_all(inc.config.parent().unwrap()).unwrap();
    fs::write(&inc.config, &legacy).unwrap();

    inc.uninstall().unwrap();
    assert_eq!(
        fs::read_to_string(&inc.config).unwrap(),
        format!("{user_before}{user_after}")
    );
}

#[test]
fn unrelated_enclave_user_comments_are_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let inc = include(dir.path());
    let user_cfg = concat!(
        "# Enclave: AWS Nitro bastion hosts\n",
        "Host nitro-bastion\n",
        "  HostName 10.20.30.40\n",
        "\n",
        "# Custom: personal note\n",
        "Host notes\n",
        "  HostName notes.example\n",
    );
    fs::create_dir_all(inc.config.parent().unwrap()).unwrap();
    fs::write(&inc.config, user_cfg).unwrap();

    inc.install().unwrap();
    let installed = fs::read_to_string(&inc.config).unwrap();
    assert_eq!(installed, format!("{MARKER}\n{}\n\n{user_cfg}", inc.line()));

    inc.uninstall().unwrap();
    assert_eq!(fs::read_to_string(&inc.config).unwrap(), user_cfg);
}

#[test]
fn previous_anclav_marker_upgrades_and_uninstalls_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let inc = include(dir.path());
    assert!(MARKER.starts_with("# anclav:"));
    assert!(MARKER.contains("Settings → Integrations"));
    for prev in PREVIOUS_MARKERS {
        let old = format!("{prev}\n{}\n\nHost work\n", inc.line());
        assert_eq!(
            inc.added_to(&old),
            format!("{MARKER}\n{}\n\nHost work\n", inc.line())
        );
        assert_eq!(inc.removed_from(&old), "Host work\n");
    }
}

#[test]
fn the_entries_tell_which_programs_their_proxy_commands_run() {
    let dir = tempfile::tempdir().unwrap();
    let entries = HostEntries {
        path: dir.path().join("ssh_config"),
    };
    assert!(entries.proxy_programs().unwrap().is_empty(), "no file");
    let text = format!(
        "{ENTRIES_HEADER}\nHost anclav-a\n  ProxyCommand /usr/bin/anclav proxy /r/a --profile a\n\
         Host anclav-b\n  ProxyCommand '/tmp/.mount_x/it'\\''s 100%%/anclav' proxy '/r/b' --profile b\n"
    );
    fs::write(&entries.path, text).unwrap();
    assert_eq!(
        entries.proxy_programs().unwrap(),
        [
            PathBuf::from("/usr/bin/anclav"),
            PathBuf::from("/tmp/.mount_x/it's 100%/anclav")
        ]
    );
}
