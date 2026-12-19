//! What each harness's own files say of who is signed in (ADR 0010). Each file
//! is decoded into the few fields wanted: everything else in it, its tokens
//! included, is skipped by the decoder and never kept. Formats as the tools
//! wrote them (Claude Code 2.1, Codex 0.174, Copilot CLI 1.0, Cursor agent
//! 2026.12, `OpenCode` 2.2); a field a tool does not keep, or a file it changed,
//! leaves just «signed in». Whether a file holds a sign-in at all is read the
//! same way: the token's field is there and not empty, never what it says.

use std::collections::{BTreeMap, BTreeSet};

use anclav_domain::{AccountText, SqlValue, SqlitePages, from_jsonc, plan_title, read_sqlite_table_in};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Map, Value};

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

/// A string that is there and not only blanks.
fn filled(s: Option<&str>) -> bool {
    s.is_some_and(|s| !s.trim().is_empty())
}

#[derive(Deserialize)]
struct ClaudeConfig {
    #[serde(rename = "oauthAccount")]
    account: Option<ClaudeAccount>,
    /// The Console's API key `claude auth login --console` keeps here where
    /// the system has no keychain.
    #[serde(rename = "primaryApiKey")]
    key: Option<String>,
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
    #[serde(rename = "accessToken")]
    access: Option<String>,
    #[serde(rename = "refreshToken")]
    refresh: Option<String>,
}

/// Checked variant of [`claude_has_token`]: `Err(())` when JSON is corrupt.
pub(crate) fn claude_has_token_checked(credentials: &[u8]) -> Result<bool, ()> {
    let parsed = serde_json::from_slice::<ClaudeCredentials>(credentials).map_err(|_| ())?;
    Ok(parsed
        .oauth
        .is_some_and(|o| filled(o.access.as_deref()) || filled(o.refresh.as_deref())))
}

/// Claude Code is signed in to an account: its credentials hold a token (its
/// logout can leave the plan there without one).
#[cfg(test)]
pub fn claude_has_token(credentials: &[u8]) -> bool {
    claude_has_token_checked(credentials).unwrap_or(false)
}

/// Checked variant of [`claude_has_key`]: `Err(())` when JSON is corrupt.
pub(crate) fn claude_has_key_checked(config: &[u8]) -> Result<bool, ()> {
    let parsed = serde_json::from_slice::<ClaudeConfig>(config).map_err(|_| ())?;
    Ok(filled(parsed.key.as_deref()))
}

/// Claude Code is signed in with the Console's API key.
#[cfg(test)]
pub fn claude_has_key(config: &[u8]) -> bool {
    claude_has_key_checked(config).unwrap_or(false)
}

