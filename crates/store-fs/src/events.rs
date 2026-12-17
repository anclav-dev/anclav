//! A profile's machine events (ADR 0026): `profiles/<id>/events.json`, a JSON
//! list replaced whole on each change (temporary file and rename), readable by
//! the person only. It goes with the profile's folder. Each change reads and
//! writes it under `locks/<id>.events.lock`, which the profile's deletion takes
//! too, so a change never loses another process's events nor brings back the
//! folder of a profile deleted meanwhile.

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_app::{AdapterError, EventLog, ProfileLock};
use anclav_domain::{MachineEvent, ProfileId};

use crate::Layout;
use crate::json;
use crate::profile_locks;

const EVENTS_FILE: &str = "events.json";

#[derive(Debug, Clone)]
pub struct FsEvents {
    layout: Layout,
}

impl FsEvents {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }
}

impl EventLog for FsEvents {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    fn read(&self, id: &ProfileId) -> Result<Vec<MachineEvent>, AdapterError> {
        match json::read(&self.layout.profile(id).join(EVENTS_FILE)) {
            Ok(events) => Ok(events.unwrap_or_default()),
            // A list that cannot be read starts again rather than stop every
            // other event: it holds nothing anything depends on.
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
                ) =>
            {
                Ok(Vec::new())
            }
            Err(e) => Err(e.into()),
        }
    }

    fn update(
        &self,
        id: &ProfileId,
        change: &mut dyn FnMut(&mut Vec<MachineEvent>),
    ) -> Result<(), AdapterError> {
        let _held = hold(&self.layout, id)?;
        let folder = self.layout.profile(id);
        if !folder.is_dir() {
            return Ok(());
        }
        let mut events = self.read(id)?;
        change(&mut events);
        Ok(json::write(&folder.join(EVENTS_FILE), &events)?)
    }
}

/// The lock of profile `id`'s events: taken by each change of them and by the
/// profile's deletion (inside the profile's own lock, never around it).
pub(crate) fn hold(layout: &Layout, id: &ProfileId) -> io::Result<ProfileLock> {
    profile_locks::wait_for(&layout.locks(), &layout.events_lock(id))
}

#[cfg(test)]
mod tests {
    use anclav_domain::EventKind;

    use super::*;

    fn profile(home: &std::path::Path) -> (FsEvents, ProfileId) {
        let id = ProfileId::try_from("work").unwrap();
        let layout = Layout::new(home);
        std::fs::create_dir_all(layout.profile(&id)).unwrap();
        (FsEvents::new(layout), id)
    }

    #[test]
    fn events_read_back_as_written_and_only_the_person_reads_them() {
        let home = tempfile::tempdir().unwrap();
        let (log, id) = profile(home.path());
        assert!(log.read(&id).unwrap().is_empty());
        let events = [MachineEvent::new(EventKind::Started).fact("by", "you")];
        log.update(&id, &mut |all| all.extend(events.clone())).unwrap();
        assert_eq!(log.read(&id).unwrap(), events);
        let file = home.path().join("profiles/work/events.json");
        let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_deleted_profile_gets_no_folder_back() {
        let home = tempfile::tempdir().unwrap();
        let (log, id) = profile(home.path());
        std::fs::remove_dir_all(home.path().join("profiles/work")).unwrap();
        log.update(&id, &mut |all| all.push(MachineEvent::new(EventKind::Started)))
            .unwrap();
        assert!(!home.path().join("profiles/work").exists());
    }

    #[test]
    fn two_writers_at_once_keep_each_others_events() {
        const EACH: usize = 100;
        let home = tempfile::tempdir().unwrap();
        let (_, id) = profile(home.path());
        std::thread::scope(|s| {
            for _ in 0..2 {
                // A log of its own, as another process has.
                let log = FsEvents::new(Layout::new(home.path()));
                let id = &id;
                s.spawn(move || {
                    for _ in 0..EACH {
                        log.update(id, &mut |all| all.push(MachineEvent::new(EventKind::Started)))
                            .unwrap();
                    }
                });
            }
        });
        let log = FsEvents::new(Layout::new(home.path()));
        assert_eq!(log.read(&id).unwrap().len(), 2 * EACH, "events were written over");
    }

    #[test]
    fn a_broken_file_starts_a_new_list() {
        let home = tempfile::tempdir().unwrap();
        let (log, id) = profile(home.path());
        std::fs::write(home.path().join("profiles/work/events.json"), "{not json").unwrap();
        assert!(log.read(&id).unwrap().is_empty());
    }
}
