//! Unit tests for telling anclav's machines from other programs as the cause
//! of host pressure (`host_pressure_cause.rs`), the machines' shares
//! (`machines_share`), and the `host_pressure` JSON contract.

use super::super::probe::{CpuSample, MachinesShare, MemorySample, PressureSample, machines_share};
use super::super::view::{
    HeavyMachineView, HostPressureView, LoadShareView, PressureCause, PressureLevel, SevereSinceView,
};
use super::super::{GIB, MIB, PressureState};
use super::{CPU_CAUSE, MEMORY_CAUSE};

use PressureCause::{Machines, Mixed, OtherPrograms};
use PressureLevel::{Elevated, Severe};

fn machine(id: &str, mem_mib: u64, cpu_percent: Option<f64>) -> HeavyMachineView {
    HeavyMachineView {
        id: id.to_owned(),
        name: id.to_owned(),
        memory_bytes: mem_mib * MIB,
        cpu_percent,
    }
}

/// Feeds `shares` one by one at `level` and returns the cause after each.
fn causes(bands: super::CauseBands, shares: &[f64]) -> Vec<PressureCause> {
    let mut prev: Option<LoadShareView> = None;
    shares
        .iter()
        .map(|&share| {
            prev = bands.track(Severe, prev, Some(share));
            prev.map_or(Mixed, |v| v.cause)
        })
        .collect()
}

#[test]
fn cpu_cause_follows_the_machines_share_of_the_whole_processor() {
    // The reported case: a saturated computer whose only machine uses 1 %.
    let first = CPU_CAUSE.track(Severe, None, Some(1.0));
    assert_eq!(
        first,
        Some(LoadShareView {
            cause: OtherPrograms,
            machines_percent: 1.0,
        })
    );
    assert_eq!(causes(CPU_CAUSE, &[14.9]), [OtherPrograms]);
    assert_eq!(causes(CPU_CAUSE, &[15.0]), [Mixed]);
    assert_eq!(causes(CPU_CAUSE, &[49.9]), [Mixed]);
    assert_eq!(causes(CPU_CAUSE, &[50.0]), [Machines]);
    assert_eq!(causes(CPU_CAUSE, &[97.0]), [Machines]);
}

#[test]
fn cpu_cause_hysteresis_holds_the_message_through_poll_jitter() {
    // Machines enter at 50, stay down to 40; below 40 the load is shared.
    assert_eq!(
        causes(CPU_CAUSE, &[55.0, 45.0, 40.0, 39.9, 45.0, 50.0]),
        [Machines, Machines, Machines, Mixed, Mixed, Machines]
    );
    // Other programs enter below 15, stay up to 20; at 20 the load is shared.
    assert_eq!(
        causes(CPU_CAUSE, &[10.0, 18.0, 19.9, 20.0, 18.0, 14.9]),
        [
            OtherPrograms,
            OtherPrograms,
            OtherPrograms,
            Mixed,
            Mixed,
            OtherPrograms
        ]
    );
    // A big swing still switches at once in either direction.
    assert_eq!(
        causes(CPU_CAUSE, &[2.0, 70.0, 3.0]),
        [OtherPrograms, Machines, OtherPrograms]
    );
}

#[test]
fn memory_cause_uses_its_own_bands() {
    assert_eq!(
        causes(MEMORY_CAUSE, &[40.0, 33.0, 31.9, 39.9, 40.0]),
        [Machines, Machines, Mixed, Mixed, Machines]
    );
    // 2.8 GB of a 16 GB computer (17.5 %) under pressure: shared, not the machines.
    assert_eq!(causes(MEMORY_CAUSE, &[17.5]), [Mixed]);
    assert_eq!(
        causes(MEMORY_CAUSE, &[12.0, 19.0, 20.0]),
        [OtherPrograms, OtherPrograms, Mixed]
    );
}

#[test]
fn calm_resets_and_unknown_share_keeps_the_last_known_view() {
    let machines = CPU_CAUSE.track(Elevated, None, Some(60.0));
    assert_eq!(machines.map(|v| v.cause), Some(Machines));
    // A machine whose CPU use is not read yet: keep the last view.
    assert_eq!(CPU_CAUSE.track(Severe, machines, None), machines);
    assert_eq!(CPU_CAUSE.track(Severe, machines, Some(f64::NAN)), machines);
    assert_eq!(CPU_CAUSE.track(Severe, None, None), None);
    // Calm drops it, so the next episode starts without the old hysteresis.
    assert_eq!(CPU_CAUSE.track(PressureLevel::None, machines, Some(60.0)), None);
    // Out-of-range shares are clamped.
    let clamped = CPU_CAUSE.track(Severe, None, Some(140.0));
    assert_eq!(clamped.map(|v| v.machines_percent), Some(100.0));
    let negative = CPU_CAUSE.track(Severe, None, Some(-3.0));
    assert_eq!(
        negative.map(|v| (v.cause, v.machines_percent)),
        Some((OtherPrograms, 0.0))
    );
}

