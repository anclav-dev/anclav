use std::fs;
use std::os::unix::fs::symlink;

use anclav_app::{DiscoveredSshHost, SshConfigDiscoverer};

use super::*;

fn setup_ssh(config_text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    fs::create_dir_all(&ssh).unwrap();
    fs::write(ssh.join("config"), config_text).unwrap();
    dir
}

#[test]
fn parses_basic_hosts_and_key_value_syntaxes_without_touching_identity_files() {
    let dir = setup_ssh(
        r"
# Basic server
Host prod-eu
  HostName 203.0.113.10
  User deploy
  Port 2222
  IdentityFile /nonexistent/private/key_that_must_never_be_opened

Host staging
  HostName=198.51.100.7
  User = ops
  Port = 2200

Host direct.example.net
  User ubuntu

Host ipv6-box
  HostName [2001:db8::10]
  User root

Host web-1 web-2
  HostName %h.infra.example.com
",
    );

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    assert_eq!(
        hosts,
        vec![
            DiscoveredSshHost {
                alias: "prod-eu".into(),
                host: "203.0.113.10".into(),
                port: 2222,
                user: Some("deploy".into()),
            },
            DiscoveredSshHost {
                alias: "staging".into(),
                host: "198.51.100.7".into(),
                port: 2200,
                user: Some("ops".into()),
            },
            DiscoveredSshHost {
                alias: "direct.example.net".into(),
                host: "direct.example.net".into(),
                port: 22,
                user: Some("ubuntu".into()),
            },
            DiscoveredSshHost {
                alias: "ipv6-box".into(),
                host: "2001:db8::10".into(),
                port: 22,
                user: Some("root".into()),
            },
            DiscoveredSshHost {
                alias: "web-1".into(),
                host: "web-1.infra.example.com".into(),
                port: 22,
                user: None,
            },
            DiscoveredSshHost {
                alias: "web-2".into(),
                host: "web-2.infra.example.com".into(),
                port: 22,
                user: None,
            },
        ]
    );
}

#[test]
fn applies_first_match_semantics_and_host_star_defaults_only_to_unset_fields() {
    let dir = setup_ssh(
        r"
Host alpha
  HostName 203.0.113.1
  User admin

Host alpha
  HostName 198.51.100.99
  User ignored
  Port 2201

Host beta
  HostName 203.0.113.2

Host * !beta
  Port 2222

Host *
  User fallback
  Port 2299
",
    );

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    assert_eq!(
        hosts,
        vec![
            DiscoveredSshHost {
                alias: "alpha".into(),
                host: "203.0.113.1".into(),
                port: 2201,
                user: Some("admin".into()),
            },
            DiscoveredSshHost {
                alias: "beta".into(),
                host: "203.0.113.2".into(),
                port: 2299,
                user: Some("fallback".into()),
            },
        ]
    );
}

