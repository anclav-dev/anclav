//! Many deletions at once wait. A side that lost most of the project's files in
//! one go is more often a folder not fully there (a share half listed, a project
//! being cloned again in the machine, an agent's `rm -rf` before a rebuild) than
//! a wish to delete them everywhere; and the machine's side keeps no copies. So
//! when a cycle would delete on one side more than [`MASS_PERCENT`] of the base's
//! files outside git's folders (at least [`MASS_MIN`]), or every one of them, no
//! deletion is made on that side and the project says so; once the same
//! deletions have stood for [`MASS_WAIT`] they are made. Anything else (files
//! added, changed) syncs meanwhile, so an emptied folder never stops an agent
//! filling it again.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::merge::{Action, Side};
use crate::tree::{Entry, Tree};

/// Fewer deletions than this are never held, unless they are every file.
pub const MASS_MIN: usize = 20;
/// The share of the base's files whose deletion at once is held.
pub const MASS_PERCENT: usize = 50;
/// How long the same deletions must stand before they are made.
pub const MASS_WAIT: Duration = Duration::from_secs(10 * 60);

/// Deletions waiting: on the machine's side (`on_guest`: what was deleted on this
/// computer) or on this computer's, and how many files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MassDeletion {
    pub on_guest: bool,
    pub files: usize,
}

#[derive(Debug)]
struct Held {
    paths: BTreeSet<String>,
    since: Instant,
}

/// The deletions held on each side (this computer's, the machine's).
#[derive(Debug, Default)]
pub struct Guard {
    held: [Option<Held>; 2],
}

const SIDES: [Side; 2] = [Side::Host, Side::Guest];

fn in_git(path: &str) -> bool {
    path.split('/').any(|n| n.eq_ignore_ascii_case(".git"))
}

/// Whether deleting `files` of the base's at once is held.
fn is_mass(files: usize, base: &Tree) -> bool {
    if files == 0 {
        return false;
    }
    let total = base
        .iter()
        .filter(|(p, e)| matches!(e, Entry::File { .. }) && !in_git(p))
        .count();
    files == total || (files >= MASS_MIN && files.saturating_mul(100) > total.saturating_mul(MASS_PERCENT))
}

impl Guard {
    /// Takes out of `deletes` every deletion on a side whose files (outside git's
    /// folders) are a mass deletion against `base`, until the same ones have
    /// stood for [`MASS_WAIT`].
    pub fn hold(&mut self, deletes: &mut Vec<Action>, base: &Tree, now: Instant) {
        for (i, side) in SIDES.into_iter().enumerate() {
            let files: BTreeSet<String> = deletes
                .iter()
                .filter_map(|a| match a {
                    Action::Delete {
                        on,
                        path,
                        expect: Entry::File { .. },
                    } if *on == side && !in_git(path) => Some(path.clone()),
                    _ => None,
                })
                .collect();
            let slot = &mut self.held[i];
            if !is_mass(files.len(), base) {
                *slot = None;
                continue;
            }
            match slot {
                Some(h) if h.paths == files => {
                    if now.saturating_duration_since(h.since) >= MASS_WAIT {
                        *slot = None;
                        continue;
                    }
                }
                _ => {
                    *slot = Some(Held {
                        paths: files,
                        since: now,
                    });
                }
            }
            deletes.retain(|a| !matches!(a, Action::Delete { on, .. } if *on == side));
        }
    }

    /// The held paths: each cycle looks at them again.
    pub fn held_paths(&self) -> impl Iterator<Item = &String> {
        self.held.iter().flatten().flat_map(|h| &h.paths)
    }

    /// The held deletions to tell (the machine's side first).
    pub fn told(&self) -> Option<MassDeletion> {
        [1, 0].into_iter().find_map(|i| {
            self.held[i].as_ref().map(|h| MassDeletion {
                on_guest: i == 1,
                files: h.paths.len(),
            })
        })
    }

    /// How long until held deletions may be made.
    pub fn next(&self, now: Instant) -> Option<Duration> {
        self.held
            .iter()
            .flatten()
            .map(|h| MASS_WAIT.saturating_sub(now.saturating_duration_since(h.since)))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Hash;

    fn file() -> Entry {
        Entry::File {
            size: 1,
            mtime_ns: 0,
            hash: Hash([0; 32]),
            exec: false,
        }
    }

    fn base(n: usize) -> Tree {
        (0..n).map(|i| (format!("f{i}"), file())).collect()
    }

    fn deletes(on: Side, n: usize) -> Vec<Action> {
        (0..n)
            .map(|i| Action::Delete {
                on,
                path: format!("f{i}"),
                expect: file(),
            })
            .collect()
    }

    #[test]
    fn most_of_the_project_deleted_at_once_waits_until_it_stood_for_a_while() {
        let (mut g, b, t) = (Guard::default(), base(100), Instant::now());
        let mut d = deletes(Side::Guest, 60);
        g.hold(&mut d, &b, t);
        assert!(d.is_empty(), "held");
        assert_eq!(
            g.told(),
            Some(MassDeletion {
                on_guest: true,
                files: 60
            })
        );
        assert_eq!(g.held_paths().count(), 60);
        let mut d = deletes(Side::Guest, 60);
        g.hold(&mut d, &b, t + MASS_WAIT / 2);
        assert!(d.is_empty(), "still held");
        assert_eq!(g.next(t + MASS_WAIT / 2), Some(MASS_WAIT / 2));
        let mut d = deletes(Side::Guest, 60);
        g.hold(&mut d, &b, t + MASS_WAIT);
        assert_eq!(d.len(), 60, "made once they stood");
        assert_eq!(g.told(), None);
    }

    #[test]
    fn a_few_deletions_go_at_once_and_changing_ones_start_the_wait_over() {
        let (mut g, b, t) = (Guard::default(), base(100), Instant::now());
        let mut d = deletes(Side::Host, 10);
        g.hold(&mut d, &b, t);
        assert_eq!(d.len(), 10, "few: made");
        let mut d = deletes(Side::Host, 3);
        g.hold(&mut d, &base(3), t);
        assert!(d.is_empty(), "every file of a small project: held");
        let mut d = deletes(Side::Host, 70);
        g.hold(&mut d, &b, t);
        let mut d = deletes(Side::Host, 60);
        g.hold(&mut d, &b, t + MASS_WAIT);
        assert!(d.is_empty(), "other deletions than before: the wait starts over");
        let mut git = vec![Action::Delete {
            on: Side::Host,
            path: ".git/objects/ab/cd".into(),
            expect: file(),
        }];
        Guard::default().hold(&mut git, &b, t);
        assert_eq!(git.len(), 1, "git's own files do not count");
    }
}
