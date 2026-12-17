//! The machines' days (ADR 0020), as their VMMs write them in their run
//! directories (`activity.json`); read when asked, never followed.

use std::io;

use anclav_app::ActivityLog;
use anclav_domain::{Activity, ProfileId};
use anclav_vmm_protocol::{ACTIVITY_FILE, read_json, records_dir};

use crate::logs::RunLogs;

impl ActivityLog for RunLogs {
    fn activity(&self, id: &ProfileId) -> Result<Activity, anclav_app::AdapterError> {
        match read_json(&records_dir(&self.dir_of(id)).join(ACTIVITY_FILE)) {
            Ok(a) => Ok(a),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Activity::default()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_vmm_protocol::write_json_atomic;

    #[test]
    fn a_machine_that_never_ran_has_no_days_and_one_that_did_has_its_own() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().to_owned();
        let logs = RunLogs::new(dir.clone(), move |id| dir.join(id.as_str()));
        let id = ProfileId::try_from("work").unwrap();
        assert_eq!(logs.activity(&id).unwrap(), Activity::default());
        let mut a = Activity::default();
        a.add_active(20_000, 60);
        std::fs::create_dir(root.path().join("work")).unwrap();
        write_json_atomic(&root.path().join("work").join(ACTIVITY_FILE), &a).unwrap();
        assert_eq!(logs.activity(&id).unwrap(), a);
    }
}
