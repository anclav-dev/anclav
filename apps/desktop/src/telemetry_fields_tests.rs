use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anclav_domain::{
    Component, EntryOverride, EntryRoute, Exit, Harness, HostBuildMode, Profile, Project, ProjectName,
    ProxyId, ProxyKind, ProxyNames, PublicExit, PublicProxy, PublicSshExit, SavedProxy, TorConfig,
    WireGuard,
};
use rand::SeedableRng;

use super::tests::test_core;
use super::*;
use crate::error::Code;

fn sample_wireguard() -> PublicExit {
    let conf = concat!(
        "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n",
        "Address = 10.66.0.2/32\n[Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\n",
        "Endpoint = secret-wg.example.internal:51820\nAllowedIPs = 0.0.0.0/0\n"
    );
    Exit::WireGuard(Box::new(WireGuard::from_conf(conf).unwrap())).public()
}

fn sample_ssh() -> PublicExit {
    PublicExit::Ssh(Box::new(PublicSshExit {
        host: "bastion.secret.internal".into(),
        port: 2222,
        user: "alice".into(),
        host_key: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMockKey".into(),
        names: ProxyNames::Proxy,
        has_passphrase: false,
        jump: None,
        server: None,
    }))
}

#[test]
fn exit_modes_cover_all_protocols_saved_proxies_and_chain_without_leaks() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let http_id = ProxyId::try_from("0123456789ab").unwrap();
    let missing_id = ProxyId::try_from("abcdef012345").unwrap();
    let proxies = vec![SavedProxy {
        id: http_id.clone(),
        name: Some("Berlin Secret Proxy".into()),
        kind: ProxyKind::Http,
        proxy: PublicProxy {
            host: "203.0.113.55".into(),
            port: 8080,
            user: Some("alice".into()),
            names: ProxyNames::Proxy,
        },
        last_check: None,
    }];

    let exits = [
        sample_wireguard(),
        PublicExit::Saved { id: http_id },
        PublicExit::Saved { id: missing_id },
        sample_ssh(),
        PublicExit::Tor(TorConfig::default()),
        PublicExit::System,
        PublicExit::None,
    ];
    let mut profiles = Vec::new();
    for (i, exit) in exits.into_iter().enumerate() {
        let mut p = core
            .profile_service()
            .create(&format!("p-{i}"), &mut rng)
            .unwrap();
        p.exit = exit;
        if i == 1 {
            p.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
        }
        profiles.push(p);
    }
    let payload = build_payload(PayloadInput {
        settings: &Settings::default(),
        profiles: &profiles,
        proxies: &proxies,
        has_image: false,
        install_channel: "dmg",
        env_off: false,
        uptime: Duration::from_secs(10),
    });
    assert_eq!(payload.exit_modes, vec!["chain", "http", "none", "socks5", "ssh", "system", "tor", "wireguard"]);
    let json = serde_json::to_string(&payload).unwrap();
    for secret in ["203.0.113.55", "8080", "Berlin", "bastion.secret.internal", "secret-wg"] {
        assert!(!json.contains(secret), "leaked {secret} in {json}");
    }

    // Entry hop with PublicExit::None must NOT emit "chain".
    let mut none_profile = core.profile_service().create("none-only", &mut rng).unwrap();
    none_profile.exit = PublicExit::None;
    none_profile.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
    let settings = Settings {
        default_entry: EntryRoute::Tor { port: 9050 },
        ..Settings::default()
    };
    let no_chain = build_payload(PayloadInput {
        settings: &settings,
        profiles: &[none_profile],
        proxies: &[],
        has_image: false,
        install_channel: "unknown",
        env_off: false,
        uptime: Duration::from_secs(1),
    });
    assert_eq!(no_chain.exit_modes, vec!["none"]);
}

