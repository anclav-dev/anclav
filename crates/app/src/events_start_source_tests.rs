use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use anclav_domain::{EventKind, MachineEvent, ProfileId};

use super::*;
use crate::ports::{MachinePhase, PortResult, RuntimeStatus};

#[derive(Debug, Default)]
struct SharedLog {
    files: RefCell<HashMap<ProfileId, Vec<MachineEvent>>>,
    clock: Cell<u64>,
    inject_on_update: RefCell<Option<MachineEvent>>,
}

impl EventLog for &SharedLog {
    fn now(&self) -> u64 {
        self.clock.set(self.clock.get() + 1);
        self.clock.get()
    }
    fn read(&self, id: &ProfileId) -> PortResult<Vec<MachineEvent>> {
        Ok(self.files.borrow().get(id).cloned().unwrap_or_default())
    }
    fn update(&self, id: &ProfileId, change: &mut dyn FnMut(&mut Vec<MachineEvent>)) -> PortResult<()> {
        let mut files = self.files.borrow_mut();
        let list = files.entry(id.clone()).or_default();
        if let Some(injected) = self.inject_on_update.borrow_mut().take() {
            list.push(injected);
        }
        change(list);
        Ok(())
    }
}

impl SharedLog {
    fn kinds(&self, id: &ProfileId) -> Vec<(EventKind, Option<String>)> {
        self.files
            .borrow()
            .get(id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.kind, e.fact_of("by").map(str::to_owned)))
            .collect()
    }
}

fn pid() -> ProfileId {
    ProfileId::try_from("work").unwrap()
}

fn stopped() -> RuntimeStatus {
    RuntimeStatus::Stopped {
        last: Some(MachinePhase::Ready),
        applied_revision: Some(1),
        error: None,
        idle: false,
    }
}

fn running(phase: MachinePhase) -> RuntimeStatus {
    RuntimeStatus::Running {
        phase,
        applied_revision: Some(1),
        error: None,
        exit: None,
        identity: None,
        network: None,
        projects: vec![],
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: crate::MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

#[test]
fn outside_start_attributes_ssh_cli_and_unknown_sources() {
    let log = SharedLog::default();
    let j = EventJournal::new(&log);

    j.look(&pid(), &stopped(), false, false).unwrap();

    // Booting must NOT consume the marker before Ready.
    let mut called = 0;
    let booting = j
        .look_events_with_source(&pid(), &running(MachinePhase::Booting), false, false, || {
            called += 1;
            Some("ssh")
        })
        .unwrap();
    assert_eq!(called, 0, "marker must wait until Ready");
    assert!(!booting.changed);
    assert!(booting.events.is_empty());

    let ssh_out = j
        .look_events_with_source(&pid(), &running(MachinePhase::Ready), false, false, || Some("ssh"))
        .unwrap();
    assert!(ssh_out.changed);
    assert_eq!(ssh_out.events.len(), 1);
    assert_eq!(ssh_out.events[0].fact_of("by"), Some("ssh"));

    j.look(&pid(), &stopped(), false, false).unwrap();
    let cli_out = j
        .look_events_with_source(&pid(), &running(MachinePhase::Ready), false, false, || Some("cli"))
        .unwrap();
    assert!(cli_out.changed);
    assert_eq!(cli_out.events[0].fact_of("by"), Some("cli"));

    j.look(&pid(), &stopped(), false, false).unwrap();
    let unknown_out = j
        .look_events_with_source(&pid(), &running(MachinePhase::Ready), false, false, || None)
        .unwrap();
    assert!(unknown_out.changed);
    assert_eq!(unknown_out.events[0].fact_of("by"), Some("outside"));

    assert_eq!(
        log.kinds(&pid()),
        vec![
            (EventKind::Started, Some("ssh".into())),
            (EventKind::Stopped, Some("outside".into())),
            (EventKind::Started, Some("cli".into())),
            (EventKind::Stopped, Some("outside".into())),
            (EventKind::Started, Some("outside".into())),
        ]
    );
}

#[test]
fn cli_recorded_start_before_watcher_look_does_not_duplicate_and_still_signals_change() {
    let log = SharedLog::default();
    let desktop = EventJournal::new(&log);
    let cli = EventJournal::new(&log);

    desktop.look(&pid(), &stopped(), false, false).unwrap();

    // CLI finishes first and records Started(by="ssh") on disk.
    assert!(cli.record_outside_start(&pid(), "ssh").unwrap());

    // Desktop watcher then observes Ready: must NOT duplicate, must still report changed=true
    // so the UI refreshes, and must consume any leftover marker.
    let mut consumed = false;
    let out = desktop
        .look_events_with_source(&pid(), &running(MachinePhase::Ready), false, false, || {
            consumed = true;
            Some("ssh")
        })
        .unwrap();
    assert!(consumed, "leftover start-source marker should be consumed");
    assert!(out.changed, "UI must refresh for CLI-written start event");
    assert!(out.events.is_empty(), "must not duplicate Started event");

    // Subsequent look while still Ready reports no change.
    let mut read_again = false;
    let next = desktop
        .look_events_with_source(&pid(), &running(MachinePhase::Ready), false, false, || {
            read_again = true;
            None
        })
        .unwrap();
    assert!(!read_again, "already up: must not read marker again");
    assert!(!next.changed);
    assert_eq!(log.kinds(&pid()), vec![(EventKind::Started, Some("ssh".into()))]);
}

#[test]
fn cli_record_after_watcher_look_does_not_duplicate() {
    let log = SharedLog::default();
    let desktop = EventJournal::new(&log);
    let cli = EventJournal::new(&log);

    desktop.look(&pid(), &stopped(), false, false).unwrap();
    let out = desktop
        .look_events_with_source(&pid(), &running(MachinePhase::Ready), false, false, || Some("ssh"))
        .unwrap();
    assert!(out.changed);
    assert_eq!(out.events.len(), 1);

    // CLI finishes after desktop already recorded Started(by="ssh").
    assert!(!cli.record_outside_start(&pid(), "ssh").unwrap());
    assert_eq!(log.kinds(&pid()), vec![(EventKind::Started, Some("ssh".into()))]);
}

#[test]
fn concurrent_write_between_read_and_update_is_deduplicated_atomically() {
    let log = SharedLog::default();
    let desktop = EventJournal::new(&log);

    desktop.look(&pid(), &stopped(), false, false).unwrap();
    *log.inject_on_update.borrow_mut() = Some(MachineEvent::new(EventKind::Started).fact("by", "ssh"));

    let out = desktop
        .look_events_with_source(&pid(), &running(MachinePhase::Ready), false, false, || Some("ssh"))
        .unwrap();
    assert!(out.changed);
    assert!(out.events.is_empty());
    assert_eq!(log.kinds(&pid()), vec![(EventKind::Started, Some("ssh".into()))]);
}
