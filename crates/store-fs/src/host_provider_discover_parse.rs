//! Parsers and sanitizers for JSON/JSONC local host provider configurations
//! (`OpenCode` and Claude). Strips `BiDi` overrides, control characters, and
//! embedded URL credentials; never logs raw keys.

#[path = "host_provider_discover_claude.rs"]
mod claude;

pub(crate) use claude::{parse_claude, parse_claude_json};

use anclav_app::{DiscoveredHostConfig, HostConfigDestination, ResolvedHostConfig};
use anclav_domain::{
    ApiKey, EndpointHeader, EndpointKind, EndpointUrl, ModelId, Reach, SecretName, SecretValue,
};
use serde_json::{Map, Value};

use super::opencode_db;

pub(super) const LABEL_MAX_CHARS: usize = 64;
const MAX_MODELS_PREVIEW: usize = 64;

/// Strips `BiDi` formatting/override/isolate characters and control characters.
pub(crate) fn sanitize_display(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for ch in raw.chars() {
        if is_bidi_or_control(ch) {
            continue;
        }
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
            continue;
        }
        out.push(ch);
        last_space = false;
        if out.chars().count() >= max_chars {
            break;
        }
    }
    out.trim().to_owned()
}

fn is_bidi_or_control(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Strips `#fragment`, `?query`, and any `user:pass@` authority prefix, then
/// validates through [`EndpointUrl`] (returning `None` for unimportable URLs).
pub(crate) fn sanitize_url(raw: &str) -> Option<(String, EndpointUrl)> {
    let cleaned = sanitize_display(raw, 256);
    let (scheme, rest) = if let Some(r) = cleaned.strip_prefix("https://") {
        ("https://", r)
    } else if let Some(r) = cleaned.strip_prefix("http://") {
        ("http://", r)
    } else {
        return None;
    };
    let without_fragment = rest.split('#').next().unwrap_or(rest);
    let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);
    let (authority, tail) = without_query
        .split_once('/')
        .map_or((without_query, ""), |(a, t)| (a, t));
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, hp)| hp);
    let rebuilt = if tail.is_empty() {
        format!("{scheme}{host_port}")
    } else {
        format!("{scheme}{host_port}/{tail}")
    };
    let parsed = EndpointUrl::try_from(rebuilt).ok()?;
    let display = parsed.as_str().to_owned();
    Some((display, parsed))
}

pub(super) fn infer_kind(url: &EndpointUrl, hint: &str) -> EndpointKind {
    match url.reach() {
        Reach::ThisComputer => return EndpointKind::Local,
        Reach::MyNetwork => return EndpointKind::Lan,
        Reach::Internet => {}
    }
    let lower_hint = hint.to_ascii_lowercase();
    if url.host().eq_ignore_ascii_case("openrouter.ai") || lower_hint.contains("openrouter") {
        EndpointKind::OpenRouter
    } else if lower_hint.contains("anthropic") || lower_hint.contains("claude") {
        EndpointKind::Anthropic
    } else if lower_hint.contains("google") || lower_hint.contains("gemini") {
        EndpointKind::Gemini
    } else {
        EndpointKind::OpenAi
    }
}

pub(super) fn literal_api_key(raw: Option<&str>) -> Option<ApiKey> {
    let s = raw.map(str::trim).filter(|s| !s.is_empty())?;
    if s.starts_with("{env:") || s.starts_with("${") || s.starts_with('$') {
        return None;
    }
    ApiKey::try_from(s.to_owned()).ok()
}

pub(super) fn literal_secret_value(raw: &str) -> Option<SecretValue> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("{env:")
        || trimmed.starts_with("${")
        || trimmed.starts_with('$')
    {
        return None;
    }
    SecretValue::try_from(trimmed.to_owned()).ok()
}

