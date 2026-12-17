//! The agents' request journal of a machine (ADR 0025): from its running VMM,
//! or from the file it was kept in once it stopped (its rows without their
//! bodies; one entry's bodies alone).

use std::fs;
use std::io::ErrorKind;

use anclav_app::{AdapterError, JournalPage, RequestJournal};
use anclav_domain::{JournalEntry, ProfileId};
use anclav_vmm_protocol::{
    ControlRequest, ControlResponse, JOURNAL_FILE, older_journal, read_journal_entry, read_journal_rows,
    records_dir,
};

use crate::{KrunRuntime, control};

impl RequestJournal for KrunRuntime {
    fn rows(&self, id: &ProfileId, after: u64) -> Result<JournalPage, AdapterError> {
        let dir = self.dir(id);
        match control::journal(&dir, &ControlRequest::Journal { after })? {
            Some(ControlResponse::Journal { reading, rows }) => Ok(JournalPage {
                running: true,
                reading,
                rows,
            }),
            Some(other) => Err(format!("the VMM answered {other:?} to a journal request").into()),
            None => Ok(JournalPage {
                running: false,
                reading: false,
                rows: read_journal_rows(&records_dir(&dir).join(JOURNAL_FILE), after),
            }),
        }
    }

    fn entry(&self, id: &ProfileId, row: u64) -> Result<Option<JournalEntry>, AdapterError> {
        let dir = self.dir(id);
        match control::journal(&dir, &ControlRequest::JournalEntry { id: row })? {
            Some(ControlResponse::JournalEntry { entry }) => Ok(entry.map(|e| *e)),
            Some(other) => Err(format!("the VMM answered {other:?} to a journal request").into()),
            None => Ok(read_journal_entry(&records_dir(&dir).join(JOURNAL_FILE), row)),
        }
    }

    fn clear(&self, id: &ProfileId) -> Result<(), AdapterError> {
        let dir = self.dir(id);
        if control::journal(&dir, &ControlRequest::JournalClear)?.is_some() {
            return Ok(());
        }
        let file = records_dir(&dir).join(JOURNAL_FILE);
        for f in [older_journal(&file), file] {
            match fs::remove_file(&f) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }
}
