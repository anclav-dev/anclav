#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use anclav_domain::{KeyName, PublicKey, SSH_PORT, ServerHost, ServerName, ServerUser};

const PIN: &str = "SHA256:pinnedpinnedpinnedpinnedpinnedpinnedpinne";

use super::*;
use crate::fakes::{FakeSecrets, FakeServers, FakeStore};

#[path = "servers_key_fake.rs"]
mod fake;
use fake::KeyServer;

const PROBE_OUT: &str = "os=Linux\nmachine=aarch64\nkernel=6.15.0\nkvm=usable\n\
                         free_kib=209715200\nsystemd_user=yes\ngocryptfs=yes\nlinger=yes\n";
const APP_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAppKey";
const OWN_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOwnKey";

struct World {
    profiles: FakeStore,
    servers: FakeServers,
    remote: KeyServer,
    vault: FakeSecrets,
}

impl World {
    fn new(key: ServerKey) -> (Self, ServerId) {
        let w = Self {
            profiles: FakeStore::default(),
            servers: FakeServers::default(),
            remote: KeyServer::default(),
            vault: FakeSecrets::default(),
        };
        *w.remote.password.borrow_mut() = "right horse".into();
        let s = Server::new(
            ServerId::try_from("00112233445566aa").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("box.example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("root").unwrap(),
            key,
        );
        w.servers.save(&s).unwrap();
        (w, s.id)
    }

    fn keychain() -> (Self, ServerId) {
        Self::new(ServerKey::Keychain(PublicKey::try_from(APP_KEY).unwrap()))
    }

    /// Checked once (the app's key refused, the host key pinned) and the pin
    /// confirmed by the person.
    fn confirmed(key: ServerKey) -> (Self, ServerId) {
        let (w, id) = Self::new(key);
        *w.remote.pin.borrow_mut() = Some(PIN.into());
        w.svc().check(&id).unwrap();
        w.svc().confirm_host_key(&id, PIN).unwrap();
        (w, id)
    }

    fn confirmed_keychain() -> (Self, ServerId) {
        Self::confirmed(ServerKey::Keychain(PublicKey::try_from(APP_KEY).unwrap()))
    }

    fn svc(&self) -> ServersService<'_, FakeStore, FakeServers, KeyServer, FakeSecrets> {
        ServersService {
            profiles: &self.profiles,
            servers: &self.servers,
            remote: &self.remote,
            vault: &self.vault,
        }
    }

    fn logins(&self) -> Vec<String> {
        self.remote.logins.borrow().iter().map(|l| l.0.clone()).collect()
    }
}

fn why(e: AppError) -> KeySetupError {
    match e {
        AppError::ServerKeySetup { why, .. } => why,
        other => panic!("not a key setup error: {other:?}"),
    }
}

fn id_ed25519() -> KeyName {
    KeyName::try_from("id_ed25519").unwrap()
}

#[test]
fn a_check_never_logs_in_with_anything_but_the_apps_key() {
    let (w, id) = World::keychain();
    w.remote.own_key_works.set(true);
    let s = w.svc().check(&id).unwrap();
    assert_eq!(key_refused(&s), Some(false));
    assert!(
        w.logins().is_empty(),
        "none of the person's keys is offered unasked"
    );
}

#[test]
fn only_the_pinned_host_key_the_person_was_shown_is_confirmed() {
    let (w, id) = World::keychain();
    assert_eq!(
        why(w.svc().confirm_host_key(&id, PIN).unwrap_err()),
        KeySetupError::HostKeyUnconfirmed,
        "nothing pinned yet"
    );
    *w.remote.pin.borrow_mut() = Some(PIN.into());
    assert_eq!(
        why(w.svc().confirm_host_key(&id, "SHA256:another").unwrap_err()),
        KeySetupError::HostKeyUnconfirmed
    );
    let s = w.svc().confirm_host_key(&id, PIN).unwrap();
    assert_eq!(s.host_key_confirmed.as_deref(), Some(PIN));
    assert!(w.svc().host_key_confirmed(&s).unwrap());
    *w.remote.pin.borrow_mut() = Some("SHA256:pinnedanew".into());
    assert!(
        !w.svc().host_key_confirmed(&s).unwrap(),
        "another pin is not confirmed"
    );
}

#[test]
fn nothing_is_sent_to_a_host_key_the_person_did_not_confirm() {
    let (w, id) = World::keychain();
    *w.remote.pin.borrow_mut() = Some(PIN.into());
    w.svc().check(&id).unwrap();
    assert_eq!(
        why(w.svc().add_key_with_password(&id, "right horse").unwrap_err()),
        KeySetupError::HostKeyUnconfirmed
    );
    assert_eq!(
        why(w.svc().add_key_with_own_key(&id, &id_ed25519()).unwrap_err()),
        KeySetupError::HostKeyUnconfirmed
    );
    *w.remote.pin.borrow_mut() = None;
    assert_eq!(
        why(w.svc().add_key_with_password(&id, "right horse").unwrap_err()),
        KeySetupError::HostKeyUnconfirmed,
        "no pin: refused"
    );
    assert!(w.logins().is_empty());
}

