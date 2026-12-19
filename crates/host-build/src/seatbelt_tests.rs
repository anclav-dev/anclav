//! Unit tests for Seatbelt SBPL profile generation and path validation.

use super::*;

fn sample_config() -> SeatbeltConfig {
    SeatbeltConfig {
        snapshot_dir: PathBuf::from("/private/tmp/build-1/work/proj"),
        scratch_home: PathBuf::from("/private/tmp/build-1/home"),
        scratch_tmp: PathBuf::from("/private/tmp/build-1/tmp"),
        real_home: PathBuf::from("/Users/alice"),
        anclav_home: Some(PathBuf::from("/Users/alice/Library/Application Support/Anclav")),
        extra_readonly_roots: vec![
            PathBuf::from("/Users/alice/.rustup/toolchains"),
            PathBuf::from("/Users/alice/.cargo/registry"),
        ],
    }
}

#[test]
fn generates_offline_deny_default_profile_with_correct_rule_order() {
    let profile = generate_profile(&sample_config()).unwrap();
    assert!(profile.starts_with("(version 1)\n(deny default)\n(deny network*)\n"));

    let home_deny_pos = profile
        .find("(deny file-read* file-write* (subpath \"/Users/alice\"))")
        .unwrap();
    let meta_allow_pos = profile.find("(allow file-read-metadata").unwrap();
    let sensitive_deny_pos = profile
        .rfind("(deny file-read* file-write* process-exec file-map-executable")
        .unwrap();

    // Metadata allow must follow real_home deny and precede sensitive_denies.
    assert!(home_deny_pos < meta_allow_pos);
    assert!(meta_allow_pos < sensitive_deny_pos);

    for sensitive in [
        "/Users/alice/.ssh",
        "/Users/alice/.cargo/credentials",
        "/Users/alice/.cargo/credentials.toml",
        "/Users/alice/.kube",
        "/Users/alice/.docker",
        "/Users/alice/.netrc",
        "/Users/alice/.npmrc",
        "/Users/alice/.git-credentials",
        "/Users/alice/Library/Keychains",
        "/Users/alice/Library/Application Support/Anclav",
    ] {
        assert!(
            profile.contains(&format!("(subpath \"{sensitive}\")")),
            "missing sensitive deny for {sensitive}"
        );
    }
    assert!(profile.ends_with("(deny network*)\n"));
}

#[test]
fn rejects_sbpl_injection_dot_and_double_slash() {
    for evil in [
        "/tmp/a\" (allow network*) \"b",
        "/tmp/a\\b",
        "/tmp/a\nb",
        "/tmp/a\rb",
        "/tmp/a\0b",
        "/tmp/../etc",
        "/tmp/./work",
        "/tmp//work",
        "relative/path",
    ] {
        let mut cfg = sample_config();
        cfg.snapshot_dir = PathBuf::from(evil);
        assert!(
            matches!(
                generate_profile(&cfg),
                Err(HostBuildError::InvalidSandboxPath { .. })
            ),
            "expected rejection for {evil:?}"
        );
    }
}

#[test]
fn rejects_sensitive_descendants_ancestors_and_case_variants() {
    for bad in [
        "/Users",
        "/USERS",
        "/Users/alice",
        "/Users/ALICE",
        "/Users/alice/.ssh",
        "/Users/alice/.SSH/id_ed25519",
        "/Users/alice/.cargo",
        "/Users/alice/.CARGO/credentials.toml",
        "/Users/alice/.rustup",
        "/Users/alice/.rustup/settings.toml",
        "/Users/alice/Library",
        "/Users/alice/Library/Keychains/login.keychain-db",
        "/Users/alice/Library/Developer",
        "/Users/alice/Library/Developer/Xcode/DerivedData",
        "/Users/alice/Library/Developer/Xcode/UserData/Provisioning Profiles",
        "/Users/alice/Library/Developer/CoreSimulator/Devices",
        "/Users/alice/Library/MobileDevice/Provisioning Profiles",
        "/Users/alice/Library/Application Support/Anclav/profiles",
        "/opt",
        "/opt/homebrew",
        "/opt/homebrew/var",
        "/opt/homebrew/etc/redis.conf",
        "/usr/local",
        "/usr/local/var/postgres",
        "/usr/local/etc",
    ] {
        let mut cfg = sample_config();
        cfg.extra_readonly_roots = vec![PathBuf::from(bad)];
        assert!(
            matches!(
                generate_profile(&cfg),
                Err(HostBuildError::InvalidSandboxPath { .. })
            ),
            "expected sensitive root rejection for {bad}"
        );
    }
}

