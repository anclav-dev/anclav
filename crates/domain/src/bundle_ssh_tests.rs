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

#[test]
fn a_bundle_keeps_both_ssh_identities_together_or_neither() {
    let identity = |host, pass: &str| {
        SshExit::new(
            host,
            22,
            "tunnel",
            HOST_KEY,
            ProxyNames::Proxy,
            KEY.into(),
            Some(pass.to_owned()),
        )
        .unwrap()
    };
    let mut target = identity("private.example", "target-pass");
    target.jump = Some(Box::new(
        crate::SshJumpHost::new(
            "bastion.example",
            22,
            "bob",
            HOST_KEY,
            KEY.into(),
            Some("jump-pass".into()),
        )
        .unwrap(),
    ));
    let original = Exit::Ssh(Box::new(target));
    let (public, secrets) = original.split();
    let portable = PortableProfile::from_profile(&sample_profile(), public.clone(), true, false);
    let all = ProfileSecrets {
        exit: secrets,
        ..ProfileSecrets::default()
    };
    let wire = serde_json::to_string(&(portable, all)).unwrap();
    let (portable, all): (PortableProfile, ProfileSecrets) = serde_json::from_str(&wire).unwrap();
    let (restored, kept) = portable
        .into_profile(
            Some(all),
            ProfileId::try_from("jump-in").unwrap(),
            "In".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap();
    assert_eq!(restored.exit.join(kept.exit).unwrap(), original);
    let portable = PortableProfile::from_profile(&sample_profile(), public, false, false);
    let (redacted, kept) = portable
        .into_profile(
            None,
            ProfileId::try_from("no-jump").unwrap(),
            "Out".into(),
            None,
            sample_limits(),
            None,
        )
        .unwrap();
    assert_eq!(redacted.exit, PublicExit::None);
    assert!(kept.exit.is_empty());
}
