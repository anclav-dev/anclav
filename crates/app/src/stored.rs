//! The stored profile as the use cases read and change it: loaded, changed under
//! its lock, and its secrets from the vault.

use anclav_domain::{
    Exit, ExitSecrets, Profile, ProfileId, ProfileSecrets, ProxySecrets, PublicExit, SavedProxy, VaultId,
};

use crate::error::{AppError, StepExt};
use crate::ports::{ProfileLock, ProfileStore, ProxyStore, ProxyVault, SecretVault};

/// Profile `id` with its lock held (see `docs/ARCHITECTURE.md`, «A profile's
/// lock»): what is done through it, and until it is dropped, no other thread or
/// process does to the profile.
pub(crate) struct Locked<'a, S> {
    store: &'a S,
    id: &'a ProfileId,
    _lock: ProfileLock,
}

impl<'a, S: ProfileStore> Locked<'a, S> {
    /// Waits for, then holds, the profile's lock.
    pub(crate) fn take(store: &'a S, id: &'a ProfileId) -> Result<Self, AppError> {
        let lock = store.lock(id).step("lock the profile")?;
        Ok(Self {
            store,
            id,
            _lock: lock,
        })
    }

    /// Holds the profile's lock when no one holds it, without waiting; `None`
    /// while someone does.
    pub(crate) fn try_take(store: &'a S, id: &'a ProfileId) -> Result<Option<Self>, AppError> {
        let lock = store.try_lock(id).step("lock the profile")?;
        Ok(lock.map(|lock| Self {
            store,
            id,
            _lock: lock,
        }))
    }

    /// The profile whose lock this is.
    pub(crate) fn id(&self) -> &'a ProfileId {
        self.id
    }

    /// The stored profile, as no one changes it while this is held.
    pub(crate) fn load(&self) -> Result<Profile, AppError> {
        load(self.store, self.id)
    }

    /// Loads the profile, lets `change` edit it and saves it when it changed,
    /// all or nothing.
    pub(crate) fn update<T>(
        &self,
        change: impl FnOnce(&mut Profile) -> Result<T, AppError>,
    ) -> Result<(Profile, T), AppError> {
        let mut profile = self.load()?;
        let before = profile.clone();
        let out = change(&mut profile)?;
        if profile != before {
            self.store.save(&profile).step("save profile")?;
        }
        Ok((profile, out))
    }

    /// As [`Self::update`], for a change that also writes the profile's vault item
    /// through [`VaultWrites`]: when the change fails or the profile is not saved,
    /// the item is put back as it was while this lock is held, so the old profile
    /// is never paired with the new secrets and no other writer of the item (a
    /// provider's key, another exit) comes between the write and its undo.
    pub(crate) fn update_with_vault<T, V: SecretVault>(
        &self,
        vault: &V,
        change: impl FnOnce(&mut Profile, &mut VaultWrites<'_, V>) -> Result<T, AppError>,
    ) -> Result<(Profile, T), AppError> {
        let mut writes = VaultWrites { vault, before: None };
        let done = self.update(|profile| change(profile, &mut writes));
        if done.is_err() {
            writes.undo();
        }
        done
    }
}

/// Changes the stored profile `id` under its lock ([`Locked::update`]). Two
/// changes of one profile (threads of the app, or the app and the command line)
/// take turns, so neither writes over the other. A change that needs the machine
/// for long (an install) asks the machine first and comes here with the result.
pub(crate) fn update<T>(
    store: &impl ProfileStore,
    id: &ProfileId,
    change: impl FnOnce(&mut Profile) -> Result<T, AppError>,
) -> Result<(Profile, T), AppError> {
    Locked::take(store, id)?.update(change)
}

/// [`Locked::update_with_vault`] on profile `id`.
pub(crate) fn update_with_vault<T, V: SecretVault>(
    store: &impl ProfileStore,
    vault: &V,
    id: &ProfileId,
    change: impl FnOnce(&mut Profile, &mut VaultWrites<'_, V>) -> Result<T, AppError>,
) -> Result<(Profile, T), AppError> {
    Locked::take(store, id)?.update_with_vault(vault, change)
}

/// The vault writes of one [`Locked::update_with_vault`] change, remembered so they can be
/// put back.
pub(crate) struct VaultWrites<'a, V> {
    vault: &'a V,
    before: Option<(VaultId, ProfileSecrets)>,
}

