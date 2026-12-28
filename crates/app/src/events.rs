//! A profile's machine events (ADR 0026): the one place every source records
//! through. The person's own actions come as [`PersonDid`]; what the machine
//! did by itself is found by looking at its reported status
//! ([`EventJournal::look`]); what the app checks or reads (the exit's reach,
//! who is signed in) is recorded when it changed. Each event is kept through
//! [`anclav_domain::keep_event`], so the file stays small, and its text went
//! through [`anclav_domain::redact`].

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anclav_domain::{EventKind, MachineEvent, ProfileId, keep_event};

use crate::error::{AppError, StepExt};
use crate::events_watch::{Glance, Seen, latest_life, normalize_outside_source};
use crate::ports::RuntimeStatus;
use crate::ports_events::EventLog;

/// What the person (or host power policy) had the app do to the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonDid {
    Started,
    Stopped,
    /// Stopped automatically because host laptop battery fell to `percent`%.
    AutoStoppedLowBattery(u8),
    Restarted,
    /// A start or restart that did not come up, with why.
    StartFailed(String),
}

/// How a check of the exit's reach came out, as an event says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReachResult {
    /// Every needed host answered.
    All,
    /// `blocked` of them did not.
    Some {
        blocked: usize,
    },
    None,
}

/// Result of inspecting a machine's status against the journal.
#[derive(Debug, Clone, Default)]
pub struct LookOutcome {
    /// Newly recorded events written by this look.
    pub events: Vec<MachineEvent>,
    /// Whether the on-disk event list changed (either written by this look or
    /// already written by another process such as `anclav proxy` or `anclav start`).
    pub changed: bool,
}

#[derive(Debug, Default)]
struct Known {
    seen: Seen,
    /// The harnesses signed in at the last read; `None` before the first.
    accounts: Option<BTreeSet<String>>,
    reach: Option<ReachResult>,
}

#[derive(Debug)]
pub struct EventJournal<L> {
    log: L,
    known: Mutex<HashMap<ProfileId, Known>>,
}

impl<L: EventLog> EventJournal<L> {
    pub fn new(log: L) -> Self {
        Self {
            log,
            known: Mutex::new(HashMap::new()),
        }
    }

    /// The newest `limit` events, newest first.
    pub fn list(&self, id: &ProfileId, limit: usize) -> Result<Vec<MachineEvent>, AppError> {
        self.list_with_total(id, limit).map(|(events, _)| events)
    }

    /// The newest `limit` events (newest first) together with the total stored count.
    pub fn list_with_total(
        &self,
        id: &ProfileId,
        limit: usize,
    ) -> Result<(Vec<MachineEvent>, usize), AppError> {
        let mut events = self.log.read(id).step("read the machine's events")?;
        let total = events.len();
        events.reverse();
        events.truncate(limit);
        Ok((events, total))
    }

    /// Keeps one event of an action the app made (an install, a check).
    pub fn record(&self, id: &ProfileId, event: MachineEvent) -> Result<(), AppError> {
        let _known = self.lock();
        self.keep(id, vec![event])
    }

    /// The person's start, stop or restart; what the machine reports of it
    /// meanwhile is not recorded again.
    pub fn person(&self, id: &ProfileId, did: PersonDid) -> Result<(), AppError> {
        let mut known = self.lock();
        let up = !matches!(
            did,
            PersonDid::Stopped | PersonDid::AutoStoppedLowBattery(_) | PersonDid::StartFailed(_)
        );
        let event = match did {
            PersonDid::Started => MachineEvent::new(EventKind::Started).fact("by", "you"),
            PersonDid::Stopped => MachineEvent::new(EventKind::Stopped).fact("by", "you"),
            PersonDid::AutoStoppedLowBattery(percent) => MachineEvent::new(EventKind::Stopped)
                .fact("by", "low_battery")
                .fact("percent", percent.to_string()),
            PersonDid::Restarted => MachineEvent::new(EventKind::Restarted),
            PersonDid::StartFailed(why) => MachineEvent::new(EventKind::StartFailed).detail(why),
        };
        self.known(&mut known, id)?.seen.up = Some(up);
        self.keep(id, vec![event])
    }

