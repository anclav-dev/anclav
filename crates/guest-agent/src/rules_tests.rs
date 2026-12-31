use super::*;

#[test]
fn only_a_missing_opener_or_an_agents_link_is_replaced() {
    let exe = Path::new("/run/guest-agent/system/guest-agent");
    let link = |to: &str| AtOpener::Link(PathBuf::from(to));
    assert!(replace_opener(&AtOpener::Nothing, exe));
    assert!(replace_opener(&link("/usr/sbin/guest-agent"), exe));
    assert!(!replace_opener(&link("/run/guest-agent/system/guest-agent"), exe));
    assert!(!replace_opener(&link("/usr/bin/firefox"), exe));
    assert!(!replace_opener(&AtOpener::Other, exe));
    assert!(is_agent_link(&link("/run/guest-agent/system/guest-agent")));
    assert!(is_agent_link(&link("/usr/sbin/guest-agent")));
    assert!(!is_agent_link(&link("/usr/bin/firefox")));
    assert!(!is_agent_link(&AtOpener::Nothing));
    assert!(!is_agent_link(&AtOpener::Other));
}

#[test]
fn links_an_earlier_image_left_go_and_todays_and_the_persons_stay() {
    let stale = |link: &str, to: &str| stale_link(Path::new(link), Path::new(to));
    for shim in ["xcrun", "xcodebuild", "swift", "codesign", "open"] {
        assert!(stale(&format!("{LINK_DIR}/{shim}"), HOST_BUILD_CLI), "{shim}");
    }
    assert!(
        stale("/usr/local/bin/x", "host-build"),
        "a relative link to the forwarder"
    );
    assert!(stale("/usr/local/bin/old", "/usr/sbin/guest-agent"));
    assert!(stale("/usr/local/bin/old", "/run/guest-agent/system/guest-agent"));
    for ours in OPENERS.into_iter().chain([HOST_BUILD_CLI, TOOLS_MCP_CLI]) {
        assert!(!stale(ours, "/run/guest-agent/system/guest-agent"), "{ours}");
    }
    assert!(!stale("/usr/local/bin/node", "/opt/node/bin/node"));
    assert!(
        !stale("/usr/local/bin/hb", "/opt/x/host-build"),
        "someone else's program"
    );
}

#[test]
fn only_its_own_name_starts_the_agent() {
    for name in [
        "/run/guest-agent/system/guest-agent",
        "/usr/sbin/guest-agent",
        "guest-agent",
    ] {
        assert!(starts_agent(name), "{name}");
    }
    for name in [
        "/usr/local/bin/xcrun",
        "open",
        "",
        "/x/guest-agent.bin",
        "/x/guest-agent-2",
    ] {
        assert!(!starts_agent(name), "{name}");
    }
}

#[test]
fn the_layer_the_initrd_mounts_is_where_the_agent_settles_the_disk_from() {
    let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image");
    let hook =
        std::fs::read_to_string(image.join("rootfs/etc/initramfs-tools/scripts/local-bottom/system-layer"))
            .unwrap();
    assert!(hook.contains(&format!("\nLAYER={SYSTEM_LAYER_DIR}\n")));
    let unit = std::fs::read_to_string(image.join("system/units/guest-agent.service")).unwrap();
    assert!(unit.contains(&format!("\nExecStart={SYSTEM_LAYER_DIR}/guest-agent\n")));
    // Every unit the layer brings was on the disks of earlier images, and goes.
    for unit in std::fs::read_dir(image.join("system/units")).unwrap() {
        let name = unit.unwrap().file_name().to_string_lossy().into_owned();
        let on_disk = format!("/etc/systemd/system/{name}");
        assert!(OLD_SYSTEM_FILES.contains(&on_disk.as_str()), "{on_disk}");
    }
}

#[test]
fn the_old_sources_list_goes_only_while_both_lists_are_the_images() {
    let old = Some(OLD_SOURCES_LIST_TEXT);
    let ours = Some(SOURCES_TEXT);
    assert!(SOURCES_TEXT.contains("URIs: http://deb.debian.org/debian\n"));
    assert!(drop_old_sources_list(old, ours));
    assert!(!drop_old_sources_list(None, ours));
    assert!(!drop_old_sources_list(old, None), "the person's only list stays");
    let edited = format!("{OLD_SOURCES_LIST_TEXT}deb http://deb.debian.org/debian trixie contrib\n");
    assert!(!drop_old_sources_list(Some(&edited), ours));
    let theirs = SOURCES_TEXT.replace("main", "main contrib");
    assert!(!drop_old_sources_list(old, Some(&theirs)));
}

