use std::fs;
use std::time::Duration;

use anclav_domain::{IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST};

use super::host::{detect_host_proxy_with, parse_scutil_proxy, parse_vm_stat};
use super::runtime::entitlement_enabled;
use super::*;
use crate::images::{FsImages, ImageManifest};
use crate::settings::FsSettings;

#[test]
fn parses_macos_vm_stat_available_memory() {
    let sample = "\
Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                               10000.
Pages active:                             50000.
Pages inactive:                           20000.
Pages speculative:                         5000.
Pages throttled:                              0.
Pages wired down:                         40000.
Pages purgeable:                          15000.
";
    assert_eq!(
        parse_vm_stat(sample),
        Some((10_000 + 20_000 + 5_000 + 15_000) * 16_384)
    );
}

#[test]
fn tail_lines_bounded_caps_read_and_refuses_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("big.log");
    let mut content = String::new();
    for i in 0..200 {
        let _ = writeln!(content, "line-{i:03} padding-payload");
    }
    fs::write(&file, &content).unwrap();

    let tail = tail_lines_bounded(&file, 5, 512).unwrap();
    assert_eq!(tail.len(), 5);
    assert_eq!(tail[0], "line-195 padding-payload");
    assert_eq!(tail[4], "line-199 padding-payload");

    let link = dir.path().join("link.log");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert_eq!(tail_lines_bounded(&link, 5, 512), None);
}

#[test]
fn latest_vmm_log_picks_newest_regular_file() {
    let dir = tempfile::tempdir().unwrap();
    let r1 = dir.path().join("aaa");
    let r2 = dir.path().join("bbb");
    fs::create_dir_all(&r1).unwrap();
    fs::create_dir_all(&r2).unwrap();
    fs::write(r1.join("vmm.log"), "old\n").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    fs::write(r2.join("vmm.log"), "new\n").unwrap();
    assert_eq!(latest_vmm_log(dir.path()), Some(r2.join("vmm.log")));
}

#[test]
fn scutil_proxy_parser_tracks_depth_and_matches_release_precedence() {
    let sample = "\
<dictionary> {
  ExceptionsList : <array> {
    0 : HTTPSEnable : 1
    1 : HTTPSProxy : decoy.invalid
    2 : HTTPSPort : 9999
  }
  HTTPEnable : 1
  HTTPPort : 8888
  HTTPProxy : 127.0.0.1
  SOCKSEnable : 1
  SOCKSPort : 1080
  SOCKSProxy : ::1
}
";
    // Nested ExceptionsList entries are ignored; SOCKS beats HTTP (matching anclav-release).
    let (raw, shown) = parse_scutil_proxy(sample).unwrap();
    assert_eq!(raw, "socks5://[::1]:1080");
    assert!(shown.contains("[::1]:1080"), "{shown}");

    let http_only = "\
<dictionary> {
  HTTPEnable : 1
  HTTPPort : 8888
  HTTPProxy : 127.0.0.1
}
";
    let (raw, shown) = parse_scutil_proxy(http_only).unwrap();
    assert_eq!(raw, "http://127.0.0.1:8888");
    assert!(shown.contains("127.0.0.1:8888"), "{shown}");
}

#[test]
fn detect_host_proxy_precedence_matches_release_downloader() {
    let env_all = |var: &str| match var {
        "ANCLAV_HOST_PROXY" => Some("socks5h://alice:secret@127.0.0.1:7891".to_owned()),
        "HTTPS_PROXY" => Some("http://127.0.0.1:7890".to_owned()),
        "ALL_PROXY" => Some("socks5://127.0.0.1:1080".to_owned()),
        "HTTP_PROXY" => Some("http://127.0.0.1:8080".to_owned()),
        _ => None,
    };
    let (raw, shown) = detect_host_proxy_with(env_all, || None).unwrap();
    assert_eq!(raw, "socks5h://alice:secret@127.0.0.1:7891");
    assert!(shown.starts_with("ANCLAV_HOST_PROXY="), "{shown}");
    assert!(!shown.contains("secret"), "must redact password: {shown}");

    // ALL_PROXY beats HTTP_PROXY (matching anclav-release).
    let env_all_http = |var: &str| match var {
        "ALL_PROXY" => Some("socks5://127.0.0.1:1080".to_owned()),
        "HTTP_PROXY" => Some("http://127.0.0.1:8080".to_owned()),
        _ => None,
    };
    let (raw, _) = detect_host_proxy_with(env_all_http, || None).unwrap();
    assert_eq!(raw, "socks5://127.0.0.1:1080");
}

