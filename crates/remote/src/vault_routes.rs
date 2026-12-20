//! Which requests the `DirectHost` vault proxy (ADR 0032) lends the real API key to.
//!
//! Whoever holds the dummy token on the server (every process of its user, and root)
//! can ask the proxy anything, so the key is lent only to the model endpoints the
//! harnesses call: sending a conversation, counting its tokens and listing models.
//! Everything else the key could reach (stored responses, uploaded files, batches,
//! fine-tuning, vector stores, admin) holds the person's account-wide data, made by
//! other profiles and tools, and is refused here without asking the provider.

use std::sync::{PoisonError, RwLock};

use anclav_domain::SecretVar;
use zeroize::Zeroizing;

use crate::vault_dial::{Upstream, Upstreams};

/// The real keys, kept in memory only.
#[derive(Default)]
pub(crate) struct Keys {
    anthropic: Option<Zeroizing<String>>,
    openai: Option<Zeroizing<String>>,
}

impl Keys {
    pub(crate) fn from_secrets(secrets: &[SecretVar]) -> Self {
        let mut keys = Self::default();
        for s in secrets {
            let val = s.value.expose();
            match s.name.as_str() {
                "ANTHROPIC_API_KEY" if !val.is_empty() => {
                    keys.anthropic = Some(Zeroizing::new(val.to_owned()));
                }
                "OPENAI_API_KEY" if !val.is_empty() => {
                    keys.openai = Some(Zeroizing::new(val.to_owned()));
                }
                "CODEX_API_KEY" if !val.is_empty() && keys.openai.is_none() => {
                    keys.openai = Some(Zeroizing::new(val.to_owned()));
                }
                _ => {}
            }
        }
        keys
    }
}

/// A path the key is lent to: its method and its segments after the provider's
/// prefix; `MODEL` stands for one model's id.
type Allowed = (&'static str, &'static [&'static str]);

/// Stands for one model id segment in [`Allowed`] paths.
const MODEL: &str = "{model}";

/// Anthropic's Messages API (`ANTHROPIC_BASE_URL=…/anthropic`).
const ANTHROPIC: &[Allowed] = &[
    ("POST", &["v1", "messages"]),
    ("POST", &["v1", "messages", "count_tokens"]),
    ("GET", &["v1", "models"]),
    ("GET", &["v1", "models", MODEL]),
];

/// The `OpenAI` API's inference endpoints (`OPENAI_BASE_URL=…/openai/v1`). `responses/compact`
/// computes on what it is sent, as `responses` does; reading a stored response back
/// (`GET /v1/responses/{id}`) is not lent.
const OPENAI: &[Allowed] = &[
    ("POST", &["v1", "responses"]),
    ("POST", &["v1", "responses", "compact"]),
    ("POST", &["v1", "chat", "completions"]),
    ("GET", &["v1", "models"]),
    ("GET", &["v1", "models", MODEL]),
];

pub(crate) const NOT_LENT: (u16, &str) = (403, "this endpoint is not available through anclav's key proxy");

/// A model id as one path segment: nothing that could be read as another path.
fn model_segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'@'))
        && s != "."
        && s != ".."
}

/// Whether `method` on `target` (the path after the provider's prefix, its query
/// kept) is one `allowed` lends the key to. The path is compared segment by
/// segment, as sent: an encoded or doubled segment is not one of them.
fn lent(allowed: &[Allowed], method: &str, target: &str) -> bool {
    let path = target.split_once('?').map_or(target, |(p, _)| p);
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let segments: Vec<&str> = rest.split('/').collect();
    allowed.iter().any(|(m, want)| {
        *m == method
            && want.len() == segments.len()
            && want
                .iter()
                .zip(&segments)
                .all(|(w, s)| if *w == MODEL { model_segment(s) } else { w == s })
    })
}

