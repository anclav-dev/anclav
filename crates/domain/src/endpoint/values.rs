//! The plain values of an endpoint, each checked where it is made: they are written
//! into the harnesses' JSON and TOML files and into a launcher without escaping.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{EndpointError, EndpointKind, HEADERS_MAX, HEADERS_TOTAL_BYTES_MAX, MODELS_MAX};
use crate::harness::VarName;
use crate::provider::Provider;

const NAME_MAX: usize = 32;
/// Ids Codex keeps for its own providers (Config reference, `model_providers`).
const CODEX_OWN: [&str; 6] = [
    "openai",
    "ollama",
    "lmstudio",
    "amazon-bedrock",
    "amazon-bedrock-runtime",
    "gcp",
];
const MODEL_MAX: usize = 128;
const HEADER_NAME_MAX: usize = 64;
const HEADER_VALUE_MAX: usize = 256;

/// Credential and HTTP framing/control header names refused in plaintext endpoint
/// metadata (secrets belong in the encrypted vault; framing headers prevent smuggling).
const FORBIDDEN_HEADERS: [&str; 15] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "x-api-key",
    "x-goog-api-key",
    "api-key",
    "x-auth-token",
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "upgrade",
    "te",
    "proxy-connection",
    "keep-alive",
];

/// A custom HTTP header (`name: value`) attached to an endpoint, validated so it
/// is safe in HTTP requests, JSON/TOML configs, and single-quoted shell assignments.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "RawHeader")]
pub struct EndpointHeader {
    pub name: String,
    pub value: String,
}

#[derive(Deserialize)]
struct RawHeader {
    name: String,
    value: String,
}

impl TryFrom<RawHeader> for EndpointHeader {
    type Error = EndpointError;
    fn try_from(r: RawHeader) -> Result<Self, EndpointError> {
        Self::new(&r.name, &r.value)
    }
}

impl EndpointHeader {
    pub fn new(name: &str, value: &str) -> Result<Self, EndpointError> {
        let name = name.trim().to_owned();
        let value = value.trim().to_owned();
        let name_ok = (1..=HEADER_NAME_MAX).contains(&name.len())
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !FORBIDDEN_HEADERS.iter().any(|f| name.eq_ignore_ascii_case(f));
        let value_ok = (1..=HEADER_VALUE_MAX).contains(&value.len())
            && value
                .bytes()
                .all(|b| (0x20..=0x7e).contains(&b) && !matches!(b, b'\'' | b'\\' | b'$' | b'`' | b'"'));
        if name_ok && value_ok {
            Ok(Self { name, value })
        } else {
            Err(EndpointError::BadHeader(name))
        }
    }
}

/// Validates and deduplicates custom headers (case-insensitively by name, keeping the last).
pub fn normalize_headers(headers: Vec<EndpointHeader>) -> Result<Vec<EndpointHeader>, EndpointError> {
    let mut kept: Vec<EndpointHeader> = Vec::with_capacity(headers.len());
    for h in headers {
        if let Some(pos) = kept
            .iter()
            .position(|existing| existing.name.eq_ignore_ascii_case(&h.name))
        {
            kept[pos] = h;
        } else {
            kept.push(h);
        }
    }
    if kept.len() > HEADERS_MAX {
        return Err(EndpointError::TooManyHeaders);
    }
    let combined_bytes: usize = kept
        .iter()
        .enumerate()
        .map(|(i, h)| usize::from(i > 0) * 2 + h.name.len() + 2 + h.value.len())
        .sum();
    if combined_bytes > HEADERS_TOTAL_BYTES_MAX {
        return Err(EndpointError::TooManyHeaders);
    }
    Ok(kept)
}

/// An endpoint's name, also its id in every harness and the stem of its key's
/// variable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EndpointName(String);

impl EndpointName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The variable its key is set as in every session: `deep-seek` → `DEEP_SEEK_API_KEY`.
    pub fn key_var(&self) -> VarName {
        let stem = self.0.to_ascii_uppercase().replace('-', "_");
        VarName::try_from(format!("{stem}_API_KEY")).unwrap_or_else(|_| unreachable!("checked when made"))
    }
}

impl TryFrom<String> for EndpointName {
    type Error = EndpointError;
    fn try_from(s: String) -> Result<Self, EndpointError> {
        let ok = (1..=NAME_MAX).contains(&s.len())
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !ok {
            return Err(EndpointError::BadName);
        }
        let name = Self(s);
        let var = name.key_var();
        let taken = CODEX_OWN.contains(&name.as_str())
            || Provider::ALL
                .iter()
                .any(|p| p.id() == name.as_str() || p.variables().contains(&var.as_str()));
        if taken {
            return Err(EndpointError::Reserved(name.0));
        }
        Ok(name)
    }
}

impl From<EndpointName> for String {
    fn from(n: EndpointName) -> Self {
        n.0
    }
}

impl fmt::Display for EndpointName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A model's id as its endpoint names it (`deepseek-chat`, `qwen/qwen3-coder:free`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ModelId(String);

impl ModelId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ModelId {
    type Error = EndpointError;
    fn try_from(s: String) -> Result<Self, EndpointError> {
        let ok = (1..=MODEL_MAX).contains(&s.len())
            && s.starts_with(|c: char| c.is_ascii_alphanumeric())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:/@+-".contains(&b));
        if ok {
            Ok(Self(s))
        } else {
            Err(EndpointError::BadModel(s))
        }
    }
}

impl From<ModelId> for String {
    fn from(m: ModelId) -> Self {
        m.0
    }
}

/// The ids of an `OpenAI` or Anthropic model list (`{"data":[{"id":…},…]}`), each
/// once, in its order; ids that are not plain are skipped.
pub fn parse_model_list(body: &[u8]) -> Result<Vec<ModelId>, EndpointError> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|_| EndpointError::BadList)?;
    let data = v
        .get("data")
        .and_then(|d| d.as_array())
        .ok_or(EndpointError::BadList)?;
    let mut ids: Vec<ModelId> = Vec::new();
    for id in data.iter().filter_map(|m| m.get("id")?.as_str()) {
        if let Ok(m) = ModelId::try_from(id.to_owned())
            && !ids.contains(&m)
        {
            ids.push(m);
        }
        if ids.len() == MODELS_MAX {
            break;
        }
    }
    Ok(ids)
}

/// Parses a model list for `kind`: `OpenAI`/Anthropic (`{"data":[{"id":…}]}`)
/// or Gemini (`{"models":[{"name":"models/…"}]}`).
pub fn parse_model_list_for(kind: EndpointKind, body: &[u8]) -> Result<Vec<ModelId>, EndpointError> {
    if kind != EndpointKind::Gemini {
        return parse_model_list(body);
    }
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|_| EndpointError::BadList)?;
    if v.get("data").is_some() {
        return parse_model_list(body);
    }
    let models = v
        .get("models")
        .and_then(|d| d.as_array())
        .ok_or(EndpointError::BadList)?;
    let mut ids: Vec<ModelId> = Vec::new();
    for raw in models.iter().filter_map(|m| m.get("name")?.as_str()) {
        let stripped = raw.strip_prefix("models/").unwrap_or(raw);
        if let Ok(m) = ModelId::try_from(stripped.to_owned())
            && !ids.contains(&m)
        {
            ids.push(m);
        }
        if ids.len() == MODELS_MAX {
            break;
        }
    }
    Ok(ids)
}