#[test]
fn entitlement_parser_accepts_xml_and_der_and_requires_true_boolean() {
    let key = "com.apple.security.hypervisor";
    let xml_compact = "<dict><key>com.apple.security.hypervisor</key>\n\t<true/></dict>";
    let xml_spaced = "<dict><key>com.apple.security.hypervisor</key> <true /></dict>";
    let xml_false = "<dict><key>com.apple.security.hypervisor</key>\n\t<false/></dict>";
    assert!(entitlement_enabled(xml_compact, key));
    assert!(entitlement_enabled(xml_spaced, key));
    assert!(!entitlement_enabled(xml_false, key));
    assert!(!entitlement_enabled("<dict/>", key));

    let der_true = "\
Executable=/path/to/anclav-vmm
[Dict]
\t[Key] com.apple.security.app-sandbox
\t[Value]
\t\t[Bool] false
\t[Key] com.apple.security.hypervisor
\t[Value]
\t\t[Bool] true
";
    let der_false_then_other_true = "\
[Dict]
\t[Key] com.apple.security.hypervisor
\t[Value]
\t\t[Bool] false
\t[Key] com.apple.security.other
\t[Value]
\t\t[Bool] true
";
    let der_prefix_key = "\
[Dict]
\t[Key] com.apple.security.hypervisor.extra
\t[Value]
\t\t[Bool] true
";
    assert!(entitlement_enabled(der_true, key));
    assert!(!entitlement_enabled(der_false_then_other_true, key));
    assert!(!entitlement_enabled(der_prefix_key, key));
}

#[test]
fn bug_report_contains_all_sections_and_redacts_secrets_from_logs() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    let layout = Layout::new(&data);
    fs::create_dir_all(layout.home()).unwrap();
    fs::create_dir_all(layout.runs().join("abcd1234")).unwrap();
    fs::write(
        layout.app_log(),
        "1000 start: Authorization: Bearer sk-ant-secret1234567890 path=/Users/bob/secret ip=203.0.113.55\n",
    )
    .unwrap();
    fs::write(
        layout.runs().join("abcd1234/vmm.log"),
        "PrivateKey = wgsupersecretkey1234567890\nproxy=http://alice:hunter2@198.51.100.7:8080\n",
    )
    .unwrap();

    // Import a valid test guest image.
    let build = tempfile::tempdir().unwrap();
    for f in IMAGE_FILES.into_iter().chain([IMAGE_BROWSER_LAYER]) {
        fs::write(build.path().join(f), f).unwrap();
    }
    let manifest = ImageManifest {
        os: "Debian".into(),
        kernel_release: "6.15.0".into(),
        kernel_format: "raw".into(),
        root_partition: 1,
        base_fs_uuid: "u1".into(),
        base_part_uuid: "u2".into(),
        built_at: "2026-12-10T10:00:00Z".into(),
        packages: 10,
        guest_protocol: Some(7),
        browser_version: Some("v159.0".into()),
    };
    fs::write(
        build.path().join(IMAGE_MANIFEST),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    FsImages::new(layout.clone()).import(build.path()).unwrap();

    // Enable SSH config without creating ssh_config file to verify warn check.
    FsSettings::new(layout.clone())
        .update(|s| s.ssh_config = true)
        .unwrap();

    let vmm_missing = data.join("anclav-vmm");
    let report = build_bug_report(&BugReportInput {
        app_version: "0.2.0",
        build_profile: "debug",
        doctor: DoctorInput {
            layout: &layout,
            vmm_path: &vmm_missing,
            user_home: Some(home.path()),
            expected_guest_protocol: Some(7),
            ssh_include_installed: Some(false),
            secret_store: SecretStoreProbe {
                backend: "macOS Keychain (vault.enc)".into(),
                accessible: true,
                detail: None,
                orphan_count: Some(0),
                removed_orphans: false,
            },
            offline: true,
        },
    });

    assert!(report.contains("=== anclav diagnostic report ==="));
    assert!(report.contains("=== system ==="));
    assert!(report.contains("=== guest image ==="));
    assert!(report.contains("6.15.0"), "kernel version must remain:\n{report}");
    assert!(report.contains("=== doctor checks ==="));
    assert!(report.contains("[ok] Guest image:"));
    assert!(report.contains("[warn] SSH config integration:"));
    assert!(report.contains("=== app.log (last 50 lines) ==="));
    assert!(report.contains("=== latest vmm.log (last 50 lines) ==="));

    for forbidden in [
        "sk-ant-secret1234567890",
        "bob",
        "203.0.113.55",
        "wgsupersecretkey1234567890",
        "alice",
        "hunter2",
        "198.51.100.7",
    ] {
        assert!(!report.contains(forbidden), "leaked {forbidden:?} in:\n{report}");
    }
}

/// Passwords as people paste them into proxy URLs: every character that ends
/// a URL's authority elsewhere, `@` and `%` included, and letters outside ASCII.
/// Each sits between `Ka7` and `Mz4`, so any piece of one left behind shows.
const URL_PASSWORDS: [&str; 13] = [
    "Ka7,Mz4",
    "Ka7'Mz4",
    "Ka7)Mz4",
    "Ka7]Mz4",
    "Ka7\"Mz4",
    "Ka7/Mz4",
    "Ka7?Mz4",
    "Ka7#Mz4",
    "Ka7@Mz4",
    "Ka7%40Mz4",
    "Ka7пароль密码Mz4",
    "Ka7/?#@,)Mz4",
    "Ka7:Mz4",
];

fn leaks(text: &str) -> bool {
    ["carol", "Ka7", "Mz4"].iter().any(|piece| text.contains(piece))
}

