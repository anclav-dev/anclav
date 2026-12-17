use super::*;
use anclav_domain::{PublicKey, SSH_PORT, ServerHost, ServerKey, ServerName, ServerUser};

#[test]
fn entry_ssh_call_hardens_options_and_binds_unix_socks5_socket() {
    let server = Server::new(
        ServerId::try_from("0123456789abcdef").unwrap(),
        ServerName::try_from("hop").unwrap(),
        ServerHost::try_from("hop.example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from("tunnel").unwrap(),
        ServerKey::Keychain(PublicKey::try_from("ssh-ed25519 AAAA").unwrap()),
    );
    let paths = Paths {
        control: "/run/s.ctl".into(),
        agent: "/run/s.agent".into(),
        public: "/run/s.pub".into(),
        route: None,
        known_hosts: "/data/servers/s.known_hosts".into(),
        own_key: None,
    };
    let sock = PathBuf::from("/tmp/anclav-run/entry-ssh.sock");
    check_socket_path(&sock).unwrap();
    let c = entry_call(&server, &paths, Path::new("/app/anclav"), None, &sock);
    let line: String = c
        .args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(line.starts_with("-F none "), "{line}");
    for req in [
        "IdentitiesOnly=yes",
        "UserKnownHostsFile=/data/servers/s.known_hosts",
        "ExitOnForwardFailure=yes",
        "ServerAliveInterval=15",
        "ServerAliveCountMax=3",
        "ControlMaster=no",
        "ControlPath=none",
        "-N",
        "-D /tmp/anclav-run/entry-ssh.sock",
    ] {
        assert!(line.contains(req), "missing {req} in: {line}");
    }
    // Overly long socket path (> 103 bytes) is rejected.
    let too_long = PathBuf::from(format!("/{}/entry-ssh.sock", "x".repeat(100)));
    assert!(check_socket_path(&too_long).is_err());
}
