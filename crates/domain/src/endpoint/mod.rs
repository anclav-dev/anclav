//! The person's own model endpoints (ADR 0016): an `OpenAI`- or Anthropic-compatible
//! API with its models, on the internet or on a server of this computer or its
//! network, wired into the harnesses inside the machine. Its key is a secret kept
//! with the providers' (`ProfileSecrets`); here only its variable's name.

mod url;
mod values;
mod wiring;

use std::net::{Ipv4Addr, SocketAddrV4};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use url::{EndpointUrl, Reach};
pub use values::{EndpointHeader, EndpointName, ModelId, parse_model_list, parse_model_list_for};
pub use wiring::{
    CODEX_CONFIG, ConfigFile, KIMI_CONFIG, OPENCODE_CONFIG, claude_code_launch, harness_configs,
    harness_configs_with,
};

use crate::provider::ApiKey;

/// Endpoints one profile keeps.
pub const ENDPOINTS_MAX: usize = 32;
/// Models one endpoint lists: an aggregator's whole catalog fits.
pub const MODELS_MAX: usize = 2000;
/// Custom HTTP headers one endpoint may attach.
pub const HEADERS_MAX: usize = 16;
/// Maximum combined byte length of serialized custom headers (`Name: value, ...`),
/// matching [`crate::harness::LaunchText`] so Claude Code launchers never overflow.
pub const HEADERS_TOTAL_BYTES_MAX: usize = 512;
/// The machine reaches a server of this computer or its network as
/// `<endpoint>.<LOCAL_DOMAIN>`, which stands for its gateway (ADR 0016).
pub const LOCAL_DOMAIN: &str = "models.internal";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EndpointError {
    #[error("a name is 1–32 lower-case letters, digits and `-`, starting with a letter")]
    BadName,
    #[error("{0} is taken by a provider or a harness; choose another name")]
    Reserved(String),
    #[error("not an https URL of a public host (no login, query or fragment): {0}")]
    BadUrl(String),
    #[error("{0} is on this computer or its network: choose «this computer» or «my network» as its place")]
    Local(String),
    #[error("plain http only to a server of this computer or its network, by address and port: {0}")]
    Plain(String),
    #[error("{kind} wants {want}")]
    WrongPlace { kind: &'static str, want: &'static str },
    #[error("not a model id: {0}")]
    BadModel(String),
    #[error("at most {MODELS_MAX} models per endpoint")]
    TooManyModels,
    #[error("at most {ENDPOINTS_MAX} endpoints per profile")]
    TooMany,
    #[error("the profile already has an endpoint named {0}")]
    Taken(String),
    #[error("another endpoint of this computer or its network already uses port {0}")]
    PortTaken(u16),
    #[error("no endpoint named {0}")]
    Unknown(String),
    #[error(
        "unknown kind {0}; one of: openai-compatible, anthropic-compatible, gemini-compatible, openrouter, local, lan"
    )]
    UnknownKind(String),
    #[error("Claude Code speaks only the Anthropic API; {0} is not Anthropic-compatible")]
    NotAnthropic(String),
    #[error("not a valid HTTP header: {0}")]
    BadHeader(String),
    #[error("at most {HEADERS_MAX} custom headers per endpoint")]
    TooManyHeaders,
    #[error("the model list is not an OpenAI or Anthropic list")]
    BadList,
}

/// What API an endpoint speaks and where its server is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EndpointKind {
    #[serde(rename = "openai-compatible")]
    OpenAi,
    #[serde(rename = "anthropic-compatible")]
    Anthropic,
    /// Google Gemini-compatible gateway (`GOOGLE_GEMINI_BASE_URL` / `@opencode/ai/providers/google`).
    #[serde(rename = "gemini-compatible")]
    Gemini,
    /// `OpenAI`-compatible, at the address of `OpenRouter`.
    #[serde(rename = "openrouter")]
    OpenRouter,
    /// An OpenAI-compatible server on this computer (Ollama, LM Studio, llama.cpp).
    #[serde(rename = "local")]
    Local,
    /// An OpenAI-compatible server in this computer's network.
    #[serde(rename = "lan")]
    Lan,
}

impl EndpointKind {
    pub const ALL: [Self; 6] = [
        Self::OpenAi,
        Self::Anthropic,
        Self::Gemini,
        Self::OpenRouter,
        Self::Local,
        Self::Lan,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai-compatible",
            Self::Anthropic => "anthropic-compatible",
            Self::Gemini => "gemini-compatible",
            Self::OpenRouter => "openrouter",
            Self::Local => "local",
            Self::Lan => "lan",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI-compatible",
            Self::Anthropic => "Anthropic-compatible",
            Self::Gemini => "Gemini-compatible",
            Self::OpenRouter => "OpenRouter",
            Self::Local => "Server on this computer",
            Self::Lan => "Server in my network",
        }
    }

    /// The URL a known service has.
    pub const fn preset_url(self) -> Option<&'static str> {
        match self {
            Self::OpenRouter => Some("https://openrouter.ai/api/v1"),
            _ => None,
        }
    }

    /// Whether it speaks the API of `OpenAI` (Codex can use it).
    pub const fn openai(self) -> bool {
        !matches!(self, Self::Anthropic | Self::Gemini)
    }

    /// Where its server must be.
    pub const fn reach(self) -> Reach {
        match self {
            Self::Local => Reach::ThisComputer,
            Self::Lan => Reach::MyNetwork,
            Self::OpenAi | Self::Anthropic | Self::Gemini | Self::OpenRouter => Reach::Internet,
        }
    }
}