/// The rule that starts with `header` (up to its closing line).
fn rule<'a>(profile: &'a str, header: &str) -> &'a str {
    let start = profile.find(&format!("({header}\n")).unwrap();
    let len = profile[start..].find("\n)\n").unwrap();
    &profile[start..start + len]
}

#[test]
fn what_the_person_installed_is_neither_read_nor_run_and_hostname_sysctls_are_denied() {
    let profile = generate_profile(&sample_config()).unwrap();
    let reads = rule(&profile, "allow file-read*");
    let runs = rule(&profile, "allow process-exec");
    for installed in ["/opt", "/usr/local", "/Library/Frameworks", "/Applications"] {
        assert!(
            !reads.contains(&format!("\"{installed}")),
            "{installed} readable: {reads}"
        );
        assert!(
            !runs.contains(&format!("\"{installed}")),
            "{installed} runnable: {runs}"
        );
    }
    // `/usr` is readable, so what the person keeps in `/opt` and `/usr/local` is
    // denied after `/usr` by default (before any explicit `extra_readonly_roots`).
    let usr_allow = profile.find("(subpath \"/usr\")").unwrap();
    let default_installed_deny = profile
        .find("(deny file-read* file-write* process-exec file-map-executable")
        .unwrap();
    assert!(default_installed_deny > usr_allow);
    let sensitive_deny = profile
        .rfind("(deny file-read* file-write* process-exec file-map-executable")
        .unwrap();
    assert!(default_installed_deny < sensitive_deny);
    for installed in ["/opt", "/usr/local"] {
        assert!(
            profile[default_installed_deny..sensitive_deny].contains(&format!("(subpath \"{installed}\")")),
            "{installed} denied by default after /usr"
        );
    }
    // Started: shells and the base system's programs, never all of `/usr` or `/System`.
    for system in ["/bin", "/usr/bin", "/usr/sbin", "/usr/libexec"] {
        assert!(runs.contains(&format!("(subpath \"{system}\")")), "{system}");
    }
    for never in [
        "(subpath \"/usr\")",
        "(subpath \"/System\")",
        "(subpath \"/sbin\")",
    ] {
        assert!(!runs.contains(never), "{never} runnable");
    }
    assert!(
        rule(&profile, "allow file-map-executable").contains("(subpath \"/System/Library/Frameworks\")"),
        "frameworks still load"
    );
    assert!(
        profile.contains("(regex #\"^/System/(.+/)?Library/CoreServices/[^/]*Version[^/]*\\.plist$\")"),
        "the system build's files are denied"
    );
    assert!(
        !profile.contains("(allow sysctl-read)"),
        "no blanket sysctl reads"
    );
    let denied = profile.rfind("(deny sysctl-read").unwrap();
    let allowed = profile.find("(allow sysctl-read").unwrap();
    assert!(allowed < denied, "the identifying denies come last");
    for name in [
        "kern.hostname",
        "kern.hostid",
        "hw.model",
        "machdep.cpu.brand_string",
        "kern.boottime",
    ] {
        assert!(
            profile[denied..].contains(&format!("(sysctl-name \"{name}\")")),
            "{name}"
        );
        assert!(
            !profile[allowed..denied].contains(&format!("\"{name}\"")),
            "{name} never allowed"
        );
    }
    assert!(profile.contains("(literal \"/private/etc/localtime\")"));
}

#[test]
fn of_system_only_its_libraries_are_read_and_its_volumes_are_denied_last() {
    let profile = generate_profile(&sample_config()).unwrap();
    for rule_header in ["allow file-read*", "allow file-map-executable"] {
        let allowed = rule(&profile, rule_header);
        for whole in ["/System", "/System/Library"] {
            assert!(
                !allowed.contains(&format!("(subpath \"{whole}\")")),
                "{rule_header}: {allowed}"
            );
        }
        assert!(
            allowed.contains("(subpath \"/System/Library/Frameworks\")"),
            "{rule_header}"
        );
    }
    let denied = profile
        .rfind("(deny file-read* file-write* process-exec file-map-executable")
        .unwrap();
    for gone in [
        "/System/Volumes",
        "/System/Library/Kernels",
        "/System/Library/Caches",
    ] {
        assert!(
            profile[denied..].contains(&format!("(subpath \"{gone}\")")),
            "{gone}"
        );
    }
}

