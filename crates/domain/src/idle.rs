//! Machine idle state and activity reasons reported by `anclav-vmm`.

use serde::{Deserialize, Serialize};

/// Current phase of a running machine's idle monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleState {
    Active,
    Idle,
    Grace,
    KeepAwake,
    Disabled,
}

/// Signal that marked a running machine as active or postponed auto-stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleReason {
    Network,
    Cpu,
    Ssh,
    Terminal,
    Browser,
    Sync,
    Install,
    PortForward,
    HostBuild,
    Snooze,
}

/// Snapshot of a running machine's idle state included in `VmStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdleStatus {
    pub state: IdleState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reason: Option<IdleReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_at_s: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_state_and_reason_round_trip_as_snake_case() {
        for (state, expected) in [
            (IdleState::Active, "\"active\""),
            (IdleState::Idle, "\"idle\""),
            (IdleState::Grace, "\"grace\""),
            (IdleState::KeepAwake, "\"keep_awake\""),
            (IdleState::Disabled, "\"disabled\""),
        ] {
            let encoded = serde_json::to_string(&state).unwrap();
            assert_eq!(encoded, expected);
            assert_eq!(serde_json::from_str::<IdleState>(&encoded).unwrap(), state);
        }

        for (reason, expected) in [
            (IdleReason::Network, "\"network\""),
            (IdleReason::Cpu, "\"cpu\""),
            (IdleReason::Ssh, "\"ssh\""),
            (IdleReason::Terminal, "\"terminal\""),
            (IdleReason::Browser, "\"browser\""),
            (IdleReason::Sync, "\"sync\""),
            (IdleReason::Install, "\"install\""),
            (IdleReason::PortForward, "\"port_forward\""),
            (IdleReason::HostBuild, "\"host_build\""),
            (IdleReason::Snooze, "\"snooze\""),
        ] {
            let encoded = serde_json::to_string(&reason).unwrap();
            assert_eq!(encoded, expected);
            assert_eq!(serde_json::from_str::<IdleReason>(&encoded).unwrap(), reason);
        }
    }

    #[test]
    fn idle_status_omits_none_fields_and_round_trips() {
        let minimal = IdleStatus {
            state: IdleState::Active,
            last_reason: None,
            stop_at_s: None,
            cpu_percent: None,
        };
        let encoded = serde_json::to_string(&minimal).unwrap();
        assert_eq!(encoded, r#"{"state":"active"}"#);
        assert_eq!(serde_json::from_str::<IdleStatus>(&encoded).unwrap(), minimal);

        let full = IdleStatus {
            state: IdleState::Grace,
            last_reason: Some(IdleReason::PortForward),
            stop_at_s: Some(1_800_000_000),
            cpu_percent: Some(37),
        };
        let encoded_full = serde_json::to_string(&full).unwrap();
        assert_eq!(serde_json::from_str::<IdleStatus>(&encoded_full).unwrap(), full);
    }
}
