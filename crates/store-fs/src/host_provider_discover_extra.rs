//! Read-only host config parsers for `GitHub` Copilot CLI, Cursor agent, and
//! Antigravity CLI.
//!
//! Strictly reads allowlisted JSON / `JSONC` config files via bounded `O_NOFOLLOW`
//! I/O. Never reads process environment variables for tokens, never touches
//! Cursor `SQLite` databases, and never copies `OAuth` / subscription login files.

use std::path::{Path, PathBuf};

use anclav_app::{DiscoveredHostConfig, HostConfigDestination, ResolvedHostConfig};
use anclav_domain::{ModelId, Provider, SecretName, SecretValue};
use serde_json::{Map, Value};

use super::parse::{infer_kind, literal_api_key, sanitize_url};
use super::{HostDiscoverEnv, push_unique_path, read_regular_file_bounded};

const SOURCE_COPILOT: &str = "~/.copilot/config.json";
const SOURCE_CURSOR: &str = "cli-config.json";
const SOURCE_ANTIGRAVITY_CLI: &str = "~/.gemini/antigravity-cli/settings.json";
const SOURCE_GEMINI_SETTINGS: &str = "~/.gemini/settings.json";

/// Discovers local host configs for Copilot CLI, Cursor agent, and Antigravity CLI.
pub(crate) fn discover_extra_harnesses(user_home: &Path, env: &HostDiscoverEnv) -> Vec<ResolvedHostConfig> {
    let mut out = Vec::new();

    for path in copilot_config_paths(user_home, env) {
        if let Some(text) = read_regular_file_bounded(&path) {
            out.extend(parse_copilot(&text));
        }
    }

    for path in cursor_config_paths(user_home, env) {
        if let Some(text) = read_regular_file_bounded(&path) {
            out.extend(parse_cursor(&text));
        }
    }

    let antigravity_paths = [
        (
            user_home.join(".gemini/antigravity-cli/settings.json"),
            SOURCE_ANTIGRAVITY_CLI,
        ),
        (user_home.join(".gemini/settings.json"), SOURCE_GEMINI_SETTINGS),
    ];
    for (path, source) in antigravity_paths {
        if let Some(text) = read_regular_file_bounded(&path) {
            out.extend(parse_antigravity(&text, source));
        }
    }

    out
}

fn copilot_config_paths(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = &env.copilot_home {
        push_unique_path(&mut paths, dir.join("config.json"));
    }
    if let Some(xdg) = &env.xdg_config_home {
        push_unique_path(&mut paths, xdg.join("copilot/config.json"));
    }
    push_unique_path(&mut paths, user_home.join(".copilot/config.json"));
    push_unique_path(&mut paths, user_home.join(".config/copilot/config.json"));
    paths
}

fn cursor_config_paths(user_home: &Path, env: &HostDiscoverEnv) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = &env.cursor_config_dir {
        push_unique_path(&mut paths, dir.join("cli-config.json"));
    }
    if let Some(xdg) = &env.xdg_config_home {
        push_unique_path(&mut paths, xdg.join("cursor/cli-config.json"));
    }
    push_unique_path(&mut paths, user_home.join(".cursor/cli-config.json"));
    push_unique_path(&mut paths, user_home.join(".config/cursor/cli-config.json"));
    paths
}

/// Parses `GitHub` Copilot CLI `config.json` (`JSONC`-safe) for a literal token.
pub(crate) fn parse_copilot(raw: &str) -> Vec<ResolvedHostConfig> {
    let Some(Value::Object(root)) = anclav_domain::from_jsonc::<Value>(raw) else {
        return Vec::new();
    };
    let auth_kind = root
        .get("type")
        .or_else(|| root.get("auth_type"))
        .and_then(Value::as_str);
    if auth_kind.is_some_and(|k| k.eq_ignore_ascii_case("oauth")) {
        return Vec::new();
    }
    let raw_token = root
        .get("github_token")
        .or_else(|| root.get("token"))
        .or_else(|| root.get("copilot_token"))
        .and_then(Value::as_str);
    let Some(api_key) = literal_api_key(raw_token) else {
        return Vec::new();
    };
    vec![ResolvedHostConfig {
        preview: DiscoveredHostConfig {
            id: "copilot:github".to_owned(),
            source: SOURCE_COPILOT.to_owned(),
            harness: "copilot".to_owned(),
            label: "GitHub Copilot".to_owned(),
            destination: HostConfigDestination::ProviderKey,
            kind: None,
            base_url: None,
            models: Vec::new(),
            has_api_key: true,
            hints: vec!["COPILOT_GITHUB_TOKEN".to_owned()],
        },
        endpoint_name: None,
        provider: Some(Provider::GitHub),
        headers: Vec::new(),
        api_key: Some(api_key),
        secret_vars: Vec::new(),
    }]
}

