use std::num::NonZeroU16;

use anclav_app::{ServerStore, ServerVault};
use anclav_domain::{
    PrivateKey, PublicKey, Server, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets, ServerUser,
    ssh_host_key_fingerprint,
};
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::tests::{assert_no_nulls, call_tool, enable_mcp};
use crate::ctx::Ctx;

const SAMPLE_HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
const SAMPLE_PRIV_KEY: &str =
    "-----BEGIN OPENSSH PRIVATE KEY-----\nMCP-PRIVATE-KEY-NEVER-EXPOSED\n-----END OPENSSH PRIVATE KEY-----\n";

fn assert_no_ssh_secrets(value: &serde_json::Value) {
    let raw = serde_json::to_string(value).unwrap();
    assert!(!raw.contains("MCP-PRIVATE-KEY-NEVER-EXPOSED"), "{raw}");
    assert!(!raw.contains("mcp-super-passphrase"), "{raw}");
}

#[test]
fn mcp_set_exit_ssh_rejects_missing_host_key_relative_path_and_inline_password() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(81);
    let pid = ctx
        .profile_service()
        .create("SshMcp", &mut rng)
        .unwrap()
        .id
        .as_str()
        .to_owned();
    let key_file = dir.path().join("id_ed25519");
    std::fs::write(&key_file, SAMPLE_PRIV_KEY).unwrap();

    // Missing ssh_host_key is refused (never blind-TOFU from an MCP agent).
    let (err_msg, is_err) = call_tool(
        &ctx,
        1,
        "network",
        &json!({
            "action": "set_exit", "id": pid, "exit": "ssh",
            "ssh_host": "vps.example.com", "ssh_port": 2222, "ssh_user": "ops",
            "ssh_key_file": key_file.to_str().unwrap(),
        }),
    );
    assert!(
        is_err && err_msg.as_str().unwrap().contains("ssh_host_key"),
        "{err_msg}"
    );

    // Relative key file path is refused cleanly.
    let (_, is_err) = call_tool(
        &ctx,
        2,
        "network",
        &json!({
            "action": "set_exit", "id": pid, "exit": "ssh://ops@vps.example.com:2222",
            "ssh_host_key": SAMPLE_HOST_KEY, "ssh_key_file": "relative/id_ed25519",
        }),
    );
    assert!(is_err);

    // Inline password in ssh:// URL is refused without leaking it.
    let (pw_err, is_err) = call_tool(
        &ctx,
        3,
        "network",
        &json!({
            "action": "set_exit", "id": pid, "exit": "ssh://ops:never-echo-pw@vps.example.com:2222",
            "ssh_host_key": SAMPLE_HOST_KEY, "ssh_key_file": key_file.to_str().unwrap(),
        }),
    );
    assert!(
        is_err && !pw_err.as_str().unwrap().contains("never-echo-pw"),
        "{pw_err}"
    );
}

#[test]
fn mcp_set_exit_ssh_explicit_and_profile_views_never_leak_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let mut rng = StdRng::seed_from_u64(82);

    let pid = ctx
        .profile_service()
        .create("SshMcp", &mut rng)
        .unwrap()
        .id
        .as_str()
        .to_owned();
    let key_file = dir.path().join("id_ed25519");
    let pass_file = dir.path().join("passphrase");
    std::fs::write(&key_file, SAMPLE_PRIV_KEY).unwrap();
    std::fs::write(&pass_file, "mcp-super-passphrase\r\n").unwrap();

    // Explicit ssh exit succeeds and returns compact non-secret exit_detail.
    let (set_res, is_err) = call_tool(
        &ctx,
        4,
        "network",
        &json!({
            "action": "set_exit", "id": pid, "exit": "ssh",
            "ssh_host": "vps.example.com", "ssh_port": 2222, "ssh_user": "ops",
            "ssh_host_key": SAMPLE_HOST_KEY,
            "ssh_key_file": key_file.to_str().unwrap(),
            "ssh_passphrase_file": pass_file.to_str().unwrap(),
            "names": "proxy",
        }),
    );
    assert!(!is_err, "{set_res}");
    assert_no_nulls(&set_res);
    let expected_fp = ssh_host_key_fingerprint(SAMPLE_HOST_KEY).unwrap();
    assert_eq!(set_res["exit"], "ssh://ops@vps.example.com:2222");
    assert_eq!(set_res["exit_detail"]["kind"], "ssh");
    assert_eq!(set_res["exit_detail"]["host"], "vps.example.com");
    assert_eq!(set_res["exit_detail"]["port"], 2222);
    assert_eq!(set_res["exit_detail"]["user"], "ops");
    assert_eq!(set_res["exit_detail"]["fingerprint"], expected_fp);
    assert_eq!(set_res["exit_detail"]["names"], "proxy");
    assert_eq!(set_res["exit_detail"]["has_passphrase"], true);
    assert_no_ssh_secrets(&set_res);

    // profiles show and profiles list expose the same safe ssh exit_detail.
    let (shown, is_err) = call_tool(&ctx, 5, "profiles", &json!({ "action": "show", "id": pid }));
    assert!(!is_err, "{shown}");
    assert_no_nulls(&shown);
    assert_eq!(shown["exit"], "ssh://ops@vps.example.com:2222");
    assert_eq!(shown["exit_detail"]["kind"], "ssh");
    assert_eq!(shown["exit_detail"]["fingerprint"], expected_fp);
    assert_eq!(shown["exit_detail"]["has_passphrase"], true);
    assert_no_ssh_secrets(&shown);

    let (listed, is_err) = call_tool(&ctx, 6, "profiles", &json!({ "action": "list" }));
    assert!(!is_err, "{listed}");
    assert_no_nulls(&listed);
    assert_eq!(listed["profiles"][0]["exit_detail"]["kind"], "ssh");
    assert_eq!(listed["profiles"][0]["exit_detail"]["fingerprint"], expected_fp);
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

    // Once known_hosts is pinned, ssh_server resolves key & host key inside Rust.
    std::fs::write(
        ctx.servers.known_hosts(&sid),
        format!("198.51.100.55 {SAMPLE_HOST_KEY}\n"),
    )
    .unwrap();
    let (res, is_err) = call_tool(
        &ctx,
        2,
        "network",
        &json!({
            "action": "set_exit",
            "id": pid,
            "exit": "ssh",
            "ssh_server": sid.as_str(),
            "names": "host",
        }),
    );
    assert!(!is_err, "{res}");
    assert_no_nulls(&res);
    assert_eq!(res["exit"], "ssh://anclav@198.51.100.55");
    assert_eq!(res["exit_detail"]["kind"], "ssh");
    assert_eq!(res["exit_detail"]["port"], 22);
    assert_eq!(res["exit_detail"]["names"], "host");
    assert_eq!(res["exit_detail"]["has_passphrase"], false);
    assert!(
        !serde_json::to_string(&res)
            .unwrap()
            .contains("MCP-PRIVATE-KEY-NEVER-EXPOSED")
    );

    // probe_ssh_host_key rejects invalid host and port 0 before touching the network.
    let (_, bad_host) = call_tool(
        &ctx,
        3,
        "network",
        &json!({ "action": "probe_ssh_host_key", "host": "-oProxyCommand=evil" }),
    );
    assert!(bad_host);
    let (_, bad_port) = call_tool(
        &ctx,
        4,
        "network",
        &json!({ "action": "probe_ssh_host_key", "host": "198.51.100.55", "port": 0 }),
    );
    assert!(bad_port);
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
        assert!(
            err.as_str().unwrap().contains("ssh_server uses the saved server"),
            "{err}"
        );
    }
}
