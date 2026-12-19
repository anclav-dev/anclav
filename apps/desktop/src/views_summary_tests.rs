//! What a profile row says of the machine's hardware and idle state.

use anclav_domain::PublicExit;

use super::*;

#[test]
fn summary_hardware_reports_neoverse_n1_when_persona_is_disabled() {
    use anclav_domain::{CpuChoice, CpuModelId, CustomCpu};

    let status = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    let mut p = profile("plain-cpu");
    p.device.cpu = CpuChoice::Model(CpuModelId::CortexA76);
    p.persona_enabled = false;
    assert_eq!(summary(&p, &status, None).hardware.cpu, "Neoverse-N1");

    p.persona_enabled = true;
    assert_eq!(summary(&p, &status, None).hardware.cpu, "Cortex-A76");

    // Even a custom MIDR collapses to the neutral Neoverse-N1 default while persona is off.
    p.device.cpu = CpuChoice::Custom(CustomCpu::new(0x410f_d070, CpuModelId::CortexA57).unwrap());
    p.persona_enabled = false;
    assert_eq!(summary(&p, &status, None).hardware.cpu, "Neoverse-N1");

    p.persona_enabled = true;
    assert_eq!(summary(&p, &status, None).hardware.cpu, "");

    p.agents_enabled = false;
    assert!(!summary(&p, &status, None).agents_enabled);
    p.agents_enabled = true;
    assert!(summary(&p, &status, None).agents_enabled);
}

#[test]
fn summary_reports_keep_awake_and_idle_only_when_running_and_not_busy() {
    use anclav_domain::{IdleReason, IdleState, IdleStatus};

    let mut p = profile("idle-check");
    p.keep_awake = true;
    let mut status = running(MachinePhase::Ready, 1, PublicExit::None);
    if let RuntimeStatus::Running { idle, .. } = &mut status {
        *idle = Some(IdleStatus {
            state: IdleState::Grace,
            last_reason: Some(IdleReason::Terminal),
            stop_at_s: Some(1_800_000_060),
            cpu_percent: Some(12),
        });
    }
    let json = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert_eq!(json["keepAwake"], true);
    assert_eq!(json["idle"]["state"], "grace");
    assert_eq!(json["idle"]["lastReason"], "terminal");
    assert!(summary(&p, &status, Some(Doing::Stopping)).idle.is_none());
}
