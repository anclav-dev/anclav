//! A profile's secrets for its machine's sessions (ADR 0011, ADR 0016): the
//! providers' API keys and the person's own variables, kept in the vault with the
//! exit's secrets, only their names in the profile; a running machine's new
//! sessions get a change at once, the others at the next start.

use anclav_domain::{
    ApiKey, Profile, ProfileId, ProfileSecrets, Provider, SecretName, SecretValue, VariableError,
};

use crate::error::{AppError, StepExt};
use crate::ports::{MachineRuntime, ProfileStore, SecretVault};
use crate::stored::{Locked, load, vault_key};

#[derive(Debug)]
pub struct ProviderService<'a, S, R, V> {
    pub store: &'a S,
    pub runtime: &'a R,
    pub vault: &'a V,
}

/// Whether a change reached a running machine's sessions too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// Its new sessions have it.
    Now,
    /// At the next start (it is not running).
    NextStart,
}

impl<S: ProfileStore, R: MachineRuntime, V: SecretVault> ProviderService<'_, S, R, V> {
    /// Every provider, and whether the profile has its key.
    pub fn list(&self, id: &ProfileId) -> Result<Vec<(Provider, bool)>, AppError> {
        let profile = load(self.store, id)?;
        Ok(Provider::ALL
            .into_iter()
            .map(|p| (p, profile.providers.contains(&p)))
            .collect())
    }

    /// Keeps `key` for `provider` in place of any it had.
    pub fn set(&self, id: &ProfileId, provider: Provider, key: ApiKey) -> Result<Applied, AppError> {
        self.change(id, |_, kept| {
            kept.providers.insert(provider, key);
            Ok(())
        })
    }

    /// Forgets the key of `provider`.
    pub fn remove(&self, id: &ProfileId, provider: Provider) -> Result<Applied, AppError> {
        self.change(id, |_, kept| {
            kept.providers.remove(&provider);
            Ok(())
        })
    }

    /// The person's own variables the profile keeps (names only).
    pub fn variables(&self, id: &ProfileId) -> Result<Vec<SecretName>, AppError> {
        Ok(load(self.store, id)?.variables.into_iter().collect())
    }

    /// Keeps the variable `name` with `value` in place of any it had. A name a
    /// provider's or an endpoint's key is set as is theirs.
    pub fn set_variable(
        &self,
        id: &ProfileId,
        name: SecretName,
        value: SecretValue,
    ) -> Result<Applied, AppError> {
        self.change(id, |profile, kept| {
            let taken = Provider::ALL
                .iter()
                .any(|p| p.variables().contains(&name.as_str()))
                || profile
                    .endpoints
                    .iter()
                    .any(|e| e.name.key_var().as_str() == name.as_str());
            if taken {
                return Err(VariableError::Taken(name.to_string()).into());
            }
            kept.variables.insert(name, value);
            Ok(())
        })
    }

    /// Forgets the variable `name`.
    pub fn remove_variable(&self, id: &ProfileId, name: &SecretName) -> Result<Applied, AppError> {
        self.change(id, |_, kept| {
            kept.variables.remove(name);
            Ok(())
        })
    }

    fn change(
        &self,
        id: &ProfileId,
        edit: impl FnOnce(&mut Profile, &mut ProfileSecrets) -> Result<(), AppError>,
    ) -> Result<Applied, AppError> {
        change_secrets(self.store, self.runtime, self.vault, id, edit).map(|(_, applied)| applied)
    }
}

/// Changes a profile and what the vault keeps for it, under the profile's lock: two
/// changes at once each keep theirs, and a profile from before vault ids gets one
/// id, not one per change. The vault is written first, so a stored profile never
/// names a secret that is not kept, and put back if the profile is not saved. Still under the lock, a running machine gets
/// the sessions' variables and the endpoints as they are now: of two changes, the
/// last one's reach it last, so a key removed never comes back.
pub(crate) fn change_secrets<S: ProfileStore, R: MachineRuntime, V: SecretVault>(
    store: &S,
    runtime: &R,
    vault: &V,
    id: &ProfileId,
    edit: impl FnOnce(&mut Profile, &mut ProfileSecrets) -> Result<(), AppError>,
) -> Result<(Profile, Applied), AppError> {
    let locked = Locked::take(store, id)?;
    let (profile, (kept, endpoints_changed)) = locked.update_with_vault(vault, |profile, writes| {
        let vault_id = vault_key(profile);
        let before = writes.get(&vault_id)?;
        let mut kept = before.clone();
        let endpoints = profile.endpoints.clone();
        edit(profile, &mut kept)?;
        writes.set(&vault_id, before, &kept, "keep the secret")?;
        profile.providers = kept.providers.keys().copied().collect();
        profile.endpoint_keys = kept.endpoints.keys().cloned().collect();
        profile.variables = kept.variables.keys().cloned().collect();
        Ok((kept, profile.endpoints != endpoints))
    })?;
    if endpoints_changed {
        runtime
            .set_endpoints(id, &profile.endpoints)
            .step("give the running machine the endpoints")?;
    }
    let now = runtime
        .set_session_secrets(id, &kept.sessions())
        .step("give the running machine the keys")?;
    drop(locked);
    Ok((profile, if now { Applied::Now } else { Applied::NextStart }))
}

#[cfg(test)]
#[path = "providers_tests.rs"]
mod tests;
