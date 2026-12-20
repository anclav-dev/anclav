#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::path::PathBuf;

use anclav_domain::{KeyName, SSH_PORT, Server, ServerHost, ServerId, ServerKey, ServerName, ServerUser};

use super::*;
use crate::reconnect::Link;

#[test]
fn valid_reverse_name_allows_plain_ascii_kebab_and_rejects_shell_chars() {
    for ok in ["api-proxy", "host-build", "a", "x1-y2"] {
        assert!(valid_reverse_name(ok).is_ok(), "{ok}");
    }
    for bad in ["", "-lead", "trail-", "A", "a_b", "a/b", "a b", "a;rm"] {
        assert!(valid_reverse_name(bad).is_err(), "{bad}");
    }
}

#[test]
fn link_tracks_api_proxy_and_host_build_simultaneously_per_remote_run() {
    let mut link = Link::default();
    link.opened();
    let dir = PathBuf::from("/tmp/anclav/m-1234567890ab");
    let vp = dir.join("vp-1-0.sock");
    let hb = dir.join("hb-1-0.sock");

    assert!(link.want_reverse(vp.clone(), "/r/p1".into()));
    assert!(link.want_reverse_named(hb.clone(), "/r/p1".into(), HOST_BUILD_NAME.into()));
    assert_eq!(link.pending_reverse().len(), 2);

    link.set_reverse(
        "/r/p1",
        API_PROXY_NAME,
        "/r/p1/api-proxy-1.sock".into(),
        vp.clone(),
        1,
    );
    link.set_reverse(
        "/r/p1",
        HOST_BUILD_NAME,
        "/r/p1/host-build-1.sock".into(),
        hb.clone(),
        1,
    );
    assert!(link.pending_reverse().is_empty());

    // Rotating host-build to a new local socket preserves active_local for `-O cancel -R`.
    let hb2 = dir.join("hb-1-1.sock");
    assert!(link.want_reverse_named(hb2.clone(), "/r/p1".into(), HOST_BUILD_NAME.into()));
    let pending = link.pending_reverse();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].local, hb2);
    assert_eq!(pending[0].active_local.as_ref(), Some(&hb));
    link.set_reverse(
        "/r/p1",
        HOST_BUILD_NAME,
        "/r/p1/host-build-2.sock".into(),
        hb2.clone(),
        2,
    );

    // Forgetting only host-build keeps api-proxy intact.
    let removed = link.forget_reverse_named("/r/p1", HOST_BUILD_NAME).unwrap();
    assert_eq!(removed.name, HOST_BUILD_NAME);
    assert_eq!(removed.local, hb2);
    assert_eq!(removed.active_local.as_ref(), Some(&hb2));
    assert_eq!(link.reverse_forwards.len(), 1);
    assert_eq!(link.reverse_forwards[0].name, API_PROXY_NAME);

    // Re-adding host-build and forgetting the whole dir clears both.
    assert!(link.want_reverse_named(hb, "/r/p1".into(), HOST_BUILD_NAME.into()));
    let both = link.forget_reverse_under(&dir);
    assert_eq!(both.len(), 2);
    assert!(link.reverse_forwards.is_empty());
}

fn sample_server() -> Server {
    Server::new(
        ServerId::try_from("0123456789abcdef").unwrap(),
        ServerName::try_from("vps").unwrap(),
        ServerHost::try_from("203.0.113.10").unwrap(),
        SSH_PORT,
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    )
}

fn call_text(call: &Call) -> String {
    call.args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn stale_teardown_cancels_tunnel_without_remote_rm_while_normal_teardown_cleans_remote() {
    let dir = tempfile::tempdir().unwrap();
    let remote = SshRemote::new(
        PathBuf::from("/bin/true"),
        dir.path().to_path_buf(),
        dir.path().to_path_buf(),
        |id| PathBuf::from(format!("/tmp/{id}.kh")),
    );
    let server = sample_server();
    let rev = ReverseForward {
        name: API_PROXY_NAME.to_owned(),
        local: PathBuf::from("/tmp/anclav/m-abc/vp-11-0.sock"),
        remote_run: "/r/p1".to_owned(),
        active_remote: Some("/r/p1/api-proxy-1.sock".to_owned()),
        active_local: Some(PathBuf::from("/tmp/anclav/m-abc/vp-11-0.sock")),
        forwarded_on: 1,
        sock_gen: 1,
    };

    let stale_calls = remote.reverse_teardown_calls(&server, &rev, false);
    assert_eq!(stale_calls.len(), 1);
    let cancel_line = call_text(&stale_calls[0].0);
    assert!(
        cancel_line.contains("-O cancel -R /r/p1/api-proxy-1.sock:/tmp/anclav/m-abc/vp-11-0.sock"),
        "{cancel_line}"
    );
    assert!(!cancel_line.contains("rm -f"), "{cancel_line}");
    assert!(!cancel_line.contains(".path"), "{cancel_line}");

    let full_calls = remote.reverse_teardown_calls(&server, &rev, true);
    assert_eq!(full_calls.len(), 2);
    assert_eq!(call_text(&full_calls[0].0), cancel_line);
    let clean_line = call_text(&full_calls[1].0);
    assert!(
        clean_line.contains("rm -f '/r/p1/api-proxy-'*.sock '/r/p1/api-proxy.path'"),
        "{clean_line}"
    );
}

#[test]
fn forget_stale_reverse_helpers_remove_only_matching_entries() {
    let dir = tempfile::tempdir().unwrap();
    let kh = dir.path().to_path_buf();
    let remote = SshRemote::new(
        PathBuf::from("/bin/true"),
        dir.path().to_path_buf(),
        dir.path().to_path_buf(),
        move |id| kh.join(format!("{id}.kh")),
    );
    let server = sample_server();
    let vp = dir.path().join("vp-1-0.sock");
    let hb = dir.path().join("hb-1-0.sock");
    {
        let mut all = remote.lock();
        let link = &mut all.entry(server.id.clone()).or_default().link;
        link.opened();
        link.want_reverse(vp.clone(), "/r/p1".into());
        link.want_reverse_named(hb.clone(), "/r/p1".into(), HOST_BUILD_NAME.into());
    }
    remote.forget_stale_reverse_under(&server, &vp);
    {
        let all = remote.lock();
        let left = &all.get(&server.id).unwrap().link.reverse_forwards;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, HOST_BUILD_NAME);
    }
    remote.forget_stale_reverse_named(&server, "/r/p1", HOST_BUILD_NAME);
    assert!(
        remote
            .lock()
            .get(&server.id)
            .unwrap()
            .link
            .reverse_forwards
            .is_empty()
    );
}
