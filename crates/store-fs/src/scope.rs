//! A data directory's own part of its Keychain items' names (`vault-scope`), with
//! the identity of the directory it was made in (`vault-scope.origin`: inode and
//! path). A copied or restored data directory has another inode: it still shares the
//! items with the original, and is told so.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::json;

const SCOPE_FILE: &str = "vault-scope";
const ORIGIN_FILE: &str = "vault-scope.origin";
const SCOPE_LEN: usize = 16;
const PRIVATE_FILE: u32 = 0o600;

/// The scope, and where it was made when that was another directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub id: String,
    pub copied_from: Option<PathBuf>,
}

impl Scope {
    /// A scope made in this directory (not a copy's).
    pub fn own(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            copied_from: None,
        }
    }
}

pub fn random_scope() -> String {
    anclav_domain::random_hex(&mut rand::rng(), SCOPE_LEN)
}

fn valid(s: &str) -> bool {
    s.len() == SCOPE_LEN && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Writes `content` to `path` only if it does not exist yet; `false` if it did. The
/// content is written to a file of its own first and linked into place whole, so
/// another process never reads it half-written.
pub(crate) fn create_new(path: &Path, content: &str) -> io::Result<bool> {
    let tmp = path.with_extension(format!("{}.tmp", random_scope()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&tmp)?;
    let written = f.write_all(content.as_bytes()).and_then(|()| f.sync_all());
    drop(f);
    let linked = written.and_then(|()| fs::hard_link(&tmp, path));
    let _ = fs::remove_file(&tmp);
    match linked {
        Ok(()) => {
            if let Some(dir) = path.parent() {
                json::sync_dir(dir)?;
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

fn identity(home: &Path) -> io::Result<String> {
    let real = home.canonicalize()?;
    Ok(format!("{}\n{}", fs::metadata(&real)?.ino(), real.display()))
}

/// The scope `vault-scope` names now; `None` before one was made. Cheap enough
/// to ask before each use of the secrets: another process may have given the
/// data directory a new scope (`anclav doctor --new-scope`).
pub fn read_id(home: &Path) -> io::Result<Option<String>> {
    let path = home.join(SCOPE_FILE);
    match fs::read_to_string(&path) {
        Ok(s) if valid(s.trim()) => Ok(Some(s.trim().to_owned())),
        Ok(_) => Err(io::Error::other(format!("{} is not a scope", path.display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Reads the data directory's scope without creating `home`, `vault-scope`, or
/// `vault-scope.origin`, and without rewriting `vault-scope.origin` on a moved
/// directory. Returns `Ok(None)` when `vault-scope` does not exist.
pub(crate) fn read_readonly(home: &Path) -> io::Result<Option<Scope>> {
    let Some(id) = read_id(home)? else {
        return Ok(None);
    };
    let origin = home.join(ORIGIN_FILE);
    let recorded = match fs::read_to_string(&origin) {
        Ok(recorded) => recorded,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Some(Scope::own(&id))),
        Err(e) => return Err(e),
    };
    let here = identity(home)?;
    let (inode, at) = recorded.split_once('\n').unwrap_or((recorded.as_str(), ""));
    let copied_from = here.split_once('\n').is_none_or(|(i, _)| i != inode).then(|| PathBuf::from(at));
    Ok(Some(Scope { id, copied_from }))
}

/// The data directory's scope, made on first use (two processes starting at once
/// agree: the file is created only once, then read).
pub fn scope_of(home: &Path) -> io::Result<Scope> {
    json::private_dir(home)?;
    let id = if let Some(id) = read_id(home)? {
        id
    } else {
        create_new(&home.join(SCOPE_FILE), &random_scope())?;
        read_id(home)?.ok_or_else(|| io::Error::other("vault-scope vanished while it was made"))?
    };
    let here = identity(home)?;
    let origin = home.join(ORIGIN_FILE);
    if create_new(&origin, &here)? {
        return Ok(Scope {
            id,
            copied_from: None,
        });
    }
    let recorded = fs::read_to_string(&origin)?;
    let (inode, at) = recorded.split_once('\n').unwrap_or((recorded.as_str(), ""));
    if here.split_once('\n').is_some_and(|(i, _)| i == inode) {
        if !here.ends_with(at) {
            // The same directory, moved or renamed: it keeps its items.
            json::write_text(&origin, &here)?;
        }
        return Ok(Scope {
            id,
            copied_from: None,
        });
    }
    Ok(Scope {
        id,
        copied_from: Some(PathBuf::from(at)),
    })
}

/// Makes `id` the data directory's scope (after a copy, a new one), made here.
/// Each file is written durably, the scope first: a crash between the two leaves
/// the new scope still marked as copied, which only keeps shared items longer
/// (never the other way round, which would delete items the original uses).
pub fn set_scope(home: &Path, id: &str) -> io::Result<()> {
    json::write_text(&home.join(SCOPE_FILE), id)?;
    json::write_text(&home.join(ORIGIN_FILE), &identity(home)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_is_made_once_and_a_copy_of_the_directory_is_noticed() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("data");
        let first = scope_of(&home).unwrap();
        assert_eq!(first.copied_from, None);
        assert_eq!(scope_of(&home).unwrap(), first);
        // A copy: the same files in another directory (another inode).
        let copy = d.path().join("copy");
        fs::create_dir_all(&copy).unwrap();
        for f in [SCOPE_FILE, ORIGIN_FILE] {
            fs::copy(home.join(f), copy.join(f)).unwrap();
        }
        let copied = scope_of(&copy).unwrap();
        assert_eq!(copied.id, first.id);
        assert_eq!(copied.copied_from, Some(home.canonicalize().unwrap()));
        let own = random_scope();
        set_scope(&copy, &own).unwrap();
        assert_ne!(own, first.id);
        assert_eq!(
            scope_of(&copy).unwrap(),
            Scope {
                id: own,
                copied_from: None
            }
        );
        // Moved (renamed): the same inode, still its own.
        let moved = d.path().join("moved");
        fs::rename(&home, &moved).unwrap();
        assert_eq!(scope_of(&moved).unwrap().copied_from, None);
    }

    #[test]
    fn processes_starting_at_once_agree_and_never_read_half_a_file() {
        for _ in 0..20 {
            let d = tempfile::tempdir().unwrap();
            let home = d.path().join("data");
            let scopes: Vec<Scope> = std::thread::scope(|s| {
                let runs: Vec<_> = (0..8).map(|_| s.spawn(|| scope_of(&home).unwrap())).collect();
                runs.into_iter().map(|r| r.join().unwrap()).collect()
            });
            assert!(scopes.iter().all(|s| *s == scopes[0]), "{scopes:?}");
            let left: Vec<_> = fs::read_dir(&home)
                .unwrap()
                .flatten()
                .map(|e| e.file_name())
                .collect();
            assert_eq!(left.len(), 2, "no temporary files left: {left:?}");
        }
    }

    #[test]
    fn read_readonly_never_creates_or_rewrites_files_and_handles_missing_moved_and_copied_dirs() {
        let d = tempfile::tempdir().unwrap();

        // Missing home directory: Ok(None), directory not created.
        let missing = d.path().join("missing");
        assert_eq!(read_readonly(&missing).unwrap(), None);
        assert!(!missing.exists());

        // Empty home directory: Ok(None), stays empty.
        let empty = d.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(read_readonly(&empty).unwrap(), None);
        assert!(fs::read_dir(&empty).unwrap().next().is_none());

        // `vault-scope` present without `vault-scope.origin`: reads scope, creates nothing.
        let no_origin = d.path().join("no-origin");
        fs::create_dir_all(&no_origin).unwrap();
        fs::write(no_origin.join(SCOPE_FILE), "aabbccddeeff0011").unwrap();
        assert_eq!(
            read_readonly(&no_origin).unwrap(),
            Some(Scope::own("aabbccddeeff0011"))
        );
        assert!(!no_origin.join(ORIGIN_FILE).exists());

        // Moved directory: same inode, keeps `copied_from: None`, does NOT rewrite origin.
        let orig = d.path().join("orig");
        let first = scope_of(&orig).unwrap();
        let origin_before = fs::read_to_string(orig.join(ORIGIN_FILE)).unwrap();
        let moved = d.path().join("moved");
        fs::rename(&orig, &moved).unwrap();
        assert_eq!(read_readonly(&moved).unwrap(), Some(first.clone()));
        assert_eq!(
            fs::read_to_string(moved.join(ORIGIN_FILE)).unwrap(),
            origin_before,
            "read_readonly must never rewrite vault-scope.origin on a moved directory"
        );

        // Copied directory: different inode, reports `copied_from` without writing anything.
        let copy = d.path().join("copy");
        fs::create_dir_all(&copy).unwrap();
        for f in [SCOPE_FILE, ORIGIN_FILE] {
            fs::copy(moved.join(f), copy.join(f)).unwrap();
        }
        let copied = read_readonly(&copy).unwrap().unwrap();
        assert_eq!(copied.id, first.id);
        assert!(copied.copied_from.is_some());
        assert_eq!(fs::read_to_string(copy.join(ORIGIN_FILE)).unwrap(), origin_before);
    }
}
