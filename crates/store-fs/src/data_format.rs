//! The data directory's format (`data-format.json`): a number raised only when a
//! stored type changes so that an older copy of anclav would lose data by
//! rewriting it (ADR 0021). Each store is read into this copy's types and
//! written back whole, so a copy that does not know a newer format (a CLI or MCP
//! server left running across an update, a Homebrew CLI behind the app, a
//! downgrade) would drop what it does not know: an SSH exit's key in the vault,
//! a profile's newer settings. Such a copy still reads everything; it refuses to
//! change anything and says how to go on: update it, or, to go back to it on
//! purpose, `anclav doctor --downgrade-data`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::json;

/// The mark, in the data directory.
pub(crate) const MARK_FILE: &str = "data-format.json";
/// Held while the mark is checked and moved forward.
pub(crate) const MARK_LOCK: &str = "data-format.lock";
/// The format this copy writes. Raise it (and say why in ADR 0021) only when a
/// stored type changes so that an older copy would drop or misread data on
/// rewrite: a new field it would not keep, a new enum value it cannot parse, a
/// changed meaning. A release that changes no stored type keeps it.
/// Format 3 protects the independent SSH jump key and passphrase. A format 2
/// writer would discard them when rewriting the profile vault.
pub const DATA_FORMAT: u32 = 3;

/// A mark from before formats were numbered names the format then: 1.
const fn first_format() -> u32 {
    1
}

#[derive(Debug, Serialize, Deserialize)]
struct Mark {
    /// The newest format any copy of anclav wrote this data in.
    #[serde(default = "first_format")]
    format: u32,
}

/// A change refused because a newer anclav wrote the data (or its mark cannot
/// be read): nothing was changed.
#[derive(Debug, thiserror::Error)]
pub enum DataFormatError {
    #[error(
        "this data was changed by a newer anclav (data format {format}; this copy knows up to {own}): update \
         this copy of anclav; to go back to it on purpose, run `anclav doctor --downgrade-data` (what only the \
         newer version knows is then lost); nothing was changed"
    )]
    Newer { format: u32, own: u32 },
    #[error(
        "{} cannot be read ({why}): nothing was changed; `anclav doctor --downgrade-data` writes it again",
        path.display()
    )]
    Unreadable { path: PathBuf, why: String },
}

/// Before a store in `home` is rewritten: refused when a newer format is
/// marked; else the data is marked with [`DATA_FORMAT`]. Callers hold the
/// store's own lock (settings and servers take theirs here; profiles, proxies,
/// folders and templates are written only under the lock their use cases take:
/// `Locked`, `ProxyLock`, `FolderLock`, `TemplateLock`), so a newer copy's write
/// cannot slip in between.
pub(crate) fn admit(home: &Path) -> Result<(), DataFormatError> {
    admit_as(home, DATA_FORMAT)
}

fn admit_as(home: &Path, own: u32) -> Result<(), DataFormatError> {
    let path = home.join(MARK_FILE);
    if !needs_mark(&path, own)? {
        return Ok(());
    }
    let _held = json::hold(&home.join(MARK_LOCK), false).map_err(|e| unreadable(&path, &e))?;
    // Again under the lock: another copy may have moved it meanwhile.
    if needs_mark(&path, own)? {
        write_mark(&path, own)?;
    }
    Ok(())
}

/// [`DataFormatError::Newer`] when the data is marked with a newer format than
/// this copy knows (it then cannot be expected to parse it); else `None`.
pub(crate) fn newer(home: &Path) -> Option<DataFormatError> {
    needs_mark(&home.join(MARK_FILE), DATA_FORMAT)
        .err()
        .filter(|e| matches!(e, DataFormatError::Newer { .. }))
}

/// `anclav doctor --downgrade-data`: marks the data with this copy's format
/// although a newer one (or an unreadable mark) says otherwise, so that this
/// copy may change it again; what only the newer version knows is dropped by
/// its next rewrites. The format the data was marked with, when it was newer.
pub fn downgrade_data(home: &Path) -> Result<Option<u32>, DataFormatError> {
    let path = home.join(MARK_FILE);
    let _held = json::hold(&home.join(MARK_LOCK), false).map_err(|e| unreadable(&path, &e))?;
    let had = match needs_mark(&path, DATA_FORMAT) {
        Err(DataFormatError::Newer { format, .. }) => Some(format),
        Err(DataFormatError::Unreadable { .. }) => None,
        Ok(_) => return Ok(None),
    };
    write_mark(&path, DATA_FORMAT)?;
    Ok(had)
}

fn unreadable(path: &Path, e: &dyn std::fmt::Display) -> DataFormatError {
    DataFormatError::Unreadable {
        path: path.to_owned(),
        why: e.to_string(),
    }
}

fn write_mark(path: &Path, format: u32) -> Result<(), DataFormatError> {
    json::write(path, &Mark { format }).map_err(|e| unreadable(path, &e))
}