#[test]
fn machines_share_sums_cpu_only_when_every_machine_is_known() {
    let none_running = machines_share(&[], Some(16 * GIB));
    assert_eq!(none_running.cpu_percent, Some(0.0));
    assert_eq!(none_running.memory_percent, Some(0.0));

    let known = [machine("a", 2048, Some(30.0)), machine("b", 2048, Some(12.5))];
    let share = machines_share(&known, Some(16 * GIB));
    assert_eq!(share.cpu_percent, Some(42.5));
    assert_eq!(share.memory_percent, Some(25.0));

    let fresh = [machine("a", 2048, Some(30.0)), machine("b", 1024, None)];
    assert_eq!(machines_share(&fresh, Some(16 * GIB)).cpu_percent, None);

    let unknown_size = machines_share(&known, None);
    assert_eq!(unknown_size.memory_percent, None);
    let overfull = machines_share(
        &[machine("a", 40 * 1024, Some(70.0)), machine("b", 1, Some(60.0))],
        Some(16 * GIB),
    );
    assert_eq!(overfull.cpu_percent, Some(100.0));
    assert_eq!(overfull.memory_percent, Some(100.0));
}

#[test]
fn state_reports_other_programs_for_a_saturated_computer_with_an_idle_machine() {
    let mut state = PressureState::default();
    let hot = |machines_cpu: Option<f64>, memory: PressureLevel| PressureSample {
        memory: MemorySample::Direct(memory),
        cpu: CpuSample {
            psi_some_avg60: None,
            load_per_core: Some(2.6),
            vmm_cpu_percent: machines_cpu,
        },
        machines: MachinesShare {
            cpu_percent: machines_cpu,
            memory_percent: Some(17.5),
        },
        profiles: vec![machine("anclav", 2867, machines_cpu)],
        ..PressureSample::default()
    };
    // First read: the machine's CPU use is not known yet.
    let first = state.apply(hot(None, Severe), 1_000);
    assert_eq!(first.cpu, Elevated);
    assert_eq!(first.cpu_share, None);
    assert_eq!(first.memory_share.map(|v| v.cause), Some(Mixed));

    let second = state.apply(hot(Some(1.0), Severe), 16_000);
    assert_eq!(second.cpu, Severe);
    assert_eq!(
        second.cpu_share,
        Some(LoadShareView {
            cause: OtherPrograms,
            machines_percent: 1.0,
        })
    );
    // The machine still carries a part of the memory, so it is offered.
    assert_eq!(second.heaviest_profiles.len(), 1);

    // Only the processor is pressed, by other programs: no machine is offered.
    let cpu_only = state.apply(hot(Some(1.0), PressureLevel::None), 31_000);
    assert_eq!(cpu_only.cpu, Severe);
    assert_eq!(cpu_only.memory_share, None);
    assert!(cpu_only.heaviest_profiles.is_empty());

    let calm = state.apply(PressureSample::default(), 46_000);
    assert_eq!(calm.cpu_share, None);
    assert_eq!(calm.memory_share, None);
}

#[test]
fn after_a_long_pause_no_cpu_cause_is_shown_until_a_fresh_reading() {
    let mut state = PressureState::default();
    let hot = |machines_cpu: Option<f64>| PressureSample {
        cpu: CpuSample {
            psi_some_avg60: None,
            load_per_core: Some(2.6),
            vmm_cpu_percent: machines_cpu,
        },
        machines: MachinesShare {
            cpu_percent: machines_cpu,
            memory_percent: None,
        },
        ..PressureSample::default()
    };
    let before = state.apply(hot(Some(70.0)), 1_000);
    assert_eq!(before.cpu_share.map(|v| v.cause), Some(Machines));
    // The window was hidden for an hour: the meter has no share for now, and
    // the one from before the pause is not shown either.
    let back = state.apply(hot(None), 3_601_000);
    assert_eq!(back.cpu_share, None);
    let fresh = state.apply(hot(Some(1.0)), 3_616_000);
    assert_eq!(fresh.cpu_share.map(|v| v.cause), Some(OtherPrograms));
}

#[test]
fn json_contract_matches_exact_camel_case_and_snake_case_schema() {
    let view = HostPressureView {
        memory: Elevated,
        cpu: Severe,
        disk: Severe,
        disk_free_bytes: Some(3 * GIB),
        cpu_share: Some(LoadShareView {
            cause: OtherPrograms,
            machines_percent: 1.5,
        }),
        memory_share: None,
        heaviest_profiles: vec![machine("a", 2048, Some(12.5)), machine("b", 1024, None)],
        severe_since: SevereSinceView {
            memory: None,
            cpu: None,
            disk: Some(1_700_000_000_000),
        },
    };
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(json["memory"], "elevated");
    assert_eq!(json["cpu"], "severe");
    assert_eq!(json["disk"], "severe");
    assert_eq!(json["diskFreeBytes"], 3 * GIB);
    assert_eq!(json["cpuShare"]["cause"], "other_programs");
    assert_eq!(json["cpuShare"]["machinesPercent"], 1.5);
    assert!(json.get("memoryShare").is_none());
    assert_eq!(json["heaviestProfiles"][0]["memoryBytes"], 2048 * MIB);
    assert_eq!(json["heaviestProfiles"][0]["cpuPercent"], 12.5);
    assert!(json["heaviestProfiles"][1].get("cpuPercent").is_none());
    assert!(json["severeSince"].get("memory").is_none());
    assert!(json["severeSince"].get("cpu").is_none());
    assert_eq!(json["severeSince"]["disk"], 1_700_000_000_000_u64);

    let mixed = serde_json::to_value(LoadShareView {
        cause: Mixed,
        machines_percent: 30.0,
    })
    .unwrap();
    assert_eq!(mixed["cause"], "mixed");
    let machines = serde_json::to_value(Machines).unwrap();
    assert_eq!(machines, "machines");
}
