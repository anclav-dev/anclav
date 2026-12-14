//! Updating a machine's harnesses on their own after it starts, while the
//! person keeps that setting on (ADR 0011): each installed harness the catalog
//! has a newer version of is installed at it, the way a person's «Update» does
//! (through the profile's exit, checked against the catalog's digest). One a
//! session runs from is left for the next start; a failure is reported and the
//! rest go on. Nothing is tried, and nothing reported, where the person chose
//! that nothing leaves the machine, or for a harness whose download host the
//! exit is already known to refuse (ADR 0022 says so on its row).

use std::collections::BTreeSet;

use anclav_domain::{Harness, ProfileId, PublicExit, due_updates, in_use_script, parse_in_use};

use crate::error::{AppError, StepExt};
use crate::harnesses::{HarnessService, Installed};
use crate::ports::{GuestShell, ImageCatalog, MachineRuntime, ProfileStore};
use crate::stored::load;

/// How one harness's automatic update went.
#[derive(Debug)]
pub enum UpdateOutcome {
    Updated(Installed),
    /// A session runs it: it is not replaced under it.
    InUse,
    Failed(AppError),
}

#[derive(Debug)]
pub struct HarnessUpdate {
    pub harness: Harness,
    pub outcome: UpdateOutcome,
}

impl<S: ProfileStore, I: ImageCatalog, R: MachineRuntime> HarnessService<'_, S, I, R> {
    /// Updates the running machine's harnesses the catalog has newer, one after
    /// another; nothing while `on` (the person's setting) is off or the machine
    /// has no exit. `refused`: hosts the exit's last reachability check found
    /// refused; a harness that downloads from one is left. Each is asked for
    /// again just before it goes: one removed meanwhile, updated by the person,
    /// or now run by a session is left as it is.
    pub fn update_due(
        &self,
        shell: &impl GuestShell,
        id: &ProfileId,
        on: bool,
        refused: &BTreeSet<String>,
    ) -> Result<Vec<HarnessUpdate>, AppError> {
        if !on {
            return Ok(Vec::new());
        }
        let due: Vec<Harness> = due_updates(&load(self.store, id)?.harnesses)
            .into_iter()
            .filter(|h| !refused.contains(h.download_host()))
            .collect();
        if due.is_empty() {
            return Ok(Vec::new());
        }
        let status = self.runtime.status(id).step("read the machine's status")?;
        if self.exit(id, status)? == PublicExit::None {
            return Ok(Vec::new());
        }
        let mut done = Vec::new();
        for harness in due {
            let profile = load(self.store, id)?;
            if !due_updates(&profile.harnesses).contains(&harness) {
                continue;
            }
            let outcome = match shell
                .run_script(&profile, &in_use_script())
                .step("ask the machine which harnesses run")
            {
                Ok(out) if parse_in_use(&out).contains(&harness) => UpdateOutcome::InUse,
                Ok(_) => self
                    .install(id, harness)
                    .map_or_else(UpdateOutcome::Failed, UpdateOutcome::Updated),
                Err(e) => UpdateOutcome::Failed(e),
            };
            done.push(HarnessUpdate { harness, outcome });
        }
        Ok(done)
    }
}

#[cfg(test)]
#[path = "harness_updates_tests.rs"]
mod tests;
