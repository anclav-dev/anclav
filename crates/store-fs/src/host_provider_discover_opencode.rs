//! Hardened read-only discovery for `OpenCode` v2.2+ `SQLite` (`opencode.db`)
//! and legacy `auth.json` credentials under `~/.local/share/opencode/`.
//!
//! Maps built-in providers directly to [`Provider`], models.dev/env-var
//! providers (such as `nearai` -> `NEARAI_API_KEY`) into profile vault
//! variables, and custom URL-only providers into custom endpoints.

#[path = "host_provider_discover_sqlite.rs"]
mod sqlite;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use anclav_app::{DiscoveredHostConfig, HostConfigDestination, ResolvedHostConfig};
use anclav_domain::{Provider, SecretName};
use serde_json::Value;

#[cfg(test)]
pub(crate) use self::sqlite::sqlite_readonly_uri;

use self::sqlite::{
    CatalogEntry, CredentialRow, extract_credential_key, is_valid_integration_id, query_models_dev_catalog,
    read_opencode_db_credentials,
};
use super::parse::{
    LABEL_MAX_CHARS, infer_kind, literal_api_key, literal_secret_value, sanitize_display, sanitize_url,
};
use super::read_regular_file_bounded;

const SOURCE_OPENCODE_DB: &str = "OpenCode (opencode.db)";
const SOURCE_OPENCODE_AUTH: &str = "OpenCode (auth.json)";

/// Discovers active API-key providers from `share_dir/opencode.db` and `share_dir/auth.json`.
pub(crate) fn discover_opencode_share_dir(share_dir: &Path) -> Vec<ResolvedHostConfig> {
    discover_opencode_paths(&share_dir.join("opencode.db"), Some(&share_dir.join("auth.json")))
}

/// Discovers active API-key providers directly from an explicit `OPENCODE_DB` file.
pub(crate) fn discover_opencode_db_file(db_path: &Path) -> Vec<ResolvedHostConfig> {
    discover_opencode_paths(db_path, None)
}

fn discover_opencode_paths(db_path: &Path, auth_path: Option<&Path>) -> Vec<ResolvedHostConfig> {
    let db_rows = read_opencode_db_credentials(db_path);
    let auth_rows = auth_path
        .and_then(read_regular_file_bounded)
        .map(|raw| parse_auth_json_rows(&raw))
        .unwrap_or_default();

    if db_rows.is_empty() && auth_rows.is_empty() {
        return Vec::new();
    }

    let mut all_ids = Vec::new();
    let mut seen = HashSet::new();
    for row in db_rows.iter().chain(auth_rows.iter()) {
        if is_valid_integration_id(&row.integration_id) && seen.insert(row.integration_id.clone()) {
            all_ids.push(row.integration_id.clone());
        }
    }
    let catalog = query_models_dev_catalog(db_path, &all_ids);

    let mut out = Vec::new();
    let mut emitted_ids = HashSet::new();
    for row in &db_rows {
        if let Some(item) = build_resolved(row, SOURCE_OPENCODE_DB, &catalog)
            && emitted_ids.insert(item.preview.id.clone())
        {
            out.push(item);
        }
    }
    for row in &auth_rows {
        if let Some(item) = build_resolved(row, SOURCE_OPENCODE_AUTH, &catalog)
            && emitted_ids.insert(item.preview.id.clone())
        {
            out.push(item);
        }
    }
    out
}