impl std::str::FromStr for EndpointKind {
    type Err = EndpointError;
    fn from_str(s: &str) -> Result<Self, EndpointError> {
        Self::ALL
            .into_iter()
            .find(|k| k.id() == s)
            .ok_or_else(|| EndpointError::UnknownKind(s.to_owned()))
    }
}

/// An endpoint without its key: safe to store and to send to the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawEndpoint")]
pub struct Endpoint {
    pub name: EndpointName,
    pub kind: EndpointKind,
    pub url: EndpointUrl,
    /// The first is its default.
    #[serde(default)]
    pub models: Vec<ModelId>,
    /// Optional custom HTTP headers sent to this endpoint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<EndpointHeader>,
}

#[derive(Deserialize)]
struct RawEndpoint {
    name: EndpointName,
    kind: EndpointKind,
    url: EndpointUrl,
    #[serde(default)]
    models: Vec<ModelId>,
    #[serde(default)]
    headers: Vec<EndpointHeader>,
}

impl TryFrom<RawEndpoint> for Endpoint {
    type Error = EndpointError;
    fn try_from(r: RawEndpoint) -> Result<Self, EndpointError> {
        Self::new(r.name, r.kind, r.url, r.models)?.with_headers(r.headers)
    }
}

impl Endpoint {
    /// Its URL must be where its kind says; models are kept once each, in order.
    pub fn new(
        name: EndpointName,
        kind: EndpointKind,
        url: EndpointUrl,
        models: Vec<ModelId>,
    ) -> Result<Self, EndpointError> {
        if url.reach() != kind.reach() {
            let want = match kind.reach() {
                Reach::Internet => "an https URL on the internet",
                Reach::ThisComputer => "http://127.0.0.1:<port>",
                Reach::MyNetwork => "http://<address in your network>:<port>",
            };
            return Err(EndpointError::WrongPlace {
                kind: kind.title(),
                want,
            });
        }
        let mut e = Self {
            name,
            kind,
            url,
            models: Vec::new(),
            headers: Vec::new(),
        };
        e.set_models(models)?;
        Ok(e)
    }

    /// Attaches validated custom HTTP headers to this endpoint.
    pub fn with_headers(mut self, headers: Vec<EndpointHeader>) -> Result<Self, EndpointError> {
        self.headers = values::normalize_headers(headers)?;
        Ok(self)
    }

    /// Replaces its models: each once, in the order given.
    pub fn set_models(&mut self, models: Vec<ModelId>) -> Result<(), EndpointError> {
        let mut kept: Vec<ModelId> = Vec::with_capacity(models.len());
        for m in models {
            if !kept.contains(&m) {
                kept.push(m);
            }
        }
        if kept.len() > MODELS_MAX {
            return Err(EndpointError::TooManyModels);
        }
        self.models = kept;
        Ok(())
    }

    /// Its server as the machine reaches it: the URL itself, or for a server of
    /// this computer or its network the local route's name at the same port.
    pub fn guest_url(&self) -> String {
        match self.local_route() {
            None => self.url.as_str().to_owned(),
            Some(route) => format!("http://{}:{}{}", route.name, route.port, self.url.path()),
        }
    }

    /// Where its model list is asked for, from the machine.
    pub fn models_url(&self) -> String {
        match self.kind {
            // Its list comes in pages of 20 unless asked for more (at most 1000).
            EndpointKind::Anthropic => format!("{}/v1/models?limit=1000", self.guest_url()),
            EndpointKind::Gemini => {
                let base = self.guest_url();
                if base.ends_with("/v1beta") || base.ends_with("/v1") {
                    format!("{base}/models")
                } else {
                    format!("{base}/v1beta/models")
                }
            }
            _ => format!("{}/models", self.guest_url()),
        }
    }

    /// The one address and port of the host's side its profile opens for it.
    pub fn local_route(&self) -> Option<LocalRoute> {
        if self.url.reach() == Reach::Internet {
            return None;
        }
        let ip: Ipv4Addr = self.url.host().parse().ok()?;
        let port = self.url.port()?;
        Some(LocalRoute {
            name: format!("{}.{LOCAL_DOMAIN}", self.name),
            port,
            to: SocketAddrV4::new(ip, port),
        })
    }
}

/// A server on the host's side the machine may reach: by `name` (which stands for
/// its gateway) at `port`, connected to `to` from the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRoute {
    pub name: String,
    pub port: u16,
    pub to: SocketAddrV4,
}

/// `endpoints` with `new` added at the end.
pub fn add_endpoint(endpoints: &[Endpoint], new: Endpoint) -> Result<Vec<Endpoint>, EndpointError> {
    if endpoints.iter().any(|e| e.name == new.name) {
        return Err(EndpointError::Taken(new.name.to_string()));
    }
    if endpoints.len() >= ENDPOINTS_MAX {
        return Err(EndpointError::TooMany);
    }
    // Two routes on one port of the gateway could not be told apart.
    if let Some(route) = new.local_route()
        && endpoints
            .iter()
            .filter_map(Endpoint::local_route)
            .any(|r| r.port == route.port)
    {
        return Err(EndpointError::PortTaken(route.port));
    }
    let mut all = endpoints.to_vec();
    all.push(new);
    Ok(all)
}

/// The endpoint named `name`.
pub fn endpoint_named<'a>(
    endpoints: &'a [Endpoint],
    name: &EndpointName,
) -> Result<&'a Endpoint, EndpointError> {
    endpoints
        .iter()
        .find(|e| &e.name == name)
        .ok_or_else(|| EndpointError::Unknown(name.to_string()))
}

/// A model list to fetch through the machine: the key, if any, goes to curl's stdin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelsAsk {
    pub endpoint: Endpoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<ApiKey>,
}

#[cfg(test)]
mod header_tests;
#[cfg(test)]
mod tests;
