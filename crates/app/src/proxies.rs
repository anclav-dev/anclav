//! Shared proxy library use cases: list, save/dedup, update, delete (with safe
//! detach into referencing profiles), bulk import, and batch reachability checks.

use std::collections::{HashMap, HashSet};

use anclav_domain::{
    Exit, ExitError, Profile, ProxyCheck, ProxyId, ProxyKey, ProxyNames, ProxySecrets, PublicExit,
    PublicProxy, SavedProxy,
};
use rand::Rng;

#[path = "proxy_helpers.rs"]
mod helpers;
#[path = "proxies_list_check.rs"]
mod list_check;

use self::helpers::{
    clean_name, clean_opt, failed_check, fresh_id, missing_secret_check, resolve_password, validate_proxy,
    write_secret,
};
pub use self::list_check::ListedProxy;
use crate::check_entry::{CheckRoute, check_entry};
use crate::entry::BootEntry;
use crate::error::{AppError, StepExt};
pub use crate::ports::{BulkImportItem, BulkImportReport, SaveProxyInput};
use crate::ports::{ProfileStore, ProxyBatchCheck, ProxyStore, ProxyVault, SecretVault};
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
        let saved = self.get(id)?;
        let secrets = if saved.proxy.user.is_some() {
            ProxyVault::get(self.vault, id).step("read the proxy's password")?
        } else {
            ProxySecrets::default()
        };
        saved
            .join(secrets.password)
            .map_err(|source| AppError::ProxyExit {
                id: id.clone(),
                source,
            })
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
        let user = clean_opt(input.user);
        let password = clean_opt(input.password);
        let host = input.host.trim().to_ascii_lowercase();
        let key = ProxyKey::new(input.kind, &host, input.port, user.as_deref());
        let existing = self.list()?;
        if let Some(mut found) = existing.iter().find(|p| p.key() == key).cloned() {
            let final_pw = resolve_password(
                &found.id,
                user.as_deref(),
                found.proxy.user.as_deref(),
                password,
                self.vault,
            )?;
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
            if input.last_check.is_some() {
                found.last_check = input.last_check;
            }
            write_secret(self.vault, &found.id, final_pw)?;
            self.proxies.save(&found).step("save proxy")?;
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
        write_secret(self.vault, &id, password)?;
        self.proxies.save(&saved).step("save proxy")?;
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
        let user = clean_opt(input.user);
        let password = clean_opt(input.password);
        let host = input.host.trim().to_ascii_lowercase();
        let next_key = ProxyKey::new(input.kind, &host, input.port, user.as_deref());
        if all.iter().any(|p| &p.id != id && p.key() == next_key) {
            return Err(AppError::ProxyDuplicate);
        }
        let final_pw = resolve_password(
            id,
            user.as_deref(),
            current.proxy.user.as_deref(),
            password,
            self.vault,
        )?;
        validate_proxy(
            &host,
            input.port,
            user.as_deref(),
            final_pw.as_deref(),
            input.names,
        )?;
        let endpoint_changed = current.kind != input.kind
            || current.proxy.host != host
            || current.proxy.port != input.port
            || current.proxy.user != user;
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
        } else if endpoint_changed {
            current.last_check = None;
        }
        write_secret(self.vault, id, final_pw)?;
        self.proxies.save(&current).step("save proxy")?;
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
        let _lock = self.proxies.lock().step("lock saved proxies")?;
        let mut all = self.list()?;
        let mut seen_keys: HashSet<ProxyKey> = all.iter().map(SavedProxy::key).collect();
        let mut taken_ids: HashSet<ProxyId> = all.iter().map(|p| p.id.clone()).collect();
        let mut report = BulkImportReport::default();
        for item in items {
            let name = clean_name(item.name)?;
            let user = clean_opt(item.user);
            let password = clean_opt(item.password);
            let host = item.host.trim().to_ascii_lowercase();
            let key = ProxyKey::new(item.kind, &host, item.port, user.as_deref());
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
            write_secret(self.vault, &id, password)?;
            all.push(saved.clone());
            report.added.push(saved);
        }
        if !report.added.is_empty() {
            self.proxies.save_all(&all).step("save imported proxies")?;
        }
        Ok(report)
    }

    /// Runs reachability + IP/country/RTT checks for saved proxies through the
    /// entry hop `route` resolves to (ADR 0029). Network I/O runs outside the
    /// proxy lock; missing secrets record `ok: false` instead of aborting the
    /// batch; results merge by id under the lock.
    pub fn check_saved(
        &self,
        ids: &[ProxyId],
        route: &CheckRoute,
        checker: &impl ProxyBatchCheck,
        on_progress: &mut dyn FnMut(ProxyId, ProxyCheck),
    ) -> Result<Vec<SavedProxy>, AppError> {
        // Each proxy goes through the entry hop its users hide behind (ADR 0029);
        // proxies with the same hop are checked together.
        let mut batches: Vec<(BootEntry, Vec<(String, Exit)>)> = Vec::new();
        let mut by_id: HashMap<String, ProxyCheck> = HashMap::new();
        for id in ids {
            match self.resolve(id) {
                Ok(exit) => match self.check_hop(route, id) {
                    Ok(entry) => {
                        let target = (id.as_str().to_owned(), exit);
                        match batches.iter_mut().find(|(e, _)| *e == entry) {
                            Some((_, batch)) => batch.push(target),
                            None => batches.push((entry, vec![target])),
                        }
                    }
                    Err(why) => {
                        let check = failed_check(why);
                        on_progress(id.clone(), check.clone());
                        by_id.insert(id.as_str().to_owned(), check);
                    }
                },
                Err(AppError::ProxyExit {
                    source: ExitError::SecretMissing(_),
                    ..
                }) => {
                    let check = missing_secret_check();
                    on_progress(id.clone(), check.clone());
                    by_id.insert(id.as_str().to_owned(), check);
                }
                Err(AppError::ProxyNotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let mut forward = |key: String, check: ProxyCheck| {
            if let Ok(id) = ProxyId::try_from(key) {
                on_progress(id, check);
            }
        };
        for (entry, targets) in &batches {
            for (k, v) in checker
                .check_many(entry, targets, &mut forward)
                .step("check saved proxies")?
            {
                by_id.insert(k, v);
            }
        }
        if by_id.is_empty() {
            return Ok(Vec::new());
        }
        let _lock = self.proxies.lock().step("lock saved proxies")?;
        let mut all = self.list()?;
        let mut updated = Vec::with_capacity(by_id.len());
        for proxy in &mut all {
            if let Some(check) = by_id.get(proxy.id.as_str()) {
                proxy.last_check = Some(check.clone());
                updated.push(proxy.clone());
            }
        }
        if !updated.is_empty() {
            self.proxies.save_all(&all).step("save proxy checks")?;
        }
        Ok(updated)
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