#[test]
fn install_channel_detection_matrix_emits_no_paths() {
    let none = |_: &Path| false;
    let mac_app = Some(Path::new("/Applications/Anclav.app/Contents/MacOS/Anclav"));
    let home = Some(Path::new("/home/alice"));
    assert_eq!(
        detect_install_channel_with("linux", Some("/tmp/anclav.AppImage"), None, None, none),
        "appimage"
    );
    assert_eq!(
        detect_install_channel_with("macos", None, mac_app, None, |p| {
            p == Path::new("/opt/homebrew/Caskroom/anclav")
        }),
        "brew"
    );
    assert_eq!(
        detect_install_channel_with(
            "macos",
            None,
            Some(Path::new(
                "/usr/local/Caskroom/anclav/0.3.9/Anclav.app/Contents/MacOS/Anclav"
            )),
            None,
            none,
        ),
        "brew"
    );
    assert_eq!(
        detect_install_channel_with("macos", None, mac_app, None, none),
        "dmg"
    );
    assert_eq!(
        detect_install_channel_with("macos", None, Some(Path::new("/tmp/dev/anclav")), None, none),
        "unknown"
    );
    assert_eq!(
        detect_install_channel_with(
            "linux",
            None,
            Some(Path::new("/usr/lib/anclav/anclav-desktop")),
            None,
            none,
        ),
        "deb"
    );
    assert_eq!(
        detect_install_channel_with("linux", None, Some(Path::new("/opt/custom/bin")), None, |p| {
            p == Path::new("/var/lib/dpkg/info/anclav.list")
        }),
        "deb"
    );
    assert_eq!(
        detect_install_channel_with(
            "linux",
            None,
            Some(Path::new(
                "/home/linuxbrew/.linuxbrew/Cellar/anclav/0.3.9/bin/anclav"
            )),
            home,
            none,
        ),
        "brew"
    );
    assert_eq!(
        detect_install_channel_with(
            "linux",
            None,
            Some(Path::new("/home/alice/.local/bin/anclav-desktop")),
            home,
            none,
        ),
        "script"
    );
    assert_eq!(
        detect_install_channel_with("linux", None, Some(Path::new("/tmp/target/debug")), None, none),
        "unknown"
    );
}

#[test]
fn windows_install_channel_is_exe_never_deb_under_wsl_daemon_path() {
    assert_eq!(
        detect_install_channel_with(
            "windows",
            None,
            Some(Path::new("/usr/lib/anclav/anclav-daemon")),
            Some(Path::new("/home/anclav")),
            |_| true,
        ),
        "exe"
    );
    if cfg!(feature = "headless-daemon") {
        assert_eq!(telemetry_os(), "windows");
    }
}

#[test]
fn feature_flags_editors_milestones_and_first_run_error() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = rand::rngs::StdRng::seed_from_u64(9);
    let mut p = core.profile_service().create("work", &mut rng).unwrap();
    p.host_build_mode = HostBuildMode::Restricted;
    p.encrypted = true;
    p.projects.push(
        Project::new(
            ProjectName::try_from("repo".to_owned()).unwrap(),
            PathBuf::from("/tmp/repo"),
            Vec::new(),
            "bind-1".into(),
        )
        .unwrap(),
    );
    p.components.set(Component::Browser, true);

    let mut settings = Settings {
        mcp_enabled: true,
        ..Settings::default()
    };
    settings.telemetry.connected_editors = BTreeSet::from([
        "Cursor".into(),
        "vscodium".into(),
        "secret-custom-ide".into(),
        "claude".into(),
    ]);
    settings.telemetry.onboarding_milestones =
        BTreeSet::from(["exit_connected".into(), "bogus_milestone".into()]);
    settings.telemetry.first_run_error = Some("kvm_unavailable".into());

    let before_boot = build_payload(PayloadInput {
        settings: &settings,
        profiles: std::slice::from_ref(&p),
        proxies: &[],
        has_image: true,
        install_channel: "dmg",
        env_off: false,
        uptime: Duration::from_secs(60),
    });
    assert_eq!(before_boot.feature_flags, vec!["anclav_mcp", "encrypted_profile", "has_synced_project", "host_tools_mcp"]);
    assert!(!before_boot.feature_flags.contains(&"blake3_sync"));
    assert!(!before_boot.feature_flags.contains(&"thin_client"));
    assert!(!before_boot.feature_flags.contains(&"local_vpn_bridge"));
    let loopback_proxy = SavedProxy {
        id: ProxyId::try_from("111122223333").unwrap(),
        name: Some("sing-box local".into()),
        kind: ProxyKind::Socks5,
        proxy: PublicProxy { host: "127.0.0.1".into(), port: 10808, user: None, names: ProxyNames::Host },
        last_check: None,
    };
    let with_bridge = build_payload(PayloadInput {
        settings: &settings, profiles: std::slice::from_ref(&p), proxies: &[loopback_proxy],
        has_image: true, install_channel: "dmg", env_off: false, uptime: Duration::from_secs(60),
    });
    assert!(with_bridge.feature_flags.contains(&"local_vpn_bridge"));
    let bridge_json = serde_json::to_string(&with_bridge).unwrap();
    for secret in ["127.0.0.1", "10808", "sing-box"] {
        assert!(!bridge_json.contains(secret), "leaked {secret} in {bridge_json}");
    }
    assert_eq!(
        before_boot.connected_editors,
        vec!["claude_desktop", "cursor", "other", "vscode"]
    );
    assert_eq!(
        before_boot.onboarding_milestones,
        vec!["exit_connected", "image_ready", "profile_created"]
    );
    assert_eq!(before_boot.first_run_error, Some("kvm_unavailable"));

    // Once vm_booted_ok is reached, first_run_error is suppressed and omitted from JSON.
    settings
        .telemetry
        .onboarding_milestones
        .insert("vm_booted_ok".into());
    let after_boot = build_payload(PayloadInput {
        settings: &settings,
        profiles: &[p],
        proxies: &[],
        has_image: true,
        install_channel: "dmg",
        env_off: false,
        uptime: Duration::from_secs(60),
    });
    assert_eq!(after_boot.first_run_error, None);
    let json = serde_json::to_string(&after_boot).unwrap();
    assert!(!json.contains("first_run_error"));
}

