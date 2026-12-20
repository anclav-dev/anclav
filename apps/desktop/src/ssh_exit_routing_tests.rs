//! Server-routing attribution when an SSH exit's endpoint diverges from `fromServerId`.

use super::*;

fn saved_server(id: &str, name: &str, host: &str, port: u16, user: &str) -> Server {
    Server::new(
        ServerId::try_from(id).unwrap(),
        ServerName::try_from(name).unwrap(),
        ServerHost::try_from(host).unwrap(),
        NonZeroU16::new(port).unwrap(),
        ServerUser::try_from(user).unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    )
}

#[test]
fn stale_from_server_id_never_tags_an_exit_pointing_at_another_endpoint() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let server_a = saved_server("0123456789abcdef", "alpha", "alpha.example.com", 2222, "deploy");
    let server_b = saved_server("fedcba9876543210", "beta", "beta.example.com", 2200, "alice");
    core.servers.save(&server_a).unwrap();
    core.servers.save(&server_b).unwrap();

    // Existing exit targeting server B whose private key is reused when saving.
    let current = Exit::Ssh(Box::new(
        SshExit::new(
            "beta.example.com",
            2200,
            "alice",
            SAMPLE_HOST_KEY,
            ProxyNames::Proxy,
            OTHER_PRIVATE_KEY.into(),
            None,
        )
        .unwrap(),
    ));

    // Caller passes stale fromServerId = server_a while targeting server_b's host:port.
    let input = ExitInput {
        kind: "ssh".into(),
        host: Some("beta.example.com".into()),
        port: Some(2200),
        user: Some("alice".into()),
        host_key: Some(SAMPLE_HOST_KEY.into()),
        from_server_id: Some(server_a.id.to_string()),
        ..ExitInput::default()
    };
    let made = std::cell::RefCell::new(Vec::new());
    let Exit::Ssh(resolved) =
        resolve_ssh_exit_with(Some(&core), &input, &current, &exit_key_for(&made)).unwrap()
    else {
        unreachable!("expected Exit::Ssh");
    };
    assert!(made.borrow().is_empty(), "must not mint a key on server_a");
    assert_eq!(resolved.private_key, OTHER_PRIVATE_KEY);
    assert_ne!(resolved.server.as_ref(), Some(&server_a.id));
    assert_eq!(resolved.server.as_ref(), Some(&server_b.id));

    // Editing only the port away from server_a with an inline key must clear server attribution.
    let mut moved_port = ssh_input("alpha.example.com", Some(2223), "deploy");
    moved_port.from_server_id = Some(server_a.id.to_string());
    let Exit::Ssh(unlinked) =
        resolve_ssh_exit_with(Some(&core), &moved_port, &Exit::None, &exit_key_for(&made)).unwrap()
    else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(unlinked.server, None);
}
