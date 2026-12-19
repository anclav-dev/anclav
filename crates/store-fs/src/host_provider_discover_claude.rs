//! Parser for Claude Code `~/.claude/settings.json` and `~/.claude.json`.

use anclav_app::{DiscoveredHostConfig, HostConfigDestination, ResolvedHostConfig};
use anclav_domain::{ModelId, Provider, SecretName, SecretValue};
use serde_json::Value;

use super::{infer_kind, literal_api_key, parse_headers_line, sanitize_url};

/// Parses Claude Code `~/.claude/settings.json`.
pub(crate) fn parse_claude(raw: &str) -> Vec<ResolvedHostConfig> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(Value::Object(env)) = root.get("env") else {
        return Vec::new();
    };
    let get = |k: &str| {
        env.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let truthy = |k: &str| get(k).is_some_and(|v| matches!(v, "1" | "true" | "TRUE" | "yes"));
    let base_url = get("ANTHROPIC_BASE_URL").and_then(sanitize_url);
    let bedrock = truthy("CLAUDE_CODE_USE_BEDROCK");
    let vertex = truthy("CLAUDE_CODE_USE_VERTEX");
    let (headers, header_key) = get("ANTHROPIC_CUSTOM_HEADERS")
        .map(parse_headers_line)
        .unwrap_or_default();
    let models = claude_models(env);
    let api_key =
        literal_api_key(get("ANTHROPIC_AUTH_TOKEN").or_else(|| get("ANTHROPIC_API_KEY"))).or(header_key);
    if base_url.is_none() && !bedrock && !vertex {
        return api_key
            .map(|k| vec![plain_anthropic_config(models, k, "claude")])
            .unwrap_or_default();
    }
    let has_api_key = api_key.is_some();
    let mut hints = Vec::new();
    let mut secret_vars = Vec::new();
    let mut push_var = |k: &str| {
        if let Some(v) = get(k)
            && let (Ok(sn), Ok(sv)) = (
                SecretName::try_from(k.to_owned()),
                SecretValue::try_from(v.to_owned()),
            )
        {
            secret_vars.push((sn, sv));
        }
    };
    if bedrock {
        hints.push("Bedrock".to_owned());
        push_var("CLAUDE_CODE_USE_BEDROCK");
        push_var("AWS_REGION");
    }
    if vertex {
        hints.push("Vertex".to_owned());
        push_var("CLAUDE_CODE_USE_VERTEX");
        push_var("CLOUD_ML_REGION");
        push_var("ANTHROPIC_VERTEX_PROJECT_ID");
    }
    if base_url.is_some() && !headers.is_empty() {
        hints.push("Custom headers".to_owned());
    }
    let provider = if base_url.is_none() {
        push_var("ANTHROPIC_MODEL");
        attach_claude_key_without_url(api_key.as_ref(), &get, &mut secret_vars)
    } else {
        None
    };
    let (kind, url_str) = match base_url {
        Some((s, u)) => (Some(infer_kind(&u, "anthropic")), Some(s)),
        None => (None, None),
    };
    let label = if bedrock {
        "Claude Code (Bedrock)"
    } else if vertex {
        "Claude Code (Vertex)"
    } else {
        "Claude Code custom endpoint"
    };
    let destination = if kind.is_some() {
        HostConfigDestination::OwnModel
    } else {
        HostConfigDestination::SecretVariable
    };
    vec![ResolvedHostConfig {
        preview: DiscoveredHostConfig {
            id: "claude:settings".to_owned(),
            source: "claude".to_owned(),
            harness: "claude-code".to_owned(),
            label: label.to_owned(),
            destination,
            kind,
            base_url: url_str,
            models,
            has_api_key,
            hints,
        },
        endpoint_name: Some("claude-custom".to_owned()),
        provider,
        headers,
        api_key,
        secret_vars,
    }]
}

fn attach_claude_key_without_url<'a>(
    api_key: Option<&anclav_domain::ApiKey>,
    get: &impl Fn(&str) -> Option<&'a str>,
    secret_vars: &mut Vec<(SecretName, SecretValue)>,
) -> Option<Provider> {
    let key = api_key?;
    if get("ANTHROPIC_AUTH_TOKEN").is_some() || get("ANTHROPIC_API_KEY").is_none() {
        if let (Ok(sn), Ok(sv)) = (
            SecretName::try_from("ANTHROPIC_AUTH_TOKEN".to_owned()),
            SecretValue::try_from(key.expose().to_owned()),
        ) {
            secret_vars.push((sn, sv));
        }
        None
    } else {
        Some(Provider::Anthropic)
    }
}

fn claude_models(env: &serde_json::Map<String, Value>) -> Vec<String> {
    [
        "ANTHROPIC_MODEL",
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    ]
    .into_iter()
    .filter_map(|k| {
        env.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|m| ModelId::try_from(m.to_owned()).ok())
    })
    .map(|m| m.as_str().to_owned())
    .fold(Vec::new(), |mut acc, m| {
        if !acc.contains(&m) {
            acc.push(m);
        }
        acc
    })
}

/// Parses Claude Code `~/.claude.json` (or `<CLAUDE_CONFIG_DIR>/.claude.json`)
/// for a literal `primaryApiKey` (never copying `OAuth` account tokens).
pub(crate) fn parse_claude_json(raw: &str) -> Vec<ResolvedHostConfig> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let raw_key = root.get("primaryApiKey").and_then(Value::as_str);
    let Some(api_key) = literal_api_key(raw_key) else {
        return Vec::new();
    };
    vec![plain_anthropic_config(Vec::new(), api_key, "~/.claude.json")]
}

fn plain_anthropic_config(
    models: Vec<String>,
    api_key: anclav_domain::ApiKey,
    source: &str,
) -> ResolvedHostConfig {
    ResolvedHostConfig {
        preview: DiscoveredHostConfig {
            id: "claude:anthropic".to_owned(),
            source: source.to_owned(),
            harness: "claude-code".to_owned(),
            label: "Anthropic".to_owned(),
            destination: HostConfigDestination::ProviderKey,
            kind: None,
            base_url: None,
            models,
            has_api_key: true,
            hints: vec!["ANTHROPIC_API_KEY".to_owned()],
        },
        endpoint_name: None,
        provider: Some(Provider::Anthropic),
        headers: Vec::new(),
        api_key: Some(api_key),
        secret_vars: Vec::new(),
    }
}
