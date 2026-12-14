//! Exit, exit-pin, and saved-proxy binding methods on [`super::ProfileService`].

use anclav_domain::{
    EntryOverride, Exit, ExitPin, Profile, ProfileId, ProxyId, PublicExit, validate_entry_for_exit,
};

use super::{ProfileService, changed};
use crate::error::{AppError, StepExt};
use crate::ports::{HostInfo, ProfileStore, ProxyStore, ProxyVault, SecretVault};
use crate::stored::{kept, resolve_exit, update, vault_key, whole_exit};

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Replaces the exit; a running machine keeps its old one until it restarts. The
    /// device is untouched, so nothing is provisioned again. The secrets go to the
    /// vault first, so a stored profile never names secrets that are not kept.
    pub fn set_exit(&self, id: &ProfileId, exit: &Exit) -> Result<Profile, AppError> {
        let (public, secrets) = exit.split();
        changed(update(self.store, id, |profile| {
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
                let mut kept = self.vault.get(&key).step("read the profile's secrets")?;
                kept.exit = secrets;
                self.vault.set(&key, &kept).step("keep the exit's secrets")?;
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
            profile.exit_pin = pin;
            Ok(())
        }))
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
        let _proxy_lock = proxies.lock().step("lock saved proxies")?;
        if proxies.load(proxy_id).step("load saved proxy")?.is_none() {
            return Err(AppError::ProxyNotFound(proxy_id.clone()));
        }
        changed(update(self.store, id, |profile| {
            if let Some(key) = &profile.vault_id {
                let mut kept = self.vault.get(key).step("read the profile's secrets")?;
                if !kept.exit.is_empty() {
                    kept.exit = anclav_domain::ExitSecrets::default();
                    self.vault
                        .set(key, &kept)
                        .step("clear the inline exit's secrets")?;
                }
            }
            let next = PublicExit::Saved { id: proxy_id.clone() };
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
mod tests {
    use anclav_domain::{EntryError, EntryOverride, EntryRoute, Exit, PublicExit, TorConfig};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::fakes::{FakeHost, FakeStore, FakeVault};

    #[test]
    fn set_exit_rejects_tor_when_custom_entry_hop_is_configured() {
        let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
        let svc = ProfileService::new(&store, &host, &vault);
        let mut p = svc.create("TorEntry", &mut StdRng::seed_from_u64(42)).unwrap();
        p.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
        store.save(&p).unwrap();

        let err = svc.set_exit(&p.id, &Exit::Tor(TorConfig::default())).unwrap_err();
        assert!(
            matches!(
                err,
                AppError::Entry {
                    source: EntryError::IncompatibleWithTorExit,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(svc.get(&p.id).unwrap().exit, PublicExit::None);
        assert!(vault.keys().unwrap().is_empty());
    }
}
