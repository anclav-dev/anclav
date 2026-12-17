#![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

use clap::Parser;

use super::*;
use crate::{Cli, Cmd, server};

fn pin() -> HostKey {
    HostKey {
        kind: "ssh-ed25519".into(),
        fingerprint: "SHA256:pinnedpinnedpinnedpinnedpinnedpinnedpinne".into(),
    }
}

fn ask(given: Option<&str>, tty: bool, typed: &str) -> (Result<()>, String) {
    let mut out = Vec::new();
    let result = confirmed_by_person(&pin(), given, tty, typed.as_bytes(), &mut out);
    (result, String::from_utf8(out).unwrap())
}

#[test]
fn the_host_key_is_shown_with_how_to_compare_it_and_asked_before_anything() {
    let (ok, shown) = ask(None, true, "y\n");
    assert!(ok.is_ok());
    assert!(shown.contains("ssh-ed25519 SHA256:pinned"), "{shown}");
    assert!(
        shown.contains("ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub"),
        "{shown}"
    );
    assert!(shown.ends_with("Is this your server? [y/N] "), "{shown}");
    for no in ["\n", "n\n", "maybe\n", ""] {
        assert!(ask(None, true, no).0.is_err(), "{no:?}");
    }
}

#[test]
fn without_a_terminal_only_the_exact_fingerprint_confirms() {
    assert!(ask(None, false, "y\n").0.is_err(), "a piped y is not the person");
    assert!(ask(Some(&pin().fingerprint), false, "").0.is_ok());
    assert!(ask(Some("SHA256:another"), false, "").0.is_err());
}

#[test]
fn a_host_key_is_compared_with_its_own_file() {
    assert_eq!(
        host_key_file("ecdsa-sha2-nistp256"),
        "/etc/ssh/ssh_host_ecdsa_key.pub"
    );
    assert_eq!(host_key_file("ssh-rsa"), "/etc/ssh/ssh_host_rsa_key.pub");
}

#[test]
fn the_key_to_log_in_with_is_one_key_pair_in_ssh() {
    assert_eq!(key_name(Path::new("id_ed25519")).unwrap().as_str(), "id_ed25519");
    let home = std::env::var_os("HOME").unwrap();
    let in_ssh = Path::new(&home).join(".ssh/work_ed25519.pub");
    assert_eq!(key_name(&in_ssh).unwrap().as_str(), "work_ed25519");
    assert!(key_name(Path::new("/tmp/elsewhere/id_ed25519")).is_err());
}

#[test]
fn check_parses_one_way_to_add_the_key() {
    let cli = Cli::try_parse_from([
        "anclav",
        "server",
        "check",
        "0123456789abcdef",
        "--with-key",
        "id_ed25519",
        "--host-key",
        "SHA256:abc",
    ])
    .unwrap();
    assert!(matches!(
        cli.cmd,
        Cmd::Server(server::ServerCmd::Check { add_key, .. })
            if add_key.with_key.as_deref() == Some(Path::new("id_ed25519"))
            && add_key.host_key.as_deref() == Some("SHA256:abc")
            && !add_key.password
    ));
    assert!(
        Cli::try_parse_from([
            "anclav",
            "server",
            "check",
            "0123456789abcdef",
            "--password",
            "--with-key",
            "id_ed25519",
        ])
        .is_err(),
        "one way only"
    );
}
