use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use anclav_domain::{BrowserFault, Failure, Fault, SyncReport};

use super::*;
use crate::browser::BrowserStatus;
use crate::ports::{ExitState, MachinePhase, PortResult, ProjectSync};

#[derive(Debug, Default)]
struct FakeLog {
    files: RefCell<HashMap<ProfileId, Vec<MachineEvent>>>,
    clock: Cell<u64>,
}

impl EventLog for &FakeLog {
    fn now(&self) -> u64 {
        self.clock.set(self.clock.get() + 1);
        self.clock.get()
    }
    fn read(&self, id: &ProfileId) -> PortResult<Vec<MachineEvent>> {
        Ok(self.files.borrow().get(id).cloned().unwrap_or_default())
    }
    fn update(&self, id: &ProfileId, change: &mut dyn FnMut(&mut Vec<MachineEvent>)) -> PortResult<()> {
        change(self.files.borrow_mut().entry(id.clone()).or_default());
        Ok(())
    }
}

impl FakeLog {
    fn all(&self, id: &ProfileId) -> PortResult<Vec<MachineEvent>> {
        (&self).read(id)
    }

    fn kinds(&self, id: &ProfileId) -> Vec<(EventKind, Option<String>)> {
        self.all(id)
            .unwrap()
            .into_iter()
            .map(|e| (e.kind, e.fact_of("by").map(str::to_owned)))
            .collect()
    }
}

fn id() -> ProfileId {
    ProfileId::try_from("work").unwrap()
}

fn stopped(idle: bool, error: Option<&str>) -> RuntimeStatus {
    RuntimeStatus::Stopped {
        last: Some(MachinePhase::Ready),
        applied_revision: Some(1),
        error: error.map(|e| Failure::new(Fault::Crashed, e)),
        idle,
    }
}

#[derive(Default)]
struct Up {
    down: Option<&'static str>,
    browser: Option<BrowserStatus>,
    given_back: u32,
    conflicts: usize,
    review: usize,
}

fn up(u: Up) -> RuntimeStatus {
    RuntimeStatus::Running {
        phase: MachinePhase::Ready,
        applied_revision: Some(1),
        error: None,
        exit: None,
        identity: None,
        network: u.down.map(|why| ExitState {
            text: "exit down".into(),
            down: Some(why.into()),
            hop: None,
            pin_mismatch: None,
        }),
        projects: vec![ProjectSync {
            name: "app".into(),
            state: String::new(),
            report: Some(SyncReport {
                conflict_count: u.conflicts,
                review_count: u.review,
                ..SyncReport::default()
            }),
        }],
        browser: u.browser,
        install: None,
        outdated: false,
        memory_given_back: u.given_back,
        reach: crate::MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

fn by(kind: EventKind, who: &str) -> (EventKind, Option<String>) {
    (kind, Some(who.to_owned()))
}

#[test]
fn the_persons_start_and_stop_are_theirs_and_said_once() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    j.look(&id(), &stopped(false, None), false, false).unwrap();
    j.look(&id(), &up(Up::default()), false, true).unwrap();
    j.person(&id(), PersonDid::Started).unwrap();
    j.look(&id(), &up(Up::default()), false, false).unwrap();
    j.person(&id(), PersonDid::Stopped).unwrap();
    j.look(&id(), &stopped(false, None), false, false).unwrap();
    j.person(&id(), PersonDid::Restarted).unwrap();
    assert_eq!(
        log.kinds(&id()),
        [
            by(EventKind::Started, "you"),
            by(EventKind::Stopped, "you"),
            (EventKind::Restarted, None)
        ]
    );
}

#[test]
fn a_machine_that_stops_by_itself_says_why() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    j.look(&id(), &stopped(false, None), false, false).unwrap();
    j.look(&id(), &up(Up::default()), false, false).unwrap();
    j.look(&id(), &stopped(true, None), false, false).unwrap();
    j.look(&id(), &up(Up::default()), false, false).unwrap();
    j.look(&id(), &stopped(false, Some("the VMM crashed")), false, false)
        .unwrap();
    j.look(&id(), &up(Up::default()), false, false).unwrap();
    j.look(&id(), &stopped(false, None), false, false).unwrap();
    assert_eq!(
        log.kinds(&id()),
        [
            by(EventKind::Started, "outside"),
            by(EventKind::Stopped, "idle"),
            by(EventKind::Started, "outside"),
            by(EventKind::Stopped, "crash"),
            by(EventKind::Started, "outside"),
            by(EventKind::Stopped, "outside"),
        ]
    );
    let crash = &log.all(&id()).unwrap()[3];
    assert_eq!(crash.detail.as_deref(), Some("the VMM crashed"));
}

