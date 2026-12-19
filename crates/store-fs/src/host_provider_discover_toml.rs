//! Parsers for TOML-based local host provider configs (Codex and Kimi), read
//! with the `toml` crate: any valid TOML (multi-line and literal strings,
//! inline and quoted-key tables, escapes) reads as Codex and Kimi read it.

use anclav_app::{DiscoveredHostConfig, HostConfigDestination, ResolvedHostConfig};
use anclav_domain::{ApiKey, EndpointHeader, ModelId, Provider, SecretName, SecretValue};
use serde_json::Value;
use toml::Table;

use super::parse::{
    LABEL_MAX_CHARS, extract_header_api_key, infer_kind, literal_api_key, literal_secret_value,
    sanitize_display, sanitize_url,
};

/// Parses Codex `~/.codex/config.toml` (`[model_providers.<name>]`).
pub(crate) fn parse_codex(raw: &str) -> Vec<ResolvedHostConfig> {
    let Some(top) = parse_table(raw) else {
        return Vec::new();
    };
    let default_model = text(&top, "model")
        .and_then(|m| ModelId::try_from(m.to_owned()).ok())
        .map(|m| m.as_str().to_owned());
    let active_provider = text(&top, "model_provider");
    let mut out = Vec::new();
    for (name_key, fields) in sub_tables(&top, "model_providers") {
        let name_key = name_key.as_str();
        let Some((url_str, parsed_url)) = text(fields, "base_url").and_then(sanitize_url) else {
            continue;
        };
        let label = sanitize_display(text(fields, "name").unwrap_or(name_key), LABEL_MAX_CHARS);
        let slug = sanitize_display(name_key, 32);
        if label.is_empty() || slug.is_empty() {
            continue;
        }
        let (headers, header_key) =
            parse_toml_headers(fields.get("http_headers").and_then(toml::Value::as_table));
        let api_key =
            literal_api_key(text(fields, "experimental_bearer_token").or_else(|| text(fields, "api_key")))
                .or(header_key);
        let has_api_key = api_key.is_some();
        let hints = build_toml_hints(&headers, text(fields, "env_key"));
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
                hints,
            },
            endpoint_name: Some(slug),
            provider: None,
            headers,
            api_key,
            secret_vars: Vec::new(),
        });
    }
    out
}

/// Parses Codex `~/.codex/auth.json` for literal `OPENAI_API_KEY` and `bedrock_api_key`.
pub(crate) fn parse_codex_auth(raw: &str) -> Vec<ResolvedHostConfig> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let raw_key = root
        .get("OPENAI_API_KEY")
        .or_else(|| root.get("openai_api_key"))
        .or_else(|| root.get("api_key"))
        .and_then(Value::as_str);
    if let Some(api_key) = literal_api_key(raw_key) {
        out.push(ResolvedHostConfig {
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
        });
    }
    if let Some(bedrock_val) = extract_bedrock_secret(root.get("bedrock_api_key"))
        && let Ok(var_name) = SecretName::try_from("AWS_BEARER_TOKEN_BEDROCK".to_owned())
    {
        out.push(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: "codex:bedrock".to_owned(),
                source: "codex".to_owned(),
                harness: "codex".to_owned(),
                label: "Codex (Bedrock)".to_owned(),
                destination: HostConfigDestination::SecretVariable,
                kind: None,
                base_url: None,
                models: Vec::new(),
                has_api_key: true,
                hints: vec!["AWS_BEARER_TOKEN_BEDROCK".to_owned()],
            },
            endpoint_name: None,
            provider: None,
            headers: Vec::new(),
            api_key: None,
            secret_vars: vec![(var_name, bedrock_val)],
        });
    }
    out
}

fn extract_bedrock_secret(val: Option<&Value>) -> Option<SecretValue> {
    let raw = match val? {
        Value::String(s) => s.as_str(),
        Value::Object(obj) => obj
            .get("api_key")
            .or_else(|| obj.get("key"))
            .or_else(|| obj.get("token"))
            .or_else(|| obj.get("bearer_token"))
            .and_then(Value::as_str)?,
        _ => return None,
    };
    let trimmed = raw.trim();
    if trimmed.len() < 8 {
        return None;
    }
    literal_secret_value(trimmed)
}

