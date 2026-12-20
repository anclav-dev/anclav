use super::*;
use crate::servers::view;
use anclav_domain::{KeyName, SSH_PORT, Server, ServerHost, ServerId, ServerKey, ServerName, ServerUser};

const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

fn sample_conf(port: u16) -> String {
    format!(
        "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\n\
         [Peer]\nPublicKey = {PUBLIC}\nEndpoint = vpn.example.com:{port}\nAllowedIPs = 0.0.0.0/0\n"
    )
}

fn sample_wg(port: u16) -> WireGuard {
    WireGuard::from_conf(&sample_conf(port)).unwrap()
}

#[test]
fn pending_server_wg_evicts_oldest_and_consumes_once() {
    let pending = PendingServerWg::default();
    let now = Instant::now();
    let mut tokens = Vec::new();
    for i in 0..MAX_PENDING_WG + 2 {
        let port = 51800 + u16::try_from(i).unwrap();
        tokens.push((pending.store_at(sample_wg(port), now), port));
    }
    assert!(pending.take_at(&tokens[0].0, now).is_none());
    assert!(pending.take_at(&tokens[1].0, now).is_none());
    for (token, port) in tokens.iter().skip(2) {
        let (got, created_at) = pending.take_at(token, now).unwrap();
        assert_eq!(got.endpoint.port, *port);
        assert_eq!(created_at, now);
        assert!(pending.take_at(token, now).is_none());
    }
    assert!(pending.take_at("missing-token", now).is_none());
}

#[test]
fn pending_server_wg_expires_and_restore_preserves_original_ttl() {
    let pending = PendingServerWg::default();
    let start = Instant::now();
    let token = pending.store_at(sample_wg(51820), start);
    let expired = start + PENDING_WG_TTL + Duration::from_secs(1);
    assert!(pending.take_at(&token, expired).is_none());

    // Restoring near the end of the TTL does not extend expiry past start + TTL.
    let token2 = pending.store_at(sample_wg(51821), start);
    let mid = start + PENDING_WG_TTL.saturating_sub(Duration::from_secs(5));
    let (wg2, created_at) = pending.take_at(&token2, mid).unwrap();
    assert_eq!(created_at, start);
    pending.restore_at(
        PendingRestore {
            token: token2.clone(),
            wg: wg2.clone(),
            created_at,
        },
        mid,
    );
    assert!(pending.take_at(&token2, mid + Duration::from_secs(1)).is_some());

    // Restoring after TTL has already passed drops the entry immediately.
    pending.restore_at(
        PendingRestore {
            token: token2.clone(),
            wg: wg2,
            created_at,
        },
        expired,
    );
    assert!(pending.take_at(&token2, expired).is_none());
}

#[test]
fn pending_server_wg_debug_prints_count_only_never_tokens() {
    let pending = PendingServerWg::default();
    let token = pending.store(sample_wg(51820));
    let dbg = format!("{pending:?}");
    assert!(dbg.contains("count: 1"), "{dbg}");
    assert!(!dbg.contains(&token), "{dbg}");
    assert!(!dbg.contains(PRIVATE), "{dbg}");
}

#[test]
fn resolve_route_handles_wireguard_tokens_and_missing_token_error() {
    let pending = PendingServerWg::default();
    let token = pending.store(sample_wg(51820));
    let input = RouteInput {
        kind: "wireguard".into(),
        token: Some(token),
        ..RouteInput::default()
    };
    let (exit, restore) = resolve_route(&input, &Exit::None, &pending).unwrap();
    let Exit::WireGuard(wg) = exit else {
        unreachable!("expected Exit::WireGuard")
    };
    assert_eq!(wg.endpoint.to_string(), "vpn.example.com:51820");
    assert!(restore.is_some());

    // Consuming the same token twice fails cleanly with wireguardMissing.
    let err = resolve_route(&input, &Exit::None, &pending).unwrap_err();
    assert_eq!(err.code, Code::ServerValue);
    assert_eq!(
        err.params.get("why").map(String::as_str),
        Some("wireguardMissing")
    );

    // Restoring makes the token usable again (e.g. after fixing a form typo).
    pending.restore(restore.unwrap());
    assert!(resolve_route(&input, &Exit::None, &pending).is_ok());

    // Missing token field also returns wireguardMissing.
    let no_token = RouteInput {
        kind: "wireguard".into(),
        ..RouteInput::default()
    };
    let err = resolve_route(&no_token, &Exit::None, &pending).unwrap_err();
    assert_eq!(err.code, Code::ServerValue);
    assert_eq!(
        err.params.get("why").map(String::as_str),
        Some("wireguardMissing")
    );
}

