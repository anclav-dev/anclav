use std::path::Path;

use anclav_app::LocalCrypt;

use super::*;

#[test]
fn proxy_parses_socket_with_and_without_profile_flag() {
    let plain = Cli::try_parse_from(["anclav", "proxy", "/tmp/anclav/ssh.sock"]).unwrap();
    assert!(matches!(
        plain.cmd,
        Cmd::Proxy { socket, profile: None } if socket == Path::new("/tmp/anclav/ssh.sock")
    ));

    let server =
        Cli::try_parse_from(["anclav", "proxy", "/tmp/anclav/ssh.sock", "--profile", "work"]).unwrap();
    assert!(matches!(
        server.cmd,
        Cmd::Proxy { socket, profile }
            if socket == Path::new("/tmp/anclav/ssh.sock")
            && profile.as_deref() == Some("work")
    ));
}

#[test]
fn new_parses_server_encrypted_and_folder_flags() {
    let cli = Cli::try_parse_from([
        "anclav",
        "new",
        "Remote Box",
        "--server",
        "0123456789abcdef",
        "--encrypted",
        "--folder",
        "abcdef0123456789",
        "--agents",
        "off",
    ])
    .unwrap();
    assert!(matches!(
        cli.cmd,
        Cmd::New(a)
            if a.name == "Remote Box"
                && a.server.as_deref() == Some("0123456789abcdef")
                && a.encrypted
                && a.folder.as_deref() == Some("abcdef0123456789")
                && a.agents == Some(server::OnOff::Off)
    ));
}

#[test]
fn server_subcommands_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "list"]).unwrap().cmd,
        Cmd::Server(server::ServerCmd::List)
    ));
    assert!(matches!(
        Cli::try_parse_from([
            "anclav",
            "server",
            "add",
            "eu-1",
            "192.0.2.10",
            "--user",
            "deploy",
            "--port",
            "2222",
            "--key",
            "id_ed25519",
        ])
        .unwrap()
        .cmd,
        Cmd::Server(server::ServerCmd::Add {
            name,
            host,
            user,
            port: 2222,
            key: Some(k),
            ..
        }) if name == "eu-1" && host == "192.0.2.10" && user == "deploy" && k == "id_ed25519"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "check", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::Check { id, add_key })
            if id == "0123456789abcdef" && add_key == server_key::AddKeyArgs::default()
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "install", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::Install { id }) if id == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "uninstall", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::Uninstall { id }) if id == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "rm", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::Rm { id }) if id == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "setup-user", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::SetupUser { id }) if id == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "route", "0123456789abcdef", "--exit", "direct"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::Route { id, route, via: None })
            if id == "0123456789abcdef" && route.exit.as_deref() == Some("direct")
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "route", "0123456789abcdef", "--proxy", "-"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::Route { id, route, via: None })
            if id == "0123456789abcdef" && route.proxy.as_deref() == Some("-")
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "route", "0123456789abcdef", "--wg", "/tmp/wg0.conf"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::Route { id, route, via: None })
            if id == "0123456789abcdef" && route.wg.as_deref() == Some(Path::new("/tmp/wg0.conf"))
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "auto-start", "0123456789abcdef", "on"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::AutoStart { id, state: server::OnOff::On })
            if id == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "server", "auto-start", "0123456789abcdef", "off"])
            .unwrap()
            .cmd,
        Cmd::Server(server::ServerCmd::AutoStart { id, state: server::OnOff::Off })
            if id == "0123456789abcdef"
    ));
    assert!(Cli::try_parse_from(["anclav", "server", "auto-start", "0123456789abcdef", "maybe"]).is_err());
}

#[test]
fn set_exit_pin_parses() {
    for (raw, expected) in [
        ("off", set::ExitPinMode::Off),
        ("country", set::ExitPinMode::Country),
        ("ip", set::ExitPinMode::Ip),
    ] {
        let cli = Cli::try_parse_from(["anclav", "set", "work", "--exit-pin", raw]).unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::Set(a) if a.id == "work" && a.exit_pin == Some(expected)
        ));
    }
    assert!(Cli::try_parse_from(["anclav", "set", "work", "--exit-pin", "city"]).is_err());
}

#[test]
fn proxy_lib_subcommands_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "proxy-lib", "list"]).unwrap().cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::List)
    ));
    assert!(matches!(
        Cli::try_parse_from([
            "anclav",
            "proxy-lib",
            "add",
            "socks5://192.0.2.5:1080",
            "--name",
            "EU",
        ])
        .unwrap()
        .cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::Add {
            line,
            name: Some(n),
            ..
        }) if line == "socks5://192.0.2.5:1080" && n == "EU"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "proxy-lib", "rm", "0123456789abcdef", "--force"])
            .unwrap()
            .cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::Rm { id, force: true }) if id == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "proxy-lib", "bind", "work", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::ProxyLib(proxy_lib::ProxyLibCmd::Bind { profile, proxy_id })
            if profile == "work" && proxy_id == "0123456789abcdef"
    ));
}

#[test]
fn folder_subcommands_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "folder", "list"]).unwrap().cmd,
        Cmd::Folder(folder::FolderCmd::List)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "folder", "add", "Work", "--color", "4"])
            .unwrap()
            .cmd,
        Cmd::Folder(folder::FolderCmd::Add { name, color: 4 }) if name == "Work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "folder", "rename", "0123456789abcdef", "Clients"])
            .unwrap()
            .cmd,
        Cmd::Folder(folder::FolderCmd::Rename { id, name, color: None })
            if id == "0123456789abcdef" && name == "Clients"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "folder", "rm", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::Folder(folder::FolderCmd::Rm { id }) if id == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "folder", "assign", "work", "0123456789abcdef"])
            .unwrap()
            .cmd,
        Cmd::Folder(folder::FolderCmd::Assign {
            profile,
            folder: Some(f),
            clear: false,
        }) if profile == "work" && f == "0123456789abcdef"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "folder", "assign", "work", "--clear"])
            .unwrap()
            .cmd,
        Cmd::Folder(folder::FolderCmd::Assign {
            profile,
            folder: None,
            clear: true,
        }) if profile == "work"
    ));
    assert!(Cli::try_parse_from(["anclav", "folder", "assign", "work"]).is_err());
}

