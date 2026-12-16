use std::fs;
use std::num::NonZeroU16;
use std::path::PathBuf;

use anclav_app::{ServerStore, ServerVault};
use anclav_domain::{
    EntryError, Exit, ExitError, KeyName, MAX_SSH_PRIVATE_KEY_BYTES, PrivateKey, ProxyNames, PublicKey,
    Server, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets, ServerUser, SshExit, SshExitError,
    ssh_host_key_fingerprint,
};
use anclav_store_fs::{Layout, ProgramDirs, Vault};

use super::*;
use crate::core::Core;
use crate::entry::entry_error;
use crate::error::{Code, ErrorKind};
use crate::exits::{ExitInput, exit_from};
use crate::views;

const SAMPLE_HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
const SAMPLE_PRIVATE_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmU=\n-----END OPENSSH PRIVATE KEY-----\n";
const OTHER_PRIVATE_KEY: &str =
    "-----BEGIN OPENSSH PRIVATE KEY-----\nYW5vdGhlci1rZXktcGF5bG9hZA==\n-----END OPENSSH PRIVATE KEY-----\n";
const SAMPLE_PUBLIC_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";

fn test_core(dir: &Path) -> Core {
    let layout = Layout::new(dir);
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    Core::new(layout, vault, PathBuf::new(), PathBuf::new())
}

fn ssh_input(host: &str, port: Option<u16>, user: &str) -> ExitInput {
    ExitInput {
        kind: "ssh".into(),
        host: Some(host.into()),
        port,
        user: Some(user.into()),
        host_key: Some(SAMPLE_HOST_KEY.into()),
        private_key: Some(SAMPLE_PRIVATE_KEY.into()),
        ..ExitInput::default()
    }
}

#[test]
fn ssh_exit_input_builds_valid_exit_and_redacts_debug() {
    let mut input = ssh_input("Jump.Example.COM", Some(2222), "alice");
    input.passphrase = Some("super-secret-pass".into());
    input.names = Some("host".into());

    let formatted = format!("{input:?}");
    assert!(!formatted.contains("BEGIN OPENSSH"), "{formatted}");
    assert!(!formatted.contains("super-secret-pass"), "{formatted}");
    assert!(
        formatted.contains("private_key: Some(\"[redacted]\")"),
        "{formatted}"
    );
    assert!(
        formatted.contains("passphrase: Some(\"[redacted]\")"),
        "{formatted}"
    );

    let empty_secrets = ExitInput {
        kind: "ssh".into(),
        ..ExitInput::default()
    };
    let formatted_none = format!("{empty_secrets:?}");
    assert!(formatted_none.contains("private_key: None"), "{formatted_none}");
    assert!(formatted_none.contains("passphrase: None"), "{formatted_none}");

    let wire: ExitInput = serde_json::from_value(serde_json::json!({
        "kind": "ssh",
        "host": "Jump.Example.COM",
        "port": 2222,
        "user": "alice",
        "hostKey": SAMPLE_HOST_KEY,
        "privateKey": SAMPLE_PRIVATE_KEY,
        "passphrase": "super-secret-pass",
        "clearPassphrase": false,
        "fromServerId": null,
        "names": "host",
    }))
    .unwrap();
    assert_eq!(wire, input);

    let Exit::Ssh(ssh) = exit_from(&input, &Exit::None).unwrap() else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(ssh.host, "jump.example.com");
    assert_eq!(ssh.port, 2222);
    assert_eq!(ssh.user, "alice");
    assert_eq!(ssh.host_key, SAMPLE_HOST_KEY);
    assert_eq!(ssh.names, ProxyNames::Host);
    assert_eq!(ssh.private_key, SAMPLE_PRIVATE_KEY);
    assert_eq!(ssh.passphrase.as_deref(), Some("super-secret-pass"));
}

