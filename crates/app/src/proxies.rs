//! Shared proxy library use cases: list, save/dedup, update, delete (with safe
//! detach into referencing profiles), bulk import, and batch reachability checks.

use std::collections::HashSet;

use anclav_domain::{
    Exit, Profile, ProxyId, ProxyKey, ProxyNames, ProxySecrets, PublicExit, PublicProxy, SavedProxy,
};
use rand::Rng;

#[path = "proxy_helpers.rs"]
mod helpers;
#[path = "proxies_list_check.rs"]
mod list_check;

use self::helpers::{
    clean_name, fresh_id, resolve_password, save_with_passwords, validate_proxy, write_secret,
};
pub use self::list_check::ListedProxy;
use crate::check_entry::{CheckRoute, check_entry};
use crate::entry::BootEntry;
use crate::error::{AppError, StepExt};
pub use crate::ports::{BulkImportItem, BulkImportReport, SaveProxyInput};
use crate::ports::{ProfileStore, ProxyStore, ProxyVault, SecretVault};
use crate::stored::{update as update_profile, vault_key};

#[derive(Debug)]
pub struct ProxyLibraryService<'a, P, S, V> {
    pub proxies: &'a P,
    pub profiles: &'a S,
    pub vault: &'a V,
}

impl<P, S, V> ProxyLibraryService<'_, P, S, V>
where
    P: ProxyStore,
    S: ProfileStore,
    V: SecretVault + ProxyVault,
{
    pub fn list(&self) -> Result<Vec<SavedProxy>, AppError> {
        self.proxies.list().step("list saved proxies")
    }

    pub fn get(&self, id: &ProxyId) -> Result<SavedProxy, AppError> {
        self.proxies
            .load(id)
            .step("load saved proxy")?
            .ok_or_else(|| AppError::ProxyNotFound(id.clone()))
    }

    /// Profiles currently referencing `id` through `PublicExit::Saved`.
    pub fn referencing_profiles(&self, id: &ProxyId) -> Result<Vec<Profile>, AppError> {
        let all = self.profiles.list().step("list profiles")?;
        Ok(all
            .into_iter()
            .filter(|p| matches!(&p.exit, PublicExit::Saved { id: pid } if pid == id))
            .collect())
    }

    /// Resolves a saved proxy into its concrete `Exit` with its password from the vault.
    pub fn resolve(&self, id: &ProxyId) -> Result<Exit, AppError> {
        let _lock = self.proxies.lock().step("lock saved proxies")?;
        let saved = self.get(id)?;
        saved
            .join(self.secrets(&saved)?.password)
            .map_err(|source| AppError::ProxyExit {
                id: id.clone(),
                source,
            })
    }

    fn secrets(&self, saved: &SavedProxy) -> Result<ProxySecrets, AppError> {
        if saved.proxy.user.is_some() {
            ProxyVault::get(self.vault, &saved.id).step("read the proxy's password")
        } else {
            Ok(ProxySecrets::default())
        }
    }

    /// Saves a proxy into the shared library under the proxy lock, deduplicating
    /// by [`ProxyKey`]. Returns `(saved_proxy, created)`.
    pub fn save_or_find(
        &self,
        input: SaveProxyInput,
        rng: &mut impl Rng,
    ) -> Result<(SavedProxy, bool), AppError> {
        let _lock = self.proxies.lock().step("lock saved proxies")?;
        let name = clean_name(input.name)?;
        let user = input.user.filter(|s| !s.is_empty());
        let password = input.password.filter(|s| !s.is_empty());
        let host = input.host.trim().to_ascii_lowercase();
        let key = ProxyKey::new(input.kind, &host, input.port, user.as_deref());
        let existing = self.list()?;
        if let Some(mut found) = existing.iter().find(|p| p.key() == key).cloned() {
            let replace = password.is_some();
            let invalidate_check = replace || found.proxy.names != input.names;
            let final_pw = resolve_password(&found.id, user.as_deref(), true, password, self.vault)?;
            validate_proxy(
                &host,
                input.port,
                user.as_deref(),
                final_pw.as_deref(),
                input.names,
            )?;
            if name.is_some() {
                found.name = name;
            }
            found.proxy.names = input.names;
            if invalidate_check || input.last_check.is_some() {
                found.last_check = input.last_check;
            }
            let changes = final_pw.filter(|_| replace).map(|pw| (found.id.clone(), pw));
            save_with_passwords(self.vault, changes, || {
                self.proxies.save(&found).step("save proxy")
            })?;
            return Ok((found, false));
        }
        validate_proxy(
            &host,
            input.port,
            user.as_deref(),
            password.as_deref(),
            input.names,
        )?;
        let taken: HashSet<ProxyId> = existing.into_iter().map(|p| p.id).collect();
        let id = fresh_id(&taken, rng);
        let saved = SavedProxy {
            id: id.clone(),
            name,
            kind: input.kind,
            proxy: PublicProxy {
                host,
                port: input.port,
                user,
                names: input.names,
            },
            last_check: input.last_check,
        };
        save_with_passwords(self.vault, password.map(|pw| (id.clone(), pw)), || {
            self.proxies.save(&saved).step("save proxy")
        })?;
        Ok((saved, true))
    }

    /// Edits an existing saved proxy under the proxy lock. Rejects duplicate
    /// [`ProxyKey`] collisions with another saved proxy.
    pub fn update(&self, id: &ProxyId, input: SaveProxyInput) -> Result<SavedProxy, AppError> {
        let _lock = self.proxies.lock().step("lock saved proxies")?;
        let all = self.list()?;
        let mut current = all
            .iter()
            .find(|p| &p.id == id)
            .cloned()
            .ok_or_else(|| AppError::ProxyNotFound(id.clone()))?;
        let name = clean_name(input.name)?;
        let user = input.user.filter(|s| !s.is_empty());
        let password = input.password.filter(|s| !s.is_empty());
        let host = input.host.trim().to_ascii_lowercase();
        let next_key = ProxyKey::new(input.kind, &host, input.port, user.as_deref());
        if all.iter().any(|p| &p.id != id && p.key() == next_key) {
            return Err(AppError::ProxyDuplicate);
        }
        let same_key = current.key() == next_key;
        let replace = password.is_some();
        let invalidate_check = !same_key || replace || current.proxy.names != input.names;
        let final_pw = resolve_password(id, user.as_deref(), same_key, password, self.vault)?;
        validate_proxy(
            &host,
            input.port,
            user.as_deref(),
            final_pw.as_deref(),
            input.names,
        )?;
        current.name = name;
        current.kind = input.kind;
        current.proxy = PublicProxy {
            host,
            port: input.port,
            user,
            names: input.names,
        };
        if input.last_check.is_some() {
            current.last_check = input.last_check;
        } else if invalidate_check {
            current.last_check = None;
        }
        if same_key {
            let changes = final_pw.filter(|_| replace).map(|pw| (id.clone(), pw));
            save_with_passwords(self.vault, changes, || {
                self.proxies.save(&current).step("save proxy")
            })?;
        } else {
            // Neither ordering of two independent writes is safe on its own:
            // a crash could leave one endpoint with the other's password.
            let previous = ProxyVault::get(self.vault, id).step("read the proxy's password")?;
            if !previous.is_empty() {
                write_secret(self.vault, id, None)?;
            }
            if let Err(error) = self.proxies.save(&current).step("save proxy") {
                if !previous.is_empty() && self.get(id)?.key() != next_key {
                    write_secret(self.vault, id, previous.password)?;
                }
                return Err(error);
            }
            if final_pw.is_some() {
                write_secret(self.vault, id, final_pw)?;
            }
        }
        Ok(current)
    }

    /// Deletes a saved proxy under `proxy_lock -> profile_lock` order. Refuses
    /// if profiles reference it unless `detach` is true, copying the concrete
    /// inline exit + password into each referencing profile first.
    pub fn delete(&self, id: &ProxyId, detach: bool) -> Result<(), AppError> {
        let _lock = self.proxies.lock().step("lock saved proxies")?;
        let saved = self.get(id)?;
        let referencing = self.referencing_profiles(id)?;
        if !referencing.is_empty() {
            if !detach {
                let names = referencing.into_iter().map(|p| p.name).collect();
                return Err(AppError::ProxyInUse {
                    id: id.clone(),
                    profiles: names,
                });
            }
            let secrets = if saved.proxy.user.is_some() {
                ProxyVault::get(self.vault, id).step("read the proxy's password")?
            } else {
                ProxySecrets::default()
            };
            let concrete = saved
                .join(secrets.password)
                .map_err(|source| AppError::ProxyExit {
                    id: id.clone(),
                    source,
                })?;
            let (public, exit_secrets) = concrete.split();
            for profile in &referencing {
                update_profile(self.profiles, &profile.id, |p| {
                    if !matches!(&p.exit, PublicExit::Saved { id: pid } if pid == id) {
                        return Ok(());
                    }
                    let key = vault_key(p);
                    let mut kept = SecretVault::get(self.vault, &key).step("read the profile's secrets")?;
                    kept.exit = exit_secrets.clone();
                    SecretVault::set(self.vault, &key, &kept).step("keep the exit's secrets")?;
                    p.exit = public.clone();
                    Ok(())
                })?;
            }
        }
        self.proxies.delete(id).step("delete saved proxy")?;
        ProxyVault::set(self.vault, id, &ProxySecrets::default()).step("forget the proxy's password")?;
        Ok(())
    }

    /// Adds multiple validated proxies in one transactional lock + atomic write,
    /// skipping entries whose [`ProxyKey`] already exists.
    pub fn bulk_import(
        &self,
        items: Vec<BulkImportItem>,
        rng: &mut impl Rng,
    ) -> Result<BulkImportReport, AppError> {
        self.import_list(items, false, rng)
    }

    /// Password replacement is explicit and never adds new endpoints.
    pub fn import_list(
        &self,
        items: Vec<BulkImportItem>,
        replace_passwords: bool,
        rng: &mut impl Rng,
    ) -> Result<BulkImportReport, AppError> {
        let _lock = self.proxies.lock().step("lock saved proxies")?;
        let mut all = self.list()?;
        let mut seen_keys: HashSet<ProxyKey> = all.iter().map(SavedProxy::key).collect();
        let mut replaced_keys: HashSet<ProxyKey> = HashSet::new();
        let mut taken_ids: HashSet<ProxyId> = all.iter().map(|p| p.id.clone()).collect();
        let mut report = BulkImportReport::default();
        let mut changes = Vec::new();
        for item in items {
            let name = clean_name(item.name)?;
            let user = item.user.filter(|s| !s.is_empty());
            let password = item.password.filter(|s| !s.is_empty());
            let host = item.host.trim().to_ascii_lowercase();
            let key = ProxyKey::new(item.kind, &host, item.port, user.as_deref());
            if replace_passwords {
                if !replaced_keys.insert(key.clone()) {
                    report.skipped_duplicates += 1;
                    continue;
                }
                if let Some(saved) = all.iter_mut().find(|p| p.key() == key)
                    && user.is_some()
                    && let Some(password) = password
                {
                    validate_proxy(
                        &host,
                        item.port,
                        user.as_deref(),
                        Some(&password),
                        saved.proxy.names,
                    )?;
                    changes.push((saved.id.clone(), password));
                    saved.last_check = if saved.proxy.names == ProxyNames::Proxy {
                        item.last_check
                    } else {
                        None
                    };
                    report.updated.push(saved.clone());
                }
                continue;
            }
            if !seen_keys.insert(key) {
                report.skipped_duplicates += 1;
                continue;
            }
            validate_proxy(
                &host,
                item.port,
                user.as_deref(),
                password.as_deref(),
                ProxyNames::Proxy,
            )?;
            let id = fresh_id(&taken_ids, rng);
            taken_ids.insert(id.clone());
            let saved = SavedProxy {
                id: id.clone(),
                name,
                kind: item.kind,
                proxy: PublicProxy {
                    host,
                    port: item.port,
                    user,
                    names: ProxyNames::Proxy,
                },
                last_check: item.last_check,
            };
            if let Some(password) = password {
                changes.push((id, password));
            }
            all.push(saved.clone());
            report.added.push(saved);
        }
        if !report.added.is_empty() || !report.updated.is_empty() {
            save_with_passwords(self.vault, changes, || {
                self.proxies.save_all(&all).step("save imported proxies")
            })?;
        }
        Ok(report)
    }
}

impl<P, S, V> ProxyLibraryService<'_, P, S, V>
where
    S: ProfileStore,
    V: SecretVault,
{
    /// The entry hop saved proxy `id` is checked through; the reason code when it
    /// cannot be (an SSH entry whose tunnel does not run, a hop that cannot carry it).
    fn check_hop(&self, route: &CheckRoute, id: &ProxyId) -> Result<BootEntry, &'static str> {
        let route = route
            .for_saved(id, self.profiles)
            .map_err(|_| "incompatibleEntry")?;
        check_entry(&route, self.profiles, self.vault).map_err(|e| match e {
            AppError::Entry { .. } => "incompatibleEntry",
            _ => "entrySshDown",
        })
    }
}

#[cfg(test)]
#[path = "proxies_tests.rs"]
mod tests;
