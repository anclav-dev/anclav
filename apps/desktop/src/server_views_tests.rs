use anclav_domain::ServerFacts;

use super::*;

#[test]
fn server_part_failed_moves_stderr_into_detail_and_normalizes_steps() {
    for (raw, normalized) in [
        ("preparing the folder", "checking"),
        ("checking", "checking"),
        ("uploading", "uploading"),
        ("unpacking", "unpacking"),
        ("installing", "installing"),
        ("removing the server part", "uninstalling"),
        ("creating the anclav user", "creatingUser"),
        ("adding the key", "addingKey"),
        ("turning swap off", "swapOff"),
    ] {
        let err = command_error(&AppError::ServerPartFailed {
            server: "box-1".into(),
            step: raw,
            said: "tar: unexpected EOF".into(),
        });
        assert_eq!(err.code, Code::ServerPartFailed);
        assert_eq!(err.params.get("name").map(String::as_str), Some("box-1"));
        assert_eq!(err.params.get("step").map(String::as_str), Some(normalized));
        assert_eq!(
            err.params.get("detail").map(String::as_str),
            Some("tar: unexpected EOF")
        );
        assert!(!err.params.contains_key("said"));
    }
}

#[test]
fn a_login_without_root_is_its_own_code() {
    let err = command_error(&AppError::ServerNeedsRoot { server: "box".into() });
    assert_eq!(err.code, Code::ServerNeedsRoot);
    assert_eq!(err.params.get("name").map(String::as_str), Some("box"));
    let room = command_error(&AppError::ServerSwapNoRoom {
        server: "box".into(),
        in_swap_mib: 900,
        free_mib: 400,
    });
    assert_eq!(room.code, Code::ServerSwapNoRoom);
    assert_eq!(room.params.get("inSwap").map(String::as_str), Some("900"));
    assert_eq!(room.params.get("free").map(String::as_str), Some("400"));
    let via = command_error(&AppError::Server(ServerError::Via));
    assert_eq!(via.params.get("why").map(String::as_str), Some("via"));
}

#[test]
fn server_value_maps_id_and_public_key_reasons() {
    let id_err = command_error(&AppError::Server(ServerError::Id));
    assert_eq!(id_err.code, Code::ServerValue);
    assert_eq!(id_err.params.get("why").map(String::as_str), Some("id"));

    let key_err = command_error(&AppError::Server(ServerError::PublicKey));
    assert_eq!(key_err.code, Code::ServerValue);
    assert_eq!(key_err.params.get("why").map(String::as_str), Some("publicKey"));
}