#[test]
fn empty_private_key_keeps_saved_key_and_passphrase_on_same_endpoint_only() {
    let saved = Exit::Ssh(Box::new(
        SshExit::new(
            "jump.example.com",
            2222,
            "alice",
            SAMPLE_HOST_KEY,
            ProxyNames::Proxy,
            SAMPLE_PRIVATE_KEY.into(),
            Some("keep-me".into()),
        )
        .unwrap(),
    ));

    // Same endpoint (case-insensitive host) without key/passphrase keeps both.
    let mut keep = ssh_input("JUMP.EXAMPLE.COM", Some(2222), "alice");
    keep.private_key = None;
    keep.passphrase = Some(String::new());
    keep.names = Some("host".into());
    let Exit::Ssh(updated) = exit_from(&keep, &saved).unwrap() else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(updated.private_key, SAMPLE_PRIVATE_KEY);
    assert_eq!(updated.passphrase.as_deref(), Some("keep-me"));
    assert_eq!(updated.names, ProxyNames::Host);

    // clearPassphrase clears the saved passphrase while preserving the private key.
    let mut cleared = ssh_input("jump.example.com", Some(2222), "alice");
    cleared.private_key = None;
    cleared.clear_passphrase = true;
    let Exit::Ssh(no_pass) = exit_from(&cleared, &saved).unwrap() else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(no_pass.private_key, SAMPLE_PRIVATE_KEY);
    assert_eq!(no_pass.passphrase, None);

    // Replacing the private key without a passphrase does NOT inherit the old passphrase.
    let mut rotated = ssh_input("jump.example.com", Some(2222), "alice");
    rotated.private_key = Some(OTHER_PRIVATE_KEY.into());
    rotated.passphrase = None;
    let Exit::Ssh(new_key) = exit_from(&rotated, &saved).unwrap() else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(new_key.private_key, OTHER_PRIVATE_KEY);
    assert_eq!(new_key.passphrase, None);

    // Changing host, port, or user without providing a key is rejected.
    for (host, port, user) in [
        ("other.example.com", 2222, "alice"),
        ("jump.example.com", 22, "alice"),
        ("jump.example.com", 2222, "bob"),
    ] {
        let mut changed = ssh_input(host, Some(port), user);
        changed.private_key = None;
        let err = exit_from(&changed, &saved).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Invalid);
        assert_eq!(err.code, Code::SshExit);
        assert_eq!(err.params.get("why").map(String::as_str), Some("privateKey"));
    }
}

#[test]
fn ssh_exit_view_serializes_public_metadata_without_secrets() {
    let ssh = SshExit::new(
        "jump.example.com",
        2222,
        "alice",
        SAMPLE_HOST_KEY,
        ProxyNames::Proxy,
        SAMPLE_PRIVATE_KEY.into(),
        Some("top-secret".into()),
    )
    .unwrap();
    let public = Exit::Ssh(Box::new(ssh)).public();
    let view = views::exit(&public);
    let json = serde_json::to_value(&view).unwrap();
    let serialized = json.to_string();

    assert_eq!(views::exit_kind(&public), "ssh");
    assert_eq!(json["kind"], "ssh");
    assert_eq!(json["endpoint"], "ssh://alice@jump.example.com:2222");
    assert_eq!(json["user"], "alice");
    assert_eq!(json["names"], "proxy");
    assert_eq!(json["ssh"]["host"], "jump.example.com");
    assert_eq!(json["ssh"]["port"], 2222);
    assert_eq!(json["ssh"]["user"], "alice");
    assert_eq!(json["ssh"]["hostKey"], SAMPLE_HOST_KEY);
    assert_eq!(
        json["ssh"]["fingerprint"],
        ssh_host_key_fingerprint(SAMPLE_HOST_KEY).unwrap()
    );
    assert_eq!(json["ssh"]["names"], "proxy");
    assert_eq!(json["ssh"]["hasPassphrase"], true);
    assert!(!serialized.contains("BEGIN OPENSSH"), "{serialized}");
    assert!(!serialized.contains("top-secret"), "{serialized}");
}

#[test]
fn from_server_id_resolves_own_key_and_pinned_host_key_inside_rust() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let home = dir.path().join("home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/id_ed25519"), SAMPLE_PRIVATE_KEY).unwrap();

    let sid = ServerId::try_from("0123456789abcdef").unwrap();
    let server = Server::new(
        sid.clone(),
        ServerName::try_from("jump").unwrap(),
        ServerHost::try_from("jump.example.com").unwrap(),
        NonZeroU16::new(2222).unwrap(),
        ServerUser::try_from("deploy").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    core.servers.save(&server).unwrap();
    let kh = core.servers.known_hosts(&sid);
    fs::write(
        &kh,
        format!("# comment\n[jump.example.com]:2222 {SAMPLE_HOST_KEY}\n"),
    )
    .unwrap();

    let prefill = server_prefill(&core, sid.as_str()).unwrap();
    let prefill_json = serde_json::to_value(&prefill).unwrap();
    assert_eq!(prefill_json["serverId"], "0123456789abcdef");
    assert_eq!(prefill_json["host"], "jump.example.com");
    assert_eq!(prefill_json["port"], 2222);
    assert_eq!(prefill_json["user"], "deploy");
    assert_eq!(prefill_json["hostKey"], SAMPLE_HOST_KEY);
    assert_eq!(
        prefill_json["fingerprint"],
        ssh_host_key_fingerprint(SAMPLE_HOST_KEY).unwrap()
    );
    assert_eq!(prefill_json["keySourceLabel"], "~/.ssh/id_ed25519");
    assert!(!prefill_json.to_string().contains("BEGIN OPENSSH"));

    let input = ExitInput {
        kind: "ssh".into(),
        host: Some("jump.example.com".into()),
        port: Some(2222),
        user: Some("deploy".into()),
        from_server_id: Some(sid.to_string()),
        ..ExitInput::default()
    };
    let Exit::Ssh(resolved) =
        resolve_ssh_exit_with_home(Some(&core), Some(&home), &input, &Exit::None).unwrap()
    else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(resolved.private_key, SAMPLE_PRIVATE_KEY);
    assert_eq!(resolved.host_key, SAMPLE_HOST_KEY);

    // Must not reuse server's pinned host key if the target host changed.
    let mut other_host = input;
    other_host.host = Some("other.example.com".into());
    let err = resolve_ssh_exit_with_home(Some(&core), Some(&home), &other_host, &Exit::None).unwrap_err();
    assert_eq!(err.code, Code::SshExit);
    assert_eq!(err.params.get("why").map(String::as_str), Some("hostKey"));
}