#[test]
fn a_stop_while_the_app_was_closed_is_found_once_from_the_list() {
    let log = FakeLog::default();
    EventJournal::new(&log).person(&id(), PersonDid::Started).unwrap();
    // The app starts again: it knows only the file.
    let j = EventJournal::new(&log);
    j.look(&id(), &stopped(true, None), false, false).unwrap();
    j.look(&id(), &stopped(true, None), false, false).unwrap();
    let again = EventJournal::new(&log);
    again.look(&id(), &stopped(true, None), false, false).unwrap();
    assert_eq!(
        log.kinds(&id()),
        [by(EventKind::Started, "you"), by(EventKind::Stopped, "idle")]
    );
}

#[test]
fn the_exit_the_browser_and_memory_while_it_runs() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    j.look(&id(), &up(Up::default()), false, false).unwrap();
    let browser = |run| {
        Some(BrowserStatus::Running {
            opened: 0,
            run,
            limited: false,
            dialog: false,
            tabs: 0,
        })
    };
    let steps = [
        Up {
            down: Some("refused"),
            ..Up::default()
        },
        Up::default(),
        Up {
            browser: browser(1),
            ..Up::default()
        },
        Up {
            browser: browser(1),
            given_back: 1,
            ..Up::default()
        },
        Up {
            browser: browser(1),
            given_back: 3,
            ..Up::default()
        },
        Up {
            browser: Some(BrowserStatus::Failed {
                error: "it fell".into(),
                why: BrowserFault::TimedOut,
            }),
            ..Up::default()
        },
    ];
    for step in steps {
        j.look(&id(), &up(step), false, false).unwrap();
    }
    let events = log.all(&id()).unwrap();
    let kinds: Vec<_> = events.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            EventKind::ExitDown,
            EventKind::ExitBack,
            EventKind::BrowserOpened,
            EventKind::MemoryReturned,
            EventKind::BrowserFailed
        ]
    );
    assert_eq!(events[0].fact_of("why"), Some("refused"));
    assert_eq!(events[3].count, 3, "memory given back is one quiet line");
    assert_eq!(events[4].fact_of("why"), Some("timed_out"));
}

#[test]
fn exit_pin_pending_is_ignored_and_subsequent_mismatch_emits_exit_down() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    j.look(
        &id(),
        &up(Up {
            down: Some("exitPinPending"),
            ..Up::default()
        }),
        false,
        false,
    )
    .unwrap();
    assert!(
        log.kinds(&id()).is_empty(),
        "transient exitPinPending emits no event"
    );

    let recorded = j
        .look_events(
            &id(),
            &up(Up {
                down: Some("exitPinMismatch"),
                ..Up::default()
            }),
            false,
            false,
        )
        .unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].kind, EventKind::ExitDown);
    assert_eq!(recorded[0].fact_of("why"), Some("exitPinMismatch"));
}

#[test]
fn what_the_app_does_itself_records_nothing_of_the_machines_life() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    j.look(&id(), &stopped(false, None), false, false).unwrap();
    j.look(&id(), &up(Up::default()), false, true).unwrap();
    j.look(&id(), &stopped(false, None), false, true).unwrap();
    assert!(log.kinds(&id()).is_empty());
}

