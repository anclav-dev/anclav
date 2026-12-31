//! Model providers and their API keys (ADR 0011). A key is a secret: kept in the
//! vault with the exit's, handed to the machine's sessions in memory only, never
//! printed (its `Debug` hides it and it has no `Display`).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::variables::SecretValue;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProviderError {
    #[error("unknown provider {0}; one of: {list}", list = Provider::ids())]
    Unknown(String),
    #[error("an API key is 8–512 letters, digits and `_ - . : /`, on one line")]
    BadKey,
}

/// A provider whose key a harness reads from its environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
    Google,
    Xai,
    Moonshot,
    #[serde(rename = "openrouter")]
    OpenRouter,
    #[serde(rename = "github")]
    GitHub,
}

impl Provider {
    pub const ALL: [Self; 7] = [
        Self::Anthropic,
        Self::OpenAi,
        Self::Google,
        Self::Xai,
        Self::Moonshot,
        Self::OpenRouter,
        Self::GitHub,
    ];

    /// The id used on the command line and in stored profiles.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Google => "google",
            Self::Xai => "xai",
            Self::Moonshot => "moonshot",
            Self::OpenRouter => "openrouter",
            Self::GitHub => "github",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Anthropic => "Anthropic",
            Self::OpenAi => "OpenAI",
            Self::Google => "Google Gemini",
            Self::Xai => "xAI",
            Self::Moonshot => "Moonshot (Kimi)",
            Self::OpenRouter => "OpenRouter",
            Self::GitHub => "GitHub Copilot",
        }
    }

    /// The variables its key is set as in every session: the names the harnesses
    /// of the catalog read (`OpenCode` reads the models.dev names).
    pub const fn variables(self) -> &'static [&'static str] {
        match self {
            Self::Anthropic => &["ANTHROPIC_API_KEY"],
            // Codex reads the second in `codex exec`.
            Self::OpenAi => &["OPENAI_API_KEY", "CODEX_API_KEY"],
            Self::Google => &["GEMINI_API_KEY", "GOOGLE_GENERATIVE_AI_API_KEY"],
            Self::Xai => &["XAI_API_KEY"],
            Self::Moonshot => &["MOONSHOT_API_KEY"],
            Self::OpenRouter => &["OPENROUTER_API_KEY"],
            // A fine-grained token with "Copilot Requests"; not GH_TOKEN, which
            // would give every other GitHub tool the account too.
            Self::GitHub => &["COPILOT_GITHUB_TOKEN"],
        }
    }

    /// The host its API is on: what a harness reading its key needs to reach
    /// (ADR 0022). A tool host no preset refuses.
    pub const fn api_host(self) -> &'static str {
        match self {
            Self::Anthropic => "api.anthropic.com",
            Self::OpenAi => "api.openai.com",
            Self::Google => "generativelanguage.googleapis.com",
            Self::Xai => "api.x.ai",
            Self::Moonshot => "api.moonshot.ai",
            Self::OpenRouter => "openrouter.ai",
            Self::GitHub => "api.githubcopilot.com",
        }
    }

    fn ids() -> String {
        Self::ALL.map(Self::id).join(", ")
    }
}

impl std::str::FromStr for Provider {
    type Err = ProviderError;
    fn from_str(s: &str) -> Result<Self, ProviderError> {
        Self::ALL
            .into_iter()
            .find(|p| p.id() == s)
            .ok_or_else(|| ProviderError::Unknown(s.to_owned()))
    }
}

const KEY_MIN: usize = 8;
const KEY_MAX: usize = 512;

/// An API key: plain characters only, so it is set without quoting anywhere.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ApiKey(String);

impl ApiKey {
    /// The key itself, for the one place that hands it on.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ApiKey {
    type Error = ProviderError;
    fn try_from(s: String) -> Result<Self, ProviderError> {
        let ok = (KEY_MIN..=KEY_MAX).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.:/".contains(&b));
        if ok {
            Ok(Self(s))
        } else {
            Err(ProviderError::BadKey)
        }
    }
}

impl From<ApiKey> for String {
    fn from(mut k: ApiKey) -> Self {
        std::mem::take(&mut k.0)
    }
}

impl Drop for ApiKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl ZeroizeOnDrop for ApiKey {}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(***)")
    }
}

/// A secret variable of the machine's sessions: a name and a key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretVar {
    pub name: String,
    pub value: SecretValue,
}

impl fmt::Debug for SecretVar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretVar({}=***)", self.name)
    }
}

/// The variables the keys are set as, in a stable order.
pub fn session_secrets(keys: &BTreeMap<Provider, ApiKey>) -> Vec<SecretVar> {
    keys.iter()
        .flat_map(|(p, key)| {
            p.variables().iter().map(|name| SecretVar {
                name: (*name).to_owned(),
                value: key.clone().into(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_plain_and_never_shown() {
        fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
        let k = ApiKey::try_from("sk-ant-api03-AbC_d.e".to_owned()).unwrap();
        wiped_on_drop(&k);
        assert_eq!(format!("{k:?}"), "ApiKey(***)");
        for bad in [
            "short",
            "has space key",
            "quote'key12",
            "new\nline12",
            &"a".repeat(513),
        ] {
            assert_eq!(
                ApiKey::try_from(bad.to_owned()),
                Err(ProviderError::BadKey),
                "{bad:?}"
            );
        }
        let vars = session_secrets(&[(Provider::OpenAi, k)].into());
        let names: Vec<&str> = vars.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["OPENAI_API_KEY", "CODEX_API_KEY"]);
        assert!(!format!("{vars:?}").contains("sk-ant"));
    }

    #[test]
    fn ids_round_trip() {
        for p in Provider::ALL {
            assert_eq!(p.id().parse::<Provider>(), Ok(p));
            let json = serde_json::to_string(&p).unwrap();
            assert_eq!(json, format!("\"{}\"", p.id()));
        }
        assert!("vim".parse::<Provider>().is_err());
    }
}
