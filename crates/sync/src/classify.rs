//! Which paths a cycle leaves alone, and why: git's rules ([`crate::gitpolicy`]), the
//! project's size limits, and names the Mac cannot keep apart (case, Unicode form).
//! Only the paths that changed are looked at; what was found is remembered.

use std::collections::{BTreeSet, HashMap};
use std::hash::{BuildHasher, RandomState};

use crate::gitpolicy::{EntryKind, GitContext, GitKind, git_kind};
use crate::merge::{Action, Side};
use crate::names::{fold, has_hfs_ignorable};
use crate::tree::{Entry, Hash, Tree};

/// A project's size limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// A larger file is not synced either way.
    pub max_file: u64,
    /// Above this on either side, nothing more is copied.
    pub max_total: u64,
    /// Nothing is written to the Mac when its volume has less free space.
    pub min_free: u64,
}

const GIB: u64 = 1024 * 1024 * 1024;

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file: 2 * GIB,
            max_total: 50 * GIB,
            min_free: 5 * GIB,
        }
    }
}

/// How many paths of a tree share each folded name, without keeping the names: for
/// 50 000 files a few megabytes instead of two more copies of every path.
#[derive(Debug, Default)]
pub struct Folds {
    hasher: RandomState,
    /// Each path counted (by its own hash) with its folded name's hash.
    counted: HashMap<u64, u64>,
    count: HashMap<u64, u32>,
}

impl Folds {
    pub fn of(tree: &Tree) -> Self {
        let mut f = Self::default();
        for p in tree.keys() {
            f.add(p);
        }
        f
    }

    fn folded(&self, p: &str) -> u64 {
        self.hasher.hash_one(fold(p))
    }

    fn add(&mut self, p: &str) {
        let (own, folded) = (self.hasher.hash_one(p), self.folded(p));
        if self.counted.insert(own, folded).is_none() {
            *self.count.entry(folded).or_default() += 1;
        }
    }

    fn remove(&mut self, p: &str) {
        if let Some(folded) = self.counted.remove(&self.hasher.hash_one(p))
            && let Some(n) = self.count.get_mut(&folded)
        {
            *n -= 1;
            if *n == 0 {
                self.count.remove(&folded);
            }
        }
    }

    /// Follows `changed` paths of `tree`.
    pub fn update(&mut self, tree: &Tree, changed: &BTreeSet<String>) {
        for p in changed {
            if tree.contains_key(p) {
                self.add(p);
            } else {
                self.remove(p);
            }
        }
    }

    /// Whether some path folds to the same name as `p`.
    pub fn has(&self, p: &str) -> bool {
        self.sharing(p) > 0
    }

    /// How many paths fold to the same name as `p`.
    fn sharing(&self, p: &str) -> u32 {
        self.count.get(&self.folded(p)).copied().unwrap_or(0)
    }
}

/// What the cycle found to leave alone, kept between cycles for the status.
#[derive(Debug, Default)]
pub struct Marks {
    /// The host's only (git config, hooks …) where the guest has its own: not taken.
    pub guest_held: BTreeSet<String>,
    pub too_large: BTreeSet<String>,
    /// Guest names that are another name on the Mac.
    pub clash: BTreeSet<String>,
    /// Guest changes that wait for the person (`anclav project accept`).
    pub review: BTreeSet<String>,
    /// What the host's-only paths were last given to the guest as: what it
    /// got, not what was only sent.
    pub given: HashMap<String, Entry>,
    /// The host's-only paths this cycle sends to the guest, and whether each
    /// undoes the guest's own change; they count once the guest has them
    /// ([`Marks::given_to_guest`]).
    pub sending: HashMap<String, bool>,
    /// The host's-only files the guest changed and got back as the host has them
    /// (editor settings): kept for the machine's run, so the person hears of it.
    pub put_back: BTreeSet<String>,
}

impl Marks {
    /// The guest has `entry` at `path` now: given, and put back when it undid
    /// the guest's change, if this cycle sent it as a host's-only path.
    pub fn given_to_guest(&mut self, path: &str, entry: &Entry) {
        if let Some(undone) = self.sending.remove(path) {
            if undone {
                self.put_back.insert(path.to_owned());
            }
            self.given.insert(path.to_owned(), entry.clone());
        }
    }
}

/// A cycle's view of both sides.
#[derive(Debug)]
pub struct Sides<'a> {
    pub base: &'a Tree,
    pub host: &'a Tree,
    pub guest: &'a Tree,
    pub host_folds: &'a Folds,
    pub guest_folds: &'a Folds,
    /// What the Mac's git config names inside the project, folded.
    pub host_only: &'a [String],
    /// Guest versions the person accepted, by content.
    pub accepted: &'a HashMap<String, Hash>,
}

