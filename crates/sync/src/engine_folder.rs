//! The project folder on the Mac, and what is at its path when it is not the one
//! the base was read from. A folder that went (renamed, an ejected disk, a share
//! that dropped) is never read as "every file deleted": nothing is planned until
//! it is back. Another folder at the path (a share mounted again, a disk with
//! another device number, a folder put back from a backup or cloned again) is
//! taken for the project only when it holds most of the project's files, and is
//! then synced as at a first sync: nothing is deleted in the machine, what
//! differs becomes conflict copies. Otherwise it is told apart and left alone.
//! The project's own folder found emptied is many deletions at once
//! ([`crate::mass`]); only before its identity was ever recorded (a state of an
//! earlier version) is an empty folder taken for one not there yet.

use std::os::unix::fs::MetadataExt;

use super::{Engine, Stop};
use crate::classify::{Folds, Sides};
use crate::gitpolicy::{EntryKind, GitKind};
use crate::names::fold;
use crate::scan::{Folder, Scanner};
use crate::tree::{Entry, Tree};

/// A folder's identity and the times its own entries last changed: any file or
/// folder made, removed or renamed at its top changes it.
type Stamp = (u64, u64, i64, i64);

/// Another folder at the project's path.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum OtherFolder {
    #[default]
    None,
    /// Not taken for the project, as it was then: read again once something
    /// comes or goes at its top.
    Refused(Stamp),
    /// Taken for the project: the next cycle syncs it as a first sync, against
    /// what both sides hold alike.
    Taken,
}

/// Whether the stale pre-restore base has already been reset for this session.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum RestoreBase {
    #[default]
    Pending,
    Done,
}

/// The share of the base's files (outside git's own folders) another folder must
/// hold at the same paths to be taken for the project: an older or newer state of
/// the same project has most of them, another project few.
const SAME_PROJECT_PERCENT: usize = 50;

impl Engine {
    /// Before a cycle reads anything: whether the folder at the project's path is
    /// the project's. When it is not, the cycle plans nothing and the status says
    /// why.
    pub(super) fn folder_at_its_path(&mut self) -> bool {
        match self.scanner.look() {
            // Nothing at its top, and which folder the base came from is not known:
            // perhaps a mount point before its share. Not read, so the machine's
            // side is not read whole each time.
            Folder::Same if self.unconfirmed() && nothing_at_top(&self.scanner) => {
                self.stopped(Stop::FolderGone);
                false
            }
            Folder::Same => true,
            Folder::Gone => {
                self.stopped(Stop::FolderGone);
                false
            }
            Folder::Other => self.another_folder(),
        }
    }

    /// After a cycle read both sides: whether the read found the project's
    /// folder, and something in it while the base has files.
    pub(super) fn folder_there(&mut self) -> bool {
        if self.scanner.seen() != Folder::Same {
            self.stopped(Stop::FolderGone);
            return false;
        }
        if self.unconfirmed() && self.scanner.tree().is_empty() {
            self.stopped(Stop::FolderGone);
            return false;
        }
        if self.restore_blocked() {
            return false;
        }
        let reset_for_restore = self.state.restore_pending && self.restore_base == RestoreBase::Pending;
        if std::mem::take(&mut self.other) == OtherFolder::Taken || reset_for_restore {
            // As at a first sync: only what both sides hold alike is agreed, so
            // nothing is deleted in the machine and what differs is a conflict.
            let (host, guest) = (self.scanner.tree(), &self.guest);
            let agreed = host
                .iter()
                .filter(|(p, e)| Entry::same(Some(e), guest.get(*p)))
                .map(|(p, e)| (p.clone(), e.clone()))
                .collect();
            self.replace_base(agreed);
            if reset_for_restore {
                self.restore_base = RestoreBase::Done;
            }
        }
        if self.state.folder != self.scanner.folder() {
            self.state.folder = self.scanner.folder();
            self.dirty = true;
        }
        true
    }