#[test]
fn the_login_banner_goes_only_while_it_is_debians_own() {
    // The sizes of Debian's two files (the machine test reads the real one).
    assert_eq!((MOTD_TEXT.len(), UNAME_BANNER_TEXT.len()), (286, 23));
    let both = banner_steps(Some(MOTD_TEXT), Some(UNAME_BANNER_TEXT));
    assert_eq!(
        both,
        BannerSteps {
            empty_motd: true,
            remove_uname: true
        }
    );
    let none = BannerSteps {
        empty_motd: false,
        remove_uname: false,
    };
    assert_eq!(banner_steps(None, None), none, "nothing there, nothing to do");
    assert_eq!(banner_steps(Some(""), Some("")), none, "already gone");
    let edited = format!("{MOTD_TEXT}Mine.\n");
    assert_eq!(banner_steps(Some(&edited), Some("#!/bin/sh\nuname -a\n")), none);
    for text in [SSHD_LOGIN_FILE, SSHD_LOGIN_TEXT] {
        let lower = text.to_lowercase();
        assert!(!lower.contains("anclav") && !lower.contains("enclave"));
    }
    assert!(SSHD_LOGIN_TEXT.contains("PrintMotd no\n"));
    assert!(SSHD_LOGIN_TEXT.contains(&format!("ForceCommand {SESSION_SHELL}\n")));
}

#[test]
fn update_fstab_preserves_proc_hidepid_and_updates_root_uuid() {
    let existing = "UUID=old / ext4 errors=remount-ro,discard 0 1\n\
        proc /proc proc defaults,hidepid=invisible,gid=proc 0 0\n";
    let updated = update_fstab(existing, "UUID=new / ext4 errors=remount-ro,discard 0 1");
    assert_eq!(
        updated,
        "UUID=new / ext4 errors=remount-ro,discard 0 1\n\
         proc /proc proc defaults,hidepid=invisible,gid=proc 0 0\n"
    );
    assert_eq!(
        update_fstab("", "UUID=new / ext4 errors=remount-ro,discard 0 1"),
        "UUID=new / ext4 errors=remount-ro,discard 0 1\n"
    );
}

#[test]
fn locales_are_found_in_locale_a_spelling() {
    let listed = "C\nC.utf8\nPOSIX\nde_DE.utf8\n";
    assert!(locale_available("de_DE.UTF-8", listed));
    assert!(locale_available("C.UTF-8", listed));
    assert!(!locale_available("en_US.UTF-8", listed));
}

#[test]
fn a_half_done_rename_is_finished() {
    assert_eq!(user_steps(None, None, "dev"), [UserStep::Create]);
    assert_eq!(
        user_steps(Some("old"), Some("old"), "dev"),
        [
            UserStep::RenameUser { from: "old".into() },
            UserStep::RenameGroup { from: "old".into() }
        ]
    );
    // usermod worked, groupmod did not.
    assert_eq!(
        user_steps(Some("dev"), Some("old"), "dev"),
        [UserStep::RenameGroup { from: "old".into() }]
    );
    assert!(user_steps(Some("dev"), Some("dev"), "dev").is_empty());
}

#[test]
fn a_new_machine_id_makes_new_host_ids() {
    let (a, b) = ("a".repeat(32), "b".repeat(32));
    // First provisioning: nothing made yet.
    assert!(ids_stale(None, "", &a));
    assert!(!ids_stale(Some(&a), &a, &a));
    assert!(ids_stale(Some(&a), &a, &b));
    // Interrupted after the machine-id was written: the mark still says `a`.
    assert!(ids_stale(Some(&a), &b, &b));
    // Made before marks existed: they belong to the machine-id on disk.
    assert!(!ids_stale(None, &a, &a));
    assert!(ids_stale(Some(""), &a, &b));
}

#[test]
fn each_place_gets_the_session_variables_in_its_own_form() {
    let vars = [
        EnvVar::new("DISABLE_TELEMETRY", "1").unwrap(),
        EnvVar::new("DO_NOT_TRACK", "1").unwrap(),
    ];
    let [profile, sshd, systemd, sudo] = session_files(&vars);
    assert_eq!(
        profile.content,
        "export DISABLE_TELEMETRY=1\nexport DO_NOT_TRACK=1\n"
    );
    assert_eq!(sshd.content, "SetEnv DISABLE_TELEMETRY=1 DO_NOT_TRACK=1\n");
    assert_eq!(sshd.mode, Some(SSHD_FILE_MODE));
    assert_eq!(systemd.content, "DISABLE_TELEMETRY=1\nDO_NOT_TRACK=1\n");
    assert_eq!(
        sudo.content,
        "Defaults env_keep += \"DISABLE_TELEMETRY DO_NOT_TRACK\"\n"
    );
    assert_eq!(sudo.mode, Some(SUDOERS_MODE));
    assert!(
        !sudo.path.rsplit('/').next().unwrap().contains('.'),
        "sudo would skip it"
    );
    for f in session_files(&vars) {
        for word in ["anclav", "enclave", "telemetry"] {
            assert!(!f.path.contains(word) && !f.content.contains('#'), "{}", f.path);
        }
    }
}
