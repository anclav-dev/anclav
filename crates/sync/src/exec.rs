//! Carrying a plan out: host changes directly, the guest's as one batch per phase,
//! each finished change recorded in the base and in both sides' trees.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::client::{Conn, Op, OpResult};
use crate::engine::Engine;
use crate::fsops::{KEPT_FOLDER, Refusal};
use crate::landing::Landing;
use crate::merge::{Action, Side};
use crate::scan::is_git_path_file;
use crate::transfer::HashingWriter;
use crate::tree::{Entry, Hash, Tree};
use crate::wire::{Request, WireError};

pub(crate) fn remove_under(tree: &mut Tree, path: &str) {
    let prefix = format!("{path}/");
    let keys: Vec<String> = tree
        .range(path.to_owned()..)
        .take_while(|(p, _)| p.starts_with(path))
        .filter(|(p, _)| *p == path || p.starts_with(&prefix))
        .map(|(p, _)| p.clone())
        .collect();
    for k in keys {
        tree.remove(&k);
    }
}

/// Where a tree already has the content of the files about to be sent (`wanted`),
/// so they are copied locally (a rename) instead of sent.
/// A side receiving no files skips the tree walk entirely.
pub(crate) fn by_hash(tree: &Tree, side: Side, phases: &[Vec<Action>]) -> HashMap<Hash, String> {
    let wanted: HashSet<Hash> = phases
        .iter()
        .flatten()
        .filter_map(|a| match a {
            Action::Send { to, entry, .. } if *to == side => entry.hash(),
            _ => None,
        })
        .collect();
    if wanted.is_empty() {
        return HashMap::new();
    }
    tree.iter()
        .filter_map(|(path, entry)| {
            let hash = entry.hash()?;
            // Folding every component for Git rules is expensive on large trees.
            (wanted.contains(&hash) && !is_git_path_file(path)).then(|| (hash, path.clone()))
        })
        .collect()
}

fn local_source<'a>(copies: &'a HashMap<Hash, String>, path: &str, source: &Entry) -> Option<&'a str> {
    if is_git_path_file(path) {
        return None;
    }
    copies
        .get(&source.hash()?)
        .map(String::as_str)
        .filter(|p| *p != path)
}

/// The request for an action that needs the guest (`None`: the host's alone).
fn guest_op(
    a: &Action,
    host_copies: &HashMap<Hash, String>,
    guest_copies: &HashMap<Hash, String>,
) -> Option<Op> {
    let op = match a {
        Action::Send {
            to: Side::Guest,
            path,
            entry,
            expect,
        } => match entry {
            Entry::Dir => Op::Plain(Request::Mkdir {
                path: path.clone(),
                expect: expect.clone(),
            }),
            Entry::Symlink { target } => Op::Plain(Request::Symlink {
                path: path.clone(),
                target: target.clone(),
                expect: expect.clone(),
            }),
            Entry::File {
                hash, exec, mtime_ns, ..
            } => match local_source(guest_copies, path, entry) {
                Some(from) => Op::Plain(Request::Copy {
                    from: from.to_owned(),
                    hash: *hash,
                    path: path.clone(),
                    exec: *exec,
                    mtime_ns: *mtime_ns,
                    expect: expect.clone(),
                }),
                None => Op::Put {
                    path: path.clone(),
                    source: entry.clone(),
                    expect: expect.clone(),
                },
            },
        },
        Action::Send {
            to: Side::Host,
            path,
            entry: entry @ Entry::File { .. },
            expect,
        } if local_source(host_copies, path, entry).is_none() => Op::Get {
            path: path.clone(),
            source: entry.clone(),
            expect: expect.clone(),
        },
        Action::Delete {
            on: Side::Guest,
            path,
            expect,
        } => Op::Plain(Request::Remove {
            path: path.clone(),
            expect: Some(expect.clone()),
        }),
        Action::Rename {
            on: Side::Guest,
            path,
            to,
            expect,
        } => Op::Plain(Request::Rename {
            from: path.clone(),
            to: to.clone(),
            expect: Some(expect.clone()),
        }),
        _ => return None,
    };
    Some(op)
}

