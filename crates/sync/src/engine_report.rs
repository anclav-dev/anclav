//! What a cycle tells about the project: its counts and the one reason it is
//! stuck, if any.

use super::{Engine, Stop, ToReview};
use crate::names::is_conflict_copy;
use crate::tree::{Entry, remove_under};

/// Only the paths and file kinds in the base affect the two cached status fields.
#[derive(Debug)]
pub(super) enum BaseStatus {
    Current,
    Recount,
}

impl Engine {
    pub(super) fn replace_base(&mut self, base: super::Tree) {
        self.state.base = base;
        self.base_status = BaseStatus::Recount;
        self.dirty = true;
    }

    pub(super) fn forget_host_only(&mut self, path: &str) {
        if self.state.base.remove(path).is_some() {
            self.base_status = BaseStatus::Recount;
            self.dirty = true;
        }
    }

    /// Content edits leave the file count and conflict names unchanged.
    pub(crate) fn record_base(&mut self, path: &str, entry: Option<Entry>) {
        if let Some(entry) = entry {
            let file = matches!(entry, Entry::File { .. });
            let old = self.state.base.insert(path.to_owned(), entry);
            if old.is_none() || file != matches!(old, Some(Entry::File { .. })) {
                self.base_status = BaseStatus::Recount;
            }
        } else {
            remove_under(&mut self.state.base, path);
            self.base_status = BaseStatus::Recount;
        }
    }

    /// Fills the status after a cycle; `refused` changes wait for another one.
    pub(crate) fn report(&mut self, refused: usize, too_big: bool) {
        let s = &mut self.status;
        s.pending = refused;
        // Files waiting for review are listed apart (`review`), with their reason.
        s.held = self.scanner.held().iter().cloned().collect();
        s.guest_kept = self.marks.guest_held.iter().cloned().collect();
        s.review = self
            .marks
            .review
            .iter()
            .filter_map(|p| {
                let hash = self.guest.get(p).and_then(Entry::hash)?;
                Some(ToReview {
                    path: p.clone(),
                    hash,
                })
            })
            .collect();
        s.mac_hooks.clone_from(&self.host_git.now.hooks);
        let (guest, base) = (&self.guest, &self.state.base);
        self.accepted.retain(|p, _| guest.get(p) != base.get(p));
        s.external_links = self.scanner.external_link_count()
            + if self.guest_unreadable == Some(false) {
                self.guest_errors.len()
            } else {
                0
            };
        s.skipped = self.scanner.errors().len() + self.guest_errors.len();
        s.too_large = self.marks.too_large.len();
        s.clashes = self.marks.clash.len();
        s.put_back = self.marks.put_back.len();
        s.kept = self.kept.len();
        if let BaseStatus::Recount = self.base_status {
            s.files = 0;
            s.conflicts.clear();
            for (path, entry) in base {
                if matches!(entry, Entry::File { .. }) {
                    s.files += 1;
                }
                if is_conflict_copy(path) {
                    s.conflicts.push(path.clone());
                }
            }
            self.base_status = BaseStatus::Current;
        }
        #[cfg(debug_assertions)]
        {
            debug_assert_eq!(
                s.files,
                base.values().filter(|e| matches!(e, Entry::File { .. })).count()
            );
            debug_assert!(s.conflicts.iter().eq(base.keys().filter(|p| is_conflict_copy(p))));
        }
        s.error = if too_big {
            Some(Stop::TooLarge {
                limit_gib: self.project.limits.max_total >> 30,
            })
        } else if self.low_space && refused > 0 {
            Some(Stop::DiskNearlyFull)
        } else if let Some(p) = self.unresolved.first() {
            Some(Stop::BothChanged { path: p.clone() })
        } else if let Some(m) = self.mass.told() {
            Some(Stop::MassDeletion(m))
        } else if let Some(o) = self.objects.told() {
            Some(Stop::ObjectsWaiting(o))
        } else {
            self.retries.told().map(Stop::Refused)
        };
    }
}
