//! Strictly opt-in discovery and 1-click import of local host provider/endpoint
//! configurations (`OpenCode`, Claude, Codex, Kimi) into ONE chosen profile's vault.
//!
//! Raw API keys and secret env values NEVER cross IPC: [`preview_host_configs`]
//! returns only redacted [`DiscoveredHostConfig`] previews, and
//! [`import_host_configs`] re-reads selected entries on the backend directly into
//! the target profile's `EndpointService` / `ProviderService` (`vault.enc`).

use std::collections::BTreeSet;
use std::fmt;

use anclav_domain::{
    ApiKey, Endpoint, EndpointHeader, EndpointKind, EndpointName, EndpointUrl, ModelId, ProfileId, Provider,
    SecretName, SecretValue,
};

use crate::endpoints::EndpointService;
use crate::error::{AppError, StepExt};
use crate::ports::{ImageCatalog, MachineRuntime, PortResult, ProfileStore, SecretVault};
use crate::providers::ProviderService;

/// Where an imported host config lands inside the chosen profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostConfigDestination {
    ProviderKey,
    OwnModel,
    SecretVariable,
}

impl HostConfigDestination {
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::ProviderKey => "provider-key",
            Self::OwnModel => "own-model",
            Self::SecretVariable => "secret-variable",
        }
    }
}

/// Redacted preview of a custom provider/endpoint discovered on this computer.
/// Never carries raw API keys or secret variable values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredHostConfig {
    /// Stable selection key within a scan (`"<source>:<slug>"`).
    pub id: String,
    /// Source tool name: `"opencode"`, `"claude"`, `"codex"`, `"kimi"`.
    pub source: String,
    /// Target harness id: `"opencode"`, `"claude-code"`, `"codex"`, `"kimi"`.
    pub harness: String,
    /// Sanitized display label (`BiDi` and control characters stripped).
    pub label: String,
    /// Where this item is written when imported (`Provider key`, `Own model`, or `Secret variable`).
    pub destination: HostConfigDestination,
    /// Inferred endpoint kind when a valid base URL is present.
    pub kind: Option<EndpointKind>,
    /// Sanitized base URL (any embedded userinfo stripped), if present.
    pub base_url: Option<String>,
    /// Sanitized model IDs discovered for this provider.
    pub models: Vec<String>,
    /// Whether an API key or auth token was present in the source file (never the key).
    pub has_api_key: bool,
    /// Non-secret tags describing extra config (e.g., `"Bedrock"`, `"Vertex"`, `"Custom headers"`).
    pub hints: Vec<String>,
}

/// Backend-only resolved configuration entry. Never serialized to IPC.
#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedHostConfig {
    pub preview: DiscoveredHostConfig,
    /// Candidate endpoint name stem (sanitized before constructing [`EndpointName`]).
    pub endpoint_name: Option<String>,
    /// Validated custom HTTP headers for the endpoint.
    pub headers: Vec<EndpointHeader>,
    /// Built-in provider target when the config maps directly to a known [`Provider`].
    pub provider: Option<Provider>,
    /// API key read from the local config file (never leaves backend).
    pub api_key: Option<ApiKey>,
    /// Additional config/secret env variables to store in the chosen profile's vault.
    pub secret_vars: Vec<(SecretName, SecretValue)>,
}

impl fmt::Debug for ResolvedHostConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let var_names: Vec<&str> = self.secret_vars.iter().map(|(n, _)| n.as_str()).collect();
        f.debug_struct("ResolvedHostConfig")
            .field("preview", &self.preview)
            .field("endpoint_name", &self.endpoint_name)
            .field("provider", &self.provider)
            .field("headers_count", &self.headers.len())
            .field("has_api_key", &self.api_key.is_some())
            .field("secret_vars", &var_names)
            .finish()
    }
}

/// Result of importing selected host configs into a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportHostConfigsOutcome {
    pub imported: usize,
    pub skipped: usize,
}

/// Port for opt-in read-only discovery of local provider/endpoint configs on this computer.
pub trait HostProviderDiscoverer {
    fn discover(&self) -> PortResult<Vec<ResolvedHostConfig>>;
}

/// Scans this computer read-only and returns strictly redacted previews (no secrets).
pub fn preview_host_configs(
    discoverer: &impl HostProviderDiscoverer,
) -> Result<Vec<DiscoveredHostConfig>, AppError> {
    let resolved = discoverer
        .discover()
        .step("discover provider configurations on this computer")?;
    Ok(resolved.into_iter().map(|r| r.preview).collect())
}

