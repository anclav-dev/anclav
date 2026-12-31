//! The three-way merge: from the tree both sides had after the last cycle (the base)
//! and each side's tree now, what to do so both hold the same again. Pure: no disk,
//! no clock (the caller gives the time conflict copies are named after).

use std::collections::{BTreeMap, BTreeSet};

use crate::names::conflict_name;
use crate::tree::{Entry, Tree, parent};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Host,
    Guest,
}

impl Side {
    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Host => Self::Guest,
            Self::Guest => Self::Host,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Guest => "guest",
        }
    }
}

/// `expect` is what the acted-on side had at the path in its scan (after this plan's
/// renames): a side that changed since is left alone until the next cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Make `path` on `to` what the other side has there (`entry`).
    Send {
        to: Side,
        path: String,
        entry: Entry,
        expect: Option<Entry>,
    },
    Delete {
        on: Side,
        path: String,
        expect: Entry,
    },
    /// Moves a conflict's other version aside on `on`, as `to`.
    Rename {
        on: Side,
        path: String,
        to: String,
        expect: Entry,
    },
    /// Both sides already agree; only the base learns it (`None`: gone on both).
    Agree {
        path: String,
        entry: Option<Entry>,
    },
}

/// The actions in the order they must run: conflict renames, directories (parents
/// first), files and links, removals (deepest first), then the conflict copies.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub renames: Vec<Action>,
    pub dirs: Vec<Action>,
    pub files: Vec<Action>,
    pub deletes: Vec<Action>,
    pub copies: Vec<Action>,
    pub agree: Vec<Action>,
    /// Changed differently on both sides where a copy would not do (the refs of a
    /// repository): left as they are, and shown as an error.
    pub unresolved: Vec<String>,
}

impl Plan {
    /// Actions that change a side (not counting the base's bookkeeping).
    pub fn changes(&self) -> usize {
        self.renames.len() + self.dirs.len() + self.files.len() + self.deletes.len() + self.copies.len()
    }

    /// Conflicts this plan settles.
    pub fn conflicts(&self) -> usize {
        self.renames.len()
    }
}

