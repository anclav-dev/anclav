//! The SSH key pair the host uses to log into a profile's machine.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use anclav_app::SshKeys;
use anclav_domain::ProfileId;

use crate::layout::Layout;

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

impl SshKeys for FsKeys {
    fn ensure(&self, id: &ProfileId) -> Result<String> {
        let key = self.private_key(id);
        let public = key.with_extension("pub");
        if !public.exists() {
            crate::json::private_dir(&self.layout.profile(id))?;
            let _ = fs::remove_file(&key);
            // An empty comment: the default would carry the host's user and machine name.
            let out = Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
                .arg(&key)
                .output()?;
            if !out.status.success() {
                return Err(format!("ssh-keygen: {}", String::from_utf8_lossy(&out.stderr).trim()).into());
            }
        }
        Ok(fs::read_to_string(public)?.trim().to_owned())
    }

    fn private_key(&self, id: &ProfileId) -> PathBuf {
        self.layout.profile(id).join(KEY_FILE)
    }

    fn delete(&self, id: &ProfileId) -> Result<()> {
        let key = self.private_key(id);
        for p in [key.with_extension("pub"), key] {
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
