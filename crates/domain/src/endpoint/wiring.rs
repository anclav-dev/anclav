//! What the harnesses read of the endpoints (ADR 0016): the system-wide
//! configuration files of `OpenCode` and Codex, the variables of Claude Code's
//! launcher. A key is never in them, only its variable's name.

use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use super::{Endpoint, EndpointKind};
use crate::harness::{LaunchValue, LaunchVar, VarName};

/// The configuration of `OpenCode` in its system directory, read for every user.
pub const OPENCODE_CONFIG: &str = "/etc/opencode/opencode.json";
/// Codex's System layer, below the user's own `~/.codex/config.toml`.
pub const CODEX_CONFIG: &str = "/etc/codex/config.toml";
/// Kimi Code's system-wide custom provider configuration.
pub const KIMI_CONFIG: &str = "/etc/kimi-code/config.toml";

/// A file the guest agent keeps; `None`: it is removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFile {
    pub path: &'static str,
    pub content: Option<String>,
}

/// The harnesses' files for these endpoints (without Codex telemetry opt-outs).
pub fn harness_configs(endpoints: &[Endpoint]) -> [ConfigFile; 3] {
    harness_configs_with(endpoints, false)
}

/// The harnesses' files for these endpoints, optionally disabling Codex CLI
/// telemetry (`[analytics] enabled = false`) and startup update checks
/// (`check_for_update_on_startup = false`) in `/etc/codex/config.toml`.
pub fn harness_configs_with(endpoints: &[Endpoint], codex_no_telemetry: bool) -> [ConfigFile; 3] {
    [
        ConfigFile {
            path: OPENCODE_CONFIG,
            content: opencode(endpoints),
        },
        ConfigFile {
            path: CODEX_CONFIG,
            content: codex(endpoints, codex_no_telemetry),
        },
        ConfigFile {
            path: KIMI_CONFIG,
            content: kimi(endpoints),
        },
    ]
}

/// `providers.<name>` of the V2 configuration of `OpenCode`.
fn opencode(endpoints: &[Endpoint]) -> Option<String> {
    if endpoints.is_empty() {
        return None;
    }
    let providers: Map<String, Value> = endpoints
        .iter()
        .map(|e| {
            let (package, base) = match e.kind {
                EndpointKind::OpenAi | EndpointKind::Local | EndpointKind::Lan => {
                    ("@opencode/ai/providers/openai-compatible", e.guest_url())
                }
                EndpointKind::OpenRouter => ("@opencode/ai/providers/openrouter", e.guest_url()),
                // Its package appends `/messages` to a base that has `/v1`.
                EndpointKind::Anthropic => (
                    "@opencode/ai/providers/anthropic-compatible",
                    format!("{}/v1", e.guest_url()),
                ),
                EndpointKind::Gemini => ("@opencode/ai/providers/google", e.guest_url()),
            };
            let models: Map<String, Value> = e
                .models
                .iter()
                .map(|m| (m.as_str().to_owned(), json!({})))
                .collect();
            let mut settings = Map::new();
            settings.insert("baseURL".into(), Value::String(base));
            if !e.headers.is_empty() {
                let hdrs: Map<String, Value> = e
                    .headers
                    .iter()
                    .map(|h| (h.name.clone(), Value::String(h.value.clone())))
                    .collect();
                settings.insert("headers".into(), Value::Object(hdrs));
            }
            let provider = json!({
                "name": e.name.as_str(),
                "env": [e.name.key_var().as_str()],
                "package": package,
                "settings": Value::Object(settings),
                "models": models,
            });
            (e.name.as_str().to_owned(), provider)
        })
        .collect();
    let config = json!({
        "$schema": "https://opencode.ai/config.json",
        "providers": providers,
    });
    serde_json::to_string_pretty(&config).ok().map(|mut s| {
        s.push('\n');
        s
    })
}

/// System-layer `/etc/codex/config.toml`: optional telemetry/update opt-outs
/// plus `[model_providers.<name>]` for `OpenAI`-compatible endpoints.
/// Every value is plain (checked when made), so it is quoted as it is.
fn codex(endpoints: &[Endpoint], no_telemetry: bool) -> Option<String> {
    let mut s = String::new();
    if no_telemetry {
        let _ = writeln!(s, "check_for_update_on_startup = false");
        let _ = writeln!(s);
        let _ = writeln!(s, "[analytics]");
        let _ = writeln!(s, "enabled = false");
    }
    for e in endpoints.iter().filter(|e| e.kind.openai()) {
        if !s.is_empty() {
            s.push('\n');
        }
        let name = e.name.as_str();
        let _ = writeln!(s, "[model_providers.{name}]");
        let _ = writeln!(s, "name = \"{name}\"");
        let _ = writeln!(s, "base_url = \"{}\"", e.guest_url());
        let _ = writeln!(s, "env_key = \"{}\"", e.name.key_var().as_str());
        if !e.headers.is_empty() {
            let pairs: Vec<String> = e
                .headers
                .iter()
                .map(|h| format!("\"{}\" = \"{}\"", h.name, h.value))
                .collect();
            let _ = writeln!(s, "http_headers = {{ {} }}", pairs.join(", "));
        }
    }
    (!s.is_empty()).then_some(s)
}

