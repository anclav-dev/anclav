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
            PathBuf::from("/Users/alice/.rustup"),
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
        .find("(deny file-read* file-write* process-exec file-map-executable")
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
        "/Users/alice/Library",
        "/Users/alice/Library/Keychains/login.keychain-db",
        "/Users/alice/Library/Application Support/Anclav/profiles",
        "/opt/homebrew/var",
        "/opt/homebrew/etc/redis.conf",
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

#[test]
fn narrows_homebrew_subpaths_and_denies_homebrew_state_and_hostname_sysctl() {
    let profile = generate_profile(&sample_config()).unwrap();
    assert!(
        !profile.contains("(subpath \"/opt/homebrew\")"),
        "blanket /opt/homebrew subpath must not be granted"
    );
    for allowed in [
        "/opt/homebrew/bin",
        "/opt/homebrew/lib",
        "/opt/homebrew/include",
        "/opt/homebrew/Cellar",
        "/opt/homebrew/opt",
        "/opt/homebrew/share",
        "/opt/homebrew/Frameworks",
    ] {
        assert!(
            profile.contains(&format!("(subpath \"{allowed}\")")),
            "missing narrow homebrew subpath {allowed}"
        );
    }
    for denied in [
        "/opt/homebrew/var",
        "/opt/homebrew/etc",
        "/usr/local/var",
        "/usr/local/etc",
    ] {
        assert!(
            profile.contains(&format!("(subpath \"{denied}\")")),
            "missing explicit deny for {denied}"
        );
    }
    assert!(
        profile.contains("(deny sysctl-read (sysctl-name \"kern.hostname\") (sysctl-name \"kern.hostid\"))")
    );
}
