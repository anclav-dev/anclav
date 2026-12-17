//! The person's own model endpoints of a profile (ADR 0016): kept in the profile,
//! their keys in the vault; a running machine's harnesses get a change at once,
//! the others at the next start. Their model lists are fetched by the machine.

use anclav_domain::{
    ApiKey, BlockedBy, Endpoint, EndpointError, EndpointName, Harness, ModelId, ModelsAsk, Profile,
    ProfileId, Reach, add_endpoint, endpoint_named,
};

use crate::error::{AppError, StepExt};
use crate::harnesses::{HarnessService, require_running};
use crate::ports::{ImageCatalog, MachineRuntime, ProfileStore, SecretVault};
use crate::providers::{Applied, change_secrets};
use crate::stored::{kept, load};

#[derive(Debug)]
pub struct EndpointService<'a, S, I, R, V> {
    pub store: &'a S,
    /// Claude Code's launcher is relinked with the endpoint it uses.
    pub images: &'a I,
    pub runtime: &'a R,
    pub vault: &'a V,
}

/// An endpoint as the profile has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointView {
    pub endpoint: Endpoint,
    pub has_key: bool,
    /// What refuses its host: nothing would reach it.
    pub blocked: Option<BlockedBy>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointsView {
    pub endpoints: Vec<EndpointView>,
    /// The endpoint Claude Code uses in place of Anthropic.
    pub claude_code: Option<EndpointName>,
}

impl<S: ProfileStore, I: ImageCatalog, R: MachineRuntime, V: SecretVault> EndpointService<'_, S, I, R, V> {
    pub fn list(&self, id: &ProfileId) -> Result<EndpointsView, AppError> {
        let profile = load(self.store, id)?;
        let endpoints = profile
            .endpoints
            .iter()
            .map(|e| EndpointView {
                endpoint: e.clone(),
                has_key: profile.endpoint_keys.contains(&e.name),
                blocked: (e.url.reach() == Reach::Internet)
                    .then(|| profile.presets.blocking_for(profile.agents_enabled, e.url.host()))
                    .flatten(),
            })
            .collect();
        Ok(EndpointsView {
            endpoints,
            claude_code: profile.claude_code_endpoint,
        })
    }

    /// Adds `endpoint` with its key, if it has one.
    pub fn add(&self, id: &ProfileId, endpoint: Endpoint, key: Option<ApiKey>) -> Result<Applied, AppError> {
        self.change(id, |profile, kept| {
            let name = endpoint.name.clone();
            profile.endpoints = add_endpoint(&profile.endpoints, endpoint)?;
            if let Some(key) = key {
                kept.endpoints.insert(name, key);
            }
            Ok(())
        })
    }

    /// Removes an endpoint and its key; not the one Claude Code uses.
    pub fn remove(&self, id: &ProfileId, name: &EndpointName) -> Result<Applied, AppError> {
        self.change(id, |profile, kept| {
            endpoint_named(&profile.endpoints, name)?;
            if profile.claude_code_endpoint.as_ref() == Some(name) {
                return Err(AppError::EndpointInUse(name.to_string()));
            }
            profile.endpoints.retain(|e| &e.name != name);
            kept.endpoints.remove(name);
            Ok(())
        })
    }

    /// Keeps `key` for the endpoint (`None`: forgets it).
    pub fn set_key(
        &self,
        id: &ProfileId,
        name: &EndpointName,
        key: Option<ApiKey>,
    ) -> Result<Applied, AppError> {
        self.change(id, |profile, kept| {
            endpoint_named(&profile.endpoints, name)?;
            match key {
                Some(k) => kept.endpoints.insert(name.clone(), k),
                None => kept.endpoints.remove(name),
            };
            Ok(())
        })
    }

    /// Replaces the endpoint's models. Claude Code's launcher names the first, so
    /// for the endpoint an installed Claude Code uses the machine must run.
    pub fn set_models(
        &self,
        id: &ProfileId,
        name: &EndpointName,
        models: &[ModelId],
    ) -> Result<Applied, AppError> {
        let set = |profile: &mut Profile| -> Result<(), AppError> {
            let at = profile
                .endpoints
                .iter()
                .position(|e| &e.name == name)
                .ok_or_else(|| EndpointError::Unknown(name.to_string()))?;
            Ok(profile.endpoints[at].set_models(models.to_vec())?)
        };
        let mut planned = load(self.store, id)?;
        set(&mut planned)?;
        let claude = Harness::ClaudeCode;
        if planned.claude_code_endpoint.as_ref() == Some(name) && planned.harnesses.contains_key(&claude) {
            self.harnesses().relink(id, &planned, claude)?;
        }
        self.change(id, |profile, _| set(profile))
    }

    /// The model list of `endpoint` (not kept yet, from the dialog adding it),
    /// fetched by the running machine through its own network.
    pub fn fetch(
        &self,
        id: &ProfileId,
        endpoint: Endpoint,
        key: Option<ApiKey>,
    ) -> Result<Vec<ModelId>, AppError> {
        require_running(self.runtime, id)?;
        if endpoint.url.reach() == Reach::Internet {
            self.harnesses().online(id)?;
        }
        self.runtime
            .list_models(id, &ModelsAsk { endpoint, key })
            .step("fetch the model list")
    }

    /// The model list of a kept endpoint, with its kept key.
    pub fn fetch_kept(&self, id: &ProfileId, name: &EndpointName) -> Result<Vec<ModelId>, AppError> {
        let profile = load(self.store, id)?;
        let endpoint = endpoint_named(&profile.endpoints, name)?.clone();
        let key = kept(self.vault, &profile)?.endpoints.remove(name);
        self.fetch(id, endpoint, key)
    }

    fn change(
        &self,
        id: &ProfileId,
        edit: impl FnOnce(&mut Profile, &mut anclav_domain::ProfileSecrets) -> Result<(), AppError>,
    ) -> Result<Applied, AppError> {
        change_secrets(self.store, self.runtime, self.vault, id, edit).map(|(_, applied)| applied)
    }

    fn harnesses(&self) -> HarnessService<'_, S, I, R> {
        HarnessService {
            store: self.store,
            images: self.images,
            runtime: self.runtime,
            cache: None,
            downloader: None,
            default_entry: None,
        }
    }
}

#[cfg(test)]
#[path = "endpoints_tests.rs"]
mod tests;
