#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::os::unix::net::UnixListener;
use std::thread;

use anclav_vmm_protocol::CONTROL_SOCKET;

use super::*;

/// A VMM of `version` that answers a status request and closes any other one,
/// as a VMM built before that request existed does.
fn vmm_closing_requests(dir: &std::path::Path, version: u32) -> thread::JoinHandle<()> {
    let listener = UnixListener::bind(dir.join(CONTROL_SOCKET)).unwrap();
    let status: VmStatus = serde_json::from_str(&format!(
        r#"{{"version":{version},"phase":"ready","pid":1,"phase_at_ms":0,"applied_revision":null,"error":null}}"#
    ))
    .unwrap();
    thread::spawn(move || {
        for conn in listener.incoming().take(2).flatten() {
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut writer = &conn;
            if recv::<ControlRequest>(&mut reader).unwrap() == ControlRequest::Status {
                send(
                    &mut writer,
                    &ControlResponse::Status {
                        status: status.clone(),
                    },
                )
                .unwrap();
            }
        }
    })
}

#[test]
fn a_running_vmm_that_closes_a_request_is_too_old_not_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let id = ProfileId::try_from("p1").unwrap();
    let machine = Machine {
        id: &id,
        dir: dir.path().to_path_buf(),
    };
    let vmm = vmm_closing_requests(dir.path(), CONTROL_VERSION - 1);
    let err = machine
        .set_host_build_mode(HostBuildMode::Restricted)
        .unwrap_err();
    vmm.join().unwrap();
    let old = err.downcast_ref::<VmmTooOld>();
    assert!(old.is_some_and(|old| old.0 == id), "{err}");
}

#[test]
fn with_no_vmm_the_machine_is_not_running() {
    let dir = tempfile::tempdir().unwrap();
    let id = ProfileId::try_from("p1").unwrap();
    let machine = Machine {
        id: &id,
        dir: dir.path().to_path_buf(),
    };
    let err = machine
        .set_host_build_mode(HostBuildMode::Restricted)
        .unwrap_err();
    assert_eq!(err.to_string(), "p1 is not running");
}

#[test]
fn a_current_vmm_that_closes_a_request_is_a_plain_failure_not_an_older_version() {
    let dir = tempfile::tempdir().unwrap();
    let id = ProfileId::try_from("p1").unwrap();
    let machine = Machine {
        id: &id,
        dir: dir.path().to_path_buf(),
    };
    let vmm = vmm_closing_requests(dir.path(), CONTROL_VERSION);
    let err = machine
        .set_host_build_mode(HostBuildMode::Restricted)
        .unwrap_err();
    vmm.join().unwrap();
    assert!(err.downcast_ref::<VmmTooOld>().is_none(), "{err}");
    assert!(err.to_string().contains("closed the request"), "{err}");
}