    /// Records an external start (`ssh` or `cli`) unless the latest lifecycle
    /// event on disk is already `Started` or `Restarted`. Returns `true` when
    /// a new event was appended.
    pub fn record_outside_start(&self, id: &ProfileId, by: &str) -> Result<bool, AppError> {
        let mut known = self.lock();
        let source = normalize_outside_source(Some(by));
        let now = self.log.now();
        let mut recorded = false;
        self.log
            .update(id, &mut |all| {
                if latest_life(all) == Some(true) {
                    return;
                }
                keep_event(all, MachineEvent::new(EventKind::Started).fact("by", source), now);
                recorded = true;
            })
            .step("keep the machine's events")?;
        if let Some(entry) = known.get_mut(id) {
            entry.seen.up = Some(true);
        }
        Ok(recorded)
    }

    /// Records what the machine's status shows happened since the last look.
    /// `doing`: the app is starting or stopping it now. Returns whether
    /// anything was recorded or observed from disk.
    pub fn look(
        &self,
        id: &ProfileId,
        status: &RuntimeStatus,
        image_older: bool,
        doing: bool,
    ) -> Result<bool, AppError> {
        self.look_events_with_source(id, status, image_older, doing, || None)
            .map(|outcome| outcome.changed)
    }

    /// Records what the machine's status shows happened since the last look
    /// and returns the newly recorded events.
    pub fn look_events(
        &self,
        id: &ProfileId,
        status: &RuntimeStatus,
        image_older: bool,
        doing: bool,
    ) -> Result<Vec<MachineEvent>, AppError> {
        self.look_events_with_source(id, status, image_older, doing, || None)
            .map(|outcome| outcome.events)
    }

    /// Like [`Self::look_events`], resolving an outside start's origin (`ssh`,
    /// `cli`, or `None` -> `outside`) via `outside_by` only when an outside
    /// transition to `Ready` is observed, and deduplicating against any
    /// `Started` event already written on disk by the CLI.
    pub fn look_events_with_source(
        &self,
        id: &ProfileId,
        status: &RuntimeStatus,
        image_older: bool,
        doing: bool,
        mut outside_by: impl FnMut() -> Option<&'static str>,
    ) -> Result<LookOutcome, AppError> {
        let mut known = self.lock();
        let glance = Glance::of(status, image_older);
        let entry = self.known(&mut known, id)?;
        let outside_start = entry.seen.is_outside_start(&glance, doing);
        let mut synced_outside_start = false;
        let mut chosen_by = None;

        if outside_start {
            let on_disk = self.log.read(id).step("read the machine's events")?;
            if latest_life(&on_disk) == Some(true) {
                entry.seen.up = Some(true);
                synced_outside_start = true;
                // Consume any stale marker so it cannot leak to a later boot.
                let _ = outside_by();
            } else {
                chosen_by = outside_by();
            }
        }

        let mut events = entry.seen.look_with_source(glance, doing, chosen_by);
        if !events.is_empty() {
            let dedup_started = outside_start && !synced_outside_start;
            let (written, skipped_started) = self.keep_checked(id, events, dedup_started)?;
            events = written;
            synced_outside_start |= skipped_started;
        }
        let changed = synced_outside_start || !events.is_empty();
        Ok(LookOutcome { events, changed })
    }

    /// Who is signed in now, by harness: records the sign-ins and sign-outs
    /// since the last read (the first read only sets the mark).
    pub fn accounts(&self, id: &ProfileId, signed_in: &[&str]) -> Result<bool, AppError> {
        let mut known = self.lock();
        let now: BTreeSet<String> = signed_in.iter().map(|s| (*s).to_owned()).collect();
        let entry = self.known(&mut known, id)?;
        let Some(before) = entry.accounts.replace(now.clone()) else {
            return Ok(false);
        };
        let ins = now
            .difference(&before)
            .map(|h| MachineEvent::new(EventKind::SignedIn).fact("harness", h));
        let outs = before
            .difference(&now)
            .map(|h| MachineEvent::new(EventKind::SignedOut).fact("harness", h));
        let events: Vec<_> = ins.chain(outs).collect();
        let any = !events.is_empty();
        self.keep(id, events)?;
        Ok(any)
    }

