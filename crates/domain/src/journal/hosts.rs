//! Which hosts the journal watches, whose they are, and which tool asked.

use crate::endpoint::{Endpoint, LOCAL_DOMAIN, Reach};
use crate::harness::Harness;
use crate::provider::Provider;
use crate::reach::HTTPS_PORT;

/// Built-in model API hosts watched beyond [`Provider::ALL`] (open TLS):
/// harness-native and OpenAI-compatible cloud APIs (ADR 0025).
const EXTRA_WATCHED: [(&str, &str); 2] = [
    // Kimi Code's own API: it signs in to Kimi rather than reading a provider's key.
    ("api.kimi.com", "Kimi"),
    // NEAR AI Cloud (OpenAI-compatible API used by OpenCode with NEARAI_API_KEY).
    ("cloud-api.near.ai", "NEAR AI Cloud"),
];

/// Watched for the journal but never opened (ADR 0025): bytes and time only.
/// `chatgpt.com` scores TLS hellos (Cloudflare) and holds the person's `ChatGPT`
/// account; the other two speak HTTP/2 with gRPC-like bodies.
const PASSED: [(&str, &str); 3] = [
    ("chatgpt.com", "ChatGPT"),
    ("api2.cursor.sh", "Cursor"),
    ("cloudcode-pa.googleapis.com", "Google (Antigravity)"),
];

/// A host the journal watches, at one port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedHost {
    pub host: String,
    pub port: u16,
    /// Its TLS is opened and its requests read; else it passes, counted only.
    pub open: bool,
}

/// The model APIs of the providers and of the person's endpoints on the internet,
/// each once, then the hosts that only pass.
pub fn watched_hosts(endpoints: &[Endpoint]) -> Vec<WatchedHost> {
    let mut list: Vec<WatchedHost> = Vec::new();
    let mut add = |host: &str, port: u16, open: bool| {
        let host = host.to_ascii_lowercase();
        if !list.iter().any(|w| w.host == host && w.port == port) {
            list.push(WatchedHost { host, port, open });
        }
    };
    for p in Provider::ALL {
        add(p.api_host(), HTTPS_PORT, true);
    }
    for (host, _) in EXTRA_WATCHED {
        add(host, HTTPS_PORT, true);
    }
    for e in endpoints
        .iter()
        .filter(|e| e.url.reach() == Reach::Internet && e.url.host().parse::<std::net::IpAddr>().is_err())
    {
        add(e.url.host(), e.url.port().unwrap_or(HTTPS_PORT), true);
    }
    for (host, _) in PASSED {
        add(host, HTTPS_PORT, false);
    }
    list
}

/// Whose API `host` is, in words for the list: a provider, an endpoint by its
/// name (a local route's `<name>.models.internal` too), else the host itself.
pub fn provider_of(host: &str, endpoints: &[Endpoint]) -> String {
    let host = host.to_ascii_lowercase();
    if let Some(p) = Provider::ALL.into_iter().find(|p| p.api_host() == host) {
        return p.title().to_owned();
    }
    if let Some((_, name)) = EXTRA_WATCHED.iter().find(|(h, _)| *h == host) {
        return (*name).to_owned();
    }
    if let Some((_, name)) = PASSED.iter().find(|(h, _)| *h == host) {
        return (*name).to_owned();
    }
    let local = host.strip_suffix(LOCAL_DOMAIN).and_then(|h| h.strip_suffix('.'));
    endpoints
        .iter()
        .find(|e| e.url.host().eq_ignore_ascii_case(&host) || Some(e.name.as_str()) == local)
        .map_or(host.clone(), |e| e.name.as_str().to_owned())
}

/// The tool a `User-Agent` names: a harness of the catalog when it is one, else
/// the agent's first product token, else «unknown».
pub fn tool_of(agent: &str) -> String {
    let lower = agent.to_ascii_lowercase();
    // The products each harness writes at the start of its agent string.
    let known: [(&str, Harness); 7] = [
        ("claude-cli/", Harness::ClaudeCode),
        ("claude-code/", Harness::ClaudeCode),
        ("codex_cli_rs/", Harness::Codex),
        ("codex_exec/", Harness::Codex),
        ("opencode/", Harness::OpenCode),
        ("copilot/", Harness::Copilot),
        ("kimi", Harness::Kimi),
    ];
    if let Some((_, h)) = known.iter().find(|(prefix, _)| lower.contains(prefix)) {
        return h.title().to_owned();
    }
    if lower.contains("cursor") {
        return Harness::Cursor.title().to_owned();
    }
    let first = agent.split_whitespace().next().unwrap_or("");
    let product = first.split('/').next().unwrap_or("").trim();
    if product.is_empty() {
        "unknown".to_owned()
    } else {
        product.chars().take(40).collect()
    }
}