#[test]
fn from_server_id_resolves_keychain_key_without_crossing_ipc() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let sid = ServerId::try_from("fedcba9876543210").unwrap();
    let server = Server::new(
        sid.clone(),
        ServerName::try_from("vault-box").unwrap(),
        ServerHost::try_from("vps.example.com").unwrap(),
        NonZeroU16::new(22).unwrap(),
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Keychain(PublicKey::try_from(SAMPLE_PUBLIC_KEY).unwrap()),
    );
    core.servers.save(&server).unwrap();
    ServerVault::set(
        &*core.vault,
        &sid,
        &ServerSecrets {
            key: Some(PrivateKey(SAMPLE_PRIVATE_KEY.into())),
            ..ServerSecrets::default()
        },
    )
    .unwrap();

    let prefill = server_prefill(&core, sid.as_str()).unwrap();
    assert_eq!(prefill.key_source_label, "Keychain");
    assert_eq!(prefill.host_key, None);
    assert_eq!(prefill.fingerprint, None);

    let input = ExitInput {
        kind: "ssh".into(),
        host: Some("vps.example.com".into()),
        port: Some(22),
        user: Some("anclav".into()),
        host_key: Some(SAMPLE_HOST_KEY.into()),
        from_server_id: Some(sid.to_string()),
        ..ExitInput::default()
    };
    let Exit::Ssh(resolved) = resolve_ssh_exit_with_home(Some(&core), None, &input, &Exit::None).unwrap()
    else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(resolved.private_key, SAMPLE_PRIVATE_KEY);
}

#[test]
fn read_ssh_private_key_file_enforces_size_type_and_format() {
    let dir = tempfile::tempdir().unwrap();
    let valid = dir.path().join("id_ed25519");
    fs::write(&valid, SAMPLE_PRIVATE_KEY).unwrap();
    assert_eq!(read_ssh_private_key_file(&valid).unwrap(), SAMPLE_PRIVATE_KEY);

    let oversized = dir.path().join("huge");
    fs::write(&oversized, vec![b'A'; MAX_SSH_PRIVATE_KEY_BYTES + 1]).unwrap();
    let err = read_ssh_private_key_file(&oversized).unwrap_err();
    assert_eq!(err.code, Code::SshExit);
    assert_eq!(err.params.get("why").map(String::as_str), Some("privateKey"));

    let not_pem = dir.path().join("plain.txt");
    fs::write(&not_pem, "not a key").unwrap();
    let err = read_ssh_private_key_file(&not_pem).unwrap_err();
    assert_eq!(err.code, Code::SshExit);
    assert_eq!(err.params.get("why").map(String::as_str), Some("privateKey"));

    let err = read_ssh_private_key_file(dir.path()).unwrap_err();
    assert_eq!(err.code, Code::SshExit);
    assert_eq!(err.params.get("why").map(String::as_str), Some("privateKey"));
}

#[test]
fn ssh_exit_and_entry_errors_map_to_structured_codes() {
    for (err, why) in [
        (SshExitError::InvalidHost, "host"),
        (SshExitError::InvalidPort, "port"),
        (SshExitError::InvalidUser, "user"),
        (SshExitError::InvalidHostKey, "hostKey"),
        (SshExitError::InvalidPrivateKey, "privateKey"),
        (SshExitError::InvalidPassphrase, "passphrase"),
        (SshExitError::InvalidUrl, "url"),
    ] {
        let cmd = CommandError::from(&ExitError::Ssh(err));
        assert_eq!(cmd.kind, ErrorKind::Invalid);
        assert_eq!(cmd.code, Code::SshExit);
        assert_eq!(cmd.params.get("why").map(String::as_str), Some(why));
    }

    let entry_err = entry_error(&EntryError::IncompatibleWithSshExit);
    assert_eq!(entry_err.code, Code::EntryIncompatible);
    assert_eq!(entry_err.params.get("why").map(String::as_str), Some("sshExit"));
}
