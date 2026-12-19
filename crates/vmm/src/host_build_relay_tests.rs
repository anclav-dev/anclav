#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fs;
use std::os::unix::net::{UnixListener, UnixStream};

use anclav_guest_protocol::host_build::{
    HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use anclav_vmm_protocol::{HOST_BUILD_PATH_FILE, HOST_BUILD_SOCKET};

use super::{DISCONNECTED_REASON, resolve_target, serve};

fn sample_req() -> HostBuildWireRequest {
    HostBuildWireRequest::Run(HostBuildRun {
        project: "app".into(),
        program: "cargo".into(),
        args: vec!["check".into()],
        cwd_rel: None,
    })
}

#[test]
fn relay_round_trip_traversal_rejection_and_disconnected_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let relay_sock = dir.path().join(HOST_BUILD_SOCKET);
    let listener = crate::host_build::bind_socket(&relay_sock).unwrap();
    let run_dir = dir.path().to_path_buf();
    std::thread::spawn(move || serve(&listener, &run_dir));

    // 1. Missing host-build.path returns a clean Refused frame without hanging.
    let mut c1 = UnixStream::connect(&relay_sock).unwrap();
    write_frame(&mut c1, &sample_req(), MAX_REQUEST_BYTES).unwrap();
    let resp: HostBuildWireResponse = read_frame(&mut c1, MAX_RESPONSE_BYTES).unwrap();
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: DISCONNECTED_REASON.into()
        }
    );

    // 2. Path traversal and symlink escape outside run_dir are rejected.
    fs::write(dir.path().join(HOST_BUILD_PATH_FILE), "../escape.sock\n").unwrap();
    assert_eq!(resolve_target(dir.path()), None);
    let outside = tempfile::tempdir().unwrap();
    let outside_sock = outside.path().join("outside.sock");
    let _outside_listener = UnixListener::bind(&outside_sock).unwrap();
    std::os::unix::fs::symlink(&outside_sock, dir.path().join("link.sock")).unwrap();
    fs::write(dir.path().join(HOST_BUILD_PATH_FILE), "link.sock\n").unwrap();
    assert_eq!(resolve_target(dir.path()), None);

    let mut c2 = UnixStream::connect(&relay_sock).unwrap();
    write_frame(&mut c2, &sample_req(), MAX_REQUEST_BYTES).unwrap();
    let resp: HostBuildWireResponse = read_frame(&mut c2, MAX_RESPONSE_BYTES).unwrap();
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: DISCONNECTED_REASON.into()
        }
    );

    // 3. Valid plain socket filename inside run_dir relays framed messages end-to-end.
    let mock_sock = dir.path().join("fwd-1.sock");
    let mock_listener = UnixListener::bind(&mock_sock).unwrap();
    std::thread::spawn(move || {
        let (mut s, _) = mock_listener.accept().unwrap();
        let req: HostBuildWireRequest = read_frame(&mut s, MAX_REQUEST_BYTES).unwrap();
        assert_eq!(req, sample_req());
        write_frame(
            &mut s,
            &HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "RELAY_OK".into(),
                stderr: String::new(),
                duration_ms: 5,
            },
            MAX_RESPONSE_BYTES,
        )
        .unwrap();
    });
    fs::write(dir.path().join(HOST_BUILD_PATH_FILE), "fwd-1.sock\n").unwrap();
    let mut c3 = UnixStream::connect(&relay_sock).unwrap();
    write_frame(&mut c3, &sample_req(), MAX_REQUEST_BYTES).unwrap();
    let resp: HostBuildWireResponse = read_frame(&mut c3, MAX_RESPONSE_BYTES).unwrap();
    assert!(matches!(
        resp,
        HostBuildWireResponse::Completed { ref stdout, .. } if stdout == "RELAY_OK"
    ));
}