/// Reserves `entry`'s byte size against tracked `free_space`, returning false
/// if admitting the file would drop available disk space below `min_free`.
fn reserve_space(free_space: &mut Option<u64>, entry: &Entry, min_free: u64) -> bool {
    let Entry::File { size, .. } = entry else {
        return true;
    };
    let Some(free) = free_space.as_mut() else {
        return true;
    };
    if *free < min_free || free.saturating_sub(*size) < min_free {
        return false;
    }
    *free = free.saturating_sub(*size);
    true
}

/// Outcomes accumulated across phases of a single sync cycle.
#[derive(Debug, Default)]
pub(crate) struct CycleTrack {
    pub(crate) refused: usize,
    pub(crate) kept_sends: Vec<String>,
    pub(crate) deleted: Vec<String>,
}

impl Engine {
    /// Schedules an immediate retry for any `Send` refused with `KEPT_FOLDER` whose
    /// blocking children were deleted later in the same cycle.
    pub(crate) fn retry_cleared_folders(&mut self, track: &CycleTrack) {
        for folder in &track.kept_sends {
            let cleared = track.deleted.iter().any(|d| {
                d.strip_prefix(folder.as_str())
                    .is_some_and(|r| r.starts_with('/'))
            });
            if cleared {
                self.kept.remove(folder);
                self.retries.soon(folder);
            }
        }
    }

    /// Host changes are made here at once; the guest's go out as one batch.
    pub(crate) fn run_phase(
        &mut self,
        conn: &mut Conn,
        actions: &[Action],
        copies: &(HashMap<Hash, String>, HashMap<Hash, String>),
        track: &mut CycleTrack,
    ) -> Result<(), WireError> {
        let mut ops = Vec::new();
        let mut for_ops = Vec::new();
        let min_free = self.project.limits.min_free;
        let mut free_space = self.available_space();
        for a in actions {
            match guest_op(a, &copies.0, &copies.1) {
                Some(Op::Get { ref source, .. })
                    if self.low_space || !reserve_space(&mut free_space, source, min_free) =>
                {
                    self.low_space = true;
                    let why = Err("this computer's disk is nearly full".to_owned());
                    track.refused += usize::from(!self.record(a, why, track));
                }
                Some(op) => {
                    ops.push(op);
                    for_ops.push(a);
                }
                None => {
                    let host_copy = matches!(
                        a,
                        Action::Send {
                            to: Side::Host,
                            entry: Entry::File { .. },
                            ..
                        }
                    );
                    if host_copy
                        && let Action::Send { entry, .. } = a
                        && (self.low_space || !reserve_space(&mut free_space, entry, min_free))
                    {
                        self.low_space = true;
                        let why = Err("this computer's disk is nearly full".to_owned());
                        track.refused += usize::from(!self.record(a, why, track));
                        continue;
                    }
                    let done = self.on_host(a, &copies.0).map_err(|Refusal(r)| r);
                    track.refused += usize::from(!self.record(a, done, track));
                }
            }
        }
        if ops.is_empty() {
            return Ok(());
        }
        let results = conn.batch(&ops, &self.root, &self.rules, &self.project.limits)?;
        for (a, result) in for_ops.into_iter().zip(results) {
            track.refused += usize::from(!self.record(a, result, track));
        }
        Ok(())
    }