impl<V: SecretVault> VaultWrites<'_, V> {
    /// What the vault keeps under `key`.
    pub(crate) fn get(&self, key: &VaultId) -> Result<ProfileSecrets, AppError> {
        self.vault.get(key).step("read the profile's secrets")
    }

    /// Keeps `next` under `key`; `before` is what it held, put back on undo.
    pub(crate) fn set(
        &mut self,
        key: &VaultId,
        before: ProfileSecrets,
        next: &ProfileSecrets,
        step: &'static str,
    ) -> Result<(), AppError> {
        self.vault.set(key, next).step(step)?;
        if self.before.is_none() {
            self.before = Some((key.clone(), before));
        }
        Ok(())
    }

    fn undo(self) {
        if let Some((key, before)) = self.before {
            let _ = self.vault.set(&key, &before);
        }
    }
}

/// The stored profile `id`.
pub(crate) fn load(store: &impl ProfileStore, id: &ProfileId) -> Result<Profile, AppError> {
    store
        .load(id)
        .step("load profile")?
        .ok_or_else(|| AppError::NotFound(id.clone()))
}

/// The profile's vault key; a profile from before vault ids gets one (saved by the
/// caller, after the secrets).
pub(crate) fn vault_key(profile: &mut Profile) -> VaultId {
    profile
        .vault_id
        .get_or_insert_with(|| VaultId::generate(&mut rand::rng()))
        .clone()
}

/// What the vault keeps for the profile; nothing is read when it keeps nothing.
pub(crate) fn kept(vault: &impl SecretVault, profile: &Profile) -> Result<ProfileSecrets, AppError> {
    match &profile.vault_id {
        Some(key)
            if profile.exit.has_secrets()
                || profile.entry.has_secrets()
                || !profile.providers.is_empty()
                || !profile.endpoint_keys.is_empty()
                || !profile.variables.is_empty() =>
        {
            vault.get(key).step("read the profile's secrets")
        }
        // Not moved to the vault yet (an older profile): missing, as `join` says.
        _ => Ok(ProfileSecrets::default()),
    }
}

/// The profile's exit joined with its secrets.
pub(crate) fn whole_exit(profile: &Profile, secrets: ExitSecrets) -> Result<Exit, AppError> {
    profile
        .exit
        .clone()
        .join(secrets)
        .map_err(|source| AppError::Exit {
            id: profile.id.clone(),
            source,
        })
}

/// Readers may already hold a profile lock and cannot take the proxy lock in
/// reverse order. Verify that the endpoint still owns the secret just read.
pub(crate) fn saved_secrets(
    saved: &SavedProxy,
    vault: &impl ProxyVault,
    proxies: &impl ProxyStore,
) -> Result<ProxySecrets, AppError> {
    if saved.proxy.user.is_none() {
        return Ok(ProxySecrets::default());
    }
    let secrets = ProxyVault::get(vault, &saved.id).step("read the proxy's password")?;
    let current = proxies.load(&saved.id).step("recheck saved proxy")?;
    if current.is_none_or(|p| p.key() != saved.key()) {
        return Err(AppError::ProxyNotFound(saved.id.clone()));
    }
    Ok(secrets)
}

/// Resolves a profile's exit into a concrete [`Exit`], reusing already-loaded
/// `exit_secrets` for inline exits and looking up `PublicExit::Saved` in
/// `proxies` + `vault`.
pub(crate) fn resolve_exit_with<V: ProxyVault>(
    profile: &Profile,
    exit_secrets: ExitSecrets,
    vault: &V,
    proxies: &impl ProxyStore,
) -> Result<Exit, AppError> {
    if let PublicExit::Saved { id } = &profile.exit {
        let saved = proxies
            .load(id)
            .step("load saved proxy")?
            .ok_or_else(|| AppError::ProxyNotFound(id.clone()))?;
        let secrets = saved_secrets(&saved, vault, proxies)?;
        return saved.join(secrets.password).map_err(|source| AppError::Exit {
            id: profile.id.clone(),
            source,
        });
    }
    whole_exit(profile, exit_secrets)
}

/// Resolves a profile's exit into a concrete [`Exit`], reading the profile's
/// inline secrets from `vault` when needed.
pub(crate) fn resolve_exit<V: SecretVault + ProxyVault>(
    profile: &Profile,
    vault: &V,
    proxies: &impl ProxyStore,
) -> Result<Exit, AppError> {
    if matches!(profile.exit, PublicExit::Saved { .. }) {
        return resolve_exit_with(profile, ExitSecrets::default(), vault, proxies);
    }
    whole_exit(profile, kept(vault, profile)?.exit)
}

/// Resolves `PublicExit::Saved` to its concrete `PublicExit::Http`/`Socks5`
/// for comparing against what a running machine booted with.
pub(crate) fn resolve_public_exit(
    exit: &PublicExit,
    proxies: &impl ProxyStore,
) -> Result<PublicExit, AppError> {
    if let PublicExit::Saved { id } = exit {
        return Ok(proxies
            .load(id)
            .step("load saved proxy")?
            .map_or_else(|| exit.clone(), |saved| saved.public_exit()));
    }
    Ok(exit.clone())
}
