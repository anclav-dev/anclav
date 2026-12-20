//! Harnesses in a profile's machine (ADR 0011): what the catalog offers and what is
//! installed; installing, updating and removing them while the machine runs. The
//! machine downloads through its own exit, checks each download against the
//! catalog's digest and keeps the files on the profile's disk.

use anclav_domain::{
    AccountSet, Credential, EndpointError, EndpointKind, EndpointName, EntryRoute, EnvVar, Harness,
    HarnessCacheKey, PermissionMode, Profile, ProfileId, Provider, PublicExit, endpoint_named,
    harness_removal,
};

#[path = "harnesses_arch.rs"]
pub(crate) mod arch;

use crate::boot::{direct_host_environment, environment};
use crate::entry::effective_entry_route;
use crate::error::{AppError, StepExt};
use crate::harness_cache::{download_verified, stream_to_guest};
use crate::harness_permissions::record_applied_permission;
use crate::ports::{
    CachedArtifact, HarnessCache, HarnessDownloader, ImageCatalog, MachineRuntime, ProfileStore,
    RuntimeStatus,
};
use crate::stored::{load, update};

#[derive(Debug)]
pub struct HarnessService<'a, S, I, R> {
    pub store: &'a S,
    /// The machine's image decides part of every session's variables.
    pub images: &'a I,
    pub runtime: &'a R,
    /// Optional host-side SHA-256-verified harness binary cache.
    pub cache: Option<&'a dyn HarnessCache>,
    /// Optional host-side HTTPS downloader that populates `cache`.
    pub downloader: Option<&'a dyn HarnessDownloader>,
    /// The global default entry hop (ADR 0029); `None` when it could not be read,
    /// which keeps every download in the machine.
    pub default_entry: Option<EntryRoute>,
}

/// A harness as a profile sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessView {
    pub harness: Harness,
    /// The version the catalog installs.
    pub version: &'static str,
    /// The version in the machine, when installed.
    pub installed: Option<String>,
    /// The providers whose keys it reads.
    pub providers: &'static [Provider],
    /// Keys, or a sign-in to its own account.
    pub credential: Credential,
    /// Default permission mode inside the isolated VM.
    pub permission_mode: PermissionMode,
    /// Whether this harness's current catalog version is already in the host cache.
    pub cached: bool,
    /// Whether it can have several accounts here (ADR 0037; never on a Direct VPS).
    pub accounts_apart: bool,
    /// Its accounts, when it has more than the one in the tool's own place.
    pub accounts: Option<AccountSet>,
}

impl HarnessView {
    /// Installed, at another version than the catalog's.
    pub fn outdated(&self) -> bool {
        self.installed.as_deref().is_some_and(|v| v != self.version)
    }
}

/// What an install left in the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installed {
    pub version: &'static str,
    /// Bytes its folder takes.
    pub bytes: u64,
    /// True when the artifact was served from the local host cache without downloading.
    pub from_cache: bool,
}