/// Parses Cursor agent `cli-config.json` (`JSONC`-safe) for a literal API key
/// and/or custom `OpenAI`-compatible base URL. Never reads Cursor `SQLite`.
pub(crate) fn parse_cursor(raw: &str) -> Vec<ResolvedHostConfig> {
    let Some(Value::Object(root)) = anclav_domain::from_jsonc::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let raw_key = root
        .get("apiKey")
        .or_else(|| root.get("api_key"))
        .and_then(Value::as_str);
    if let Some(api_key) = literal_api_key(raw_key)
        && let Ok(var_name) = SecretName::try_from("CURSOR_API_KEY".to_owned())
    {
        out.push(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "cursor:api-key".to_owned(),
                source: SOURCE_CURSOR.to_owned(),
                harness: "cursor".to_owned(),
                label: "Cursor API key".to_owned(),
                destination: HostConfigDestination::SecretVariable,
                kind: None,
                base_url: None,
                models: Vec::new(),
                has_api_key: true,
                hints: vec!["CURSOR_API_KEY".to_owned()],
            },
            endpoint_name: None,
            provider: None,
            headers: Vec::new(),
            api_key: None,
            secret_vars: vec![(var_name, SecretValue::from(api_key))],
        });
    }
    let raw_url = root
        .get("baseUrl")
        .or_else(|| root.get("baseURL"))
        .or_else(|| root.get("openaiBaseUrl"))
        .or_else(|| root.get("openaiBaseURL"))
        .and_then(Value::as_str);
    if let Some((url_str, parsed_url)) = raw_url.and_then(sanitize_url) {
        let custom_key = literal_api_key(
            root.get("openaiApiKey")
                .or_else(|| root.get("openai_api_key"))
                .and_then(Value::as_str),
        );
        let models = cursor_model(&root).into_iter().collect();
        out.push(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "cursor:custom-endpoint".to_owned(),
                source: SOURCE_CURSOR.to_owned(),
                harness: "cursor".to_owned(),
                label: "Cursor custom endpoint".to_owned(),
                destination: HostConfigDestination::OwnModel,
                kind: Some(infer_kind(&parsed_url, "openai")),
                base_url: Some(url_str),
                models,
                has_api_key: custom_key.is_some(),
                hints: Vec::new(),
            },
            endpoint_name: Some("cursor-custom".to_owned()),
            provider: None,
            headers: Vec::new(),
            api_key: custom_key,
            secret_vars: Vec::new(),
        });
    }
    out
}

fn cursor_model(root: &Map<String, Value>) -> Option<String> {
    let raw = match root.get("model")? {
        Value::String(s) => s.as_str(),
        Value::Object(obj) => obj
            .get("modelId")
            .or_else(|| obj.get("id"))
            .and_then(Value::as_str)?,
        _ => return None,
    };
    ModelId::try_from(raw.trim().to_owned())
        .ok()
        .map(|m| m.as_str().to_owned())
}

/// Parses Antigravity CLI / Gemini `settings.json` (`JSONC`-safe) for a literal
/// Google Gemini API key. Never touches `OAuth` credential files.
pub(crate) fn parse_antigravity(raw: &str, source: &str) -> Vec<ResolvedHostConfig> {
    let Some(Value::Object(root)) = anclav_domain::from_jsonc::<Value>(raw) else {
        return Vec::new();
    };
    let env = root.get("env").and_then(Value::as_object);
    let raw_key = root
        .get("GEMINI_API_KEY")
        .or_else(|| root.get("GOOGLE_API_KEY"))
        .or_else(|| root.get("apiKey"))
        .or_else(|| root.get("api_key"))
        .or_else(|| env.and_then(|e| e.get("GEMINI_API_KEY")))
        .or_else(|| env.and_then(|e| e.get("GOOGLE_API_KEY")))
        .and_then(Value::as_str);
    let Some(api_key) = literal_api_key(raw_key) else {
        return Vec::new();
    };
    let models = root
        .get("model")
        .and_then(Value::as_str)
        .and_then(|m| ModelId::try_from(m.trim().to_owned()).ok())
        .map(|m| vec![m.as_str().to_owned()])
        .unwrap_or_default();
    vec![ResolvedHostConfig {
        preview: DiscoveredHostConfig {
            id: "antigravity:google".to_owned(),
            source: source.to_owned(),
            harness: "antigravity".to_owned(),
            label: "Google Gemini".to_owned(),
            destination: HostConfigDestination::ProviderKey,
            kind: None,
            base_url: None,
            models,
            has_api_key: true,
            hints: vec!["GEMINI_API_KEY".to_owned()],
        },
        endpoint_name: None,
        provider: Some(Provider::Google),
        headers: Vec::new(),
        api_key: Some(api_key),
        secret_vars: Vec::new(),
    }]
}

#[cfg(feature = "fuzzing")]
pub(crate) fn parse_antigravity_default(raw: &str) -> Vec<ResolvedHostConfig> {
    parse_antigravity(raw, SOURCE_GEMINI_SETTINGS)
}