/// Parses Kimi `~/.kimi/config.toml` and `~/.kimi-code/config.toml`.
pub(crate) fn parse_kimi(raw: &str) -> Vec<ResolvedHostConfig> {
    let Some(top) = parse_table(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name_key, fields) in sub_tables(&top, "providers") {
        let name_key = name_key.as_str();
        let Some((url_str, parsed_url)) = text(fields, "base_url").and_then(sanitize_url) else {
            continue;
        };
        let kind_hint = text(fields, "type").unwrap_or(name_key);
        let label = sanitize_display(name_key, LABEL_MAX_CHARS);
        let slug = sanitize_display(name_key, 32);
        if label.is_empty() || slug.is_empty() {
            continue;
        }
        let (headers, header_key) =
            parse_toml_headers(fields.get("custom_headers").and_then(toml::Value::as_table));
        let api_key = literal_api_key(text(fields, "api_key")).or(header_key);
        let has_api_key = api_key.is_some();
        let hints = build_toml_hints(&headers, text(fields, "api_key_env"));
        let models = text(fields, "model")
            .and_then(|m| ModelId::try_from(m.to_owned()).ok())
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
                hints,
            },
            endpoint_name: Some(slug),
            provider: None,
            headers,
            api_key,
            secret_vars: Vec::new(),
        });
    }
    if out.is_empty()
        && let Some((url_str, parsed_url)) = text(&top, "base_url").and_then(sanitize_url)
    {
        let (headers, header_key) =
            parse_toml_headers(top.get("custom_headers").and_then(toml::Value::as_table));
        let api_key = literal_api_key(text(&top, "api_key")).or(header_key);
        let has_api_key = api_key.is_some();
        let hints = build_toml_hints(&headers, text(&top, "api_key_env"));
        let models = text(&top, "model")
            .and_then(|m| ModelId::try_from(m.to_owned()).ok())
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
                hints,
            },
            endpoint_name: Some("kimi-custom".to_owned()),
            provider: None,
            headers,
            api_key,
            secret_vars: Vec::new(),
        });
    }
    out
}

/// The whole file as TOML; `None` when it is not valid TOML (the tools that
/// own it refuse such a file too, so nothing in it is offered).
fn parse_table(raw: &str) -> Option<Table> {
    toml::from_str(raw).ok()
}

/// A string value of `table`; other value types are not what is asked for.
fn text<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
    table.get(key)?.as_str()
}

/// The tables under `key` (`[key.<name>]`), by name.
fn sub_tables<'a>(top: &'a Table, key: &str) -> impl Iterator<Item = (&'a String, &'a Table)> {
    top.get(key)
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name, value.as_table()?)))
}

fn parse_toml_headers(table: Option<&Table>) -> (Vec<EndpointHeader>, Option<ApiKey>) {
    let Some(map) = table else {
        return (Vec::new(), None);
    };
    let mut headers = Vec::new();
    let mut extracted_key = None;
    for (k, v) in map {
        let Some(val) = v.as_str() else { continue };
        if extracted_key.is_none()
            && let Some(key) = extract_header_api_key(k, val)
        {
            extracted_key = Some(key);
            continue;
        }
        if let Ok(hdr) = EndpointHeader::new(k, val) {
            headers.push(hdr);
        }
    }
    (headers, extracted_key)
}

fn build_toml_hints(headers: &[EndpointHeader], env_hint: Option<&str>) -> Vec<String> {
    let mut hints = Vec::new();
    if !headers.is_empty() {
        hints.push("Custom headers".to_owned());
    }
    if let Some(raw) = env_hint.map(str::trim).filter(|s| !s.is_empty())
        && let Ok(name) = SecretName::try_from(raw.to_owned())
    {
        hints.push(name.as_str().to_owned());
    }
    hints
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_reads_any_toml_spelling_of_a_provider() {
        let raw = r#"
model = "gpt-5" # the default model
model_provider = "my.proxy"

[model_providers."my.proxy"]
name = """Team \
    proxy"""
base_url = 'https://llm.example.com/v1'
env_key = "X"

[model_providers]
inline = { base_url = "https://inline.example.com/v1", name = "Inline A" }
"#;
        let found = parse_codex(raw);
        let by_id = |id: &str| &found.iter().find(|c| c.preview.id == id).unwrap().preview;
        assert_eq!(found.len(), 2);
        let proxy = by_id("codex:my.proxy");
        assert_eq!(proxy.label, "Team proxy");
        assert_eq!(proxy.base_url.as_deref(), Some("https://llm.example.com/v1"));
        assert_eq!(proxy.models, ["gpt-5"]);
        let inline = by_id("codex:inline");
        assert_eq!(inline.label, "Inline A");
        assert!(inline.models.is_empty());
    }

    #[test]
    fn kimi_reads_providers_and_falls_back_to_the_top_level() {
        let raw =
            "[providers.moon]\ntype = 'kimi'\nbase_url = \"https://api.moon.example/v1\"\nmodel = \"k2\"\n";
        let found = parse_kimi(raw);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].preview.id, "kimi:moon");
        assert_eq!(found[0].preview.models, ["k2"]);

        let top = parse_kimi("base_url = \"https://api.moon.example/v1\"\n");
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].preview.id, "kimi:default");
    }

    #[test]
    fn invalid_toml_and_non_string_values_offer_nothing() {
        assert!(parse_codex("[model_providers.a\nbase_url = \"https://x.example/v1\"").is_empty());
        assert!(parse_codex("[model_providers.a]\nbase_url = 42\n").is_empty());
        assert!(parse_kimi("providers = \"not a table\"\n").is_empty());
    }
}
