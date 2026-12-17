//! The SSH key pair the host uses to log into a profile's machine.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anclav_app::SshKeys;
use anclav_domain::ProfileId;

use crate::json;
use crate::layout::Layout;
use crate::manager_program::host_command;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

const KEY_FILE: &str = "id_ed25519";

#[derive(Debug, Clone)]
pub struct FsKeys {
    layout: Layout,
}

impl FsKeys {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }
}

/// `path` with `.pub` added (ssh-keygen's name for its public half).
fn public_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".pub");
    PathBuf::from(name)
}

/// A new pair for `key`, made under names of its own and moved into place
/// private half first: a `.pub` there always has its private half beside it.
fn generate(key: &Path) -> Result<()> {
    let made = key.with_extension(format!("new-{}", std::process::id()));
    for stale in [public_of(&made), made.clone()] {
        remove(&stale)?;
    }
    let mut keygen = host_command("ssh-keygen", &[]).ok_or("ssh-keygen is not installed")?;
    // An empty comment: the default would carry the host's user and machine name.
    let out = keygen
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
        .arg(&made)
        .stdin(Stdio::null())
        .output()?;
    let placed = if out.status.success() {
        fs::rename(&made, key).and_then(|()| fs::rename(public_of(&made), public_of(key)))
    } else {
        Err(io::Error::other(format!(
            "ssh-keygen: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    };
    if let Err(e) = placed {
        for stale in [public_of(&made), made] {
            let _ = fs::remove_file(stale);
        }
        return Err(e.into());
    }
    key.parent().map_or(Ok(()), json::sync_dir)?;
    Ok(())
}

impl SshKeys for FsKeys {
    fn ensure(&self, id: &ProfileId) -> Result<String> {
        let key = self.private_key(id);
        let public = public_of(&key);
        // One process at a time (the app, the command line): none ever replaces
        // a pair another has just made and handed to its machine.
        let lock = self.layout.locks().join(format!("{}.ssh-key.lock", id.as_str()));
        let _held = json::hold(&lock, false)?;
        if !public.exists() {
            json::private_dir(&self.layout.profile(id))?;
            generate(&key)?;
        }
        Ok(fs::read_to_string(public)?.trim().to_owned())
    }

    fn private_key(&self, id: &ProfileId) -> PathBuf {
        self.layout.profile(id).join(KEY_FILE)
    }

    fn delete(&self, id: &ProfileId) -> Result<()> {
        let key = self.private_key(id);
        for p in [public_of(&key), key] {
            remove(&p)?;
        }
        Ok(())
    }

    fn forget_host_keys(&self, id: &ProfileId) -> Result<()> {
        remove(&self.layout.known_hosts(id))
    }
}

/// Removes a file that may not be there.
fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_made_once_and_carries_no_comment() {
        let home = tempfile::tempdir().unwrap();
        let keys = FsKeys::new(Layout::new(home.path()));
        let id = ProfileId::try_from("work").unwrap();
        let a = keys.ensure(&id).unwrap();
        assert_eq!(keys.ensure(&id).unwrap(), a);
        assert_eq!(a.split_whitespace().count(), 2, "{a}");
        keys.delete(&id).unwrap();
        assert!(!keys.private_key(&id).exists());
    }

    #[test]
    fn processes_ensuring_one_key_at_once_all_get_the_pair_left_in_place() {
        let home = tempfile::tempdir().unwrap();
        let layout = Layout::new(home.path());
        let id = ProfileId::try_from("work").unwrap();
        let handed: Vec<String> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..6)
                .map(|_| s.spawn(|| FsKeys::new(layout.clone()).ensure(&id).unwrap()))
                .collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        assert!(handed.iter().all(|p| *p == handed[0]), "{handed:?}");
        let keys = FsKeys::new(layout.clone());
        let private = keys.private_key(&id);
        // The private half on disk is the one whose public half every caller got.
        let derived = std::process::Command::new("/usr/bin/ssh-keygen")
            .args(["-y", "-f"])
            .arg(&private)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&derived.stdout).trim(), handed[0]);
        let left: Vec<_> = fs::read_dir(layout.profile(&id))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 2, "no half-made pair left behind: {left:?}");
    }

    #[test]
    fn forgetting_host_keys_empties_what_ssh_recorded() {
        let home = tempfile::tempdir().unwrap();
        let layout = Layout::new(home.path());
        let keys = FsKeys::new(layout.clone());
        let id = ProfileId::try_from("work").unwrap();
        keys.forget_host_keys(&id).unwrap();
        keys.ensure(&id).unwrap();
        fs::write(layout.known_hosts(&id), "machine-a ssh-ed25519 AAAA\n").unwrap();
        keys.forget_host_keys(&id).unwrap();
        assert!(!layout.known_hosts(&id).exists());
    }
}