/// Re-scans locally on the backend and copies ONLY the user-selected entries into
/// `profile_id`'s vault/endpoints. Raw keys never cross IPC.
pub fn import_host_configs<S: ProfileStore, I: ImageCatalog, R: MachineRuntime, V: SecretVault>(
    endpoints: &EndpointService<'_, S, I, R, V>,
    providers: &ProviderService<'_, S, R, V>,
    discoverer: &impl HostProviderDiscoverer,
    profile_id: &ProfileId,
    selected_ids: &[String],
) -> Result<ImportHostConfigsOutcome, AppError> {
    let wanted: BTreeSet<&str> = selected_ids.iter().map(String::as_str).collect();
    if wanted.is_empty() {
        return Ok(ImportHostConfigsOutcome {
            imported: 0,
            skipped: 0,
        });
    }
    let resolved = discoverer
        .discover()
        .step("discover provider configurations on this computer")?;
    let mut existing_names: BTreeSet<String> = endpoints
        .list(profile_id)?
        .endpoints
        .into_iter()
        .map(|e| e.endpoint.name.to_string())
        .collect();
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for item in resolved {
        if !wanted.contains(item.preview.id.as_str()) {
            continue;
        }
        let mut did_any = false;
        if let (Some(provider), Some(api_key)) = (item.provider, item.api_key.clone()) {
            providers.set(profile_id, provider, api_key)?;
            did_any = true;
        }
        if let Some(ep) = build_endpoint(&item, &existing_names) {
            let name_str = ep.name.to_string();
            match endpoints.add(profile_id, ep, item.api_key.clone()) {
                Ok(_) => {
                    existing_names.insert(name_str);
                    did_any = true;
                }
                Err(AppError::Endpoint(_)) => {}
                Err(e) => return Err(e),
            }
        }
        for (var_name, var_val) in item.secret_vars {
            match providers.set_variable(profile_id, var_name, var_val) {
                Ok(_) => did_any = true,
                Err(AppError::Variable(_)) => {}
                Err(e) => return Err(e),
            }
        }
        if did_any {
            imported += 1;
        } else {
            skipped += 1;
        }
    }
    Ok(ImportHostConfigsOutcome { imported, skipped })
}

fn build_endpoint(item: &ResolvedHostConfig, existing: &BTreeSet<String>) -> Option<Endpoint> {
    let kind = item.preview.kind?;
    let raw_url = item.preview.base_url.as_ref()?;
    let url = EndpointUrl::try_from(raw_url.clone()).ok()?;
    let stem = item.endpoint_name.as_deref().unwrap_or(&item.preview.label);
    let name = unique_endpoint_name(stem, existing)?;
    let models: Vec<ModelId> = item
        .preview
        .models
        .iter()
        .filter_map(|m| ModelId::try_from(m.clone()).ok())
        .collect();
    let ep = Endpoint::new(name, kind, url, models).ok()?;
    ep.with_headers(item.headers.clone()).ok()
}

/// Derives a valid, non-reserved, non-colliding [`EndpointName`] from `raw`.
pub fn unique_endpoint_name(raw: &str, existing: &BTreeSet<String>) -> Option<EndpointName> {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            slug.push(lower);
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let slug = slug.trim_matches('-').to_owned();
    let base = if slug.is_empty() || !slug.starts_with(|c: char| c.is_ascii_lowercase()) {
        format!("custom-{slug}").trim_end_matches('-').to_owned()
    } else {
        slug
    };
    let try_make = |candidate: String| -> Option<EndpointName> {
        if existing.contains(&candidate) {
            return None;
        }
        EndpointName::try_from(candidate).ok()
    };
    let capped: String = base.chars().take(32).collect();
    if let Some(name) = try_make(capped.clone()) {
        return Some(name);
    }
    // Reserved provider/codex id or collision: try `<stem>-custom`, then `<stem>-2..=32`.
    let custom_stem: String = base.chars().take(25).collect();
    if let Some(name) = try_make(format!("{custom_stem}-custom")) {
        return Some(name);
    }
    let num_stem: String = base.chars().take(28).collect();
    for n in 2..=32 {
        if let Some(name) = try_make(format!("{num_stem}-{n}")) {
            return Some(name);
        }
    }
    None
}

#[cfg(test)]
#[path = "host_provider_discover_tests.rs"]
mod tests;
