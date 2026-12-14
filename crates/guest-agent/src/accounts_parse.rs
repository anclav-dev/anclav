//! What each harness's own files say of who is signed in (ADR 0010). Each file
//! is decoded into the few fields wanted: everything else in it, its tokens
//! included, is skipped by the decoder and never kept. Formats as the tools
//! wrote them (Claude Code 2.1, Codex 0.174, Copilot CLI 1.0, Cursor agent
//! 2026.12, `OpenCode` 2.2); a field a tool does not keep, or a file it changed,
//! leaves just «signed in».

use std::collections::{BTreeMap, BTreeSet};

use anclav_domain::{AccountText, SqlValue, plan_title, read_sqlite_table};
use serde::Deserialize;
use serde::de::IgnoredAny;

/// Whom an account is of and on what plan, each when the files tell.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub who: Option<AccountText>,
    pub plan: Option<AccountText>,
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "taken as the decoder gives it, in `find_map`"
)]
fn text(s: Option<String>) -> Option<AccountText> {
    s.as_deref().and_then(AccountText::fit)
}

/// The first of `names` fit to show.
fn first(names: impl IntoIterator<Item = Option<String>>) -> Option<AccountText> {
    names.into_iter().find_map(text)
}

#[derive(Deserialize)]
struct ClaudeConfig {
    #[serde(rename = "oauthAccount")]
    account: Option<ClaudeAccount>,
}

#[derive(Deserialize)]
struct ClaudeAccount {
    #[serde(rename = "emailAddress")]
    email: Option<String>,
    #[serde(rename = "displayName")]
    name: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeCredentials {
    #[serde(rename = "claudeAiOauth")]
    oauth: Option<ClaudeOauth>,
}

#[derive(Deserialize)]
struct ClaudeOauth {
    #[serde(rename = "subscriptionType")]
    subscription: Option<String>,
}

/// Claude Code: the account in `~/.claude.json`, the plan beside the token in
/// `~/.claude/.credentials.json`.
pub fn claude(config: Option<&[u8]>, credentials: &[u8]) -> Who {
    let account = config
        .and_then(|c| serde_json::from_slice::<ClaudeConfig>(c).ok())
        .and_then(|c| c.account);
    let plan = serde_json::from_slice::<ClaudeCredentials>(credentials)
        .ok()
        .and_then(|c| c.oauth?.subscription);
    Who {
        who: account.and_then(|a| first([a.email, a.name])),
        plan: plan.as_deref().and_then(plan_title),
    }
}

#[derive(Deserialize)]
struct CodexAuth {
    tokens: Option<CodexTokens>,
}

#[derive(Deserialize)]
struct CodexTokens {
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct CodexClaims {
    email: Option<String>,
    #[serde(rename = "https://api.openai.com/auth")]
    auth: Option<CodexPlan>,
}

#[derive(Deserialize)]
struct CodexPlan {
    chatgpt_plan_type: Option<String>,
}

/// Codex: the email and the `ChatGPT` plan are claims of the sign-in's ID token
/// in `~/.codex/auth.json`, read here and dropped; an API key tells nothing.
pub fn codex(auth: &[u8]) -> Who {
    let claims = serde_json::from_slice::<CodexAuth>(auth)
        .ok()
        .and_then(|a| a.tokens?.id_token)
        .and_then(|jwt| jwt.split('.').nth(1).and_then(base64url))
        .and_then(|body| serde_json::from_slice::<CodexClaims>(&body).ok());
    let Some(claims) = claims else {
        return Who::default();
    };
    Who {
        who: text(claims.email),
        plan: claims
            .auth
            .and_then(|a| a.chatgpt_plan_type)
            .as_deref()
            .and_then(plan_title),
    }
}

#[derive(Deserialize)]
struct CopilotConfig {
    last_logged_in_user: Option<GitHubUser>,
    #[serde(default)]
    logged_in_users: Vec<GitHubUser>,
}

#[derive(Deserialize)]
struct GitHubUser {
    login: Option<String>,
}

/// Copilot CLI keeps its settings in `~/.copilot/config.json` too: it is
/// signed in only while a GitHub user is named there. `None`: not signed in.
pub fn copilot(config: &[u8]) -> Option<Who> {
    let c = serde_json::from_slice::<CopilotConfig>(config).ok()?;
    let user = c
        .last_logged_in_user
        .or_else(|| c.logged_in_users.into_iter().next())?;
    Some(Who {
        who: text(user.login),
        plan: None,
    })
}

#[derive(Deserialize)]
struct CursorConfig {
    #[serde(rename = "authInfo")]
    auth: Option<CursorAuth>,
}

#[derive(Deserialize)]
struct CursorAuth {
    email: Option<String>,
    #[serde(rename = "displayName")]
    name: Option<String>,
}

/// Cursor agent: the account in `~/.cursor/cli-config.json`, beside its token's
/// file.
pub fn cursor(config: Option<&[u8]>) -> Who {
    let auth = config
        .and_then(|c| serde_json::from_slice::<CursorConfig>(c).ok())
        .and_then(|c| c.auth);
    Who {
        who: auth.and_then(|a| first([a.email, a.name])),
        plan: None,
    }
}

/// `OpenCode` v2.2+ active `integration_id` rows from `opencode.db`: only the
/// provider IDs stand for whom (credential values are never read). `None`: none.
pub fn opencode_ids(ids: &[String]) -> Option<Who> {
    let mut valid = BTreeSet::new();
    for id in ids {
        if !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            valid.insert(id.as_str());
        }
    }
    if valid.is_empty() {
        return None;
    }
    let joined: Vec<&str> = valid.into_iter().collect();
    Some(Who {
        who: AccountText::fit(&joined.join(", ")),
        plan: None,
    })
}

/// Pure-Rust in-memory reader for `OpenCode` v2.2+ `opencode.db` (`credential`
/// table, active rows only); used when the `sqlite3` CLI is unavailable.
pub fn opencode_db_bytes(db: &[u8]) -> Option<Who> {
    let table = read_sqlite_table(db, "credential")?;
    let id_col = table.col_index("integration_id")?;
    let active_col = table.col_index("active");
    let mut ids = Vec::new();
    for row in &table.rows {
        let is_active = active_col
            .and_then(|idx| row.get(idx))
            .and_then(SqlValue::as_i64)
            .is_none_or(|v| v == 1);
        if !is_active {
            continue;
        }
        if let Some(id) = row.get(id_col).and_then(SqlValue::as_text) {
            ids.push(id.to_owned());
        }
    }
    opencode_ids(&ids)
}

/// Legacy `OpenCode` `auth.json`: keeps a sign-in per provider in one file and
/// no account name; the providers it is signed in to stand for whom. `None`: none.
#[allow(
    clippy::zero_sized_map_values,
    reason = "only the providers' names are wanted: their sign-ins are skipped, never kept"
)]
pub fn opencode(auth: &[u8]) -> Option<Who> {
    let providers = serde_json::from_slice::<BTreeMap<String, IgnoredAny>>(auth).ok()?;
    let names: Vec<&str> = providers
        .keys()
        .map(String::as_str)
        .filter(|k| {
            !k.is_empty()
                && k.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .collect();
    if providers.is_empty() {
        return None;
    }
    Some(Who {
        who: AccountText::fit(&names.join(", ")),
        plan: None,
    })
}

/// The bytes of base64url text without padding (a JWT's part); `None` when it
/// is not that.
fn base64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in s.trim_end_matches('=').bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        // Only the bits not yet passed out are kept: at most 13.
        acc = ((acc << 6) | u32::from(v)) & 0xFFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "accounts_parse_tests.rs"]
mod tests;