    fn restore_blocked(&mut self) -> bool {
        // A directory would displace the host file before its children arrive.
        if !self.state.restore_pending {
            return false;
        }
        self.host_git.refresh(&self.project.host_dir);
        let blocked = {
            let sides = Sides {
                base: &self.state.base,
                host: self.scanner.tree(),
                guest: &self.guest,
                host_folds: &self.host_folds,
                guest_folds: &self.guest_folds,
                host_only: &self.host_git.now.host_only,
                accepted: &self.accepted,
            };
            self.scanner.tree().iter().find_map(|(path, entry)| {
                if matches!(entry, Entry::Dir) || !matches!(self.guest.get(path), Some(Entry::Dir)) {
                    return None;
                }
                if matches!(entry, Entry::File { size, .. } if *size > self.project.limits.max_file) {
                    return None;
                }
                let kind = if matches!(entry, Entry::Symlink { .. }) {
                    EntryKind::Symlink
                } else {
                    EntryKind::File
                };
                (sides.kind(path, kind) != GitKind::Never).then(|| path.clone())
            })
        };
        if let Some(path) = blocked {
            self.status.pending = 0;
            self.status.error = Some(Stop::BothChanged { path });
            return true;
        }
        false
    }

    pub(super) fn finish_restore(&mut self, refused: usize, too_big: bool) {
        let host_blocks = self.scanner.seen() != Folder::Same
            || (self.scanner.unreadable()
                && self
                    .scanner
                    .errors()
                    .iter()
                    .any(|p| tree_has_at_or_under(&self.guest, p)));
        let guest_unreadable = self.guest_unreadable.unwrap_or(!self.guest_errors.is_empty());
        let guest_blocks = guest_unreadable
            && (self.guest_errors.is_empty()
                || self
                    .guest_errors
                    .iter()
                    .any(|p| tree_has_at_or_under(self.scanner.tree(), p)));
        // Commit the generation and its base once the restore pass finishes cleanly.
        if self.state.restore_pending
            && !self.low_space
            && self.status.error.is_none()
            && !host_blocks
            && !guest_blocks
            && refused == 0
            && !too_big
        {
            self.state.restore_pending = false;
            self.dirty = true;
            self.save();
            self.state.restore_pending = self.dirty;
        }
    }

    /// The base has files, and which folder they were read from was never
    /// recorded (a state of an earlier version).
    fn unconfirmed(&self) -> bool {
        self.state.folder.is_none() && !self.state.base.is_empty()
    }

    fn stopped(&mut self, why: Stop) {
        // Read everything again once it is back.
        self.read = false;
        self.status.pending = 0;
        self.status.error = Some(why);
    }

    /// Another folder is at the project's path: read it apart, and take it for
    /// the project when it holds most of the project's files.
    fn another_folder(&mut self) -> bool {
        let now = stamp(&self.scanner);
        if now.is_some_and(|n| self.other == OtherFolder::Refused(n)) {
            // Looked at already, and nothing came or went at its top since.
            return false;
        }
        let mut trial = Scanner::new(
            self.project.host_dir.clone(),
            self.scanner.ignore().clone(),
            self.scanner.rules().clone(),
        );
        trial.set_cache(self.scanner.cache().clone());
        trial.scan();
        if trial.seen() != Folder::Same {
            self.stopped(Stop::FolderGone);
            return false;
        }
        let base = &self.state.base;
        if !base.is_empty() && !is_the_project(base, trial.tree()) {
            self.other = now.map_or(OtherFolder::None, OtherFolder::Refused);
            let why = if trial.tree().is_empty() {
                Stop::FolderGone
            } else {
                Stop::FolderReplaced
            };
            self.stopped(why);
            return false;
        }
        self.host_folds = Folds::of(trial.tree());
        self.scanner = trial;
        self.state.folder = self.scanner.folder();
        self.dirty = true;
        self.read = false;
        self.other = OtherFolder::Taken;
        true
    }
}

