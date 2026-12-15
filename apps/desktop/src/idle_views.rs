//! Machine idle status serialized for the page (`views.rs`).

use anclav_app::RuntimeStatus;
use anclav_domain::{IdleReason, IdleState, IdleStatus};
use serde::Serialize;

use crate::views::Doing;

/// Snapshot of a running machine's smart idle monitor for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdleStatusView {
    pub state: IdleState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_reason: Option<IdleReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_at_s: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<u8>,
}

impl From<IdleStatus> for IdleStatusView {
    fn from(status: IdleStatus) -> Self {
        Self {
            state: status.state,
            last_reason: status.last_reason,
            stop_at_s: status.stop_at_s,
            cpu_percent: status.cpu_percent,
        }
    }
}

/// Maps a machine's runtime status to its idle view (`None` while stopped or transitioning).
pub fn idle_status(status: &RuntimeStatus, doing: Option<Doing>) -> Option<IdleStatusView> {
    if doing.is_some() {
        return None;
    }
    match status {
        RuntimeStatus::Running { idle, .. } => idle.map(IdleStatusView::from),
        RuntimeStatus::Stopped { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_status_view_serializes_camel_case_fields_and_snake_case_enums() {
        let minimal = IdleStatusView::from(IdleStatus {
            state: IdleState::KeepAwake,
            last_reason: None,
            stop_at_s: None,
            cpu_percent: None,
        });
        assert_eq!(
            serde_json::to_value(minimal).unwrap(),
            serde_json::json!({ "state": "keep_awake" })
        );

        let full = IdleStatusView::from(IdleStatus {
            state: IdleState::Grace,
            last_reason: Some(IdleReason::PortForward),
            stop_at_s: Some(1_800_000_120),
            cpu_percent: Some(42),
        });
        assert_eq!(
            serde_json::to_value(full).unwrap(),
            serde_json::json!({
                "state": "grace",
                "lastReason": "port_forward",
                "stopAtS": 1_800_000_120,
                "cpuPercent": 42,
            })
        );
    }

    #[test]
    fn idle_status_is_none_when_stopped_or_transitioning() {
        let stopped = RuntimeStatus::Stopped {
            last: None,
            applied_revision: None,
            error: None,
            idle: false,
        };
        assert_eq!(idle_status(&stopped, None), None);
        let running = RuntimeStatus::Running {
            phase: anclav_app::MachinePhase::Ready,
            applied_revision: Some(1),
            error: None,
            exit: None,
            identity: None,
            network: None,
            projects: Vec::new(),
            browser: None,
            install: None,
            outdated: false,
            memory_given_back: 0,
            reach: anclav_app::MachineReach::Local,
            ports: Vec::new(),
            idle: Some(IdleStatus {
                state: IdleState::Active,
                last_reason: Some(IdleReason::Terminal),
                stop_at_s: None,
                cpu_percent: Some(5),
            }),
        };
        assert!(idle_status(&running, None).is_some());
        assert_eq!(idle_status(&running, Some(Doing::Starting)), None);
        assert_eq!(idle_status(&running, Some(Doing::Stopping)), None);
    }
}