pub(super) fn extract_header_api_key(name: &str, value: &str) -> Option<ApiKey> {
    let name = name.trim();
    let value = value.trim();
    if name.eq_ignore_ascii_case("authorization") {
        let token = value
            .get(..7)
            .filter(|p| p.eq_ignore_ascii_case("bearer "))
            .map_or(value, |_| &value[7..]);
        return literal_api_key(Some(token));
    }
    if name.eq_ignore_ascii_case("x-api-key")
        || name.eq_ignore_ascii_case("x-goog-api-key")
        || name.eq_ignore_ascii_case("api-key")
        || name.eq_ignore_ascii_case("x-auth-token")
    {
        return literal_api_key(Some(value));
    }
    None
}

fn parse_headers_map(obj: Option<&Map<String, Value>>) -> (Vec<EndpointHeader>, Option<ApiKey>) {
    let Some(map) = obj else {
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

pub(super) fn parse_headers_line(raw: &str) -> (Vec<EndpointHeader>, Option<ApiKey>) {
    let mut headers = Vec::new();
    let mut extracted_key = None;
    for part in raw.split(['\n', ',']) {
        let Some((k, v)) = part.split_once(':') else {
            continue;
        };
        if extracted_key.is_none()
            && let Some(key) = extract_header_api_key(k, v)
        {
            extracted_key = Some(key);
            continue;
        }
        if let Ok(hdr) = EndpointHeader::new(k, v) {
            headers.push(hdr);
        }
    }
    (headers, extracted_key)
}

fn collect_models(val: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |raw: &str| {
        if out.len() < MAX_MODELS_PREVIEW
            && let Ok(m) = ModelId::try_from(raw.trim().to_owned())
            && !out.iter().any(|x| x == m.as_str())
        {
            out.push(m.as_str().to_owned());
        }
    };
    match val {
        Some(Value::Object(map)) => map.keys().for_each(|k| push(k)),
        Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_str).for_each(push),
        _ => {}
    }
    out
}

fn opencode_default_models(root: &Map<String, Value>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for field in ["model", "small_model"] {
        let Some(raw) = root.get(field).and_then(Value::as_str) else {
            continue;
        };
        let Some((prov, model_raw)) = raw.trim().split_once('/') else {
            continue;
        };
        let prov = prov.trim();
        if !prov.is_empty()
            && let Ok(model) = ModelId::try_from(model_raw.trim().to_owned())
        {
            out.push((prov.to_owned(), model.as_str().to_owned()));
        }
    }
    out
}

fn matching_default_models(defaults: &[(String, String)], provider_key: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (prov, model) in defaults {
        if prov.eq_ignore_ascii_case(provider_key) && !out.contains(model) {
            out.push(model.clone());
        }
    }
    out
}

/// Parses `OpenCode` `opencode.json` / `opencode.jsonc` / `config.json`.
pub(crate) fn parse_opencode(raw: &str) -> Vec<ResolvedHostConfig> {
    let Some(Value::Object(root)) = anclav_domain::from_jsonc::<Value>(raw) else {
        return Vec::new();
    };
    let default_models = opencode_default_models(&root);
    let mut out = Vec::new();
    for section_key in ["provider", "providers"] {
        let Some(Value::Object(providers)) = root.get(section_key) else {
            continue;
        };
        for (key, entry) in providers {
            let Some(obj) = entry.as_object() else { continue };
            let opts = obj
                .get("options")
                .or_else(|| obj.get("settings"))
                .and_then(Value::as_object);
            let label = sanitize_display(
                obj.get("name").and_then(Value::as_str).unwrap_or(key),
                LABEL_MAX_CHARS,
            );
            let slug = sanitize_display(key, 32);
            if label.is_empty() || slug.is_empty() {
                continue;
            }
            let raw_key = obj
                .get("apiKey")
                .or_else(|| opts.and_then(|o| o.get("apiKey")))
                .and_then(Value::as_str);
            let (headers, header_key) = parse_headers_map(
                obj.get("headers")
                    .or_else(|| opts.and_then(|o| o.get("headers")))
                    .and_then(Value::as_object),
            );
            let api_key = literal_api_key(raw_key).or(header_key);
            let mut models = collect_models(obj.get("models"));
            if models.is_empty() {
                models = matching_default_models(&default_models, key);
            }
            let raw_url = obj
                .get("baseURL")
                .or_else(|| obj.get("baseUrl"))
                .or_else(|| obj.get("api"))
                .or_else(|| {
                    opts.and_then(|o| {
                        o.get("baseURL")
                            .or_else(|| o.get("baseUrl"))
                            .or_else(|| o.get("api"))
                    })
                })
                .and_then(Value::as_str);
            let Some((url_str, parsed_url)) = raw_url.and_then(sanitize_url) else {
                if let Some(item) = api_key.and_then(|k| opencode_key_only(key, &slug, label, models, k)) {
                    out.push(item);
                }
                continue;
            };
            let is_known = opencode_db::map_builtin_provider(key).is_some()
                || opencode_db::known_provider_env(key).is_some();
            let is_canonical = is_known
                && headers.is_empty()
                && matches!(parsed_url.port(), None | Some(443))
                && opencode_db::canonical_provider_host(key)
                    .is_some_and(|h| parsed_url.host().eq_ignore_ascii_case(h));
            if is_canonical {
                if let Some(item) = api_key.and_then(|k| opencode_key_only(key, &slug, label, models, k)) {
                    out.push(item);
                }
                continue;
            }
            let pkg = obj
                .get("package")
                .or_else(|| obj.get("npm"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let hints = if headers.is_empty() {
                Vec::new()
            } else {
                vec!["Custom headers".to_owned()]
            };
            out.push(ResolvedHostConfig {
                preview: DiscoveredHostConfig {
                    id: format!("opencode:{slug}"),
                    source: "opencode".to_owned(),
                    harness: "opencode".to_owned(),
                    label,
                    destination: HostConfigDestination::OwnModel,
                    kind: Some(infer_kind(&parsed_url, &format!("{key} {pkg}"))),
                    base_url: Some(url_str),
                    models,
                    has_api_key: api_key.is_some(),
                    hints,
                },
                endpoint_name: Some(slug),
                provider: None,
                headers,
                api_key,
                secret_vars: Vec::new(),
            });
        }
    }
    out
}

fn opencode_key_only(
    key: &str,
    slug: &str,
    label: String,
    models: Vec<String>,
    api_key: ApiKey,
) -> Option<ResolvedHostConfig> {
    if let Some(provider) = opencode_db::map_builtin_provider(key) {
        let hints = provider
            .variables()
            .first()
            .map(|v| (*v).to_owned())
            .into_iter()
            .collect();
        return Some(ResolvedHostConfig {
            preview: DiscoveredHostConfig {
                id: format!("opencode:{slug}"),
                source: "opencode".to_owned(),
                harness: "opencode".to_owned(),
                label,
                destination: HostConfigDestination::ProviderKey,
                kind: None,
                base_url: None,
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
    let secret_name = opencode_db::known_provider_env(key)
        .and_then(|s| SecretName::try_from(s.to_owned()).ok())
        .or_else(|| opencode_db::derive_env_var_name(key))?;
    let secret_val = SecretValue::try_from(api_key.expose().to_owned()).ok()?;
    let hint = secret_name.as_str().to_owned();
    Some(ResolvedHostConfig {
        preview: DiscoveredHostConfig {
            id: format!("opencode:{slug}"),
            source: "opencode".to_owned(),
            harness: "opencode".to_owned(),
            label,
            destination: HostConfigDestination::SecretVariable,
            kind: None,
            base_url: None,
            models,
            has_api_key: true,
            hints: vec![hint],
        },
        endpoint_name: None,
        provider: None,
        headers: Vec::new(),
        api_key: None,
        secret_vars: vec![(secret_name, secret_val)],
    })
}