/// Every data-volume folder this Mac firmlinks into the system volume's readable
/// parts (`/usr/share/firmlinks`) is denied after `/usr` is allowed; system
/// firmlinks stay denied last while user-installed roots (`/usr/local`) stay
/// denied by default before explicit `extra_readonly_roots` carve-outs.
#[cfg(target_os = "macos")]
#[test]
fn every_firmlinked_system_folder_is_denied() {
    let Ok(firmlinks) = fs::read_to_string("/usr/share/firmlinks") else {
        return;
    };
    let profile = generate_profile(&sample_config()).unwrap();
    let user_denied = profile
        .find("(deny file-read* file-write* process-exec file-map-executable\n  (subpath \"/opt\")")
        .unwrap();
    let last_denied = profile
        .rfind("(deny file-read* file-write* process-exec file-map-executable")
        .unwrap();
    let paths = firmlinks.lines().filter_map(|line| line.split('\t').next());
    for path in paths.filter(|p| p.starts_with("/System/") || p.starts_with("/usr/")) {
        let needle = format!("(subpath \"{path}\")");
        if USER_INSTALLED_DENIED_SUBPATHS.contains(&path) {
            assert!(
                profile[user_denied..last_denied].contains(&needle),
                "user-installed firmlink {path} must be denied by default"
            );
        } else {
            assert!(
                profile[last_denied..].contains(&needle),
                "firmlinked {path} must be denied last"
            );
        }
    }
}

#[test]
fn other_processes_are_hidden_and_only_the_runs_own_are_visible() {
    let profile = generate_profile(&sample_config()).unwrap();
    let deny = profile.find("(deny process-info*)\n").unwrap();
    let allow = profile
        .find("(allow process-info* (target same-sandbox))")
        .unwrap();
    assert!(deny < allow, "the run's own processes are allowed after the deny");
}

#[test]
fn what_names_the_mac_outside_files_is_denied_after_everything_allowed() {
    let profile = generate_profile(&sample_config()).unwrap();
    let last_allow = profile.rfind("(allow ").unwrap();
    for rule in [
        "(deny iokit-get-properties)",
        "(deny iokit-open)",
        "(deny nvram*)",
        "(deny syscall-unix (syscall-number SYS_gethostuuid))",
        "(deny syscall-unix (syscall-number SYS_getlogin))",
        "(deny syscall-unix (syscall-number SYS_getfsstat SYS_getfsstat64))",
        "(deny syscall-mig (kernel-mig-routine host_kernel_version))",
        "io_registry_entry_get_name io_registry_entry_get_name_in_plane",
        "(deny mach-lookup)",
        "(deny user-preference-read)",
    ] {
        let at = profile.find(rule).expect(rule);
        assert!(at > last_allow, "{rule} must follow every allow");
    }
    assert!(!profile.contains("(allow mach-lookup"));
    assert!(!profile.contains("(allow iokit"));
    assert!(!profile.contains("(allow nvram"));
}

#[test]
fn the_macs_own_firmlinks_under_system_and_usr_are_read_and_odd_lines_left_out() {
    let text = "/Users\tUsers\n/System/Library/NewThing\tSystem/Library/NewThing\n\
                /usr/share/new\tusr/share/new\n/usr/bad\"name\tx\n/usr/../etc\tx\n";
    assert_eq!(
        firmlinked(text),
        vec!["/System/Library/NewThing", "/usr/share/new"]
    );
}

#[test]
fn explicit_homebrew_and_usr_local_roots_carve_out_after_default_deny() {
    let mut cfg = sample_config();
    cfg.extra_readonly_roots = vec![
        PathBuf::from("/opt/homebrew/Cellar/ffmpeg/7.0"),
        PathBuf::from("/usr/local/Cellar/git/2.47"),
    ];
    let profile = generate_profile(&cfg).unwrap();
    let default_deny = profile
        .find("(deny file-read* file-write* process-exec file-map-executable\n  (subpath \"/opt\")")
        .unwrap();
    let sensitive_deny = profile
        .rfind("(deny file-read* file-write* process-exec file-map-executable")
        .unwrap();
    for root in ["/opt/homebrew/Cellar/ffmpeg/7.0", "/usr/local/Cellar/git/2.47"] {
        let needle = format!("(subpath \"{root}\")");
        assert!(
            profile[default_deny..sensitive_deny].contains(&needle),
            "{root} must be carved out after default /opt deny"
        );
    }
    // Service data/configs stay denied last at highest precedence.
    for sensitive in [
        "/opt/homebrew/var",
        "/opt/homebrew/etc",
        "/usr/local/var",
        "/usr/local/etc",
    ] {
        assert!(
            profile[sensitive_deny..].contains(&format!("(subpath \"{sensitive}\")")),
            "{sensitive} must stay denied last"
        );
    }
}