impl Sides<'_> {
    /// Whether either side has, in folder `dir`, what makes git take it for a
    /// repository: `HEAD`, `objects` and `refs`, in any case.
    fn is_repo(&self, dir: &str) -> bool {
        ["HEAD", "objects", "refs"].iter().all(|n| {
            let p = format!("{dir}/{n}");
            self.host_folds.has(&p) || self.guest_folds.has(&p)
        })
    }

    pub fn kind(&self, p: &str, entry_kind: EntryKind) -> GitKind {
        let is_repo = |d: &str| self.is_repo(d);
        let ctx = GitContext {
            is_repo: Some(&is_repo),
            host_only: self.host_only,
        };
        git_kind(p, entry_kind, &ctx)
    }

    /// Whether the guest's `p` would land on another name on the Mac: one the Mac
    /// already has, or one the guest has twice (both stay, for the person to rename);
    /// or a name an HFS+ volume would read as another.
    fn clashes(&self, p: &str) -> bool {
        !self.host.contains_key(p)
            && (has_hfs_ignorable(p) || self.host_folds.sharing(p) > 0 || self.guest_folds.sharing(p) > 1)
    }
}

/// Looks at `paths`: returns those the merge leaves out, and what the host's-only
/// paths need on the guest; `marks` follows.
pub fn classify<'p>(
    paths: impl Iterator<Item = &'p String>,
    sides: &Sides<'_>,
    limits: &Limits,
    marks: &mut Marks,
) -> (BTreeSet<String>, Vec<Action>) {
    let mut skip = BTreeSet::new();
    let mut to_guest = Vec::new();
    for p in paths {
        marks.guest_held.remove(p);
        marks.too_large.remove(p);
        marks.clash.remove(p);
        marks.review.remove(p);
        marks.sending.remove(p);
        let (h, g) = (sides.host.get(p), sides.guest.get(p));
        let entry_kind = if matches!(h, Some(Entry::Symlink { .. }))
            || matches!(g, Some(Entry::Symlink { .. }))
        {
            EntryKind::Symlink
        } else if (h.is_some() || g.is_some()) && h.into_iter().chain(g).all(|e| matches!(e, Entry::Dir)) {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        let kind = sides.kind(p, entry_kind);
        // A git object the Mac has is never replaced by the guest's: the guest
        // gets the Mac's back, as for what only the Mac gives.
        let replaced_object = kind == GitKind::Object
            && matches!(h, Some(Entry::File { .. }))
            && g.is_some()
            && !Entry::same(h, g);
        match if replaced_object { GitKind::HostOnly } else { kind } {
            GitKind::Never => {
                skip.insert(p.clone());
                continue;
            }
            GitKind::HostOnly => {
                skip.insert(p.clone());
                match (h, g) {
                    (Some(h), g) if !Entry::same(Some(h), g) => {
                        // Not what the guest was given: its own change, undone.
                        let undone =
                            g.is_some() && marks.given.get(p).is_some_and(|was| !Entry::same(Some(was), g));
                        marks.sending.insert(p.clone(), undone);
                        to_guest.push(Action::Send {
                            to: Side::Guest,
                            path: p.clone(),
                            entry: h.clone(),
                            expect: g.cloned(),
                        });
                    }
                    (Some(h), Some(_)) => {
                        marks.given.insert(p.clone(), h.clone());
                    }
                    // Pack indexes and the like: each side's git makes its own.
                    (None, Some(_)) if !crate::gitobject::is_companion_path(p) => {
                        marks.guest_held.insert(p.clone());
                    }
                    _ => {}
                }
                continue;
            }
            GitKind::Review => {
                let accepted = g
                    .and_then(Entry::hash)
                    .is_some_and(|h| sides.accepted.get(p) == Some(&h));
                // The guest's change waits; the host's goes, as any file.
                let b = sides.base.get(p);
                if !accepted && !Entry::same(b, g) && !Entry::same(h, g) {
                    skip.insert(p.clone());
                    marks.review.insert(p.clone());
                    continue;
                }
            }
            GitKind::Both | GitKind::Ref | GitKind::Object => {}
        }
        let large =
            |e: Option<&Entry>| matches!(e, Some(Entry::File { size, .. }) if *size > limits.max_file);
        if large(h) || large(g) {
            skip.insert(p.clone());
            marks.too_large.insert(p.clone());
        } else if g.is_some() && sides.clashes(p) {
            skip.insert(p.clone());
            marks.clash.insert(p.clone());
        }
    }
    (skip, to_guest)
}

/// The total size of a tree's files that sync (a file over `max_file` does not).
/// The guest states its sizes: summed without wrapping, so no list of sizes can
/// make a tree too large for `max_total` look small (or panic a debug build).
pub fn total(tree: &Tree, max_file: u64) -> u64 {
    tree.values()
        .filter_map(|e| match e {
            Entry::File { size, .. } if *size <= max_file => Some(*size),
            _ => None,
        })
        .fold(0, u64::saturating_add)
}

#[cfg(test)]
#[path = "classify_tests.rs"]
mod tests;