#[test]
fn a_password_with_a_space_and_a_host_with_an_underscore_are_redacted_too() {
    for url in [
        "http://carol:Ka7 Mz4@proxy.example:8080",
        "http://carol:Ka7Mz4@_proxy:3128",
        "socks5://carol:Ka7 Mz4 x@10.0.0.2:1080",
    ] {
        assert!(!leaks(&redact_proxy_url(url)), "{url}: {}", redact_proxy_url(url));
        let line = sanitize(&format!("exit failed: HTTPS_PROXY={url} (retrying)"));
        assert!(!leaks(&line), "{url}: {line}");
        assert!(line.ends_with(" (retrying)"), "the rest stays: {line}");
        let quoted = sanitize(&format!("{{\"exit\":\"{url}\",\"next\":\"ok\"}}"));
        assert!(!leaks(&quoted), "{url}: {quoted}");
        assert!(quoted.contains("\"next\":\"ok\""), "{quoted}");
    }
    // A URL without credentials keeps what follows it.
    let plain = sanitize("fetch http://proxy.example:8080 failed for user@example.org");
    assert!(plain.contains("http://proxy.example:8080 failed"), "{plain}");
}

#[test]
fn proxy_passwords_with_any_punctuation_never_reach_doctor_or_bug_report() {
    for pw in URL_PASSWORDS {
        let url = format!("http://carol:{pw}@proxy.example:8080");
        let shown = redact_proxy_url(&url);
        assert_eq!(shown, "http://<redacted>@proxy.example:8080", "{pw:?}");
        let line = sanitize(&format!("exit failed: HTTPS_PROXY={url} (retrying)"));
        assert!(!leaks(&line), "{pw:?}: {line}");
        assert!(
            line.contains("HTTPS_PROXY=http://<redacted>@proxy.example:8080"),
            "{line}"
        );
        let quoted = sanitize(&format!("{{\"exit\":\"socks5://carol:{pw}@10.0.0.2:1080\"}}"));
        assert!(!leaks(&quoted), "{pw:?}: {quoted}");

        // `anclav doctor`'s host proxy line.
        let env = |var: &str| (var == "HTTPS_PROXY").then(|| url.clone());
        let (_, doctor) = detect_host_proxy_with(env, || None).unwrap();
        assert_eq!(
            doctor, "HTTPS_PROXY=http://<redacted>@proxy.example:8080",
            "{pw:?}"
        );
    }

    // The bug report's tails of app.log and vmm.log.
    let home = tempfile::tempdir().unwrap();
    let layout = Layout::new(home.path().join("data"));
    fs::create_dir_all(layout.runs().join("run1")).unwrap();
    let mut lines = String::new();
    for pw in URL_PASSWORDS {
        writeln!(lines, "exit=socks5://carol:{pw}@proxy.example:1080 ok").unwrap();
    }
    fs::write(layout.app_log(), &lines).unwrap();
    fs::write(layout.runs().join("run1/vmm.log"), &lines).unwrap();
    let vmm = layout.home().join("anclav-vmm");
    let report = build_bug_report(&BugReportInput {
        app_version: "0.3.7",
        build_profile: "debug",
        doctor: DoctorInput {
            layout: &layout,
            vmm_path: &vmm,
            user_home: None,
            expected_guest_protocol: None,
            ssh_include_installed: None,
            secret_store: SecretStoreProbe {
                backend: "local keyfile".into(),
                accessible: true,
                detail: None,
                orphan_count: Some(0),
                removed_orphans: false,
            },
            offline: true,
        },
    });
    assert!(!leaks(&report), "{report}");
    assert!(
        report.contains("reachability not checked in bug reports"),
        "{report}"
    );
    let doctor = run_checks(&DoctorInput {
        layout: &layout,
        vmm_path: &vmm,
        user_home: None,
        expected_guest_protocol: None,
        ssh_include_installed: None,
        secret_store: SecretStoreProbe {
            backend: "local keyfile".into(),
            accessible: true,
            detail: None,
            orphan_count: Some(0),
            removed_orphans: false,
        },
        offline: true,
    });
    let network = doctor.checks.iter().find(|c| c.id == "network").unwrap();
    assert!(
        network.summary.ends_with("reachability skipped (offline)"),
        "{}",
        network.summary
    );
    // Unreadable settings are said, never shown as "no entry hop".
    fs::write(layout.home().join("settings.json"), "{").unwrap();
    let doctor = run_checks(&DoctorInput {
        layout: &layout,
        vmm_path: &vmm,
        user_home: None,
        expected_guest_protocol: None,
        ssh_include_installed: None,
        secret_store: SecretStoreProbe {
            backend: "local keyfile".into(),
            accessible: true,
            detail: None,
            orphan_count: Some(0),
            removed_orphans: false,
        },
        offline: true,
    });
    let network = doctor.checks.iter().find(|c| c.id == "network").unwrap();
    assert!(network.summary.contains("cannot be read"), "{}", network.summary);
    let redacted = report
        .matches("exit=socks5://<redacted>@proxy.example:1080 ok")
        .count();
    assert_eq!(redacted, 2 * URL_PASSWORDS.len(), "{report}");
}