    /// Makes a host change directly.
    fn on_host(&self, a: &Action, copies: &HashMap<Hash, String>) -> Result<Option<Entry>, Refusal> {
        let root = &self.root;
        match a {
            Action::Send {
                path, entry, expect, ..
            } => match entry {
                Entry::Dir => root.mkdir(path, expect.as_ref()).map(Some),
                Entry::Symlink { target } => root.symlink(path, target, expect.as_ref()).map(Some),
                Entry::File {
                    hash, exec, mtime_ns, ..
                } => {
                    let from = local_source(copies, path, entry).unwrap_or_default();
                    let (mut src, _) = root.open(from, None)?;
                    let landed = root.write_file(path, *exec, *mtime_ns, expect.as_ref(), |f| {
                        // The same checks as content streamed from the guest: these
                        // bytes are the guest's too, only already on the Mac.
                        let mut landing =
                            Landing::new(path, expect.is_some(), self.project.limits.max_file, f);
                        let mut hashing = HashingWriter::new(&mut landing);
                        std::io::copy(&mut src, &mut hashing)?;
                        let got = hashing.finish();
                        landing.verdict(path)?;
                        Ok((got, got == *hash))
                    });
                    crate::gitpack::after_landing(root, path, landed).map(Some)
                }
            },
            Action::Delete { path, expect, .. } => root.remove(path, expect).map(|()| {
                crate::gitpack::forget_companions(root, path);
                None
            }),
            Action::Rename { path, to, expect, .. } => root.rename(path, to, expect).map(|()| None),
            Action::Agree { .. } => Ok(None),
        }
    }

    /// Records a finished action in the base and in the trees of the side it changed;
    /// false when it was refused (to be tried again, or a folder kept on purpose).
    pub(crate) fn record(&mut self, a: &Action, result: OpResult, track: &mut CycleTrack) -> bool {
        let (Action::Send { path, .. }
        | Action::Delete { path, .. }
        | Action::Rename { path, .. }
        | Action::Agree { path, .. }) = a;
        let now = match result {
            Ok(now) => now,
            Err(why) => {
                if why.contains(KEPT_FOLDER) {
                    self.kept.insert(path.clone());
                    self.retries.succeeded(path);
                    if matches!(a, Action::Send { .. }) {
                        track.kept_sends.push(path.clone());
                    }
                } else {
                    let on_guest = matches!(
                        a,
                        Action::Send { to: Side::Guest, .. }
                            | Action::Delete { on: Side::Guest, .. }
                            | Action::Rename { on: Side::Guest, .. }
                    );
                    let seen = (
                        self.scanner.tree().get(path).cloned(),
                        self.guest.get(path).cloned(),
                    );
                    self.retries
                        .refused(path, &why, on_guest, std::time::Instant::now(), seen);
                }
                return false;
            }
        };
        self.kept.remove(path);
        self.retries.succeeded(path);
        let mut touched = BTreeSet::from([path.clone()]);
        match a {
            Action::Send { to, path, entry, .. } => {
                let entry = now.unwrap_or_else(|| entry.clone());
                match to {
                    Side::Host => self.scanner.record(path, Some(&entry)),
                    Side::Guest => {
                        self.guest.insert(path.clone(), entry.clone());
                        self.marks.given_to_guest(path, &entry);
                    }
                }
                self.state.base.insert(path.clone(), entry);
            }
            Action::Delete { on, path, .. } => {
                match on {
                    Side::Host => self.scanner.record(path, None),
                    Side::Guest => remove_under(&mut self.guest, path),
                }
                remove_under(&mut self.state.base, path);
                self.retries.removed_under(path);
                track.deleted.push(path.clone());
            }
            Action::Rename { on, path, to, expect } => {
                match on {
                    Side::Host => {
                        self.scanner.record(path, None);
                        self.scanner.record(to, Some(expect));
                    }
                    Side::Guest => {
                        self.guest.remove(path);
                        self.guest.insert(to.clone(), expect.clone());
                    }
                }
                touched.insert(to.clone());
            }
            Action::Agree { .. } => {}
        }
        self.host_folds.update(self.scanner.tree(), &touched);
        self.guest_folds.update(&self.guest, &touched);
        self.dirty = true;
        true
    }
}

#[cfg(test)]
#[path = "exec_tests.rs"]
mod tests;
