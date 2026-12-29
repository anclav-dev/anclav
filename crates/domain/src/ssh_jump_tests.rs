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
