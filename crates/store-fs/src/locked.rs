//! Shared files that several processes change (the app, the command line in a
//! few terminals, the MCP server): each change reads the file and writes it
//! back under one lock that every process takes (`flock`), so no change is
//! made to a copy another process replaced meanwhile. Whatever a change needs
//! from the network or the person is fetched before, never under the lock.

use std::fs::File;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::Layout;
use crate::json;

/// Reads `file` (its default when there is none), lets `change` change it and
/// writes it back when `change` says it changed (`.1`), all under `lock` (a
/// file that stays, see [`json::hold`]). Before the write the data directory
/// `home` is admitted ([`crate::data_format::admit`]: refused when a newer
/// format is marked), under the same lock. `change`'s answer (`.0`) is returned.
pub(crate) fn update<T, R>(
    home: &Path,
    lock: &Path,
    file: &Path,
    change: impl FnOnce(&mut T) -> (R, bool),
) -> io::Result<R>
where
    T: Default + Serialize + DeserializeOwned,
{
    let _held = json::hold(lock, false)?;
    let mut value: T = json::read(file)?.unwrap_or_default();
    let (answer, changed) = change(&mut value);
    if changed {
        crate::data_format::admit(home).map_err(io::Error::other)?;
        json::write(file, &value)?;
    }
    Ok(answer)
}

/// Held by whoever writes the ssh `Host` entries for agent apps
/// ([`Layout::ssh_entries`]), from the list of profiles they are made of to the
/// write, so an entries file made from an older list never lands last.
pub fn hold_ssh_entries(layout: &Layout) -> io::Result<File> {
    json::hold(&layout.ssh_entries().with_extension("lock"), false)
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    /// Set by the parent test: the child process adds this many entries.
    const CHILD_ADDS: &str = "ANCLAV_LOCKED_TEST_ADDS";
    const CHILD_HOME: &str = "ANCLAV_LOCKED_TEST_HOME";
    const ADDS: usize = 200;

    fn add_one(home: &Path, tag: &str, n: usize) {
        update(
            home,
            &home.join("list.lock"),
            &home.join("list.json"),
            |all: &mut Vec<String>| {
                all.push(format!("{tag}-{n}"));
                ((), true)
            },
        )
        .unwrap();
    }

    /// Run by [`two_processes_adding_at_once_keep_every_entry`] in a second
    /// process; does nothing when run on its own.
    #[test]
    fn child_process_adds_its_entries() {
        let (Ok(home), Ok(adds)) = (std::env::var(CHILD_HOME), std::env::var(CHILD_ADDS)) else {
            return;
        };
        let adds: usize = adds.parse().unwrap();
        for n in 0..adds {
            add_one(Path::new(&home), "child", n);
        }
    }

    #[test]
    fn two_processes_adding_at_once_keep_every_entry() {
        let home = tempfile::tempdir().unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "locked::tests::child_process_adds_its_entries",
                "--test-threads=1",
            ])
            .env(CHILD_HOME, home.path())
            .env(CHILD_ADDS, ADDS.to_string())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        for n in 0..ADDS {
            add_one(home.path(), "parent", n);
        }
        assert!(child.wait().unwrap().success());
        let all: Vec<String> = json::read(&home.path().join("list.json")).unwrap().unwrap();
        assert_eq!(all.len(), 2 * ADDS, "an entry was written over");
    }

    #[test]
    fn a_change_that_changes_nothing_writes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("list.json");
        let seen = update(
            home.path(),
            &home.path().join("list.lock"),
            &file,
            |all: &mut Vec<String>| (all.len(), false),
        )
        .unwrap();
        assert_eq!(seen, 0);
        assert!(!file.exists());
    }
}