#[test]
fn route_input_debug_redacts_password_and_token() {
    let input = RouteInput {
        kind: "socks5".into(),
        endpoint: Some("proxy.example:1080".into()),
        user: Some("alice".into()),
        password: Some("super-secret-pw".into()),
        names: None,
        token: Some("secret-token-value".into()),
        ..RouteInput::default()
    };
    let dbg = format!("{input:?}");
    assert!(!dbg.contains("super-secret-pw"), "{dbg}");
    assert!(!dbg.contains("secret-token-value"), "{dbg}");
}

#[test]
fn read_wireguard_conf_enforces_size_limit_and_regular_file_check() {
    let tmp = tempfile::tempdir().unwrap();
    let valid_path = tmp.path().join("wg0.conf");
    std::fs::write(&valid_path, sample_conf(51820)).unwrap();
    let wg = read_wireguard_conf(&valid_path).unwrap();
    assert_eq!(wg.endpoint.to_string(), "vpn.example.com:51820");

    let huge_path = tmp.path().join("huge.conf");
    std::fs::write(&huge_path, vec![b'a'; MAX_WG_CONF_BYTES + 1]).unwrap();
    let err = read_wireguard_conf(&huge_path).unwrap_err();
    assert_eq!(err.code, Code::WireGuard);

    // Non-regular files (directories, FIFOs) are rejected without blocking.
    let dir_err = read_wireguard_conf(tmp.path()).unwrap_err();
    assert_eq!(dir_err.code, Code::WireGuard);

    #[cfg(unix)]
    {
        let fifo = tmp.path().join("pipe.conf");
        let status = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(status.success());
        let fifo_err = read_wireguard_conf(&fifo).unwrap_err();
        assert_eq!(fifo_err.code, Code::WireGuard);
    }
}

#[test]
fn server_view_and_picked_view_expose_wireguard_public_fields_only() {
    let wg = sample_wg(51820);
    let picked = PickedWireGuardView {
        token: "tok123".into(),
        endpoint: wg.endpoint.to_string(),
        address: format!("{}/{}", wg.address.addr, wg.address.prefix),
    };
    let picked_json = serde_json::to_string(&picked).unwrap();
    assert!(!picked_json.contains(PRIVATE), "{picked_json}");
    assert!(picked_json.contains("vpn.example.com:51820"), "{picked_json}");
    assert!(picked_json.contains("10.66.0.2/32"), "{picked_json}");

    let mut server = Server::new(
        ServerId::try_from("0123456789abcdef").unwrap(),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("box.example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    server.route = Exit::WireGuard(Box::new(wg)).public();
    let sv = view(&server);
    assert_eq!(sv.route.kind, "wireguard");
    assert_eq!(sv.route.endpoint.as_deref(), Some("vpn.example.com:51820"));
    assert_eq!(sv.route.address.as_deref(), Some("10.66.0.2/32"));
    let sv_json = serde_json::to_string(&sv).unwrap();
    assert!(!sv_json.contains(PRIVATE), "{sv_json}");
}

#[test]
fn pending_server_wg_clear_all_invalidates_pending_tokens() {
    let pending = PendingServerWg::default();
    let t1 = pending.store(sample_wg(51820));
    let t2 = pending.store(sample_wg(51821));
    pending.clear_all();
    assert!(pending.take(&t1).is_none());
    assert!(pending.take(&t2).is_none());
    assert!(format!("{pending:?}").contains("count: 0"));
}

#[test]
fn read_wireguard_conf_file_validates_regular_bounded_utf8_files() {
    let tmp = tempfile::tempdir().unwrap();
    let valid_path = tmp.path().join("wg0.conf");
    std::fs::write(&valid_path, sample_conf(51820)).unwrap();
    let wg = read_wireguard_conf_file(&valid_path).unwrap();
    assert_eq!(wg.endpoint.to_string(), "vpn.example.com:51820");

    let bad_utf8 = tmp.path().join("bin.conf");
    std::fs::write(&bad_utf8, [0xff, 0xfe, 0xfd]).unwrap();
    assert_eq!(read_wireguard_conf_file(&bad_utf8).unwrap_err().code, Code::WireGuard);

    let huge_path = tmp.path().join("huge.conf");
    std::fs::write(&huge_path, vec![b'a'; MAX_WG_CONF_BYTES + 1]).unwrap();
    assert_eq!(
        read_wireguard_conf_file(&huge_path).unwrap_err().code,
        Code::WireGuard
    );
    assert_eq!(read_wireguard_conf_file(tmp.path()).unwrap_err().code, Code::WireGuard);
}