    /// A check of the exit's reach ended: recorded when its outcome differs
    /// from the last one (the first is recorded when something was blocked).
    pub fn reach(&self, id: &ProfileId, result: ReachResult) -> Result<bool, AppError> {
        let mut known = self.lock();
        let before = self.known(&mut known, id)?.reach.replace(result);
        if before == Some(result) || (before.is_none() && result == ReachResult::All) {
            return Ok(false);
        }
        let event = MachineEvent::new(EventKind::ReachChanged);
        let event = match result {
            ReachResult::All => event.fact("result", "all"),
            ReachResult::Some { blocked } => {
                event.fact("result", "some").fact("blocked", blocked.to_string())
            }
            ReachResult::None => event.fact("result", "none"),
        };
        self.keep(id, vec![event])?;
        Ok(true)
    }

    /// The profile is gone (its file went with its folder).
    pub fn forget(&self, id: &ProfileId) {
        self.lock().remove(id);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<ProfileId, Known>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn known<'k>(
        &self,
        known: &'k mut HashMap<ProfileId, Known>,
        id: &ProfileId,
    ) -> Result<&'k mut Known, AppError> {
        match known.entry(id.clone()) {
            Entry::Occupied(found) => Ok(found.into_mut()),
            Entry::Vacant(place) => {
                let events = self.log.read(id).step("read the machine's events")?;
                let seen = Seen::from_log(&events);
                Ok(place.insert(Known {
                    seen,
                    ..Known::default()
                }))
            }
        }
    }

    /// Adds `events` to the profile's file, as it is kept now (see
    /// [`EventLog::update`]).
    fn keep(&self, id: &ProfileId, events: Vec<MachineEvent>) -> Result<(), AppError> {
        let _ = self.keep_checked(id, events, false)?;
        Ok(())
    }

    fn keep_checked(
        &self,
        id: &ProfileId,
        events: Vec<MachineEvent>,
        dedup_started: bool,
    ) -> Result<(Vec<MachineEvent>, bool), AppError> {
        if events.is_empty() {
            return Ok((events, false));
        }
        let now = self.log.now();
        let mut pending = Some(events);
        let mut kept = Vec::new();
        let mut skipped_started = false;
        self.log
            .update(id, &mut |all| {
                let already_up = dedup_started && latest_life(all) == Some(true);
                for event in pending.take().into_iter().flatten() {
                    if already_up && event.kind == EventKind::Started {
                        skipped_started = true;
                        continue;
                    }
                    kept.push(event.clone());
                    keep_event(all, event, now);
                }
            })
            .step("keep the machine's events")?;
        Ok((kept, skipped_started))
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "events_start_source_tests.rs"]
mod start_source_tests;

#[cfg(test)]
mod auto_stop_tests {
    use std::cell::RefCell;

    use anclav_domain::{EventKind, MachineEvent, ProfileId};

    use super::*;
    use crate::ports::{MachinePhase, PortResult, RuntimeStatus};

    #[derive(Default)]
    struct VecLog(RefCell<Vec<MachineEvent>>);

    impl EventLog for &VecLog {
        fn now(&self) -> u64 {
            100
        }
        fn read(&self, _: &ProfileId) -> PortResult<Vec<MachineEvent>> {
            Ok(self.0.borrow().clone())
        }
        fn update(&self, _: &ProfileId, f: &mut dyn FnMut(&mut Vec<MachineEvent>)) -> PortResult<()> {
            f(&mut self.0.borrow_mut());
            Ok(())
        }
    }

    #[test]
    fn low_battery_stop_records_facts_and_prevents_outside_duplicate() {
        let log = VecLog::default();
        let j = EventJournal::new(&log);
        let pid = ProfileId::try_from("work").unwrap();
        j.person(&pid, PersonDid::Started).unwrap();
        j.person(&pid, PersonDid::AutoStoppedLowBattery(14)).unwrap();
        let stopped = RuntimeStatus::Stopped {
            last: Some(MachinePhase::Stopping),
            applied_revision: Some(1),
            error: None,
            idle: false,
        };
        assert!(!j.look(&pid, &stopped, false, false).unwrap());
        let events = log.0.borrow();
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].kind, EventKind::Stopped);
        assert_eq!(events[1].fact_of("by"), Some("low_battery"));
        assert_eq!(events[1].fact_of("percent"), Some("14"));
    }
}
