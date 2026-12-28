//! Reading what changed on each side for a cycle: only the paths the watchers
//! named, or everything at a start, a reconnect or after a lost watch.

use std::collections::BTreeSet;

use crate::classify::Folds;
use crate::client::{Conn, GuestScan};
use crate::engine::{Changes, Engine};
use crate::tree::{Entry, apply_changes};
use crate::wire::WireError;

impl Engine {
    /// Skipped guest files never become actions that can be refused. Older
    /// guests list external links and read failures together, so keep the
    /// deletion guard if any non-ignored path could be unreadable.
    pub(crate) fn guest_files_pending(&self) -> bool {
        self.guest_unreadable.unwrap_or(!self.guest_errors.is_empty())
            || self.marks.clash.iter().any(|p| self.guest.contains_key(p))
            || self
                .scanner
                .errors()
                .iter()
                .any(|path| self.blocks_guest_change(path))
    }

    /// The merge skips a host scan error and all its descendants. Check only
    /// that part of the guest tree against the last agreed versions.
    fn blocks_guest_change(&self, path: &str) -> bool {
        let changed = |p: &str, e: &Entry| !Entry::same(self.state.base.get(p), Some(e));
        if self.guest.get(path).is_some_and(|e| changed(path, e)) {
            return true;
        }
        let prefix = format!("{path}/");
        self.guest
            .range(prefix.clone()..)
            .take_while(|(p, _)| p.starts_with(&prefix))
            .any(|(p, e)| changed(p, e))
    }

    /// Reads what changed; returns the paths to merge (`None`: all).
    pub(crate) fn read(
        &mut self,
        conn: &mut Conn,
        host: Changes,
        guest: Changes,
    ) -> Result<Option<BTreeSet<String>>, WireError> {
        let (host, guest) = if self.read {
            (host, guest)
        } else {
            (Changes::All, Changes::All)
        };
        let ask = match &guest {
            Changes::Nothing => None,
            Changes::Paths(p) => Some(Some(p.iter().cloned().collect())),
            Changes::All => Some(None),
        };
        let asked = ask.is_some();
        if let Some(paths) = ask {
            conn.ask_scan(paths)?;
        }
        let host_changed = match host {
            Changes::Nothing => Some(BTreeSet::new()),
            Changes::Paths(p) => Some(self.scanner.rescan(&p.into_iter().collect::<Vec<_>>())),
            Changes::All => {
                self.scanner.scan();
                self.host_folds = Folds::of(self.scanner.tree());
                None
            }
        };
        if let Some(h) = &host_changed {
            self.host_folds.update(self.scanner.tree(), h);
        }
        let guest_changed = match asked.then(|| conn.scanned()).transpose()? {
            None => Some(BTreeSet::new()),
            Some(GuestScan::Full {
                mut tree,
                mut errors,
                unreadable,
            }) => {
                let ignore = self.scanner.ignore();
                tree.retain(|p, _| !ignore.skips_path(p));
                errors.retain(|p| !ignore.skips_path(p));
                self.guest_unreadable = unreadable;
                self.guest = tree;
                self.guest_errors = errors.into_iter().collect();
                self.guest_folds = Folds::of(&self.guest);
                None
            }
            Some(GuestScan::Changes {
                mut changed,
                mut removed,
                mut errors,
                unreadable,
            }) => {
                let ignore = self.scanner.ignore();
                changed.retain(|p, _| !ignore.skips_path(p));
                removed.retain(|p| !ignore.skips_path(p));
                errors.retain(|p| !ignore.skips_path(p));
                self.guest_unreadable = unreadable;
                let mut paths: BTreeSet<String> = changed.keys().cloned().collect();
                paths.extend(removed.iter().cloned());
                apply_changes(&mut self.guest, changed, removed);
                self.guest_folds.update(&self.guest, &paths);
                let errors: BTreeSet<String> = errors.into_iter().collect();
                paths.extend(errors.symmetric_difference(&self.guest_errors).cloned());
                self.guest_errors = errors;
                Some(paths)
            }
        };
        self.read = true;
        if let (Some(mut h), Some(g)) = (host_changed, guest_changed) {
            h.extend(g);
            self.retries.changed(&h);
            h.extend(self.retries.take_due(std::time::Instant::now()));
            h.extend(self.mass.held_paths().cloned());
            h.extend(self.objects.held_paths().cloned());
            return Ok(Some(h));
        }
        self.retries.read_whole(self.scanner.tree(), &self.guest);
        Ok(None)
    }
}
