//! Parsers for TOML-based local host provider configs (Codex and Kimi).

use std::collections::BTreeMap;

use anclav_app::{DiscoveredHostConfig, HostConfigDestination, ResolvedHostConfig};
use anclav_domain::{ModelId, Provider};
use serde_json::Value;

use super::parse::{LABEL_MAX_CHARS, infer_kind, literal_api_key, sanitize_display, sanitize_url};

/// Parses Codex `~/.codex/config.toml` (`[model_providers.<name>]`).
pub(crate) fn parse_codex(raw: &str) -> Vec<ResolvedHostConfig> {
    let tables = parse_toml_tables(raw);
    let top = tables.get("");
    let default_model = top
        .and_then(|t| t.get("model"))
        .and_then(|m| ModelId::try_from(m.clone()).ok())
        .map(|m| m.as_str().to_owned());
    let active_provider = top.and_then(|t| t.get("model_provider")).map(String::as_str);
    let mut out = Vec::new();
    for (section, fields) in &tables {
        let Some(name_key) = section.strip_prefix("model_providers.") else {
            continue;
        };
        let Some((url_str, parsed_url)) = fields.get("base_url").and_then(|u| sanitize_url(u)) else {
            continue;
        };
        let label = sanitize_display(
            fields.get("name").map_or(name_key, String::as_str),
            LABEL_MAX_CHARS,
        );
        let slug = sanitize_display(name_key, 32);
        if label.is_empty() || slug.is_empty() {
            continue;
        }
        let api_key = literal_api_key(
            fields
                .get("experimental_bearer_token")
                .or_else(|| fields.get("api_key"))
                .map(String::as_str),
        );
        let has_api_key = api_key.is_some();
        let models = if active_provider == Some(name_key) {
            default_model.iter().cloned().collect()
        } else {
            Vec::new()
        };
        out.push(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: format!("codex:{slug}"),
                source: "codex".to_owned(),
                harness: "codex".to_owned(),
                label,
                destination: HostConfigDestination::OwnModel,
                kind: Some(infer_kind(&parsed_url, name_key)),
                base_url: Some(url_str),
                models,
                has_api_key,
                hints: Vec::new(),
            },
            endpoint_name: Some(slug),
            provider: None,
            headers: Vec::new(),
            api_key,
            secret_vars: Vec::new(),
        });
    }
    out
}

/// Parses Codex `~/.codex/auth.json` for a literal `OPENAI_API_KEY`.
pub(crate) fn parse_codex_auth(raw: &str) -> Vec<ResolvedHostConfig> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let raw_key = root
        .get("OPENAI_API_KEY")
        .or_else(|| root.get("openai_api_key"))
        .or_else(|| root.get("api_key"))
        .and_then(Value::as_str);
    let Some(api_key) = literal_api_key(raw_key) else {
        return Vec::new();
    };
    vec![ResolvedHostConfig {
        preview: DiscoveredHostConfig {
            id: "codex:openai".to_owned(),
            source: "codex".to_owned(),
            harness: "codex".to_owned(),
            label: "OpenAI".to_owned(),
            destination: HostConfigDestination::ProviderKey,
            kind: None,
            base_url: None,
            models: Vec::new(),
            has_api_key: true,
            hints: vec!["OPENAI_API_KEY".to_owned()],
        },
        endpoint_name: None,
        provider: Some(Provider::OpenAi),
        headers: Vec::new(),
        api_key: Some(api_key),
        secret_vars: Vec::new(),
    }]
}

/// Parses Kimi `~/.kimi/config.toml` and `~/.kimi-code/config.toml`.
pub(crate) fn parse_kimi(raw: &str) -> Vec<ResolvedHostConfig> {
    let tables = parse_toml_tables(raw);
    let mut out = Vec::new();
    for (section, fields) in &tables {
        let Some(name_key) = section.strip_prefix("providers.") else {
            continue;
        };
        let Some((url_str, parsed_url)) = fields.get("base_url").and_then(|u| sanitize_url(u)) else {
            continue;
        };
        let kind_hint = fields.get("type").map_or(name_key, String::as_str);
        let label = sanitize_display(name_key, LABEL_MAX_CHARS);
        let slug = sanitize_display(name_key, 32);
        if label.is_empty() || slug.is_empty() {
            continue;
        }
        let api_key = literal_api_key(fields.get("api_key").map(String::as_str));
        let has_api_key = api_key.is_some();
        let models = fields
            .get("model")
            .and_then(|m| ModelId::try_from(m.clone()).ok())
            .map(|m| vec![m.as_str().to_owned()])
            .unwrap_or_default();
        out.push(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: format!("kimi:{slug}"),
                source: "kimi".to_owned(),
                harness: "kimi".to_owned(),
                label,
                destination: HostConfigDestination::OwnModel,
                kind: Some(infer_kind(&parsed_url, kind_hint)),
                base_url: Some(url_str),
                models,
                has_api_key,
                hints: Vec::new(),
            },
            endpoint_name: Some(slug),
            provider: None,
            headers: Vec::new(),
            api_key,
            secret_vars: Vec::new(),
        });
    }
    if out.is_empty()
        && let Some(top) = tables.get("")
        && let Some((url_str, parsed_url)) = top.get("base_url").and_then(|u| sanitize_url(u))
    {
        let api_key = literal_api_key(top.get("api_key").map(String::as_str));
        let has_api_key = api_key.is_some();
        let models = top
            .get("model")
            .and_then(|m| ModelId::try_from(m.clone()).ok())
            .map(|m| vec![m.as_str().to_owned()])
            .unwrap_or_default();
        out.push(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "kimi:default".to_owned(),
                source: "kimi".to_owned(),
                harness: "kimi".to_owned(),
                label: "Kimi custom provider".to_owned(),
                destination: HostConfigDestination::OwnModel,
                kind: Some(infer_kind(&parsed_url, "kimi")),
                base_url: Some(url_str),
                models,
                has_api_key,
                hints: Vec::new(),
            },
            endpoint_name: Some("kimi-custom".to_owned()),
            provider: None,
            headers: Vec::new(),
            api_key,
            secret_vars: Vec::new(),
        });
    }
    out
}

/// Lightweight, dependency-free TOML string-value table parser.
fn parse_toml_tables(raw: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut tables: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut section = String::new();
    for line in raw.lines() {
        let stripped = strip_toml_comment(line).trim();
        if stripped.is_empty() {
            continue;
        }
        if stripped.starts_with('[') && stripped.ends_with(']') && !stripped.starts_with("[[") {
            section = stripped[1..stripped.len() - 1].trim().replace('"', "");
            tables.entry(section.clone()).or_default();
            continue;
        }
        if let Some((k, v)) = stripped.split_once('=') {
            let key = k.trim().trim_matches('"').to_owned();
            if let Some(val) = unquote_toml_string(v.trim()) {
                tables.entry(section.clone()).or_default().insert(key, val);
            }
        }
    }
    tables
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else if ch == '"' {
            in_double = true;
        } else if ch == '\'' {
            in_single = true;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

fn unquote_toml_string(raw: &str) -> Option<String> {
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Some(inner.replace("\\\"", "\"").replace("\\\\", "\\"));
    }
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Some(inner.to_owned());
    }
    None
}