/// Whether the mark must be moved forward to `own`; an error when it names a
/// newer format or cannot be read.
fn needs_mark(path: &Path, own: u32) -> Result<bool, DataFormatError> {
    let mark: Mark = match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| unreadable(path, &e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(unreadable(path, &e)),
    };
    if mark.format > own {
        return Err(DataFormatError::Newer {
            format: mark.format,
            own,
        });
    }
    Ok(mark.format < own)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Marks the data with `format`, as a newer copy would.
    pub(crate) fn mark_as_written_by(home: &Path, format: u32) {
        write_mark(&home.join(MARK_FILE), format).unwrap();
    }

    #[test]
    fn upgrading_from_two_blocks_a_format_two_writer() {
        let home = tempfile::tempdir().unwrap();
        admit_as(home.path(), 2).unwrap();
        admit_as(home.path(), 3).unwrap();
        let before = files(home.path());
        assert!(matches!(
            admit_as(home.path(), 2),
            Err(DataFormatError::Newer { format: 3, own: 2 })
        ));
        assert_eq!(before, files(home.path()));
    }

    #[test]
    fn only_a_newer_format_is_refused_and_a_deliberate_downgrade_has_a_way_out() {
        let home = tempfile::tempdir().unwrap();
        let mark = home.path().join(MARK_FILE);
        admit_as(home.path(), 1).unwrap();
        assert!(fs::read_to_string(&mark).unwrap().contains("\"format\": 1"));
        // Two copies of different versions, one format: both write.
        admit_as(home.path(), 1).unwrap();
        admit_as(home.path(), 2).unwrap();
        let older = admit_as(home.path(), 1).unwrap_err();
        assert!(matches!(older, DataFormatError::Newer { format: 2, own: 1 }));
        let said = older.to_string();
        assert!(
            said.contains("data format 2") && said.contains("anclav doctor --downgrade-data"),
            "{said}"
        );
        assert!(fs::read_to_string(&mark).unwrap().contains('2'), "left as it was");
        // A mark from before formats were numbered is format 1.
        fs::write(&mark, r#"{"written_by":"0.3.7"}"#).unwrap();
        admit_as(home.path(), 1).unwrap();
        fs::write(&mark, "{").unwrap();
        assert!(matches!(
            admit_as(home.path(), 9),
            Err(DataFormatError::Unreadable { .. })
        ));

        mark_as_written_by(home.path(), DATA_FORMAT + 1);
        assert!(newer(home.path()).is_some());
        assert_eq!(downgrade_data(home.path()).unwrap(), Some(DATA_FORMAT + 1));
        assert!(newer(home.path()).is_none());
        admit(home.path()).unwrap();
        assert_eq!(downgrade_data(home.path()).unwrap(), None, "nothing to do");
    }

    #[test]
    fn no_store_is_rewritten_by_a_copy_older_than_the_one_that_wrote_it() {
        use anclav_app::{ProfileStore, SecretVault};

        let home = tempfile::tempdir().unwrap();
        let layout = crate::Layout::new(home.path());
        let settings = crate::FsSettings::new(layout.clone());
        let profiles = crate::FsProfiles::new(layout.clone());
        let vault = crate::Vault::for_tests(&layout, crate::ProgramDirs::only(vec![]));
        settings.update(|s| s.ssh_config = true).unwrap();
        let profile = crate::profiles::tests::profile("work");
        profiles.save(&profile).unwrap();
        let key = anclav_domain::VaultId::default_entry();
        let mut secrets = anclav_domain::ProfileSecrets::default();
        secrets.exit.proxy_password = Some("pw".into());
        SecretVault::set(&vault, &key, &secrets).unwrap();
        let before = files(home.path());

        mark_as_written_by(home.path(), DATA_FORMAT + 1);
        let refused = settings.update(|s| s.ssh_config = false).unwrap_err();
        assert!(refused.downcast_ref::<DataFormatError>().is_some(), "{refused}");
        assert!(profiles.save(&profile).is_err());
        assert!(SecretVault::set(&vault, &key, &anclav_domain::ProfileSecrets::default()).is_err());
        assert!(vault.hold_writes().is_err(), "no move or re-keying either");
        let mut after = files(home.path());
        after.retain(|(name, _)| name != MARK_FILE);
        let mut before = before;
        before.retain(|(name, _)| name != MARK_FILE);
        assert_eq!(after, before, "every file byte for byte as it was");
        // Read as before.
        assert!(settings.load().unwrap().ssh_config);
        assert_eq!(SecretVault::get(&vault, &key).unwrap(), secrets);
    }

    /// Every file under `dir` with its bytes (locks left out).
    fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut todo = vec![dir.to_owned()];
        while let Some(d) = todo.pop() {
            for entry in fs::read_dir(&d).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    todo.push(path);
                } else if path.extension().is_none_or(|e| e != "lock") {
                    let name = path.strip_prefix(dir).unwrap().to_string_lossy().into_owned();
                    out.push((name, fs::read(&path).unwrap()));
                }
            }
        }
        out.sort();
        out
    }
}