#[test]
fn root_server_view_marks_is_root_without_blocking_usable_or_installable() {
    use anclav_domain::{KeyName, SSH_PORT, ServerHost, ServerId, ServerName, ServerUser};
    let facts = ServerFacts::parse(
        "os=Linux\nmachine=aarch64\nkernel=6.15.0\nkvm=usable\n\
         free_kib=209715200\nsystemd_user=yes\ngocryptfs=yes\nlinger=yes\n",
    );
    let make = |user: &str| {
        let mut s = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("box").unwrap(),
            ServerHost::try_from("box.example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from(user).unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        s.health = ServerHealth::Checked { facts: facts.clone() };
        view(&s)
    };
    let root_view = make("root");
    assert!(root_view.is_root);
    assert!(root_view.usable);
    assert!(root_view.installable);
    assert_eq!(root_view.default_mode, Some(ServerMode::MicroVm));
    assert!(root_view.supports_micro_vm);
    assert!(root_view.supports_direct_host);
    assert!(root_view.profiles.is_empty());

    let user_view = make("anclav");
    assert!(!user_view.is_root);
    assert!(user_view.usable);
    assert!(user_view.installable);
    let facts_view = user_view.health.facts.as_ref().unwrap();
    assert_eq!(facts_view.kernel_version.as_deref(), Some("6.15.0"));
    assert!(facts_view.supports_cpu_identity);
}

#[test]
fn a_refused_login_shows_the_apps_words_never_ssh_s() {
    let unreachable = |hop, reason: &str| {
        health(&ServerHealth::Unreachable {
            hop,
            reason: reason.into(),
        })
    };
    for (said, code) in [
        ("root@box: Permission denied (publickey,password).", "keyRefused"),
        ("root@box: Permission denied (publickey).", "keysOnly"),
        ("Host key verification failed.", "hostKeyChanged"),
        (
            "ssh: connect to host box port 2222: Connection refused",
            "noAnswer",
        ),
    ] {
        let h = unreachable(ServerHop::Server, said);
        assert_eq!(h.refusal, Some(code), "{said}");
        assert_eq!(h.reason, None, "no raw words for {said}");
    }
    let other = unreachable(
        ServerHop::Server,
        "kex_exchange_identification: banner line too long",
    );
    assert_eq!(other.refusal, None);
    assert!(other.reason.is_some(), "words the app has none for stay");
    let route = unreachable(ServerHop::Route, "the proxy refused the login");
    assert_eq!((route.refusal, route.hop), (None, Some("route")));
}

#[test]
fn key_setup_errors_carry_a_code_and_only_unknown_words() {
    for (why, code) in [
        (KeySetupError::WrongPassword, "wrongPassword"),
        (KeySetupError::NoPasswords, "noPasswords"),
        (KeySetupError::HostKeyChanged, "hostKeyChanged"),
        (KeySetupError::NoAnswer, "noAnswer"),
        (KeySetupError::Route, "route"),
        (KeySetupError::StillRefused, "stillRefused"),
        (KeySetupError::PasswordLine, "passwordLine"),
        (KeySetupError::HostKeyUnconfirmed, "hostKeyUnconfirmed"),
        (KeySetupError::KeyRefused, "keyRefused"),
        (KeySetupError::KeyHasPassphrase, "keyHasPassphrase"),
    ] {
        let err = command_error(&AppError::ServerKeySetup {
            server: "box".into(),
            why,
        });
        assert_eq!(err.code, Code::ServerKeySetup);
        assert_eq!(err.params.get("why").map(String::as_str), Some(code));
        assert_eq!(err.params.get("name").map(String::as_str), Some("box"));
        assert!(!err.params.contains_key("detail"));
    }
    let other = command_error(&AppError::ServerKeySetup {
        server: "box".into(),
        why: KeySetupError::Other("kex error".into()),
    });
    assert_eq!(other.params.get("why").map(String::as_str), Some("other"));
    assert_eq!(other.params.get("detail").map(String::as_str), Some("kex error"));
}

#[test]
fn an_update_of_the_server_part_is_offered_only_for_an_older_one() {
    use anclav_domain::{KeyName, SSH_PORT, ServerHost, ServerId, ServerName, ServerUser};
    let mut s = Server::new(
        ServerId::try_from("00112233445566aa").unwrap(),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("203.0.113.5").unwrap(),
        SSH_PORT,
        ServerUser::try_from("me").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    let with_part = |part: &str| ServerHealth::Checked {
        facts: ServerFacts::parse(&format!("os=Linux\nmachine=x86_64\nkvm=usable\npart={part}\n")),
    };
    let carried = |_| Some(PartVersion::try_from("0.3.8+abc").unwrap());
    assert_eq!(part_update(&s, carried), None, "unchecked");
    s.health = with_part("0.3.7+def");
    assert_eq!(part_update(&s, carried).as_deref(), Some("0.3.8+abc"));
    s.health = with_part("0.3.8+abc");
    assert_eq!(part_update(&s, carried), None, "the same");
    s.health = with_part("0.4.0+fff");
    assert_eq!(
        part_update(&s, carried),
        None,
        "newer there: the app is the one to update"
    );
    s.health = with_part("0.3.7+def");
    assert_eq!(part_update(&s, |_| None), None, "a build that carries none");
}

#[test]
fn parts_dir_from_finds_macos_appimage_and_deb_layouts() {
    let tmp = tempfile::tempdir().unwrap();
    let cases = [
        (
            "macos/anclav.app/Contents/MacOS/anclav-desktop",
            "macos/anclav.app/Contents/Resources/server-parts",
        ),
        (
            "appimage/usr/bin/anclav-desktop",
            "appimage/usr/share/anclav/server-parts",
        ),
        (
            "deb/usr/lib/anclav/anclav-desktop",
            "deb/usr/share/anclav/server-parts",
        ),
    ];
    for (exe_rel, parts_rel) in cases {
        let exe = tmp.path().join(exe_rel);
        let parts = tmp.path().join(parts_rel);
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "bin").unwrap();
        std::fs::create_dir_all(&parts).unwrap();
        assert_eq!(
            crate::servers::parts_dir_from(&exe),
            None,
            "missing manifest for {exe_rel}"
        );
        std::fs::write(parts.join(anclav_remote::MANIFEST), "{}").unwrap();
        assert_eq!(
            crate::servers::parts_dir_from(&exe),
            Some(parts),
            "expected packaged server-parts for {exe_rel}"
        );
    }
}