#[test]
fn the_picked_key_adds_the_app_key_and_only_it_is_used() {
    let (w, id) = World::confirmed_keychain();
    w.remote.own_key_works.set(true);
    let s = w.svc().add_key_with_own_key(&id, &id_ed25519()).unwrap();
    assert!(s.usable(), "{:?}", s.health);
    let logins = w.remote.logins.borrow();
    assert_eq!(logins.len(), 1, "one login, one key");
    assert_eq!(logins[0].0, "OwnKey(id_ed25519)");
    assert_eq!(logins[0].1, format!("sh -c '{}'", add_login_key_script()));
    assert_eq!(logins[0].2, format!("{APP_KEY}\n"));
}

#[test]
fn a_picked_key_the_server_turns_away_says_so() {
    let (w, id) = World::confirmed_keychain();
    assert_eq!(
        why(w.svc().add_key_with_own_key(&id, &id_ed25519()).unwrap_err()),
        KeySetupError::KeyRefused
    );
}

#[test]
fn a_picked_key_with_a_passphrase_is_refused_before_anything_is_sent() {
    let (w, id) = World::confirmed_keychain();
    w.remote.own_key_works.set(true);
    w.remote.locked_key.set(true);
    assert_eq!(
        why(w.svc().add_key_with_own_key(&id, &id_ed25519()).unwrap_err()),
        KeySetupError::KeyHasPassphrase,
        "never «the server did not take this key»"
    );
    assert!(w.logins().is_empty(), "no login was tried");
}

#[test]
fn a_picked_key_that_got_in_but_could_not_add_the_key_says_why() {
    let (w, id) = World::confirmed_keychain();
    w.remote.own_key_works.set(true);
    w.remote.script_fails.set(true);
    let err = w.svc().add_key_with_own_key(&id, &id_ed25519()).unwrap_err();
    assert!(
        matches!(&err, AppError::ServerPartFailed { step: "adding the key", said, .. }
            if said == ".ssh is not a folder"),
        "{err:?}"
    );

    let (w, id) = World::confirmed_keychain();
    w.remote.own_key_works.set(true);
    w.remote.ignores_added_key.set(true);
    assert_eq!(
        why(w.svc().add_key_with_own_key(&id, &id_ed25519()).unwrap_err()),
        KeySetupError::StillRefused
    );
}

#[test]
fn the_password_adds_the_key_once_by_the_way_the_server_listed() {
    let (w, id) = World::confirmed(ServerKey::Own(id_ed25519()));
    let s = w.svc().add_key_with_password(&id, "right horse").unwrap();
    assert!(s.usable());
    let logins = w.remote.logins.borrow();
    assert_eq!(logins.len(), 1);
    assert_eq!(logins[0].0, "Password(password, …)");
    assert_eq!(
        logins[0].2,
        format!("{OWN_KEY}\n"),
        "the server's own key's public half"
    );
    drop(logins);

    let (w, id) = World::confirmed_keychain();
    w.svc()
        .change(&id, |s| {
            s.health = ServerHealth::Unreachable {
                hop: ServerHop::Server,
                reason: "root@box: Permission denied (publickey,keyboard-interactive).".into(),
            };
        })
        .unwrap();
    w.svc().add_key_with_password(&id, "right horse").unwrap();
    assert_eq!(w.logins(), ["Password(keyboard-interactive, …)"]);
}

#[test]
fn a_failed_password_login_says_why_in_the_persons_terms() {
    let (w, id) = World::confirmed_keychain();
    assert_eq!(
        why(w.svc().add_key_with_password(&id, "wrong").unwrap_err()),
        KeySetupError::WrongPassword
    );
    let (w, id) = World::confirmed_keychain();
    w.remote.keys_only.set(true);
    assert_eq!(
        why(w.svc().add_key_with_password(&id, "right horse").unwrap_err()),
        KeySetupError::NoPasswords
    );
    let (w, id) = World::confirmed_keychain();
    w.remote.host_key_changed.set(true);
    assert_eq!(
        why(w.svc().add_key_with_password(&id, "right horse").unwrap_err()),
        KeySetupError::HostKeyChanged
    );
    let (w, id) = World::confirmed_keychain();
    w.remote.route_down.set(true);
    assert_eq!(
        why(w.svc().add_key_with_password(&id, "right horse").unwrap_err()),
        KeySetupError::Route
    );
    let (w, id) = World::confirmed_keychain();
    w.remote.ignores_added_key.set(true);
    assert_eq!(
        why(w.svc().add_key_with_password(&id, "right horse").unwrap_err()),
        KeySetupError::StillRefused
    );
}

#[test]
fn a_password_of_more_than_one_line_is_never_sent() {
    let (w, id) = World::confirmed_keychain();
    for bad in ["", "two\nlines", "cr\r"] {
        assert_eq!(
            why(w.svc().add_key_with_password(&id, bad).unwrap_err()),
            KeySetupError::PasswordLine
        );
    }
    assert!(w.logins().is_empty());
}

#[test]
fn a_password_never_shows_in_a_login_s_debug_form() {
    let login = OnceLogin::Password {
        password: "hunter2",
        method: PasswordMethod::Password,
    };
    let shown = format!("{login:?}");
    assert!(!shown.contains("hunter2"), "{shown}");
}