/// Claude Code: the account in `~/.claude.json`, the plan beside the token in
/// `~/.claude/.credentials.json`.
pub fn claude(config: Option<&[u8]>, credentials: Option<&[u8]>) -> Who {
    let account = config
        .and_then(|c| serde_json::from_slice::<ClaudeConfig>(c).ok())
        .and_then(|c| c.account);
    let plan = credentials
        .and_then(|c| serde_json::from_slice::<ClaudeCredentials>(c).ok())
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

/// What Codex 0.174 keeps in `auth.json` (`AuthDotJson`): any of them is a
/// sign-in; a file of nulls is none.
#[derive(Deserialize)]
struct CodexStore {
    #[serde(rename = "OPENAI_API_KEY")]
    api_key: Option<String>,
    personal_access_token: Option<String>,
    tokens: Option<IgnoredAny>,
    agent_identity: Option<IgnoredAny>,
    bedrock_api_key: Option<IgnoredAny>,
    bedrock_access_keys: Option<IgnoredAny>,
}

/// Checked variant of [`codex_signed_in`]: `Err(())` when JSON is corrupt.
pub(crate) fn codex_signed_in_checked(auth: &[u8]) -> Result<bool, ()> {
    let a = serde_json::from_slice::<CodexStore>(auth).map_err(|_| ())?;
    Ok(filled(a.api_key.as_deref())
        || filled(a.personal_access_token.as_deref())
        || a.tokens.is_some()
        || a.agent_identity.is_some()
        || a.bedrock_api_key.is_some()
        || a.bedrock_access_keys.is_some())
}

/// Codex is signed in: `auth.json` holds a key or a sign-in's tokens.
#[cfg(test)]
pub fn codex_signed_in(auth: &[u8]) -> bool {
    codex_signed_in_checked(auth).unwrap_or(false)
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

/// The keys Copilot CLI keeps its sign-in under, every spelling.
pub const COPILOT_SIGN_IN: [&str; 6] = [
    "last_logged_in_user",
    "logged_in_users",
    "copilot_tokens",
    "lastLoggedInUser",
    "loggedInUsers",
    "copilotTokens",
];

/// A tool's settings: JSONC, comments and trailing commas allowed
/// (Copilot's); strict JSON (Claude Code's, which can be large) is read as it
/// is.
pub fn json_settings(config: &[u8], comments: bool) -> Option<Map<String, Value>> {
    if comments {
        from_jsonc(std::str::from_utf8(config).ok()?)
    } else {
        serde_json::from_slice(config).ok()
    }
}

/// A user's `login`, when the value names one.
fn login(user: &Value) -> Option<&str> {
    user.get("login")?.as_str().filter(|l| !l.trim().is_empty())
}

/// Checked variant of [`copilot`]: `Err(())` when JSONC is corrupt.
pub(crate) fn copilot_checked(config: &[u8]) -> Result<Option<Who>, ()> {
    let c = json_settings(config, true).ok_or(())?;
    let last = ["lastLoggedInUser", "last_logged_in_user"]
        .into_iter()
        .filter_map(|k| c.get(k));
    let listed = ["loggedInUsers", "logged_in_users"]
        .into_iter()
        .filter_map(|k| c.get(k)?.as_array())
        .flatten();
    let Some(user) = last.chain(listed).find_map(login) else {
        return Ok(None);
    };
    Ok(Some(Who {
        who: AccountText::fit(user),
        plan: None,
    }))
}

/// Copilot CLI keeps its settings in `~/.copilot/config.json` too: it is
/// signed in only while a GitHub user is named there, under either spelling
/// of its keys (`lastLoggedInUser` in newer versions). A key of another shape
/// is passed over, not taken as the end. `None`: not signed in.
#[cfg(test)]
pub fn copilot(config: &[u8]) -> Option<Who> {
    copilot_checked(config).ok().flatten()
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

/// What Cursor agent keeps in `auth.json`: its tokens, or where else it put
/// them (`storedIn`, with a keyring).
#[derive(Deserialize)]
struct CursorStore {
    #[serde(rename = "accessToken")]
    access: Option<String>,
    #[serde(rename = "refreshToken")]
    refresh: Option<String>,
    #[serde(rename = "storedIn")]
    stored_in: Option<String>,
}

/// Checked variant of [`cursor_signed_in`]: `Err(())` when JSON is corrupt.
pub(crate) fn cursor_signed_in_checked(auth: &[u8]) -> Result<bool, ()> {
    let a = serde_json::from_slice::<CursorStore>(auth).map_err(|_| ())?;
    Ok(filled(a.access.as_deref()) || filled(a.refresh.as_deref()) || filled(a.stored_in.as_deref()))
}

/// Cursor agent is signed in: `auth.json` holds its token, or says where.
#[cfg(test)]
pub fn cursor_signed_in(auth: &[u8]) -> bool {
    cursor_signed_in_checked(auth).unwrap_or(false)
}

/// Cursor agent: the account in its `cli-config.json`, beside its token's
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

/// `OpenCode` v2.2+ `integration_id`s of `opencode.db`'s credentials: only the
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

/// Pure-Rust reader for `OpenCode` v2.2+ `opencode.db` (`credential` table),
/// a page at a time from wherever its pages come; used when the `sqlite3` CLI
/// is unavailable. Every row counts: `active` only picks which of an
/// integration's credentials it uses (`Credential.list` orders by it), and
/// rows it imported have none. Its `integration_id`s; `None`: the table could
/// not be read, or not all of it (more rows than the reader takes).
pub fn opencode_db_ids<S: SqlitePages + ?Sized>(db: &S, wal: Option<&[u8]>) -> Option<Vec<String>> {
    let table = read_sqlite_table_in(db, wal, "credential").filter(|t| !t.truncated)?;
    let id_col = table.col_index("integration_id")?;
    Some(
        table
            .rows
            .iter()
            .filter_map(|row| row.get(id_col).and_then(SqlValue::as_text).map(ToOwned::to_owned))
            .collect(),
    )
}

/// Checked variant of [`opencode`]: `Err(())` when JSON is corrupt.
#[allow(
    clippy::zero_sized_map_values,
    reason = "only the providers' names are wanted: their sign-ins are skipped, never kept"
)]
pub(crate) fn opencode_checked(auth: &[u8]) -> Result<Option<Who>, ()> {
    let providers = serde_json::from_slice::<BTreeMap<String, IgnoredAny>>(auth).map_err(|_| ())?;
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
        return Ok(None);
    }
    Ok(Some(Who {
        who: AccountText::fit(&names.join(", ")),
        plan: None,
    }))
}

/// Legacy `OpenCode` `auth.json`: keeps a sign-in per provider in one file and
/// no account name; the providers it is signed in to stand for whom. `None`: none.
#[cfg(test)]
pub fn opencode(auth: &[u8]) -> Option<Who> {
    opencode_checked(auth).ok().flatten()
}

/// The bytes of base64url text without padding (a JWT's part); `None` when it
/// is not that.
fn base64url(s: &str) -> Option<Vec<u8>> {
    let trimmed = s.trim_end_matches('=');
    URL_SAFE_NO_PAD
        .decode(trimmed)
        .or_else(|_| STANDARD_NO_PAD.decode(trimmed))
        .ok()
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
