//! What stays out of backups (Time Machine and others that honour the same mark):
//! guest images (downloadable again), run directories (logs of the running
//! machines), the profiles (disks holding the machines' whole life, SSH keys) and a
//! test build's file vault. The run directories are kept out of Spotlight's index
//! too (their logs and kept request journals, ADR 0025).
//! Each gets the item's own backup exclusion (`NSURLIsExcludedFromBackupKey`, what
//! `tmutil addexclusion` sets): it follows the item when moved and needs no
//! administrator rights.

use std::fs;
use std::path::Path;

use crate::disks::DISK_FILE;
use crate::json;
use crate::layout::Layout;
use crate::local_crypt::VAULT_BUNDLE;
use crate::local_vault::VAULT_FILE;

/// Written once the data directory's folders are marked; a later version that marks
/// more raises the number.
const MARKED: &str = ".backup-exclusions";
const MARKED_VERSION: &str = "5";
/// The folder of a test build's file vault.
const VAULT_DIR: &str = "vault";
/// A file whose presence keeps its folder out of Spotlight's index.
pub(crate) const NEVER_INDEX: &str = ".metadata_never_index";

/// Where the item's exclusion is kept: an extended attribute the backup reads.
/// Written directly, as `tmutil addexclusion` writes it: `tmutil` itself waits
/// ~11 s for the backup daemon on every call, 44 s on a first import.
#[cfg(target_os = "macos")]
const EXCLUDED_ATTR: &str = "com.apple.metadata:com_apple_backup_excludeItem";
/// Its value: a binary property list holding the string `com.apple.backupd`.
#[cfg(target_os = "macos")]
const EXCLUDED_VALUE: &[u8] = b"bplist00\x5f\x10\x11com.apple.backupd\x08\
    \0\0\0\0\0\0\x01\x01\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x1c";

/// Marks `path` as kept out of backups. Best effort: a failure is reported to the
/// caller to show, never fatal.
#[cfg_attr(not(target_os = "macos"), allow(clippy::unnecessary_wraps))]
pub fn exclude(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    rustix::fs::setxattr(
        path,
        EXCLUDED_ATTR,
        EXCLUDED_VALUE,
        rustix::fs::XattrFlags::empty(),
    )?;
    #[cfg(not(target_os = "macos"))]
    let _ = path;
    Ok(())
}

/// Marks `images/`, `run/`, `profiles/` (disks, SSH keys, `known_hosts`) and a test
/// build's `vault/`, once per data directory; new disks are marked when made.
pub fn exclude_data(layout: &Layout) -> std::io::Result<()> {
    let marker = layout.home().join(MARKED);
    if fs::read_to_string(&marker).is_ok_and(|v| v.trim() == MARKED_VERSION) {
        return Ok(());
    }
    for dir in [
        layout.images(),
        layout.cache(),
        layout.runs(),
        layout.profiles(),
        layout.home().join(VAULT_DIR),
    ] {
        json::private_dir(&dir)?;
        exclude(&dir)?;
    }
    fs::write(layout.runs().join(NEVER_INDEX), b"")?;
    if let Ok(entries) = fs::read_dir(layout.profiles()) {
        for e in entries.flatten() {
            let disk = e.path().join(DISK_FILE);
            if disk.exists() {
                exclude(&disk)?;
            }
            let bundle = e.path().join(VAULT_BUNDLE);
            if bundle.exists() {
                exclude(&bundle)?;
            }
        }
    }
    let vault = layout.home().join(VAULT_FILE);
    if vault.exists() {
        exclude(&vault)?;
    }
    fs::write(marker, MARKED_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_directories_are_kept_out_of_the_index() {
        let home = tempfile::tempdir().unwrap();
        let layout = Layout::new(home.path());
        exclude_data(&layout).unwrap();
        assert!(layout.runs().join(NEVER_INDEX).exists());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn an_excluded_item_carries_the_mark_time_machine_reads() {
        let dir = tempfile::tempdir().unwrap();
        exclude(dir.path()).unwrap();
        let mut value = [0u8; 128];
        let n = rustix::fs::getxattr(dir.path(), EXCLUDED_ATTR, &mut value[..]).unwrap();
        assert_eq!(&value[..n], EXCLUDED_VALUE);
        // A binary plist ends with a 32-byte trailer whose last byte, here, is
        // where the offset table starts: right after the one object.
        assert_eq!(n, 61);
        assert_eq!(usize::from(value[n - 1]), n - 32 - 1);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn vault_enc_is_excluded_from_backups_by_exclude_data() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = layout.home().join(VAULT_FILE);
        fs::write(&vault, b"encrypted").unwrap();
        exclude_data(&layout).unwrap();
        let mut value = [0u8; 128];
        let n = rustix::fs::getxattr(&vault, EXCLUDED_ATTR, &mut value[..]).unwrap();
        assert_eq!(&value[..n], EXCLUDED_VALUE);
    }
}