fn build_resolved(
    row: &CredentialRow,
    source: &str,
    catalog: &BTreeMap<String, CatalogEntry>,
) -> Option<ResolvedHostConfig> {
    let slug = sanitize_display(&row.integration_id, 32);
    if slug.is_empty() {
        return None;
    }
    let entry = catalog.get(&row.integration_id);
    let raw_label = row
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| entry.and_then(|e| e.name.as_deref()))
        .unwrap_or(&row.integration_id);
    let label = sanitize_display(raw_label, LABEL_MAX_CHARS);
    if label.is_empty() {
        return None;
    }
    let models = entry.map(|e| e.models.clone()).unwrap_or_default();
    let sanitized_api = entry.and_then(|e| e.api.as_deref()).and_then(sanitize_url);
    let id = format!("opencode-cred:{slug}");

    // 1. Direct built-in Provider match (by integration_id or catalog env var).
    let builtin = map_builtin_provider(&row.integration_id)
        .or_else(|| entry.and_then(|e| find_builtin_provider_by_env(&e.env)));
    if let Some(provider) = builtin {
        let api_key = literal_api_key(Some(&row.raw_key))?;
        let hints = provider
            .variables()
            .first()
            .map(|v| (*v).to_owned())
            .into_iter()
            .collect();
        return Some(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id,
                source: source.to_owned(),
                harness: "opencode".to_owned(),
                label,
                destination: HostConfigDestination::ProviderKey,
                kind: None,
                base_url: sanitized_api.map(|(s, _)| s),
                models,
                has_api_key: true,
                hints,
            },
            endpoint_name: None,
            provider: Some(provider),
            headers: Vec::new(),
            api_key: Some(api_key),
            secret_vars: Vec::new(),
        });
    }

    // 2. Known env-var provider first, then allowlisted models.dev catalog env var
    //    -> store in profile vault variables so OpenCode uses its native adapter.
    let env_name = known_provider_env(&row.integration_id)
        .and_then(|s| SecretName::try_from(s.to_owned()).ok())
        .or_else(|| entry.and_then(|e| first_non_builtin_secret_name(&e.env)));
    if let Some(secret_name) = env_name {
        return build_secret_var_config(
            id,
            source,
            label,
            sanitized_api.map(|(s, _)| s),
            models,
            secret_name,
            &row.raw_key,
        );
    }

    // 3. Custom provider with explicit API URL -> import as custom endpoint.
    if let Some((url_str, parsed_url)) = sanitized_api {
        let api_key = literal_api_key(Some(&row.raw_key))?;
        let kind = infer_kind(&parsed_url, &row.integration_id);
        return Some(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id,
                source: source.to_owned(),
                harness: "opencode".to_owned(),
                label,
                destination: HostConfigDestination::OwnModel,
                kind: Some(kind),
                base_url: Some(url_str),
                models,
                has_api_key: true,
                hints: Vec::new(),
            },
            endpoint_name: Some(slug),
            provider: None,
            headers: Vec::new(),
            api_key: Some(api_key),
            secret_vars: Vec::new(),
        });
    }

    // 4. Fallback: derive `<UPPER_ID>_API_KEY` secret variable.
    let derived = derive_env_var_name(&row.integration_id)?;
    build_secret_var_config(id, source, label, None, models, derived, &row.raw_key)
}

fn build_secret_var_config(
    id: String,
    source: &str,
    label: String,
    base_url: Option<String>,
    models: Vec<String>,
    secret_name: SecretName,
    raw_key: &str,
) -> Option<ResolvedHostConfig> {
    let secret_val = literal_secret_value(raw_key)?;
    let hint_name = secret_name.as_str().to_owned();
    Some(ResolvedHostConfig {
        preview: DiscoveredHostConfig {
            id,
            source: source.to_owned(),
            harness: "opencode".to_owned(),
            label,
            destination: HostConfigDestination::SecretVariable,
            kind: None,
            base_url,
            models,
            has_api_key: true,
            hints: vec![hint_name],
        },
        endpoint_name: None,
        provider: None,
        headers: Vec::new(),
        api_key: None,
        secret_vars: vec![(secret_name, secret_val)],
    })
}

fn parse_auth_json_rows(raw: &str) -> Vec<CredentialRow> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (provider_id, val) in root {
        if !is_valid_integration_id(&provider_id) {
            continue;
        }
        let Some(raw_key) = extract_credential_key(&val) else {
            continue;
        };
        out.push(CredentialRow {
            integration_id: provider_id,
            label: None,
            raw_key,
        });
    }
    out
}

pub(super) fn map_builtin_provider(integration_id: &str) -> Option<Provider> {
    match integration_id.to_ascii_lowercase().as_str() {
        "anthropic" => Some(Provider::Anthropic),
        "openai" => Some(Provider::OpenAi),
        "google" | "gemini" => Some(Provider::Google),
        "xai" => Some(Provider::Xai),
        "moonshot" | "moonshotai" => Some(Provider::Moonshot),
        "openrouter" => Some(Provider::OpenRouter),
        "github" | "github-copilot" => Some(Provider::GitHub),
        _ => None,
    }
}

fn find_builtin_provider_by_env(env: &[String]) -> Option<Provider> {
    for var in env {
        if let Some(p) = Provider::ALL
            .into_iter()
            .find(|p| p.variables().contains(&var.as_str()))
        {
            return Some(p);
        }
    }
    None
}

const CREDENTIAL_ENV_SUFFIXES: &[&str] = &[
    "_API_KEY",
    "_API_TOKEN",
    "_ACCESS_TOKEN",
    "_AUTH_TOKEN",
    "_TOKEN",
    "_SECRET_KEY",
    "_KEY",
];

