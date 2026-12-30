//! What a cycle tells about the project: its counts and the one reason it is
//! stuck, if any.

use super::{Engine, Stop, ToReview};
use crate::names::is_conflict_copy;
use crate::tree::Entry;

impl Engine {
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
        let base = &self.state.base;
        s.conflicts = base.keys().filter(|p| is_conflict_copy(p)).cloned().collect();
        s.files = base.values().filter(|e| matches!(e, Entry::File { .. })).count();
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
