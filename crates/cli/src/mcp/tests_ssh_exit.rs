use std::num::NonZeroU16;

use anclav_app::{ServerStore, ServerVault};
use anclav_domain::{
    Exit, PrivateKey, PublicKey, Server, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets,
    ServerUser, ssh_host_key_fingerprint,
};
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::handlers_net::mcp_ssh_exit_opts;
use super::tests::{assert_no_nulls, call_tool, enable_mcp};
use crate::ctx::Ctx;
use crate::exit_arg::ssh::{ExitKeyMaker, resolve_ssh_exit};

const SAMPLE_HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
const SAMPLE_PRIV_KEY: &str =
    "-----BEGIN OPENSSH PRIVATE KEY-----\nMCP-PRIVATE-KEY-NEVER-EXPOSED\n-----END OPENSSH PRIVATE KEY-----\n";

const EXIT_KEY: &str =
    "-----BEGIN OPENSSH PRIVATE KEY-----\nMCP-EXIT-KEY-NEVER-EXPOSED\n-----END OPENSSH PRIVATE KEY-----\n";

/// Stands in for the server allowing a tunnel-only key.
const FAKE_EXIT_KEY: ExitKeyMaker<'static> = &|_, _, _| {
    Ok(anclav_app::ExitKey {
        user: anclav_domain::TUNNEL_USER.to_owned(),
        key: PrivateKey(EXIT_KEY.to_owned()),
    })
};

fn assert_no_ssh_secrets(value: &serde_json::Value) {
    let raw = serde_json::to_string(value).unwrap();
    assert!(!raw.contains("MCP-PRIVATE-KEY-NEVER-EXPOSED"), "{raw}");
    assert!(!raw.contains("MCP-EXIT-KEY-NEVER-EXPOSED"), "{raw}");
    assert!(!raw.contains("mcp-super-passphrase"), "{raw}");
}

#[test]
fn mcp_set_exit_never_reads_host_files_as_keys_nor_takes_an_agents_host_key() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(81);
    let profile = ctx.profile_service().create("SshMcp", &mut rng).unwrap();
    let pid = profile.id.as_str().to_owned();
    let key_file = dir.path().join("id_ed25519");
    std::fs::write(&key_file, SAMPLE_PRIV_KEY).unwrap();
    let missing = dir.path().join("no_such_key");

    let attempts = [
        // The person's own key, with a host key the agent probed itself.
        json!({ "exit": "ssh", "ssh_host": "vps.example.com", "ssh_user": "ops",
                "ssh_host_key": SAMPLE_HOST_KEY, "ssh_key_file": key_file.to_str().unwrap() }),
        json!({ "exit": "ssh", "ssh_host": "vps.example.com", "ssh_user": "ops",
                "ssh_host_key": SAMPLE_HOST_KEY, "ssh_key_file": missing.to_str().unwrap() }),
        json!({ "exit": "ssh://ops@vps.example.com:2222", "ssh_host_key": SAMPLE_HOST_KEY,
                "ssh_key_file": key_file.to_str().unwrap() }),
        json!({ "exit": "ssh://ops:never-echo-pw@vps.example.com:2222" }),
        json!({ "exit": "ssh", "ssh_passphrase_file": key_file.to_str().unwrap() }),
        json!({ "exit": "ssh", "ssh_key_file": "relative/id_ed25519" }),
    ];
    let mut errors = Vec::new();
    for (i, extra) in attempts.into_iter().enumerate() {
        let mut args = json!({ "action": "set_exit", "id": pid });
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        let (err, is_err) = call_tool(&ctx, 1 + u64::try_from(i).unwrap(), "network", &args);
        assert!(is_err, "{args} -> {err}");
        let text = err.as_str().unwrap().to_owned();
        assert!(text.contains("saved server only"), "{text}");
        assert!(
            !text.contains("never-echo-pw") && !text.contains("id_ed25519"),
            "{text}"
        );
        errors.push(text);
    }
    assert_eq!(errors[0], errors[1], "whether a host file exists never shows");
    let now = ctx.profile_service().get(&profile.id).unwrap();
    assert_eq!(now.exit, profile.exit, "nothing was set");
}