#[test]
fn entry_subcommands_parse() {
    assert!(matches!(
        Cli::try_parse_from(["anclav", "entry", "show"]).unwrap().cmd,
        Cmd::Entry(entry::EntryCmd::Show { profile: None })
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "entry", "show", "work"]).unwrap().cmd,
        Cmd::Entry(entry::EntryCmd::Show { profile: Some(p) }) if p == "work"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "entry", "set-default", "tor:9050"])
            .unwrap()
            .cmd,
        Cmd::Entry(entry::EntryCmd::SetDefault(entry::EntryTargetArgs { target, .. }))
            if target == "tor:9050"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "entry", "clear-default"])
            .unwrap()
            .cmd,
        Cmd::Entry(entry::EntryCmd::ClearDefault)
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "entry", "set", "work", "direct"])
            .unwrap()
            .cmd,
        Cmd::Entry(entry::EntryCmd::Set {
            profile,
            target: entry::EntryTargetArgs { target, .. },
        }) if profile == "work" && target == "direct"
    ));
    assert!(matches!(
        Cli::try_parse_from(["anclav", "entry", "clear", "work"]).unwrap().cmd,
        Cmd::Entry(entry::EntryCmd::Clear { profile }) if profile == "work"
    ));
}

#[test]
fn new_creates_profile_in_folder_and_encrypted_on_server_end_to_end() {
    use anclav_app::ServerStore;
    use anclav_domain::{
        Kvm, Location, PartVersion, Server, ServerFacts, ServerHealth, ServerHost, ServerId, ServerKey,
        ServerName, ServerUser,
    };
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut r = StdRng::seed_from_u64(42);
    let folder = ctx.folder_service().create("Ops", 2, &mut r).unwrap();

    new_cmd::run(
        &ctx,
        &new_cmd::NewArgs {
            name: "LocalOps".into(),
            server: None,
            mode: None,
            encrypted: false,
            folder: Some(folder.id.as_str().into()),
            agents: None,
            vault: None,
            exit: exit_arg::ExitArgs::default(),
        },
    )
    .unwrap();
    let created = ctx.profile_service().list().unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].folder, Some(folder.id.clone()));
    assert!(created[0].agents_enabled);

    // Encrypted local profile succeeds when local encryption is available
    // (macOS hdiutil or Linux gocryptfs + /dev/fuse) and fails closed otherwise.
    let local_enc = new_cmd::run(
        &ctx,
        &new_cmd::NewArgs {
            name: "LocalEnc".into(),
            server: None,
            mode: None,
            encrypted: true,
            folder: Some(folder.id.to_string()),
            agents: None,
            vault: None,
            exit: exit_arg::ExitArgs::default(),
        },
    );
    if ctx.local_crypt.available().is_ok() {
        local_enc.unwrap();
        let all = ctx.profile_service().list().unwrap();
        let enc = all.iter().find(|p| p.name == "LocalEnc").unwrap();
        assert_eq!(enc.location, Location::Local);
        assert!(enc.encrypted);
        assert_eq!(enc.folder, Some(folder.id.clone()));
        assert!(ctx.layout.vault_bundle(&enc.id).is_dir());
    } else {
        let err = local_enc.unwrap_err();
        assert!(err.to_string().to_lowercase().contains("hdiutil"), "{err}");
    }

    // Encrypted profile on a usable server with gocryptfs succeeds (and honours --agents off).
    let sid = ServerId::generate(&mut r);
    let mut srv = Server::new(
        sid.clone(),
        ServerName::try_from("box-1").unwrap(),
        ServerHost::try_from("192.0.2.20").unwrap(),
        std::num::NonZeroU16::new(22).unwrap(),
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Own(anclav_domain::KeyName::try_from("id_ed25519").unwrap()),
    );
    srv.health = ServerHealth::Checked {
        facts: ServerFacts {
            os: "Linux".into(),
            machine: "x86_64".into(),
            kernel: "6.8.0".into(),
            kvm: Kvm::Usable,
            free_bytes: Some(40 * 1024 * 1024 * 1024),
            systemd_user: true,
            gocryptfs: true,
            linger: true,
            swap: false,
            swap_wipe: false,
            part: Some(PartVersion::try_from("0.1.0").unwrap()),
            boot_id: Some("550e8400-e29b-41d4-a716-446655440000".into()),
        },
    };
    ctx.servers.save(&srv).unwrap();
    new_cmd::run(
        &ctx,
        &new_cmd::NewArgs {
            name: "EncRemote".into(),
            server: Some(sid.as_str().into()),
            mode: None,
            encrypted: true,
            folder: Some(folder.id.as_str().into()),
            agents: Some(server::OnOff::Off),
            vault: None,
            exit: exit_arg::ExitArgs::default(),
        },
    )
    .unwrap();
    let all = ctx.profile_service().list().unwrap();
    let remote = all.iter().find(|p| p.name == "EncRemote").unwrap();
    assert_eq!(remote.location, Location::Server(sid));
    assert!(remote.encrypted);
    assert_eq!(remote.folder, Some(folder.id));
    assert!(!remote.agents_enabled);
}