impl<S: ProfileStore, I: ImageCatalog, R: MachineRuntime> HarnessService<'_, S, I, R> {
    /// Every harness Anclav installs, with what the profile has.
    pub fn list(&self, id: &ProfileId) -> Result<Vec<HarnessView>, AppError> {
        let profile = load(self.store, id)?;
        let target_arch = arch::target_arch(self.store, self.images, id, &profile);
        let perms = self
            .store
            .harness_permissions(id)
            .step("load harness permissions")?;
        Ok(Harness::ALL
            .into_iter()
            .map(|h| {
                let p = h.package();
                HarnessView {
                    harness: h,
                    version: p.version,
                    installed: profile.harnesses.get(&h).cloned(),
                    providers: p.providers,
                    credential: h.credential(&profile.signs_in),
                    permission_mode: perms.get(h),
                    cached: !profile.is_direct_host() && self.is_cached_for(h, target_arch).unwrap_or(false),
                    accounts_apart: h.accounts_apart() && !profile.is_direct_host(),
                    accounts: profile.accounts.get(&h).cloned(),
                }
            })
            .collect())
    }

    /// Whether `harness`'s catalog version is currently present in the host cache.
    pub fn is_cached(&self, harness: Harness) -> Result<bool, AppError> {
        self.is_cached_for(harness, arch::host_arch())
    }

    fn is_cached_for(&self, harness: Harness, target_arch: &str) -> Result<bool, AppError> {
        let Some(cache) = self.cache else {
            return Ok(false);
        };
        let key = HarnessCacheKey::for_catalog_arch(harness, target_arch)?;
        cache
            .is_cached(&key, &harness.catalog_digest_for(target_arch))
            .step("check harness cache")
    }

    /// Whether `harness` can be installed right now: cached on the host (even for
    /// offline `exit = none` profiles), or the machine has a reachable exit.
    pub fn can_install(&self, id: &ProfileId, harness: Harness) -> Result<(), AppError> {
        let profile = load(self.store, id)?;
        let target_arch = arch::target_arch(self.store, self.images, id, &profile);
        if !profile.is_direct_host() && self.is_cached_for(harness, target_arch)? {
            return Ok(());
        }
        self.online(id)
    }

    /// Installs `harness` at the catalog's version in the running machine (an installed one is
    /// updated to it). Serves from the SHA-256-verified host cache when present (even for offline
    /// `exit = none` profiles); on a miss, downloads once on the host, caches, installs from cache.
    pub fn install(&self, id: &ProfileId, harness: Harness) -> Result<Installed, AppError> {
        let package = harness.package();
        require_running(self.runtime, id)?;
        let mut planned = load(self.store, id)?;
        let target_arch = arch::target_arch(self.store, self.images, id, &planned);
        let key = HarnessCacheKey::for_catalog_arch(harness, target_arch)?;
        let expected = harness.catalog_digest_for(target_arch);
        planned.harnesses.insert(harness, package.version.to_owned());

        // Fast path: verified host cache hit works even when `exit = none`.
        // Bypass host cache on `DirectHost` so the VPS installs for its own architecture.
        if !planned.is_direct_host()
            && let Some(cache) = self.cache
            && let Some(artifact) = cache.open_verified(&key, &expected).step("read cached harness")?
        {
            let bytes = self.install_from_artifact(id, &planned, harness, target_arch, artifact)?;
            return self.record_installed(id, harness, package.version, bytes, true);
        }

        self.online(id)?;
        let status = self.runtime.status(id).step("read the machine's status")?;
        // Only download directly on the host when the profile's own traffic leaves
        // from the host's address too: a local profile on the system exit with no
        // entry hop.
        let no_entry_hop = self
            .default_entry
            .as_ref()
            .is_some_and(|default| effective_entry_route(&planned, default).is_off());
        let allow_host_download =
            planned.location.is_local() && no_entry_hop && self.exit(id, status)? == PublicExit::System;
        let bytes =
            if allow_host_download && let (Some(cache), Some(downloader)) = (self.cache, self.downloader) {
                let artifact = download_verified(cache, downloader, harness, &key)?;
                self.install_from_artifact(id, &planned, harness, target_arch, artifact)?
            } else {
                self.apply(id, &planned, harness)?
            };
        self.record_installed(id, harness, package.version, bytes, false)
    }

    fn permission_mode(&self, id: &ProfileId, harness: Harness) -> Result<PermissionMode, AppError> {
        Ok(self
            .store
            .harness_permissions(id)
            .step("load harness permissions")?
            .get(harness))
    }

    fn record_installed(
        &self,
        id: &ProfileId,
        harness: Harness,
        version: &'static str,
        bytes: u64,
        from_cache: bool,
    ) -> Result<Installed, AppError> {
        let mode = self.permission_mode(id, harness)?;
        update(self.store, id, |profile| {
            profile.harnesses.insert(harness, version.to_owned());
            Ok(())
        })?;
        record_applied_permission(self.store, id, harness, mode)?;
        Ok(Installed {
            version,
            bytes,
            from_cache,
        })
    }

    fn install_from_artifact(
        &self,
        id: &ProfileId,
        profile: &Profile,
        harness: Harness,
        target_arch: &str,
        artifact: CachedArtifact,
    ) -> Result<u64, AppError> {
        let mode = self.permission_mode(id, harness)?;
        let mut plan = harness.install_plan_for_version_and_arch(
            None,
            harness.credential(&profile.signs_in),
            profile.via(harness),
            mode,
            target_arch,
        )?;
        let install = plan.pop().ok_or_else(|| AppError::Adapter {
            step: "build harness install plan",
            source: "empty install plan".into(),
        })?;
        let env = self.environment(id, profile)?;
        stream_to_guest(self.runtime, id, install, env, artifact)
    }

    /// Keys or a sign-in for `harness`; an installed one is relinked at once (the
    /// machine must run then).
    pub fn set_credential(
        &self,
        id: &ProfileId,
        harness: Harness,
        credential: Credential,
    ) -> Result<(), AppError> {
        let choose = |profile: &mut Profile| {
            match credential {
                Credential::SignIn => profile.signs_in.insert(harness),
                Credential::Key => profile.signs_in.remove(&harness),
            };
        };
        let mut planned = load(self.store, id)?;
        choose(&mut planned);
        if harness.credential(&planned.signs_in) != credential {
            return Err(AppError::OnlySignIn(harness.title()));
        }
        if planned.harnesses.contains_key(&harness) {
            self.relink(id, &planned, harness)?;
        }
        update(self.store, id, |profile| {
            choose(profile);
            Ok(())
        })
        .map(|_| ())
    }

    /// What Claude Code uses: Anthropic (`None`) or an Anthropic-compatible
    /// endpoint of the profile (ADR 0016). An installed one is relinked at once
    /// (the machine must run then).
    pub fn set_claude_code_endpoint(
        &self,
        id: &ProfileId,
        via: Option<EndpointName>,
    ) -> Result<(), AppError> {
        let mut planned = load(self.store, id)?;
        if let Some(name) = &via
            && endpoint_named(&planned.endpoints, name)?.kind != EndpointKind::Anthropic
        {
            return Err(EndpointError::NotAnthropic(name.to_string()).into());
        }
        planned.claude_code_endpoint.clone_from(&via);
        let claude = Harness::ClaudeCode;
        if planned.harnesses.contains_key(&claude) {
            self.relink(id, &planned, claude)?;
        }
        update(self.store, id, |profile| {
            // Removed meanwhile: it uses Anthropic.
            profile.claude_code_endpoint = via.filter(|n| profile.endpoints.iter().any(|e| &e.name == n));
            Ok(())
        })
        .map(|_| ())
    }

    /// Relinks an installed `harness` at its installed version in the running machine.
    pub(crate) fn relink(&self, id: &ProfileId, profile: &Profile, harness: Harness) -> Result<(), AppError> {
        require_running(self.runtime, id)?;
        let mode = self.permission_mode(id, harness)?;
        let installed = profile.harnesses.get(&harness).map(String::as_str);
        self.apply_for_version(id, profile, harness, installed, mode)
            .map(|_| ())
    }

    /// Installs `harness` at the catalog version as `profile` has it.
    fn apply(&self, id: &ProfileId, profile: &Profile, harness: Harness) -> Result<u64, AppError> {
        let mode = self.permission_mode(id, harness)?;
        self.apply_for_version(id, profile, harness, None, mode)
    }

    pub(crate) fn apply_for_version(
        &self,
        id: &ProfileId,
        profile: &Profile,
        harness: Harness,
        installed_version: Option<&str>,
        mode: PermissionMode,
    ) -> Result<u64, AppError> {
        let target_arch = arch::target_arch(self.store, self.images, id, profile);
        let plan = harness.install_plan_for_version_and_arch(
            installed_version,
            harness.credential(&profile.signs_in),
            profile.via(harness),
            mode,
            target_arch,
        )?;
        self.runtime
            .install(id, &plan, &self.environment(id, profile)?)
            .step("install in the machine")
    }

    /// Updates an installed harness to the catalog's version; `None` when it is there already.
    pub fn update(&self, id: &ProfileId, harness: Harness) -> Result<Option<Installed>, AppError> {
        let profile = load(self.store, id)?;
        match profile.harnesses.get(&harness) {
            None => Err(AppError::NotInstalled(harness.title(), id.clone())),
            Some(v) if v == harness.package().version => Ok(None),
            Some(_) => self.install(id, harness).map(Some),
        }
    }

    /// Removes `harness` from the running machine.
    pub fn remove(&self, id: &ProfileId, harness: Harness) -> Result<(), AppError> {
        let mut planned = load(self.store, id)?;
        if !planned.harnesses.contains_key(&harness) {
            return Err(AppError::NotInstalled(harness.title(), id.clone()));
        }
        require_running(self.runtime, id)?;
        planned.harnesses.remove(&harness);
        let ids = harness_removal(harness)?;
        self.runtime
            .uninstall(id, &ids, &self.environment(id, &planned)?)
            .step("remove from the machine")?;
        update(self.store, id, |profile| {
            profile.harnesses.remove(&harness);
            Ok(())
        })
        .map(|_| ())
    }

    /// Every session's variables of the machine, as `profile` has it.
    fn environment(&self, id: &ProfileId, profile: &Profile) -> Result<Vec<EnvVar>, AppError> {
        if profile.is_direct_host() {
            return Ok(direct_host_environment(profile));
        }
        let state = self.store.state(id).step("load machine state")?;
        let image = state.image.ok_or_else(|| AppError::NotRunning(id.clone()))?;
        let image = self.images.get(&image).step("find the machine's image")?;
        Ok(environment(profile, &image))
    }

    /// Checks that a download can leave the machine through a live exit.
    pub fn online(&self, id: &ProfileId) -> Result<(), AppError> {
        let mut status = self.runtime.status(id).step("read the machine's status")?;
        if status.exit_down().is_some() {
            status = self.runtime.check_exit(id).step("check the machine's exit")?;
        }
        if let Some(why) = status.exit_down() {
            return Err(AppError::ExitDown(id.clone(), why.to_owned()));
        }
        if self.exit(id, status)? == PublicExit::None {
            return Err(AppError::NoExit(id.clone()));
        }
        Ok(())
    }

    /// The machine's exit: booted exit while running, else the profile's.
    pub(crate) fn exit(&self, id: &ProfileId, status: RuntimeStatus) -> Result<PublicExit, AppError> {
        match status {
            RuntimeStatus::Running {
                exit: Some(booted), ..
            } => Ok(booted),
            _ => Ok(load(self.store, id)?.exit),
        }
    }
}

/// The machine runs, on a VMM as new as the app.
pub(crate) fn require_running(runtime: &impl MachineRuntime, id: &ProfileId) -> Result<(), AppError> {
    match runtime.status(id).step("read the machine's status")? {
        RuntimeStatus::Running { outdated: true, .. } => Err(AppError::MachineOutdated(id.clone())),
        RuntimeStatus::Running { .. } => Ok(()),
        RuntimeStatus::Stopped { .. } => Err(AppError::NotRunning(id.clone())),
    }
}

#[cfg(test)]
#[path = "harnesses_tests.rs"]
pub(crate) mod tests;
