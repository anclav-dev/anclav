//! An SSH exit in a bundle (ADR 0034 §4): the server it named belongs to the
//! installation that made the bundle, never this one.

use super::*;
use crate::{Exit, SshExit};

const KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ==\n-----END OPENSSH PRIVATE KEY-----\n";
const HOST_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";

#[test]
fn an_imported_ssh_exit_names_no_server_of_another_installation() {
    let ssh = SshExit::new(
        "box.example.net",
        22,
        "tunnel",
        HOST_KEY,
        ProxyNames::Proxy,
        KEY.into(),
        None,
    )
    .unwrap()
    .at_server(Some(ServerId::try_from("00112233445566aa").unwrap()));
    let (public, secrets) = Exit::Ssh(Box::new(ssh)).split();
    let portable = PortableProfile::from_profile(&sample_profile(), public, true, false);
    let all = ProfileSecrets {
        exit: secrets,
        ..ProfileSecrets::default()
    };
    let (imported, _) = portable
        .into_profile(
            Some(all),
            ProfileId::try_from("ssh-in").unwrap(),
            "In".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap();
    let PublicExit::Ssh(ssh) = &imported.exit else {
        unreachable!("an SSH exit stays an SSH exit")
    };
    assert_eq!(ssh.server, None, "pick its server again here");
    assert_eq!(ssh.host, "box.example.net");
}
