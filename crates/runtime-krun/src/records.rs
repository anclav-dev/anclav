//! An encrypted local profile's records (its connection logs, journal, console,
//! days and projects' sync state) live in its container, never in its plain run
//! directory ([`anclav_vmm_protocol::records_dir`]). What earlier runs left in
//! the run directory, before the profile was encrypted (or by a version that
//! kept them there), is moved in once the container is open.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use anclav_vmm_protocol::{
    ACTIVITY_FILE, CONSOLE_LOG, JOURNAL_FILE, NET_LOG, NET_REFUSED_LOG, ROTATED_SUFFIX, UNSYNCED_DIR,
    older_journal,
};

use crate::PRIVATE_DIR;

/// Makes the records' folder (`None`: the run directory keeps them) and moves
/// into it the records `run_dir` still holds.
pub(crate) fn prepare(run_dir: &Path, records: Option<&Path>) -> io::Result<()> {
    let Some(records) = records.filter(|r| *r != run_dir) else {
        return Ok(());
    };
    for dir in [records, &run_dir.join(UNSYNCED_DIR)] {
        // The second says the VMM keeps the unsynced projects' names there.
        fs::DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(dir)?;
    }
    seal(run_dir, records)
}

/// Copies every record file of `run_dir` into `into` (with `sync_all`), leaving
/// the plaintext originals untouched. A copy already in `into` is newer and kept.
pub(crate) fn copy_to(run_dir: &Path, into: &Path) -> io::Result<()> {
    for_each_record(run_dir, |entry| {
        let target = into.join(entry.file_name());
        if fs::symlink_metadata(&target).is_err() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(PRIVATE_DIR)
                .create(into)?;
            fs::copy(entry.path(), &target)?;
            fs::File::open(&target)?.sync_all()?;
        }
        Ok(())
    })
}

/// Deletes every plaintext record file in `run_dir` matching [`is_record`],
/// ignoring missing directories or already-removed files.
pub(crate) fn remove_unencrypted(run_dir: &Path) -> io::Result<()> {
    let mut first_err: Option<io::Error> = None;
    for_each_record(run_dir, |entry| {
        if let Err(err) = fs::remove_file(entry.path())
            && err.kind() != io::ErrorKind::NotFound
            && first_err.is_none()
        {
            first_err = Some(err);
        }
        Ok(())
    })?;
    match first_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

/// Moves every record file of `run_dir` into `into`; one `into` has already is
/// newer (written there by a run since) and the plain copy is removed. Never
/// leaves a plain copy behind on success.
pub(crate) fn seal(run_dir: &Path, into: &Path) -> io::Result<()> {
    copy_to(run_dir, into)?;
    remove_unencrypted(run_dir)
}

fn for_each_record(run_dir: &Path, mut visit: impl FnMut(&fs::DirEntry) -> io::Result<()>) -> io::Result<()> {
    let entries = match fs::read_dir(run_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if !is_record(&name.to_string_lossy()) || !entry.file_type()?.is_file() {
            continue;
        }
        visit(&entry)?;
    }
    Ok(())
}

/// A record's file name, rotated copies included.
fn is_record(name: &str) -> bool {
    let journal = Path::new(JOURNAL_FILE);
    let older = older_journal(journal);
    let fixed = [NET_LOG, NET_REFUSED_LOG, CONSOLE_LOG, ACTIVITY_FILE, JOURNAL_FILE];
    fixed.contains(&name)
        || [NET_LOG, NET_REFUSED_LOG]
            .iter()
            .any(|log| name.strip_prefix(log) == Some(ROTATED_SUFFIX))
        || older.to_str() == Some(name)
        || name.strip_prefix("sync-").is_some_and(|rest| {
            Path::new(rest)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                && rest.len() > ".json".len()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_left_in_the_run_directory_move_into_the_container_and_nothing_else_does() {
        let root = tempfile::tempdir().unwrap();
        let run = root.path().join("run");
        let sealed = root.path().join("mnt/run");
        fs::create_dir_all(&run).unwrap();
        let records = [
            NET_LOG,
            "net.log.1",
            NET_REFUSED_LOG,
            JOURNAL_FILE,
            CONSOLE_LOG,
            ACTIVITY_FILE,
            "sync-app.json",
        ];
        for name in records {
            fs::write(run.join(name), name).unwrap();
        }
        let older = older_journal(&run.join(JOURNAL_FILE));
        fs::write(&older, "older").unwrap();
        for kept in ["spec.json", "status.json", "vmm.log", "vmm.pid", "vmm.lock"] {
            fs::write(run.join(kept), kept).unwrap();
        }
        fs::create_dir_all(&sealed).unwrap();
        fs::write(sealed.join(NET_LOG), "newer").unwrap();

        prepare(&run, Some(&sealed)).unwrap();

        let mut left: Vec<String> = fs::read_dir(&run)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "spec.json",
                "status.json",
                "unsynced",
                "vmm.lock",
                "vmm.log",
                "vmm.pid"
            ]
        );
        assert_eq!(
            fs::read_to_string(sealed.join(NET_LOG)).unwrap(),
            "newer",
            "the container's copy wins"
        );
        assert_eq!(
            fs::read_to_string(sealed.join(JOURNAL_FILE)).unwrap(),
            JOURNAL_FILE
        );
        assert_eq!(
            fs::read_to_string(sealed.join("sync-app.json")).unwrap(),
            "sync-app.json"
        );
        assert!(sealed.join(older.file_name().unwrap()).exists());

        prepare(&run, None).unwrap();
        prepare(&run, Some(&run)).unwrap();
        assert_eq!(
            fs::read_dir(&run).unwrap().count(),
            6,
            "a plain profile keeps its run directory"
        );
    }

    #[test]
    fn copy_to_keeps_plaintext_originals_until_remove_unencrypted_deletes_them() {
        let root = tempfile::tempdir().unwrap();
        let run = root.path().join("run");
        let into = root.path().join("mnt/run");
        fs::create_dir_all(&run).unwrap();
        let records = [
            NET_LOG,
            "net.log.1",
            NET_REFUSED_LOG,
            JOURNAL_FILE,
            CONSOLE_LOG,
            ACTIVITY_FILE,
            "sync-app.json",
        ];
        for name in records {
            fs::write(run.join(name), format!("plain-{name}")).unwrap();
        }
        let older = older_journal(&run.join(JOURNAL_FILE));
        fs::write(&older, "plain-older").unwrap();
        let kept = ["spec.json", "status.json", "vmm.lock", "vmm.log", "vmm.pid"];
        for name in kept {
            fs::write(run.join(name), name).unwrap();
        }

        copy_to(&run, &into).unwrap();

        for name in records {
            assert_eq!(
                fs::read_to_string(into.join(name)).unwrap(),
                format!("plain-{name}"),
                "record copied to container"
            );
            assert_eq!(
                fs::read_to_string(run.join(name)).unwrap(),
                format!("plain-{name}"),
                "plaintext original must remain intact pre-commit"
            );
        }
        assert!(older.exists(), "older journal original remains intact");
        assert!(into.join(older.file_name().unwrap()).exists());
        for name in kept {
            assert!(!into.join(name).exists(), "non-record file must not be copied");
        }

        remove_unencrypted(&run).unwrap();

        let mut remaining: Vec<String> = fs::read_dir(&run)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        remaining.sort();
        assert_eq!(remaining, kept);

        // Idempotent when called again or on a missing run dir.
        remove_unencrypted(&run).unwrap();
        remove_unencrypted(&root.path().join("missing")).unwrap();
    }
}
