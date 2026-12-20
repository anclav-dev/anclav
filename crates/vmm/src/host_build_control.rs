//! Control-socket handlers and boot-time tool names for computer tools (ADR 0038),
//! supporting both local host-bridge mode and remote KVM relay mode.

use std::sync::atomic::Ordering;

use anclav_vmm_protocol::{ControlRequest, ControlResponse, VmSpec};

use crate::host_build::Live;

/// Plain tool names enabled at boot time for a running profile, from either
/// local `host_build` or remote KVM `host_build_relay`.
pub fn initial_tool_names(spec: &VmSpec, runs: bool) -> Vec<String> {
    if !runs {
        return Vec::new();
    }
    if let Some(hb) = spec
        .host_build
        .as_ref()
        .filter(|h| h.effective_mode().is_enabled())
    {
        return hb.enabled_tools.iter().map(|t| t.name.clone()).collect();
    }
    if let Some(relay) = spec.host_build_relay.as_ref() {
        return relay.enabled_tools.clone();
    }
    Vec::new()
}

/// Handles ADR 0038 computer-tool control socket requests on a running VMM.
pub fn handle_control(machine: &crate::control::Machine, req: ControlRequest) -> ControlResponse {
    match req {
        ControlRequest::HostBuildMode { mode } => {
            if let Some(ref live) = machine.host_build {
                live.set_mode(mode);
            }
            ControlResponse::Status {
                status: machine.board.get(),
            }
        }
        ControlRequest::ComputerTools {
            enabled_tools,
            read_roots,
        } => {
            if let Some(ref live) = machine.host_build {
                let (generation, names) = live.set_tools(enabled_tools, read_roots);
                machine.link.set_computer_tools_if_supported(generation, names);
            } else if let Some(ref relay_gen) = machine.host_build_relay {
                let generation = relay_gen.fetch_add(1, Ordering::AcqRel).saturating_add(1);
                let names = enabled_tools.into_iter().map(|t| t.name).collect();
                machine.link.set_computer_tools_if_supported(generation, names);
            }
            ControlResponse::Ok
        }
        ControlRequest::ToolGrant { tool_id, grant } => {
            if let Some(ref live) = machine.host_build {
                live.set_grant(&tool_id, grant);
            }
            ControlResponse::Ok
        }
        ControlRequest::ToolAsks => ControlResponse::ToolAsks {
            asks: machine.host_build.as_ref().map_or_else(Vec::new, Live::asks),
        },
        ControlRequest::AnswerToolAsk { ask_id, answer } => {
            if let Some(ref live) = machine.host_build {
                let _ = live.answer_ask(&ask_id, answer);
            }
            ControlResponse::Ok
        }
        ControlRequest::DrainToolRuns => ControlResponse::ToolRuns {
            runs: machine
                .host_build
                .as_ref()
                .map_or_else(Vec::new, Live::drain_runs),
        },
        _ => ControlResponse::Error {
            message: "not a computer tools request".into(),
        },
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::io::BufReader;
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::time::Duration;

    use anclav_guest_protocol::{
        GuestCapabilities, GuestMessage, HostMessage, PROTOCOL_VERSION, recv, recv_hello, send, send_hello,
    };
    use anclav_vmm_protocol::EnabledToolSpec;

    use super::*;

    #[test]
    fn older_protocol_13_guest_without_capability_is_never_sent_computer_tools() {
        let dir = tempfile::tempdir().unwrap();
        let board = Arc::new(crate::status::StatusBoard::new(dir.path().join("status.json")));
        let idle = Arc::new(crate::idle::Idle::new(anclav_vmm_protocol::IdlePolicy::default()));
        let ports =
            crate::port_forward::PortManager::new(dir.path().join("ports.sock"), Arc::clone(&board), &[]);
        let link = Arc::new(crate::guest::AgentLink::default());
        let (host_end, guest_end) = UnixStream::pair().unwrap();
        // Connect without advertising `computer_tools` capability.
        link.connected_for_test(host_end);
        // Simulate older guest hello wire round-trip (caps default to false).
        let mut old_buf = Vec::new();
        let hello = GuestMessage::Hello {
            protocol: PROTOCOL_VERSION,
            agent_version: "0.3.7".into(),
            applied_revision: None,
            sets_clock: true,
            moves_files: true,
        };
        send(&mut old_buf, &hello).unwrap();
        let (_, old_caps) = recv_hello(&mut BufReader::new(old_buf.as_slice())).unwrap();
        assert_eq!(old_caps, GuestCapabilities::default());

        let mut new_buf = Vec::new();
        send_hello(&mut new_buf, &hello, GuestCapabilities::ALL).unwrap();
        let (parsed, new_caps) = recv_hello(&mut BufReader::new(new_buf.as_slice())).unwrap();
        assert_eq!(parsed, hello);
        assert_eq!(new_caps, GuestCapabilities::ALL);

        // Verify capability-gated push works when supported (connected_for_test sets ALL).
        let machine = crate::control::Machine {
            run_dir: dir.path().to_owned(),
            projects: crate::projects::Projects::new(
                dir.path().to_owned(),
                dir.path().to_owned(),
                vec![],
                Arc::clone(&board),
                Arc::clone(&idle),
            ),
            board,
            link,
            net: crate::network::NetAsks::default(),
            idle,
            routes: crate::control::RouteTable::default(),
            book: Arc::new(crate::activity::Book::open(
                dir.path().join("activity.json"),
                jiff::tz::TimeZone::UTC,
            )),
            journal: Arc::new(crate::journal::Journal::new(dir.path(), false, &[])),
            host_build: None,
            host_build_relay: Some(Arc::new(AtomicU64::new(0))),
            ports,
        };
        let req = || ControlRequest::ComputerTools {
            enabled_tools: vec![EnabledToolSpec {
                id: "rust/cargo".into(),
                name: "cargo".into(),
                program_path: PathBuf::from("/usr/bin/cargo"),
            }],
            read_roots: vec![],
        };
        // 1. Older guest without capability must NOT receive HostMessage::ComputerTools.
        machine
            .link
            .set_capabilities_for_test(GuestCapabilities::default());
        assert_eq!(handle_control(&machine, req()), ControlResponse::Ok);
        let mut guest_r = BufReader::new(guest_end);
        guest_r
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(120)))
            .unwrap();
        assert!(
            recv::<HostMessage>(&mut guest_r).is_err(),
            "older guest without computer_tools capability must not be sent HostMessage::ComputerTools"
        );

        // 2. Newer guest advertising capability DOES receive HostMessage::ComputerTools.
        machine.link.set_capabilities_for_test(GuestCapabilities::ALL);
        assert_eq!(handle_control(&machine, req()), ControlResponse::Ok);
        assert_eq!(
            recv::<HostMessage>(&mut guest_r).unwrap(),
            HostMessage::ComputerTools {
                tools: vec!["cargo".into()]
            }
        );
    }
}
