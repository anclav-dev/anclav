use super::*;

#[test]
fn jump_secrets_round_trip_and_old_readers_cannot_dial_directly() {
    let mut target = mk_ssh("private.internal", 22, "target", Some("target-pass"));
    target.jump = Some(Box::new(
        SshJumpHost::new(
            "jump.example.com",
            22,
            "bob",
            SAMPLE_ED25519,
            SAMPLE_PRIVATE_KEY.into(),
            Some("jump-pass".into()),
        )
        .unwrap(),
    ));
    let exit = Exit::Ssh(Box::new(target));
    let (public, mut secrets) = exit.split();
    let json = serde_json::to_string(&public).unwrap();
    assert!(!json.contains("fakeSecret"));
    assert!(!json.contains("-pass"));
    assert!(!format!("{exit:?}").contains("jump-pass"));
    let wire = serde_json::to_value(&exit).unwrap();
    assert_eq!(wire["host"]["jump"]["host"], "jump.example.com");
    assert_eq!(serde_json::from_value::<Exit>(wire).unwrap(), exit);
    let restored: PublicExit = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.join(secrets.clone()).unwrap(), exit);
    secrets.ssh_jump_passphrase = None;
    assert!(public.clone().join(secrets.clone()).is_err());
    secrets.ssh_jump_private_key = None;
    assert!(public.join(secrets).is_err());
}

#[test]
fn jump_rejects_chains_and_saved_server_routes() {
    let mut target = sample_ssh(None);
    target.jump = Some(Box::new(
        SshJumpHost::new(
            "jump.example.com",
            22,
            "bob",
            SAMPLE_ED25519,
            SAMPLE_PRIVATE_KEY.into(),
            None,
        )
        .unwrap(),
    ));
    for forbidden in ["jump", "server", "names"] {
        let mut wire = serde_json::to_value(&target).unwrap();
        wire["host"]["jump"][forbidden] = serde_json::json!({});
        assert!(serde_json::from_value::<SshExit>(wire).is_err());
    }
    target.server = Some(ServerId::try_from("0123456789abcdef").unwrap());
    assert_eq!(target.validate(), Err(SshExitError::InvalidJump));
}

#[test]
fn jump_normalizes_host_host_key_and_empty_passphrase_on_deserialize_and_split() {
    let raw_jump = serde_json::json!({
        "host": "Jump.Example.COM",
        "port": 2222,
        "user": "bob",
        "host_key": format!("  {SAMPLE_ED25519}  root@bastion extra  "),
        "private_key": SAMPLE_PRIVATE_KEY,
        "passphrase": "",
    });
    let jump: SshJumpHost = serde_json::from_value(raw_jump.clone()).unwrap();
    assert_eq!(jump.host, "jump.example.com");
    assert_eq!(jump.host_key, SAMPLE_ED25519);
    assert_eq!(jump.passphrase, None);

    let raw_exit = serde_json::json!({
        "host": { "target": "Private.Internal", "jump": raw_jump },
        "port": 22,
        "user": "target",
        "host_key": format!("{SAMPLE_ED25519} target@host"),
        "private_key": SAMPLE_PRIVATE_KEY,
        "passphrase": "",
    });
    let exit: SshExit = serde_json::from_value(raw_exit).unwrap();
    let parsed_jump = exit.jump.as_deref().unwrap();
    assert_eq!(parsed_jump.host, "jump.example.com");
    assert_eq!(parsed_jump.host_key, SAMPLE_ED25519);
    assert_eq!(parsed_jump.passphrase, None);

    let raw_pub = serde_json::json!({
        "kind": "ssh",
        "host": {
            "target": "Private.Internal",
            "jump": {
                "host": "Jump.Example.COM",
                "port": 2222,
                "user": "bob",
                "host_key": format!("{SAMPLE_ED25519} untrusted-comment"),
                "has_passphrase": false,
            }
        },
        "port": 22,
        "user": "target",
        "host_key": format!("{SAMPLE_ED25519} comment"),
    });
    let PublicExit::Ssh(pub_exit) = serde_json::from_value::<PublicExit>(raw_pub).unwrap() else {
        unreachable!("expected PublicExit::Ssh");
    };
    let pub_jump = pub_exit.jump.as_deref().unwrap();
    assert_eq!(pub_jump.host, "jump.example.com");
    assert_eq!(pub_jump.host_key, SAMPLE_ED25519);

    // Struct-literal SshJumpHost with Some("") passphrase must not brick split/join.
    let mut target = mk_ssh("private.internal", 22, "target", None);
    target.jump = Some(Box::new(SshJumpHost {
        host: "jump.example.com".into(),
        port: 22,
        user: "bob".into(),
        host_key: SAMPLE_ED25519.into(),
        private_key: SAMPLE_PRIVATE_KEY.into(),
        passphrase: Some(String::new()),
    }));
    let (public, secrets) = Exit::Ssh(Box::new(target)).split();
    let PublicExit::Ssh(pub_ssh) = &public else {
        unreachable!("expected PublicExit::Ssh");
    };
    assert!(!pub_ssh.jump.as_deref().unwrap().has_passphrase);
    assert_eq!(secrets.ssh_jump_passphrase, None);
    let Exit::Ssh(joined) = public.join(secrets).unwrap() else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(joined.jump.as_deref().unwrap().passphrase, None);
}