#[test]
fn mcp_set_exit_via_saved_server_and_probe_validation() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(82);

    let p = ctx.profile_service().create("SrvSshMcp", &mut rng).unwrap();
    let pid = p.id.as_str().to_owned();
    let sid = ServerId::generate(&mut rng);
    let srv = Server::new(
        sid.clone(),
        ServerName::try_from("exit-box").unwrap(),
        ServerHost::try_from("198.51.100.55").unwrap(),
        NonZeroU16::new(22).unwrap(),
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Keychain(PublicKey::try_from(SAMPLE_HOST_KEY).unwrap()),
    );
    ctx.servers.save(&srv).unwrap();
    ServerVault::set(
        &*ctx.vault,
        &sid,
        &ServerSecrets {
            key: Some(PrivateKey(SAMPLE_PRIV_KEY.to_owned())),
            ..ServerSecrets::default()
        },
    )
    .unwrap();

    // Saved server without a pinned host key fails closed (no blind TOFU).
    let (unpinned_err, is_err) = call_tool(
        &ctx,
        1,
        "network",
        &json!({
            "action": "set_exit",
            "id": pid,
            "exit": "ssh",
            "ssh_server": sid.as_str(),
        }),
    );
    assert!(is_err, "{unpinned_err}");
    assert!(
        unpinned_err.as_str().unwrap().contains("pinned"),
        "{unpinned_err}"
    );

    // Once known_hosts is pinned, ssh_server resolves the host key inside Rust and
    // the exit gets a key of its own from the server, never its login key.
    std::fs::write(
        ctx.servers.known_hosts(&sid),
        format!("198.51.100.55 {SAMPLE_HOST_KEY}\n"),
    )
    .unwrap();
    let args = json!({
        "action": "set_exit",
        "id": pid,
        "exit": "ssh",
        "ssh_server": sid.as_str(),
        "names": "host",
    });
    let args = args.as_object().unwrap();
    let mut opts = mcp_ssh_exit_opts("ssh", args, crate::exit_arg::ssh::ForProfile::HERE).unwrap();
    opts.exit_key = FAKE_EXIT_KEY;
    let exit = resolve_ssh_exit(Some(&ctx), &opts).unwrap();
    let Exit::Ssh(ssh) = &exit else {
        unreachable!("expected Exit::Ssh");
    };
    assert_eq!(ssh.private_key, EXIT_KEY);
    assert_ne!(ssh.private_key, SAMPLE_PRIV_KEY, "never the server's login key");
    ctx.profile_service().set_exit(&p.id, &exit).unwrap();
    let (res, is_err) = call_tool(&ctx, 2, "profiles", &json!({ "action": "show", "id": pid }));
    assert!(!is_err, "{res}");
    assert_no_nulls(&res);
    // The exit signs in as the tunnel-only user its key was made for.
    let tunnel = format!("ssh://{}@198.51.100.55", anclav_domain::TUNNEL_USER);
    assert_eq!(res["exit"], tunnel.as_str());
    assert_eq!(res["exit_detail"]["kind"], "ssh");
    assert_eq!(res["exit_detail"]["port"], 22);
    assert_eq!(res["exit_detail"]["names"], "host");
    assert_eq!(res["exit_detail"]["has_passphrase"], false);
    assert_no_ssh_secrets(&res);

    // profiles show and profiles list expose the same safe ssh exit_detail.
    let expected_fp = ssh_host_key_fingerprint(SAMPLE_HOST_KEY).unwrap();
    assert_eq!(res["exit_detail"]["fingerprint"], expected_fp);
    let (shown, is_err) = call_tool(&ctx, 5, "profiles", &json!({ "action": "show", "id": pid }));
    assert!(!is_err, "{shown}");
    assert_no_nulls(&shown);
    assert_eq!(shown["exit_detail"]["kind"], "ssh");
    assert_eq!(shown["exit_detail"]["fingerprint"], expected_fp);
    assert_no_ssh_secrets(&shown);
    let (listed, is_err) = call_tool(&ctx, 6, "profiles", &json!({ "action": "list" }));
    assert!(!is_err, "{listed}");
    assert_eq!(listed["profiles"][0]["exit_detail"]["fingerprint"], expected_fp);
    assert_no_ssh_secrets(&listed);
}

#[test]
fn mcp_ssh_server_cannot_be_pointed_at_another_host_or_host_key() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(83);
    let pid = ctx
        .profile_service()
        .create("SshLock", &mut rng)
        .unwrap()
        .id
        .as_str()
        .to_owned();
    let key_file = dir.path().join("id_ed25519");
    std::fs::write(&key_file, SAMPLE_PRIV_KEY).unwrap();
    let overrides = [
        json!({ "exit": "ssh://x@attacker.example" }),
        json!({ "exit": "ssh", "ssh_host": "attacker.example", "ssh_user": "x" }),
        json!({ "exit": "ssh", "ssh_port": 2222 }),
        json!({ "exit": "ssh", "ssh_host_key": SAMPLE_HOST_KEY }),
        json!({ "exit": "ssh", "ssh_key_file": key_file.to_str().unwrap() }),
    ];
    for (i, extra) in overrides.into_iter().enumerate() {
        let mut args = json!({ "action": "set_exit", "id": pid, "ssh_server": "srv-any" });
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        let (err, is_err) = call_tool(&ctx, 10 + u64::try_from(i).unwrap(), "network", &args);
        assert!(is_err, "{args} -> {err}");
        assert!(err.as_str().unwrap().contains("saved server only"), "{err}");
    }
}