/// Whether `tree` contains `path` itself or any descendant under `path/`.
fn tree_has_at_or_under(tree: &Tree, path: &str) -> bool {
    if tree.contains_key(path) {
        return true;
    }
    let prefix = format!("{path}/");
    tree.range(prefix.clone()..)
        .next()
        .is_some_and(|(k, _)| k.starts_with(&prefix))
}

/// Whether the folder holds nothing the sync reads at its top.
fn nothing_at_top(scanner: &Scanner) -> bool {
    std::fs::read_dir(scanner.root()).is_ok_and(|mut entries| {
        !entries.any(|e| {
            e.ok()
                .and_then(|e| e.file_name().into_string().ok())
                .is_none_or(|n| !scanner.ignore().skips(&n))
        })
    })
}

fn stamp(scanner: &Scanner) -> Option<Stamp> {
    let m = scanner.root().symlink_metadata().ok()?;
    let ns = |s: i64, n: i64| s.saturating_mul(1_000_000_000).saturating_add(n);
    Some((
        m.dev(),
        m.ino(),
        ns(m.mtime(), m.mtime_nsec()),
        ns(m.ctime(), m.ctime_nsec()),
    ))
}

/// Whether `found` holds at least [`SAME_PROJECT_PERCENT`] of `base`'s files at
/// the same paths, content aside (it may be older or newer). Files inside git's
/// folders are counted only when the base has no other: a clone made again
/// packs its objects differently.
fn is_the_project(base: &Tree, found: &Tree) -> bool {
    let files: Vec<&String> = base
        .iter()
        .filter(|(_, e)| matches!(e, Entry::File { .. }))
        .map(|(p, _)| p)
        .collect();
    let outside_git: Vec<&String> = files
        .iter()
        .copied()
        .filter(|p| !p.split('/').any(|n| fold(n) == ".git"))
        .collect();
    let counted = if outside_git.is_empty() {
        files
    } else {
        outside_git
    };
    let there = counted.iter().filter(|p| found.contains_key(**p)).count();
    there.saturating_mul(100) >= counted.len().saturating_mul(SAME_PROJECT_PERCENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Hash;

    fn tree(paths: &[&str]) -> Tree {
        paths
            .iter()
            .map(|p| {
                let e = Entry::File {
                    size: 1,
                    mtime_ns: 0,
                    hash: Hash([0; 32]),
                    exec: false,
                };
                ((*p).to_owned(), e)
            })
            .collect()
    }

    #[test]
    fn a_folder_with_most_of_the_projects_files_is_the_project_and_one_with_few_is_not() {
        let base = tree(&["a", "b", "src/c", "src/d", ".git/objects/x", ".git/objects/y"]);
        assert!(is_the_project(&base, &tree(&["a", "b", "src/c", "new"])));
        assert!(
            is_the_project(&base, &tree(&["a", "b", "src/c", "src/d", ".git/objects/z"])),
            "git's objects packed otherwise do not count"
        );
        assert!(!is_the_project(&base, &tree(&["a", "other", "more", "files"])));
        assert!(!is_the_project(&base, &Tree::new()));
        let only_git = tree(&[".git/HEAD", ".git/objects/x"]);
        assert!(is_the_project(&only_git, &tree(&[".git/HEAD", ".git/objects/x"])));
    }

    #[test]
    fn tree_has_at_or_under_matches_exact_and_descendant_paths_only() {
        let t = tree(&["src/lib.rs", "notes.txt", "dir-other/a"]);
        assert!(tree_has_at_or_under(&t, "notes.txt"));
        assert!(tree_has_at_or_under(&t, "src"));
        assert!(tree_has_at_or_under(&t, "src/lib.rs"));
        assert!(!tree_has_at_or_under(&t, "dir"));
        assert!(!tree_has_at_or_under(&t, "only_unreadable"));
    }
}
