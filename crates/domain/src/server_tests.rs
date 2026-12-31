//! `server.rs`'s tests.

use super::*;
use rand::SeedableRng;

#[test]
fn nothing_that_reaches_ssh_can_read_as_an_option() {
    for bad in ["-oProxyCommand=x", "", "a b", "a;b", "a/b", "[::1]"] {
        assert_eq!(ServerHost::try_from(bad), Err(ServerError::Host), "{bad}");
    }
    for good in ["example.com", "10.0.0.1", "fe80::1", "my-box"] {
        assert!(ServerHost::try_from(good).is_ok(), "{good}");
    }
    assert_eq!(
        ServerHost::try_from("2001:0db8::1").unwrap().as_str(),
        "2001:db8::1"
    );
    assert_eq!(
        ServerHost::try_from("::ffff:198.51.100.10").unwrap().as_str(),
        "198.51.100.10"
    );
    for bad in ["-root", "Root", "", "a b", &"a".repeat(33)] {
        assert_eq!(ServerUser::try_from(bad), Err(ServerError::User), "{bad}");
    }
    assert!(ServerUser::try_from("deploy_1").is_ok());
    for bad in ["../id", ".hidden", "a/b", "-i", ""] {
        assert_eq!(KeyName::try_from(bad), Err(ServerError::KeyName), "{bad}");
    }
    assert!(KeyName::try_from("id_ed25519").is_ok());
}

#[test]
fn a_public_key_is_one_ed25519_line() {
    assert!(PublicKey::try_from("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA+/=").is_ok());
    for bad in [
        "ssh-rsa AAAA",
        "ssh-ed25519",
        "ssh-ed25519 AAAA me@mac",
        "ssh-ed25519 AA\nAA",
    ] {
        assert_eq!(PublicKey::try_from(bad), Err(ServerError::PublicKey), "{bad}");
    }
}

#[test]
fn a_profile_stored_before_servers_lives_here() {
    #[derive(Deserialize)]
    struct Old {
        #[serde(default)]
        location: Location,
    }
    let old: Old = serde_json::from_str("{}").unwrap();
    assert_eq!(old.location, Location::Local);
    let id = ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(1));
    let there = serde_json::to_string(&Location::Server(id.clone())).unwrap();
    assert_eq!(there, format!("{{\"server\":\"{id}\"}}"));
    assert_eq!(
        serde_json::from_str::<Location>(&there).unwrap(),
        Location::Server(id)
    );
}

#[test]
fn a_server_reads_with_auto_start_on_and_unchecked() {
    let server = Server::new(
        ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(2)),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from("me").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    let mut json = serde_json::to_value(&server).unwrap();
    let fields = json.as_object_mut().unwrap();
    fields.remove("auto_start");
    fields.remove("health");
    fields.remove("route");
    let read: Server = serde_json::from_value(json).unwrap();
    assert!(read.auto_start && !read.usable());
    assert_eq!(read, server);
    assert_eq!(Arch::from_uname("aarch64"), Some(Arch::Arm64));
    assert_eq!(Arch::from_uname("riscv64"), None);
}
