//! The VMM's status as the use cases see it, and the browser's messages both ways.

use std::path::Path;
use std::time::Duration;

use anclav_app::{
    BrowserRequest, BrowserStatus, ExitState, MachinePhase, MachineReach, ProjectSync, RuntimeStatus,
};
use anclav_domain::{Failure, Fault, Identity, PublicExit};
use anclav_guest_protocol::{BrowserCommand, BrowserState};
use anclav_vmm_protocol::{CONTROL_VERSION, Phase, SPEC_FILE, VmSpec, VmStatus, read_json};

pub fn phase(p: Phase) -> MachinePhase {
    match p {
        Phase::Booting => MachinePhase::Booting,
        Phase::Applied => MachinePhase::Applied,
        Phase::Ready => MachinePhase::Ready,
        Phase::Failed => MachinePhase::Failed,
        Phase::Stopping => MachinePhase::Stopping,
    }
}

pub fn running(s: VmStatus, dir: &Path) -> RuntimeStatus {
    let (exit, identity) = booted(dir);
    RuntimeStatus::Running {
        outdated: s.version != CONTROL_VERSION,
        memory_given_back: s.memory_given_back,
        reach: MachineReach::Local,
        phase: phase(s.phase),
        applied_revision: s.applied_revision,
        error: Failure::of(s.fault, s.error),
        exit,
        identity,
        network: s.network.map(|text| ExitState {
            down: s
                .exit_why
                .or_else(|| said_down(&text).then(|| UNKNOWN_WHY.to_owned())),
            hop: s.exit_hop,
            pin_mismatch: s.pin_mismatch,
            text,
        }),
        projects: s
            .projects
            .into_iter()
            .map(|p| ProjectSync {
                name: p.name,
                state: p.state,
                report: p.report,
            })
            .collect(),
        browser: s
            .browser
            .map(|b| browser_status(b, s.browser_tabs, s.browser_unused_ms)),
        install: s.install,
        ports: s.ports,
        idle: s.idle,
        tool_asks_seq: s.tool_asks_seq,
        tool_runs_seq: s.tool_runs_seq,
    }
}

/// What a machine says of an exit that does not work, before its reason.
const DOWN: [&str; 3] = ["tunnel down: ", "exit down: ", "entry down: "];
/// The reason of a VMM too old to give its code.
const UNKNOWN_WHY: &str = "unknown";

fn said_down(text: &str) -> bool {
    DOWN.iter().any(|p| text.starts_with(p))
}

/// A stopped machine as its VMM last wrote its status (none: never started,
/// or nothing readable); `log_tail`: the end of the VMM's log, for a machine
/// that stopped while booting without a word.
pub fn stopped(s: Option<VmStatus>, log_tail: impl FnOnce() -> String) -> RuntimeStatus {
    let Some(s) = s else {
        return RuntimeStatus::Stopped {
            last: None,
            applied_revision: None,
            error: None,
            idle: false,
        };
    };
    let error = Failure::of(s.fault, s.error).or_else(|| {
        (s.phase == Phase::Booting)
            .then(log_tail)
            .filter(|t| !t.is_empty())
            .map(|tail| Failure::new(Fault::BootStopped, tail))
    });
    RuntimeStatus::Stopped {
        last: Some(phase(s.phase)),
        applied_revision: s.applied_revision,
        error,
        idle: s.stopped_idle,
    }
}

/// A VMM that holds the machine but has not said anything of its own yet.
pub fn setting_up(dir: &Path) -> RuntimeStatus {
    let (exit, identity) = booted(dir);
    RuntimeStatus::Running {
        phase: MachinePhase::Booting,
        applied_revision: None,
        error: None,
        exit,
        identity,
        network: None,
        projects: vec![],
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

/// The exit and the identity in the spec the running VMM was started with.
fn booted(dir: &Path) -> (Option<PublicExit>, Option<Identity>) {
    let Ok(spec) = read_json::<VmSpec>(&dir.join(SPEC_FILE)) else {
        return (None, None);
    };
    let identity = Identity {
        hostname: spec.device.hostname,
        user: spec.device.user,
        machine_id: spec.device.machine_id,
    };
    (Some(spec.network.exit), Some(identity))
}

pub fn browser_command(r: &BrowserRequest) -> BrowserCommand {
    match r {
        BrowserRequest::Open {
            config,
            prefs,
            screen,
            url,
            fonts,
            font_disk,
            udp,
            tab_discard_minutes,
            agent_control,
        } => BrowserCommand::Open {
            config: config.clone(),
            prefs: prefs.clone(),
            screen: *screen,
            url: url.clone(),
            fonts: *fonts,
            font_disk: *font_disk,
            udp: *udp,
            tab_discard_minutes: *tab_discard_minutes,
            agent_control: *agent_control,
        },
        BrowserRequest::Close => BrowserCommand::Close,
    }
}

/// The browser as the use cases see it, with how many times its tabs changed
/// and whether the idle policy closed it.
fn browser_status(s: BrowserState, tabs: u32, unused_ms: Option<u64>) -> BrowserStatus {
    match s {
        BrowserState::Running {
            opened,
            run,
            limited,
            dialog,
        } => BrowserStatus::Running {
            opened,
            run,
            limited,
            dialog,
            tabs,
        },
        BrowserState::Stopped => BrowserStatus::Stopped {
            closed_unused: unused_ms.map(Duration::from_millis),
        },
        BrowserState::Failed { error, why } => BrowserStatus::Failed { error, why },
        BrowserState::Wanted { url, opened } => BrowserStatus::Wanted { url, opened },
    }
}