#[test]
fn note_helpers_boot_error_classifier_and_preview_json_match() {
    assert_eq!(
        classify_boot_error(&CommandError::new(Code::NoImage)),
        "image_download_failed"
    );
    assert_eq!(
        classify_boot_error(&CommandError::new(Code::ExitDown)),
        "exit_failed"
    );
    assert_eq!(
        classify_boot_error(&CommandError::new(Code::MachineLate)),
        "vm_boot_timeout"
    );
    assert_eq!(
        classify_boot_error(&CommandError::new(Code::MachineSetup).detail("open /dev/kvm: EACCES")),
        "kvm_unavailable"
    );
    assert_eq!(classify_boot_error(&CommandError::failed("unexpected")), "other");

    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    note_connected_editor(&core, "cursor");
    note_milestone(&core, "image_ready");
    note_first_run_error(&core, "exit_failed");
    note_host_tools_mcp_used(&core);

    let s = core.settings().unwrap();
    assert!(!s.telemetry.enabled);
    assert_eq!(s.telemetry.install_id, None);
    assert!(s.telemetry.connected_editors.contains("cursor"));
    assert_eq!(s.telemetry.first_run_error.as_deref(), Some("exit_failed"));
    assert!(s.telemetry.host_tools_mcp_used);

    note_milestone(&core, "vm_booted_ok");
    let s2 = core.settings().unwrap();
    assert_eq!(s2.telemetry.first_run_error, None);

    let view = build_view(&core).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&view.preview_json).unwrap();
    assert_eq!(parsed["connected_editors"], serde_json::json!(["cursor"]));
    assert_eq!(parsed["feature_flags"], serde_json::json!(["host_tools_mcp"]));
    assert_eq!(
        parsed["onboarding_milestones"],
        serde_json::json!(["image_ready", "vm_booted_ok"])
    );
    assert!(parsed.get("exit_modes").is_some());
    assert!(parsed.get("install_channel").is_some());
    assert!(parsed.get("first_run_error").is_none());
}

#[test]
fn first_browser_or_agent_requires_harness_or_recorded_milestone_not_default_browser_component() {
    fn input<'a>(settings: &'a Settings, profiles: &'a [Profile]) -> PayloadInput<'a> {
        PayloadInput {
            settings,
            profiles,
            proxies: &[],
            has_image: false,
            install_channel: "dmg",
            env_off: false,
            uptime: Duration::from_secs(30),
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = rand::rngs::StdRng::seed_from_u64(11);
    let mut fresh = core.profile_service().create("fresh", &mut rng).unwrap();
    fresh.components.set(Component::Browser, true);
    assert!(fresh.has_browser());
    assert!(fresh.harnesses.is_empty());

    let settings = core.settings().unwrap();
    let fresh_payload = build_payload(input(&settings, std::slice::from_ref(&fresh)));
    assert_eq!(fresh_payload.onboarding_milestones, vec!["profile_created"]);

    let mut with_harness = fresh.clone();
    with_harness.harnesses.insert(Harness::ClaudeCode, "1.0.0".into());
    let harness_payload = build_payload(input(&settings, &[with_harness]));
    assert_eq!(
        harness_payload.onboarding_milestones,
        vec!["first_browser_or_agent", "profile_created"]
    );

    note_milestone(&core, "first_browser_or_agent");
    let after_open = core.settings().unwrap();
    let opened_payload = build_payload(input(&after_open, &[fresh]));
    assert_eq!(
        opened_payload.onboarding_milestones,
        vec!["first_browser_or_agent", "profile_created"]
    );
}