const DANGEROUS_ENV_PREFIXES: &[&str] = &[
    "OPENCODE_",
    "CLAUDE_",
    "CODEX_",
    "NODE_",
    "PYTHON",
    "RUBY",
    "PERL",
    "JAVA_",
    "GIT_",
    "HTTP_",
    "HTTPS_",
    "PROXY",
    "SSL_",
    "TLS_",
    "CURL_",
    "GPG_",
    "ZDOT",
    "LD_",
    "DYLD_",
];

/// Returns `true` only for credential-shaped env var names that do not carry
/// runtime, harness, toolchain, or proxy control prefixes.
pub(crate) fn is_safe_api_key_env_var(name: &str) -> bool {
    if DANGEROUS_ENV_PREFIXES.iter().any(|p| name.starts_with(p)) {
        return false;
    }
    CREDENTIAL_ENV_SUFFIXES.iter().any(|s| name.ends_with(s))
}

fn first_non_builtin_secret_name(env: &[String]) -> Option<SecretName> {
    for var in env {
        if !is_safe_api_key_env_var(var) {
            continue;
        }
        let taken = Provider::ALL
            .iter()
            .any(|p| p.variables().contains(&var.as_str()));
        if taken {
            continue;
        }
        if let Ok(sn) = SecretName::try_from(var.clone()) {
            return Some(sn);
        }
    }
    None
}

pub(super) fn known_provider_env(integration_id: &str) -> Option<&'static str> {
    match integration_id.to_ascii_lowercase().as_str() {
        "nearai" | "near-ai" | "near_ai" | "near-cloud" => Some("NEARAI_API_KEY"),
        "deepseek" => Some("DEEPSEEK_API_KEY"),
        "groq" => Some("GROQ_API_KEY"),
        "mistral" => Some("MISTRAL_API_KEY"),
        "perplexity" => Some("PERPLEXITY_API_KEY"),
        "cohere" => Some("COHERE_API_KEY"),
        "together" | "togetherai" => Some("TOGETHER_API_KEY"),
        "fireworks" | "fireworks-ai" => Some("FIREWORKS_API_KEY"),
        "cerebras" => Some("CEREBRAS_API_KEY"),
        "deepinfra" => Some("DEEPINFRA_API_KEY"),
        "huggingface" => Some("HF_TOKEN"),
        "siliconflow" => Some("SILICONFLOW_API_KEY"),
        "minimax" => Some("MINIMAX_API_KEY"),
        "venice" => Some("VENICE_API_KEY"),
        "chutes" => Some("CHUTES_API_KEY"),
        "nebius" => Some("NEBIUS_API_KEY"),
        "novita" => Some("NOVITA_API_KEY"),
        "baseten" => Some("BASETEN_API_KEY"),
        "nvidia" => Some("NVIDIA_API_KEY"),
        "zhipuai" | "zai" => Some("ZHIPU_API_KEY"),
        "dashscope" | "alibaba" => Some("DASHSCOPE_API_KEY"),
        "replicate" => Some("REPLICATE_API_TOKEN"),
        "inception" => Some("INCEPTION_API_KEY"),
        _ => None,
    }
}

pub(super) fn canonical_provider_host(integration_id: &str) -> Option<&'static str> {
    match integration_id.to_ascii_lowercase().as_str() {
        "nearai" | "near-ai" | "near_ai" | "near-cloud" => Some("cloud-api.near.ai"),
        "openrouter" => Some("openrouter.ai"),
        "openai" => Some("api.openai.com"),
        "anthropic" => Some("api.anthropic.com"),
        "google" | "gemini" => Some("generativelanguage.googleapis.com"),
        "deepseek" => Some("api.deepseek.com"),
        "groq" => Some("api.groq.com"),
        "mistral" => Some("api.mistral.ai"),
        "xai" => Some("api.x.ai"),
        "together" | "togetherai" => Some("api.together.xyz"),
        "fireworks" | "fireworks-ai" => Some("api.fireworks.ai"),
        "perplexity" => Some("api.perplexity.ai"),
        _ => None,
    }
}

pub(super) fn derive_env_var_name(integration_id: &str) -> Option<SecretName> {
    let mut upper = String::new();
    for ch in integration_id.chars() {
        if ch.is_ascii_alphanumeric() {
            upper.push(ch.to_ascii_uppercase());
        } else if !upper.is_empty() && !upper.ends_with('_') {
            upper.push('_');
        }
    }
    let stem = upper.trim_matches('_');
    if stem.is_empty() {
        return None;
    }
    let candidate = format!("{stem}_API_KEY");
    if !is_safe_api_key_env_var(&candidate) {
        return None;
    }
    let taken = Provider::ALL
        .iter()
        .any(|p| p.variables().contains(&candidate.as_str()));
    if taken {
        return None;
    }
    SecretName::try_from(candidate).ok()
}