#[test]
fn an_older_image_then_the_current_one() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    j.look(&id(), &up(Up::default()), false, false).unwrap();
    j.look(&id(), &up(Up::default()), true, false).unwrap();
    j.look(&id(), &stopped(false, None), false, true).unwrap();
    j.look(&id(), &up(Up::default()), false, true).unwrap();
    let kinds: Vec<_> = log.kinds(&id()).into_iter().map(|k| k.0).collect();
    assert_eq!(kinds, [EventKind::ImageOlder, EventKind::ImageUpdated]);
}

#[test]
fn conflicts_and_reviews_are_said_when_they_grow() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    j.look(
        &id(),
        &up(Up {
            conflicts: 1,
            ..Up::default()
        }),
        false,
        false,
    )
    .unwrap();
    j.look(
        &id(),
        &up(Up {
            conflicts: 2,
            review: 1,
            ..Up::default()
        }),
        false,
        false,
    )
    .unwrap();
    j.look(
        &id(),
        &up(Up {
            conflicts: 2,
            review: 1,
            ..Up::default()
        }),
        false,
        false,
    )
    .unwrap();
    j.look(
        &id(),
        &up(Up {
            conflicts: 0,
            ..Up::default()
        }),
        false,
        false,
    )
    .unwrap();
    let events = log.all(&id()).unwrap();
    let kinds: Vec<_> = events.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [EventKind::SyncConflict, EventKind::ReviewWaiting]);
    assert_eq!(events[0].fact_of("project"), Some("app"));
    assert_eq!(events[0].fact_of("count"), Some("2"));
}

#[test]
fn sign_ins_and_outs_after_the_first_read() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    assert!(
        !j.accounts(&id(), &["claude"]).unwrap(),
        "the first read sets the mark"
    );
    assert!(j.accounts(&id(), &["claude", "codex"]).unwrap());
    assert!(j.accounts(&id(), &["codex"]).unwrap());
    let events = log.all(&id()).unwrap();
    let said: Vec<_> = events
        .iter()
        .map(|e| (e.kind, e.fact_of("harness").unwrap()))
        .collect();
    assert_eq!(
        said,
        [(EventKind::SignedIn, "codex"), (EventKind::SignedOut, "claude")]
    );
}

#[test]
fn the_exits_reach_when_it_changed() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    assert!(!j.reach(&id(), ReachResult::All).unwrap());
    assert!(j.reach(&id(), ReachResult::Some { blocked: 2 }).unwrap());
    assert!(!j.reach(&id(), ReachResult::Some { blocked: 2 }).unwrap());
    assert!(j.reach(&id(), ReachResult::All).unwrap());
    let other = ProfileId::try_from("other").unwrap();
    assert!(j.reach(&other, ReachResult::None).unwrap(), "the first, blocked");
    let events = log.all(&id()).unwrap();
    assert_eq!(events[0].fact_of("blocked"), Some("2"));
}

#[test]
fn a_failed_start_keeps_why_without_its_secrets() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    let why = "proxy http://alice:hunter2@10.0.0.1:3128 refused; key sk-ant-api03-ZZZZ0123456789abcdef";
    j.person(&id(), PersonDid::StartFailed(why.into())).unwrap();
    j.record(&id(), MachineEvent::new(EventKind::HarnessFailed).detail(why))
        .unwrap();
    let stored = format!("{:?}", log.all(&id()).unwrap());
    assert!(
        !stored.contains("hunter2") && !stored.contains("sk-ant"),
        "{stored}"
    );
    assert!(stored.contains("refused"));
}

#[test]
fn the_list_is_newest_first_and_limited() {
    let log = FakeLog::default();
    let j = EventJournal::new(&log);
    for kind in [EventKind::Started, EventKind::ExitDown, EventKind::ExitBack] {
        j.record(&id(), MachineEvent::new(kind)).unwrap();
    }
    let kinds: Vec<_> = j.list(&id(), 2).unwrap().into_iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [EventKind::ExitBack, EventKind::ExitDown]);
}