/// `[providers.<name>]` of Kimi Code for `OpenAI`- and Anthropic-compatible endpoints.
fn kimi(endpoints: &[Endpoint]) -> Option<String> {
    let mut s = String::new();
    for e in endpoints.iter().filter(|e| e.kind != EndpointKind::Gemini) {
        if !s.is_empty() {
            s.push('\n');
        }
        let name = e.name.as_str();
        let kind = if e.kind == EndpointKind::Anthropic {
            "anthropic"
        } else {
            "openai_legacy"
        };
        let _ = writeln!(s, "[providers.{name}]");
        let _ = writeln!(s, "type = \"{kind}\"");
        let _ = writeln!(s, "base_url = \"{}\"", e.guest_url());
        let _ = writeln!(s, "api_key_env = \"{}\"", e.name.key_var().as_str());
        if !e.headers.is_empty() {
            let pairs: Vec<String> = e
                .headers
                .iter()
                .map(|h| format!("\"{}\" = \"{}\"", h.name, h.value))
                .collect();
            let _ = writeln!(s, "custom_headers = {{ {} }}", pairs.join(", "));
        }
    }
    (!s.is_empty()).then_some(s)
}

/// Claude Code pointed at an Anthropic-compatible endpoint: the variables its
/// command runs without (the Anthropic key never goes to another vendor) and with.
pub fn claude_code_launch(e: &Endpoint) -> (Vec<VarName>, Vec<LaunchVar>) {
    let var = |n: &str| VarName::derived(n.to_owned());
    let text = |v: &str| LaunchValue::text(v);
    let mut with = vec![
        LaunchVar {
            name: var("ANTHROPIC_BASE_URL"),
            value: text(&e.guest_url()),
        },
        LaunchVar {
            name: var("ANTHROPIC_AUTH_TOKEN"),
            value: LaunchValue::From(e.name.key_var()),
        },
    ];
    if let Some(model) = e.models.first() {
        for name in [
            "ANTHROPIC_MODEL",
            "ANTHROPIC_DEFAULT_OPUS_MODEL",
            "ANTHROPIC_DEFAULT_SONNET_MODEL",
            "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        ] {
            with.push(LaunchVar {
                name: var(name),
                value: text(model.as_str()),
            });
        }
    }
    if !e.headers.is_empty() {
        let joined = e
            .headers
            .iter()
            .map(|h| format!("{}: {}", h.name, h.value))
            .collect::<Vec<_>>()
            .join(", ");
        with.push(LaunchVar {
            name: var("ANTHROPIC_CUSTOM_HEADERS"),
            value: text(&joined),
        });
    }
    (vec![var("ANTHROPIC_API_KEY")], with)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::endpoint::{EndpointName, EndpointUrl};

    #[test]
    fn codex_config_writes_analytics_and_update_opt_out_while_preserving_endpoints() {
        let [_, codex_only, _] = harness_configs_with(&[], true);
        assert_eq!(
            codex_only.content.as_deref(),
            Some("check_for_update_on_startup = false\n\n[analytics]\nenabled = false\n")
        );

        let ep = Endpoint::new(
            EndpointName::try_from("my-openai".to_owned()).unwrap(),
            EndpointKind::OpenAi,
            EndpointUrl::try_from("https://api.example.com/v1".to_owned()).unwrap(),
            vec![],
        )
        .unwrap();
        let [_, with_ep, _] = harness_configs_with(&[ep], true);
        let body = with_ep.content.expect("codex config present");
        assert!(body.starts_with("check_for_update_on_startup = false\n\n[analytics]\nenabled = false\n\n"));
        assert!(body.contains("[model_providers.my-openai]"));
        assert!(body.contains("base_url = \"https://api.example.com/v1\""));

        let [_, off_empty, _] = harness_configs_with(&[], false);
        assert_eq!(off_empty.content, None);
    }
}