#[test]
fn mcp_set_exit_replaces_ssh_exit_for_none_tor_and_saved_proxy_and_respects_pin() {
    use anclav_app::{SaveProxyInput, SecretVault};
    use anclav_domain::{ExitPin, ProxyKind, ProxyNames, PublicExit, SshExit, TUNNEL_USER};

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(84);

    let (saved_proxy, _) = ctx
        .proxy_library()
        .save_or_find(
            SaveProxyInput {
                name: Some("Exit Pool".into()),
                kind: ProxyKind::Socks5,
                host: "10.0.0.12".into(),
                port: 1080,
                user: None,
                password: None,
                names: ProxyNames::Proxy,
                last_check: None,
            },
            &mut rng,
        )
        .unwrap();
    let sid = ServerId::generate(&mut rng);
    let srv = Server::new(
        sid,
        ServerName::try_from("mcp-retire").unwrap(),
        ServerHost::try_from("198.51.100.66").unwrap(),
        NonZeroU16::new(22).unwrap(),
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Keychain(PublicKey::try_from(SAMPLE_HOST_KEY).unwrap()),
    );
    ctx.servers.save(&srv).unwrap();

    let make_ssh_exit = || {
        Exit::Ssh(Box::new(
            SshExit::new(
                "198.51.100.66",
                22,
                TUNNEL_USER,
                SAMPLE_HOST_KEY,
                ProxyNames::Proxy,
                EXIT_KEY.to_owned(),
                None,
            )
            .unwrap(),
        ))
    };

    let saved_spec = format!("saved:{}", saved_proxy.id);
    for (idx, target) in ["none", "tor", saved_spec.as_str()].into_iter().enumerate() {
        let p = ctx
            .profile_service()
            .create(&format!("McpRetire{idx}"), &mut rng)
            .unwrap();
        ctx.profile_service().set_exit(&p.id, &make_ssh_exit()).unwrap();
        assert!(matches!(
            ctx.snapshot_ssh_exit(&p.id),
            Some(Exit::Ssh(ref s)) if s.private_key == EXIT_KEY
        ));

        let (res, is_err) = call_tool(
            &ctx,
            20 + u64::try_from(idx).unwrap(),
            "network",
            &json!({ "action": "set_exit", "id": p.id.as_str(), "exit": target }),
        );
        assert!(!is_err, "{target} -> {res}");
        assert_no_nulls(&res);
        assert!(res.get("exit_detail").is_none(), "{res}");
        assert_no_ssh_secrets(&res);
        assert_eq!(ctx.snapshot_ssh_exit(&p.id), None);
        let updated = ctx.profile_service().get(&p.id).unwrap();
        if let Some(vid) = &updated.vault_id {
            assert!(SecretVault::get(&*ctx.vault, vid).unwrap().exit.is_empty());
        }
    }

    // Pinned SSH exit must refuse MCP changes without clearing its vault secrets.
    let pinned = ctx.profile_service().create("McpPinnedSsh", &mut rng).unwrap();
    ctx.profile_service()
        .set_exit(&pinned.id, &make_ssh_exit())
        .unwrap();
    ctx.profile_service()
        .set_exit_pin(&pinned.id, ExitPin::Country { expected: None })
        .unwrap();
    for (idx, target) in ["none", saved_spec.as_str()].into_iter().enumerate() {
        let (err, is_err) = call_tool(
            &ctx,
            30 + u64::try_from(idx).unwrap(),
            "network",
            &json!({ "action": "set_exit", "id": pinned.id.as_str(), "exit": target }),
        );
        assert!(is_err, "{target} -> {err}");
    }
    assert!(matches!(
        ctx.profile_service().get(&pinned.id).unwrap().exit,
        PublicExit::Ssh(_)
    ));
    assert!(matches!(
        ctx.snapshot_ssh_exit(&pinned.id),
        Some(Exit::Ssh(ref s)) if s.private_key == EXIT_KEY
    ));
}
