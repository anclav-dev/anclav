//! Checking a pasted list of proxies before it is imported (ADR 0029): a line that
//! is a saved proxy already goes through the entry hop its users hide behind, as
//! the library's own check does; a new one goes the default way.

use anclav_domain::{Exit, ProxyCheck, ProxyId};

use super::ProxyLibraryService;
use super::helpers::failed_check;
use crate::check_entry::{CheckRoute, check_entry};
use crate::entry::BootEntry;
use crate::error::{AppError, StepExt};
use crate::ports::{ProfileStore, ProxyBatchCheck, ProxyStore, ProxyVault, SecretVault};

/// One line to check: its key, the saved proxy it is already (if any), its exit.
pub type ListedProxy = (String, Option<ProxyId>, Exit);

impl<P, S, V> ProxyLibraryService<'_, P, S, V>
where
    P: ProxyStore,
    S: ProfileStore,
    V: SecretVault + ProxyVault,
{
    /// Checks `targets`, each through its hop; `on_progress` hears each as it ends.
    /// A hop that cannot carry the check (an SSH entry whose tunnel is down) fails
    /// that line, never the others, and never sends it from this computer.
    pub fn check_list(
        &self,
        targets: Vec<ListedProxy>,
        route: &CheckRoute,
        checker: &impl ProxyBatchCheck,
        on_progress: &mut dyn FnMut(String, ProxyCheck),
    ) -> Result<Vec<(String, ProxyCheck)>, AppError> {
        let mut batches: Vec<(BootEntry, Vec<(String, Exit)>)> = Vec::new();
        let mut done = Vec::new();
        let default_hop = || {
            check_entry(route, self.profiles, self.vault).map_err(|e| match e {
                AppError::Entry { .. } => "incompatibleEntry",
                _ => "entrySshDown",
            })
        };
        for (key, saved, exit) in targets {
            let hop = match &saved {
                Some(id) => self.check_hop(route, id),
                None => default_hop(),
            };
            match hop {
                Ok(entry) => match batches.iter_mut().find(|(e, _)| *e == entry) {
                    Some((_, batch)) => batch.push((key, exit)),
                    None => batches.push((entry, vec![(key, exit)])),
                },
                Err(why) => {
                    let check = failed_check(why);
                    on_progress(key.clone(), check.clone());
                    done.push((key, check));
                }
            }
        }
        for (entry, batch) in &batches {
            done.extend(
                checker
                    .check_many(entry, batch, on_progress)
                    .step("check proxies")?,
            );
        }
        Ok(done)
    }
}
