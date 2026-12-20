//! Exit, exit-pin, and saved-proxy binding methods on [`super::ProfileService`].

use anclav_domain::{
    EntryOverride, Exit, ExitPin, Profile, ProfileId, ProfileSecrets, ProxyId, PublicExit,
    validate_entry_for_exit,
};

use super::{ProfileService, changed};
use crate::error::{AppError, StepExt};
use crate::ports::{HostInfo, ProfileStore, ProxyStore, ProxyVault, SecretVault};
use crate::stored::{kept, load, resolve_exit, update, update_with_vault, vault_key, whole_exit};

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Replaces the exit; a running machine keeps its old one until it restarts. The
    /// device is untouched, so nothing is provisioned again. The secrets go to the
    /// vault first, so a stored profile never names secrets that are not kept.
    pub fn set_exit(&self, id: &ProfileId, exit: &Exit) -> Result<Profile, AppError> {
        self.set_exit_as(id, exit, ExitAsker::Person)
    }

    /// As [`Self::set_exit`], for `asker`: an agent's change is checked by
    /// [`agent_may_set_exit`] under the profile's lock.
    pub fn set_exit_as(&self, id: &ProfileId, exit: &Exit, asker: ExitAsker) -> Result<Profile, AppError> {
        let (public, secrets) = exit.split();
        // The vault is put back if the profile is not saved: the old exit must
        // never be paired with the new one's secrets.
        changed(update_with_vault(self.store, self.vault, id, |profile, vault| {
            if profile.is_direct_host() {
                return Err(AppError::DirectHostUnsupported {
                    feature: "custom network exits",
                });
            }
            if asker == ExitAsker::Agent {
                agent_may_set_exit(profile, &public)?;
            }
            if let EntryOverride::Custom(route) = &profile.entry {
                validate_entry_for_exit(route, &public).map_err(|source| AppError::Entry {
                    id: Some(id.clone()),
                    source,
                })?;
            }
            if profile.vault_id.is_some() || !secrets.is_empty() {
                // A profile from before vault ids gets one; it is saved after the secrets.
                let key = vault_key(profile);
                // The providers' keys share the item.
                let before = vault.get(&key)?;
                let kept = ProfileSecrets {
                    exit: secrets,
                    ..before.clone()
                };
                vault.set(&key, before, &kept, "keep the exit's secrets")?;
            }
            if profile.exit != public {
                reset_exit_pin_for_new_exit(&mut profile.exit_pin, &public);
            }
            profile.exit = public;
            Ok(())
        }))
    }

    /// Replaces the profile's fail-closed exit IP / country pin after validating
    /// and normalizing it.
    pub fn set_exit_pin(&self, id: &ProfileId, pin: ExitPin) -> Result<Profile, AppError> {
        let pin = pin.normalized()?;
        changed(update(self.store, id, |profile| {
            if profile.is_direct_host() {
                return Err(AppError::DirectHostUnsupported {
                    feature: "exit pinning",
                });
            }
            profile.exit_pin = pin;
            Ok(())
        }))
    }

    /// Whether the profile can take a saved proxy as its exit (it exists and
    /// is not a direct-host profile): checked before anything in the shared
    /// library is saved for it.
    pub fn can_take_saved_exit(&self, id: &ProfileId) -> Result<(), AppError> {
        if load(self.store, id)?.is_direct_host() {
            return Err(AppError::DirectHostUnsupported {
                feature: "saved proxy exits",
            });
        }
        Ok(())
    }

    /// Binds a saved proxy from the shared library to this profile; clears any
    /// inline exit secret previously stored under the profile's vault key.
    /// Holds `proxies.lock()` before the profile lock (`proxy_lock -> profile_lock`)
    /// so a concurrent delete never leaves a dangling reference.
    pub fn set_saved_exit(
        &self,
        id: &ProfileId,
        proxy_id: &ProxyId,
        proxies: &impl ProxyStore,
    ) -> Result<Profile, AppError> {
        self.set_saved_exit_as(id, proxy_id, proxies, ExitAsker::Person)
    }

    /// As [`Self::set_saved_exit`], for `asker` (see [`Self::set_exit_as`]).
    pub fn set_saved_exit_as(
        &self,
        id: &ProfileId,
        proxy_id: &ProxyId,
        proxies: &impl ProxyStore,
        asker: ExitAsker,
    ) -> Result<Profile, AppError> {
        self.can_take_saved_exit(id)?;
        let _proxy_lock = proxies.lock().step("lock saved proxies")?;
        let Some(saved) = proxies.load(proxy_id).step("load saved proxy")? else {
            return Err(AppError::ProxyNotFound(proxy_id.clone()));
        };
        let resolved_public = saved.public_exit();
        changed(update_with_vault(self.store, self.vault, id, |profile, vault| {
            if profile.is_direct_host() {
                return Err(AppError::DirectHostUnsupported {
                    feature: "saved proxy exits",
                });
            }
            let next = PublicExit::Saved { id: proxy_id.clone() };
            if asker == ExitAsker::Agent {
                agent_may_set_exit(profile, &next)?;
            }
            if let EntryOverride::Custom(route) = &profile.entry {
                validate_entry_for_exit(route, &resolved_public).map_err(|source| AppError::Entry {
                    id: Some(id.clone()),
                    source,
                })?;
            }
            if let Some(key) = &profile.vault_id {
                let before = vault.get(key)?;
                if !before.exit.is_empty() {
                    let kept = ProfileSecrets {
                        exit: anclav_domain::ExitSecrets::default(),
                        ..before.clone()
                    };
                    vault.set(key, before, &kept, "clear the inline exit's secrets")?;
                }
            }
            if profile.exit != next {
                reset_exit_pin_for_new_exit(&mut profile.exit_pin, &next);
            }
            profile.exit = next;
            Ok(())
        }))
    }

    /// The profile's exit with its secrets, for a machine to use.
    pub fn exit(&self, profile: &Profile) -> Result<Exit, AppError> {
        whole_exit(profile, kept(self.vault, profile)?.exit)
    }

    /// The profile's exit resolved through the shared proxy library when needed.
    pub fn exit_with(&self, profile: &Profile, proxies: &impl ProxyStore) -> Result<Exit, AppError>
    where
        V: ProxyVault,
    {
        resolve_exit(profile, self.vault, proxies)
    }
}

