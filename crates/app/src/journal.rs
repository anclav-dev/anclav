//! The agents' request journal (ADR 0025): its rows from the running machine, or
//! from the file it was kept in once the machine stopped; the profile's settings
//! for it, applied on the next start.

use anclav_domain::{JournalEntry, JournalRow, JournalSettings, ProfileId, PublicExit};

use crate::error::{AppError, StepExt};
use crate::ports::{PortResult, ProfileStore};
use crate::stored::{load, update};

/// Rows after a point, as the machine (or its kept file) has them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JournalPage {
    /// The machine runs: the rows come from its memory.
    pub running: bool,
    /// The running machine reads its agents' requests (it trusts the authority).
    pub reading: bool,
    pub rows: Vec<JournalRow>,
}

/// Where a profile's journal is read.
pub trait RequestJournal {
    /// Rows newer than `after`.
    fn rows(&self, id: &ProfileId, after: u64) -> PortResult<JournalPage>;
    /// One row with its bodies; none when it is gone.
    fn entry(&self, id: &ProfileId, row: u64) -> PortResult<Option<JournalEntry>>;
    /// Empties it, in the machine's memory and its file.
    fn clear(&self, id: &ProfileId) -> PortResult<()>;
}

/// What the profile's journal section shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalView {
    pub settings: JournalSettings,
    /// The exit is a tunnel: no connection ends on this computer, nothing is read.
    pub tunnel: bool,
    pub page: JournalPage,
}

#[derive(Debug)]
pub struct JournalService<'a, S, J> {
    pub store: &'a S,
    pub journal: &'a J,
}

impl<S: ProfileStore, J: RequestJournal> JournalService<'_, S, J> {
    pub fn page(&self, id: &ProfileId, after: u64) -> Result<JournalView, AppError> {
        let profile = load(self.store, id)?;
        Ok(JournalView {
            settings: profile.journal,
            tunnel: matches!(profile.exit, PublicExit::WireGuard(_)),
            page: self.journal.rows(id, after).step("read the journal")?,
        })
    }

    pub fn entry(&self, id: &ProfileId, row: u64) -> Result<Option<JournalEntry>, AppError> {
        self.journal.entry(id, row).step("read a journal entry")
    }

    pub fn clear(&self, id: &ProfileId) -> Result<(), AppError> {
        self.journal.clear(id).step("clear the journal")
    }

    /// The journal's settings from the next start on. Disabling `on` also
    /// clears `keep` so an inactive journal never keeps persisting `journal.jsonl`.
    pub fn set(&self, id: &ProfileId, settings: JournalSettings) -> Result<(), AppError> {
        let normalized = JournalSettings {
            on: settings.on,
            keep: settings.on && settings.keep,
        };
        update(self.store, id, |p| {
            p.journal = normalized;
            Ok(())
        })
        .map(drop)
    }
}

/// A machine on a server keeps no journal yet: its network is not this
/// computer's.
impl RequestJournal for crate::ServerPending {
    fn rows(&self, _: &ProfileId, _: u64) -> PortResult<JournalPage> {
        Ok(JournalPage::default())
    }
    fn entry(&self, _: &ProfileId, _: u64) -> PortResult<Option<JournalEntry>> {
        Ok(None)
    }
    fn clear(&self, _: &ProfileId) -> PortResult<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::fakes::{FakeHost, FakeStore, FakeVault};
    use crate::ports::{MachinePhase, MachineReach, MachineState, RuntimeStatus};
    use crate::profiles::ProfileService;
    use crate::since_boot::SinceBoot;

    #[test]
    fn disabling_journal_normalizes_keep_to_false_and_flags_since_boot() {
        let store = FakeStore::default();
        let vault = FakeVault::default();
        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let p = profiles.create("Work", &mut StdRng::seed_from_u64(7)).unwrap();
        let pending = crate::ServerPending::new(0);
        let svc = JournalService {
            store: &store,
            journal: &pending,
        };

        // Enabling on + keep persists both.
        svc.set(&p.id, JournalSettings { on: true, keep: true }).unwrap();
        let enabled = profiles.get(&p.id).unwrap();
        assert_eq!(enabled.journal, JournalSettings { on: true, keep: true });

        // SinceBoot reports journal change when booted with default (off).
        let running = RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            applied_revision: Some(enabled.device_revision),
            error: None,
            exit: Some(enabled.exit.clone()),
            identity: None,
            network: None,
            projects: Vec::new(),
            browser: None,
            install: None,
            outdated: false,
            memory_given_back: 0,
            reach: MachineReach::Local,
            ports: Vec::new(),
            idle: None,
            tool_asks_seq: 0,
            tool_runs_seq: 0,
        };
        let booted = MachineState {
            journal: Some(JournalSettings {
                on: false,
                keep: false,
            }),
            ..MachineState::default()
        };
        let diff = SinceBoot::of(&enabled, &running, &booted);
        assert!(diff.journal && diff.any());

        // Turning `on` off while `keep` is still true normalizes `keep` to false.
        svc.set(
            &p.id,
            JournalSettings {
                on: false,
                keep: true,
            },
        )
        .unwrap();
        let disabled = profiles.get(&p.id).unwrap();
        assert_eq!(
            disabled.journal,
            JournalSettings {
                on: false,
                keep: false
            }
        );
        assert!(!SinceBoot::of(&disabled, &running, &booted).journal);
    }
}
