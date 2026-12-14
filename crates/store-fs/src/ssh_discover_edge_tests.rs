//! Regression tests for SSH discovery hardening and OpenSSH edge-case semantics.

use std::fs;

use anclav_app::DiscoveredSshHost;

use super::parse::{MAX_EXPANDED_HOST_BYTES, expand_hostname_tokens};
use super::*;

#[test]
fn conditional_include_inside_host_block_never_leaks_to_other_hosts() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    fs::create_dir_all(&ssh).unwrap();

    fs::write(
        ssh.join("prod-eu.conf"),
        "HostName 203.0.113.10\nPort 2222\nUser deploy\n\nHost *\n  Port 2299\n\nHost staging\n  HostName 198.51.100.99\n",
    )
    .unwrap();
    fs::write(
        ssh.join("eu-group.conf"),
        "Host app.eu\n  HostName 203.0.113.20\n\nHost app.us\n  HostName 203.0.113.21\n",
    )
    .unwrap();
    fs::write(
        ssh.join("config"),
        r"
Host prod-eu
  Include prod-eu.conf

Host staging
  User ops

Host *.eu
  Include eu-group.conf
",
    )
    .unwrap();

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
                host: "staging".into(),
                port: 22,
                user: Some("ops".into()),
            },
            DiscoveredSshHost {
                alias: "app.eu".into(),
                host: "203.0.113.20".into(),
                port: 22,
                user: None,
            },
        ]
    );
}

#[test]
fn skips_same_line_negated_host_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    fs::create_dir_all(&ssh).unwrap();
    fs::write(
        ssh.join("config"),
        r"
Host foo !foo
  HostName 203.0.113.1

Host !* bar
  HostName 203.0.113.2

Host keep drop !drop
  HostName 203.0.113.3
",
    )
    .unwrap();

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    let aliases: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
    assert_eq!(aliases, vec!["keep"]);
}

#[test]
fn blocks_ipv4_mapped_ipv6_loopback_and_dot_localhost_variants() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    fs::create_dir_all(&ssh).unwrap();
    fs::write(
        ssh.join("config"),
        r"
Host mapped-lo
  HostName ::ffff:127.0.0.1

Host mapped-lo-bracket
  HostName [::ffff:127.0.0.1]

Host mapped-unspec
  HostName ::ffff:0.0.0.0

Host dot-local
  HostName localhost.

Host sub-local
  HostName foo.localhost

Host sub-local-dot
  HostName bar.localhost.

Host foo.localhost
  HostName 203.0.113.55

Host valid-remote
  HostName my-localhost.example.com
",
    )
    .unwrap();

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    assert_eq!(
        hosts,
        vec![DiscoveredSshHost {
            alias: "valid-remote".into(),
            host: "my-localhost.example.com".into(),
            port: 22,
            user: None,
        }]
    );
}

#[test]
fn caps_hostname_token_expansion_and_rejects_oversized_expanded_host() {
    let alias = "a".repeat(32);
    let huge_template = "%h".repeat(1000);
    let expanded = expand_hostname_tokens(&huge_template, &alias);
    assert!(expanded.len() > MAX_EXPANDED_HOST_BYTES);
    assert!(expanded.len() <= MAX_EXPANDED_HOST_BYTES + alias.len());

    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    fs::create_dir_all(&ssh).unwrap();
    fs::write(
        ssh.join("config"),
        format!("Host {alias}\n  HostName {huge_template}\n\nHost ok\n  HostName 203.0.113.9\n"),
    )
    .unwrap();

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    let aliases: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
    assert_eq!(aliases, vec!["ok"]);
}

#[test]
fn deduplicates_hardlinked_include_files_without_counting_twice() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join(".ssh");
    let conf_d = ssh.join("config.d");
    fs::create_dir_all(&conf_d).unwrap();

    let first = conf_d.join("01-real.conf");
    fs::write(&first, "Host srv-one\n  HostName 203.0.113.30\n").unwrap();
    fs::hard_link(&first, conf_d.join("02-hardlink.conf")).unwrap();
    fs::write(
        ssh.join("config"),
        "Include config.d/*.conf\nInclude config.d/01-real.conf\n",
    )
    .unwrap();

    let hosts = discover_ssh_hosts(dir.path(), &[]);
    assert_eq!(
        hosts,
        vec![DiscoveredSshHost {
            alias: "srv-one".into(),
            host: "203.0.113.30".into(),
            port: 22,
            user: None,
        }]
    );
}