/// Who changes a profile's exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitAsker {
    /// The person, in the app or with `anclav`.
    Person,
    /// An agent (over MCP): it never makes the profile's network weaker.
    Agent,
}

/// An agent never makes a profile's network weaker: it does not move a profile
/// onto this computer's own address, and it leaves an exit the person pinned
/// alone (a new exit would make the pin learn the new address). Both stay the
/// person's to change. Setting the exit the profile has already is no change.
pub fn agent_may_set_exit(profile: &Profile, next: &PublicExit) -> Result<(), AppError> {
    if profile.exit == *next {
        return Ok(());
    }
    if matches!(next, PublicExit::System) {
        return Err(AppError::AgentExitSystem(profile.id.clone()));
    }
    if profile.exit_pin != ExitPin::Off {
        return Err(AppError::AgentExitPinned(profile.id.clone()));
    }
    Ok(())
}

/// Resets stale pinned expectations when the profile's exit changes: disables
/// the pin when switching to `Exit::None`, or preserves the pin mode (`Ip` /
/// `Country`) while clearing `expected` so the new exit re-pins cleanly.
fn reset_exit_pin_for_new_exit(pin: &mut ExitPin, new_exit: &PublicExit) {
    if matches!(new_exit, PublicExit::None) {
        *pin = ExitPin::Off;
    } else if let ExitPin::Ip { expected } | ExitPin::Country { expected } = pin {
        *expected = None;
    }
}

#[cfg(test)]
#[path = "profiles_exit_tests.rs"]
mod tests;