pub(crate) type RoutedRequest = (&'static str, Upstream, String, Zeroizing<String>);

fn strip_route_prefix(path: &str, prefix: &str) -> Option<String> {
    let rest = path.strip_prefix(prefix)?;
    if rest.is_empty() {
        Some("/".to_owned())
    } else if rest.starts_with('/') {
        Some(rest.to_owned())
    } else if rest.starts_with('?') {
        Some(format!("/{rest}"))
    } else {
        None
    }
}

/// The provider, its upstream, the path to send and the key's header for a
/// request the key is lent to; the status to answer otherwise.
pub(crate) fn route_request(
    method: &str,
    path: &str,
    keys: &RwLock<Keys>,
    upstreams: &Upstreams,
) -> Result<RoutedRequest, (u16, &'static str)> {
    let guard = keys.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(target) = strip_route_prefix(path, "/anthropic") {
        if !lent(ANTHROPIC, method, &target) {
            return Err(NOT_LENT);
        }
        let key = guard
            .anthropic
            .as_ref()
            .ok_or((503, "anclav vault key not configured"))?;
        return Ok((
            "anthropic",
            upstreams.anthropic.clone(),
            target,
            Zeroizing::new(format!("x-api-key: {}\r\n", key.as_str())),
        ));
    }
    if let Some(target) = strip_route_prefix(path, "/openai") {
        if !lent(OPENAI, method, &target) {
            return Err(NOT_LENT);
        }
        let key = guard
            .openai
            .as_ref()
            .ok_or((503, "anclav vault key not configured"))?;
        return Ok((
            "openai",
            upstreams.openai.clone(),
            target,
            Zeroizing::new(format!("Authorization: Bearer {}\r\n", key.as_str())),
        ));
    }
    Err((404, "unknown vault proxy route"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;
    use anclav_domain::SecretValue;

    fn secret(name: &str, value: &str) -> SecretVar {
        SecretVar {
            name: name.to_owned(),
            value: SecretValue::try_from(value.to_owned()).unwrap(),
        }
    }

    #[test]
    fn codex_api_key_alone_routes_openai_requests() {
        let keys = RwLock::new(Keys::from_secrets(&[secret("CODEX_API_KEY", "sk-codex-only")]));
        let upstreams = Upstreams::default();
        let (provider, _, target, header) =
            route_request("POST", "/openai/v1/responses", &keys, &upstreams).unwrap();
        assert_eq!(provider, "openai");
        assert_eq!(target, "/v1/responses");
        assert_eq!(header.as_str(), "Authorization: Bearer sk-codex-only\r\n");
    }

    #[test]
    fn openai_api_key_takes_precedence_over_codex_api_key_in_any_order() {
        let upstreams = Upstreams::default();
        for secrets in [
            vec![
                secret("OPENAI_API_KEY", "sk-openai-primary"),
                secret("CODEX_API_KEY", "sk-codex-fallback"),
            ],
            vec![
                secret("CODEX_API_KEY", "sk-codex-fallback"),
                secret("OPENAI_API_KEY", "sk-openai-primary"),
            ],
        ] {
            let keys = RwLock::new(Keys::from_secrets(&secrets));
            let (_, _, _, header) =
                route_request("POST", "/openai/v1/chat/completions", &keys, &upstreams).unwrap();
            assert_eq!(header.as_str(), "Authorization: Bearer sk-openai-primary\r\n");
        }
    }

    #[test]
    fn only_the_harnesses_model_calls_are_lent_the_key() {
        for (method, target) in [
            ("POST", "/v1/messages"),
            ("POST", "/v1/messages?beta=true"),
            ("POST", "/v1/messages/count_tokens?beta=true"),
            ("GET", "/v1/models"),
            ("GET", "/v1/models/claude-sonnet-4-5@20250929"),
        ] {
            assert!(lent(ANTHROPIC, method, target), "{method} {target}");
        }
        for (method, target) in [
            ("POST", "/v1/responses"),
            ("POST", "/v1/responses/compact"),
            ("POST", "/v1/chat/completions"),
            ("GET", "/v1/models/gpt-5.1-codex"),
        ] {
            assert!(lent(OPENAI, method, target), "{method} {target}");
        }
    }

    #[test]
    fn account_data_and_look_alike_paths_are_refused() {
        for (method, target) in [
            ("GET", "/v1/files"),
            ("DELETE", "/v1/files/file_1"),
            ("GET", "/v1/messages/batches"),
            ("GET", "/v1/messages"),
            ("POST", "/v1/messages/"),
            ("POST", "//v1/messages"),
            ("POST", "/v1/%6Dessages"),
            ("POST", "/v1/messages/../files"),
            ("GET", "/v1/models/.."),
            ("GET", "/v1/models/a%2Fb"),
            ("POST", "/v1/organizations/x"),
            ("post", "/v1/messages"),
        ] {
            assert!(!lent(ANTHROPIC, method, target), "{method} {target}");
        }
        for (method, target) in [
            ("GET", "/v1/chat/completions"),
            ("GET", "/v1/responses/resp_1"),
            ("GET", "/v1/files/file_1/content"),
            ("POST", "/v1/batches"),
            ("GET", "/v1/vector_stores"),
            ("POST", "/v1/fine_tuning/jobs"),
        ] {
            assert!(!lent(OPENAI, method, target), "{method} {target}");
        }
    }
}