/// Paths left out of this cycle (unreadable, or held back) and everything under them.
fn skipped(skip: &BTreeSet<String>, path: &str) -> bool {
    let mut p = Some(path);
    while let Some(x) = p {
        if skip.contains(x) {
            return true;
        }
        p = parent(x);
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Decision {
    Send(Side, Entry, Option<Entry>),
    Delete(Side, Entry),
    /// Both changed differently: the winner's version at the path, the loser's as a copy.
    Conflict {
        winner: Side,
        win: Entry,
        lose: Entry,
        copy: String,
    },
    Agree(Option<Entry>),
}

impl Decision {
    /// Whether something stays at the path afterwards.
    fn keeps(&self) -> bool {
        !matches!(self, Self::Delete(..) | Self::Agree(None))
    }
}

/// `now_s`: seconds since the Unix epoch, for naming conflict copies.
pub fn plan(base: &Tree, host: &Tree, guest: &Tree, skip: &BTreeSet<String>, now_s: i64) -> Plan {
    plan_some(base, host, guest, skip, now_s, None, &|_| false)
}

/// As [`plan`], for the `only` paths when given (those that changed on a side since
/// the last cycle; the others agree already). `no_copy` names paths whose conflicts
/// are left unresolved instead of copied.
pub fn plan_some(
    base: &Tree,
    host: &Tree,
    guest: &Tree,
    skip: &BTreeSet<String>,
    now_s: i64,
    only: Option<&BTreeSet<String>>,
    no_copy: &dyn Fn(&str) -> bool,
) -> Plan {
    let conflicts = Conflicts {
        no_copy,
        prefer_host: false,
    };
    plan_with_conflicts(base, host, guest, skip, now_s, only, conflicts)
}

#[derive(Clone, Copy)]
pub(crate) struct Conflicts<'a> {
    pub no_copy: &'a dyn Fn(&str) -> bool,
    pub prefer_host: bool,
}

pub(crate) fn plan_with_conflicts(
    base: &Tree,
    host: &Tree,
    guest: &Tree,
    skip: &BTreeSet<String>,
    now_s: i64,
    only: Option<&BTreeSet<String>>,
    conflicts: Conflicts<'_>,
) -> Plan {
    let taken = |name: &str| host.contains_key(name) || guest.contains_key(name);
    let paths: BTreeSet<&String> = match only {
        Some(only) => only.iter().collect(),
        None => base.keys().chain(host.keys()).chain(guest.keys()).collect(),
    };
    let mut decisions: BTreeMap<&str, Decision> = BTreeMap::new();
    let mut unresolved = Vec::new();
    for path in paths {
        if skipped(skip, path) {
            continue;
        }
        let (b, h, g) = (base.get(path), host.get(path), guest.get(path));
        let (host_changed, guest_changed) = (!Entry::same(b, h), !Entry::same(b, g));
        let d = match (host_changed, guest_changed) {
            (false, false) => continue,
            (true, false) => one_side(Side::Host, h, g),
            (false, true) => one_side(Side::Guest, g, h),
            (true, true) => match both_sides(path, h, g, now_s, &taken, conflicts.prefer_host) {
                Decision::Conflict { .. } if (conflicts.no_copy)(path) => {
                    unresolved.push(path.clone());
                    continue;
                }
                d => d,
            },
        };
        decisions.insert(path, d);
    }
    keep_parents(&mut decisions, host, guest);
    let mut plan = order(decisions);
    plan.unresolved = unresolved;
    plan
}

/// Only `changed` differs from the base: the other side follows it.
fn one_side(changed: Side, now: Option<&Entry>, other: Option<&Entry>) -> Decision {
    match (now, other) {
        (Some(e), other) => Decision::Send(changed.other(), e.clone(), other.cloned()),
        (None, Some(other)) => Decision::Delete(changed.other(), other.clone()),
        (None, None) => Decision::Agree(None),
    }
}

fn both_sides(
    path: &str,
    h: Option<&Entry>,
    g: Option<&Entry>,
    now_s: i64,
    taken: &impl Fn(&str) -> bool,
    prefer_host: bool,
) -> Decision {
    if Entry::same(h, g) {
        return Decision::Agree(h.cloned());
    }
    match (h, g) {
        // Removed on one side, changed on the other: the change is kept.
        (Some(e), None) => Decision::Send(Side::Guest, e.clone(), None),
        (None, Some(e)) => Decision::Send(Side::Host, e.clone(), None),
        (Some(h), Some(g)) => {
            // A directory beats a file. A snapshot can carry a later timestamp
            // than the current host file, so keep its version as the copy.
            let winner = match (h, g) {
                (Entry::Dir, _) => Side::Host,
                (_, Entry::Dir) => Side::Guest,
                _ if !prefer_host && g.mtime_ns() > h.mtime_ns() => Side::Guest,
                _ => Side::Host,
            };
            let (win, lose) = match winner {
                Side::Host => (h, g),
                Side::Guest => (g, h),
            };
            let mut copy = conflict_name(path, winner.other().name(), now_s, 1);
            let mut n = 2;
            while taken(&copy) {
                copy = conflict_name(path, winner.other().name(), now_s, n);
                n += 1;
            }
            Decision::Conflict {
                winner,
                win: win.clone(),
                lose: lose.clone(),
                copy,
            }
        }
        (None, None) => Decision::Agree(None),
    }
}

/// A directory removed on one side while something under it stays is made again
/// there instead.
fn keep_parents(decisions: &mut BTreeMap<&str, Decision>, host: &Tree, guest: &Tree) {
    let kept: Vec<&str> = decisions
        .iter()
        .filter(|(_, d)| d.keeps())
        .map(|(p, _)| *p)
        .collect();
    for path in kept {
        let mut p = parent(path);
        while let Some(dir) = p {
            // Removed on the other side of `on`, which still has it: made again there.
            if let Some(Decision::Delete(on, _)) = decisions.get(dir) {
                let on = *on;
                let still = match on {
                    Side::Host => host,
                    Side::Guest => guest,
                };
                if let Some(entry) = still.get(dir) {
                    let d = Decision::Send(on.other(), entry.clone(), None);
                    if let Some(slot) = decisions.get_mut(dir) {
                        *slot = d;
                    }
                }
            }
            p = parent(dir);
        }
    }
}

fn depth(path: &str) -> usize {
    path.matches('/').count()
}

fn order(decisions: BTreeMap<&str, Decision>) -> Plan {
    let mut plan = Plan::default();
    for (path, d) in decisions {
        let path = path.to_owned();
        match d {
            Decision::Send(to, entry, expect) => {
                let list = if entry == Entry::Dir {
                    &mut plan.dirs
                } else {
                    &mut plan.files
                };
                list.push(Action::Send {
                    to,
                    path,
                    entry,
                    expect,
                });
            }
            Decision::Delete(on, expect) => plan.deletes.push(Action::Delete { on, path, expect }),
            Decision::Agree(entry) => plan.agree.push(Action::Agree { path, entry }),
            Decision::Conflict {
                winner,
                win,
                lose,
                copy,
            } => {
                let loser = winner.other();
                plan.renames.push(Action::Rename {
                    on: loser,
                    path: path.clone(),
                    to: copy.clone(),
                    expect: lose.clone(),
                });
                let list = if win == Entry::Dir {
                    &mut plan.dirs
                } else {
                    &mut plan.files
                };
                list.push(Action::Send {
                    to: loser,
                    path,
                    entry: win,
                    expect: None,
                });
                plan.copies.push(Action::Send {
                    to: winner,
                    path: copy,
                    entry: lose,
                    expect: None,
                });
            }
        }
    }
    // BTreeMap order puts parents before children already; removals go the other way.
    plan.deletes.sort_by_key(|a| match a {
        Action::Delete { path, .. } => std::cmp::Reverse(depth(path)),
        _ => std::cmp::Reverse(0),
    });
    plan
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
