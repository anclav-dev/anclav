//! Emergency "Panic Lock All" use case: immediately stops all running local VMs
//! and detaches every mounted local encrypted container (including containers
//! left mounted for already-stopped profiles).

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use anclav_domain::{Profile, ProfileId};

use crate::error::{AppError, StepExt};
use crate::ports::{LocalCrypt, MachineRuntime, ProfileStore, RuntimeStatus};

/// Bounded wait for graceful VM shutdown before `MachineRuntime::stop` escalates to force kill.
const PANIC_STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// Summary of an emergency local panic-lock sweep.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanicLockOutcome {
    pub stopped_ids: Vec<ProfileId>,
    pub stopped_machines: usize,
    pub locked_containers: usize,
    pub errors: Vec<String>,
}

/// Stops every running local machine in parallel and detaches every mounted
/// local encrypted container across all local profiles.
///
/// Remote server profiles are intentionally untouched. Any per-profile failure
/// is recorded in `errors` without aborting the remaining stops or detaches.
pub fn panic_lock_local<S, R>(
    profiles: &S,
    runtime: &R,
    crypt: &dyn LocalCrypt,
) -> Result<PanicLockOutcome, AppError>
where
    S: ProfileStore + Sync,
    R: MachineRuntime + Sync,
{
    let local: Vec<Profile> = profiles
        .list()
        .step("list profiles")?
        .into_iter()
        .filter(|p| p.location.is_local())
        .collect();

    let was_mounted: HashSet<ProfileId> = local
        .iter()
        .filter(|p| p.encrypted && crypt.is_mounted(&p.id))
        .map(|p| p.id.clone())
        .collect();

    let mut outcome = PanicLockOutcome::default();
    let mut to_stop: Vec<&Profile> = Vec::new();
    for profile in &local {
        match runtime.status(&profile.id) {
            Ok(RuntimeStatus::Running { .. }) => to_stop.push(profile),
            Ok(RuntimeStatus::Stopped { .. }) => {}
            Err(e) => {
                outcome.errors.push(format!("{}: {e}", profile.name));
                to_stop.push(profile);
            }
        }
    }

    let stop_results = Mutex::new(Vec::with_capacity(to_stop.len()));
    std::thread::scope(|scope| {
        for profile in &to_stop {
            let results = &stop_results;
            scope.spawn(move || {
                let res = runtime.stop(&profile.id, PANIC_STOP_TIMEOUT);
                let mut guard = results.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.push((profile.id.clone(), profile.name.clone(), res));
            });
        }
    });

    for (id, name, res) in stop_results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
    {
        match res {
            Ok(()) => {
                outcome.stopped_machines += 1;
                outcome.stopped_ids.push(id);
            }
            Err(e) => outcome.errors.push(format!("{name}: {e}")),
        }
    }

    for profile in local.iter().filter(|p| p.encrypted) {
        if crypt.is_mounted(&profile.id) {
            let _lock = match profiles.lock(&profile.id) {
                Ok(lock) => lock,
                Err(e) => {
                    outcome.errors.push(format!("{}: {e}", profile.name));
                    continue;
                }
            };
            match runtime.status(&profile.id) {
                Ok(RuntimeStatus::Stopped { .. }) => match crypt.detach(&profile.id) {
                    Ok(()) => outcome.locked_containers += 1,
                    Err(e) => outcome.errors.push(format!("{}: {e}", profile.name)),
                },
                Ok(RuntimeStatus::Running { .. }) => outcome.errors.push(format!(
                    "{}: machine is still running; encrypted container kept mounted",
                    profile.name
                )),
                Err(e) => outcome.errors.push(format!("{}: {e}", profile.name)),
            }
        } else if was_mounted.contains(&profile.id) {
            // Detached during VM shutdown (e.g. by the runtime exit hook).
            outcome.locked_containers += 1;
        }
    }

    Ok(outcome)
}

#[cfg(test)]
#[path = "panic_lock_tests.rs"]
mod tests;