#[test]
fn ignores_match_blocks_cleanly_without_corrupting_adjacent_host_blocks() {
    let dir = setup_ssh(
        r#"
Host before
  HostName 203.0.113.11

Match host before exec "true"
  HostName 198.51.100.99
  User wrong
  Port 9999
  Include config.d/*

Host after
  HostName 203.0.113.12
  User ops
"#,
    );
    let conf_d = dir.path().join(".ssh/config.d");
    fs::create_dir_all(&conf_d).unwrap();
    fs::write(
        conf_d.join("hidden.conf"),
        "Host from-match\n  HostName 203.0.113.99\n",
    )
    .unwrap();

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    assert_eq!(
        hosts,
        vec![
            DiscoveredSshHost {
                alias: "before".into(),
                host: "203.0.113.11".into(),
                port: 22,
                user: None,
            },
            DiscoveredSshHost {
                alias: "after".into(),
                host: "203.0.113.12".into(),
                port: 22,
                user: Some("ops".into()),
            },
        ]
    );
}

#[test]
fn follows_sorted_include_globs_guards_cycles_and_confines_includes_to_ssh_dir() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    let conf_d = ssh.join("config.d");
    fs::create_dir_all(&conf_d).unwrap();
    fs::write(
        dir.path().join("outside.conf"),
        "Host escaped\n  HostName 203.0.113.88\n",
    )
    .unwrap();

    fs::write(
        ssh.join("config"),
        r"
Include config.d/*.conf
Include ~/.ssh/extra.conf
Include ../outside.conf
Include config
",
    )
    .unwrap();
    fs::write(
        conf_d.join("02-b.conf"),
        "Include config.d/01-a.conf\nHost beta\n  HostName 203.0.113.2\n",
    )
    .unwrap();
    fs::write(
        conf_d.join("01-a.conf"),
        "Host alpha\n  HostName 203.0.113.1\nHost *\n  Include config.d/02-b.conf\n",
    )
    .unwrap();
    fs::write(
        conf_d.join(".hidden.conf"),
        "Host hidden\n  HostName 203.0.113.9\n",
    )
    .unwrap();
    fs::write(ssh.join("extra.conf"), "Host gamma\n  HostName 203.0.113.3\n").unwrap();

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    let aliases: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
    assert_eq!(aliases, vec!["alpha", "beta", "gamma"]);
}

#[test]
fn skips_anclav_enclave_aliases_and_managed_ssh_config_file() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    fs::create_dir_all(&ssh).unwrap();

    let managed_by_path = ssh.join("managed.conf");
    fs::write(
        &managed_by_path,
        "Host should-skip-path\n  HostName 203.0.113.40\n",
    )
    .unwrap();
    let managed_by_header = ssh.join("header.conf");
    fs::write(
        &managed_by_header,
        "# Written by Anclav and rewritten when profiles change; edits here are lost.\nHost should-skip-header\n  HostName 203.0.113.41\n",
    )
    .unwrap();

    fs::write(
        ssh.join("config"),
        r"
Include managed.conf
Include header.conf

Host anclav-dev
  HostName 203.0.113.50

Host Enclave-test
  HostName 203.0.113.51

Host real-server
  HostName 203.0.113.52
",
    )
    .unwrap();

    let discoverer = FsSshConfigDiscoverer::new(dir.path(), vec![managed_by_path]);
    let hosts = discoverer.discover().unwrap();
    let aliases: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
    assert_eq!(aliases, vec!["real-server"]);
}

#[test]
fn skips_wildcards_negations_and_loopback_hosts() {
    let dir = setup_ssh(
        r"
Host *
  User default

Host *.corp.example
  User corp

Host app-?
  HostName 203.0.113.1

Host web-[0-9]
  HostName 203.0.113.2

Host !excluded
  HostName 203.0.113.3

Host localhost
  User me

Host 127.0.0.1
  User me

Host ::1
  User me

Host local-tunnel
  HostName 127.0.0.1
  Port 2222

Host local-v6
  HostName [::1]

Host remote-ok
  HostName 203.0.113.20
",
    );

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    let aliases: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
    assert_eq!(aliases, vec!["remote-ok"]);
}

#[test]
fn rejects_oversized_files_and_symlinks_and_enforces_file_limit() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    let conf_d = ssh.join("config.d");
    fs::create_dir_all(&conf_d).unwrap();

    // Oversized file (> 256 KiB) must be rejected.
    let big = conf_d.join("00-huge.conf");
    let mut big_content = String::from("Host huge\n  HostName 203.0.113.90\n# ");
    big_content.push_str(&"a".repeat(MAX_CONFIG_FILE_BYTES + 64));
    fs::write(&big, big_content).unwrap();
    assert!(read_regular_file_bounded(&big).is_none());

    // Symlink must be rejected via O_NOFOLLOW.
    let target = ssh.join("real.txt");
    fs::write(&target, "Host linked\n  HostName 203.0.113.91\n").unwrap();
    let link = conf_d.join("01-link.conf");
    symlink(&target, &link).unwrap();
    assert!(read_regular_file_bounded(&link).is_none());

    // Create 40 valid included files; total files cap (32 including config) limits reads.
    for idx in 2..42 {
        fs::write(
            conf_d.join(format!("{idx:02}.conf")),
            format!("Host srv-{idx:02}\n  HostName 203.0.113.{idx}\n"),
        )
        .unwrap();
    }
    fs::write(ssh.join("config"), "Include config.d/*.conf\n").unwrap();

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    assert!(!hosts.iter().any(|h| h.alias == "huge" || h.alias == "linked"));
    assert_eq!(hosts.len(), MAX_CONFIG_FILES - 1);
}

#[test]
fn handles_invalid_ports_invalid_users_bidi_chars_and_case_insensitive_dedupe() {
    let dir = setup_ssh(
        "Host Prod\n  HostName 203.0.113.1\n  Port 0\n  User BadUser\n\n\
         Host prod\n  HostName 203.0.113.2\n  Port 2222\n\n\
         Host overflow\n  HostName 203.0.113.3\n  Port 99999\n\n\
         Host nonnum\n  HostName 203.0.113.4\n  Port ssh\n\n\
         Host bidi\u{202E}box\n  HostName \u{200F}203.0.113.5\n  User \u{202E}ops\n\n\
         Host *\n  Port 2288\n",
    );

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    assert_eq!(
        hosts,
        vec![
            DiscoveredSshHost {
                alias: "Prod".into(),
                host: "203.0.113.1".into(),
                port: 22,
                user: None,
            },
            DiscoveredSshHost {
                alias: "overflow".into(),
                host: "203.0.113.3".into(),
                port: 22,
                user: None,
            },
            DiscoveredSshHost {
                alias: "nonnum".into(),
                host: "203.0.113.4".into(),
                port: 22,
                user: None,
            },
            DiscoveredSshHost {
                alias: "bidibox".into(),
                host: "203.0.113.5".into(),
                port: 2288,
                user: Some("ops".into()),
            },
        ]
    );
}
