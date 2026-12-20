//! Browser extensions (ADR 0013): profile metadata (`BrowserAddon`), validated
//! identifiers (`AddonId`), `manifest.json` inspection, Mozilla Add-ons slug/URL
//! parsing, anti-ZipSlip path validation, and guest wire requests (`AddonAsk`).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::files::Bytes;

/// Maximum number of user-installed extensions per profile.
pub const ADDONS_MAX: usize = 20;
/// Maximum size of an `.xpi` archive (50 MiB).
pub const ADDON_BYTES_MAX: usize = 50 * 1024 * 1024;
/// Maximum number of entries in an extension archive (zip-bomb guard).
pub const ADDON_FILES_MAX: usize = 10_000;
/// Maximum total unpacked size of an extension archive (200 MiB).
pub const ADDON_UNPACKED_MAX: usize = 200 * 1024 * 1024;
/// Maximum byte length of a normalized entry path inside an extension archive.
pub const ADDON_PATH_MAX: usize = 512;
/// Maximum directory nesting depth of an entry path inside an extension archive.
pub const ADDON_DEPTH_MAX: usize = 32;
/// Chunk size for streaming an `.xpi` over the guest channel (1 MiB, well under `MAX_LINE`).
pub const ADDON_CHUNK_BYTES: usize = 1024 * 1024;
/// Subdirectory under the guest profile user's home holding unpacked extensions.
pub const BROWSER_ADDONS_DIR: &str = ".local/share/browser-addons";
/// Bundled uBlock Origin directory inside the shared browser layer.
pub const BUNDLED_UBLOCK_DIR: &str = "/opt/browser/addons/UBO";

const ADDON_ID_MAX: usize = 80;
const SLUG_MAX: usize = 100;
const NAME_MAX: usize = 120;
const VERSION_MAX: usize = 64;
const PERMS_MAX: usize = 128;
/// The ids of the extensions anclav puts into the browser itself.
const RESERVED_IDS: [&str; 2] = [super::tab_list::TAB_LIST_ID, "tab-sleeper@localhost"];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AddonError {
    #[error("invalid extension identifier")]
    BadId,
    #[error("at most {ADDONS_MAX} extensions per profile")]
    TooMany,
    #[error("the extension package is larger than 50 MB")]
    TooLarge,
    #[error("extension {0} is already installed")]
    Duplicate(String),
    #[error("extension {0} is not installed")]
    NotFound(String),
    #[error("missing or unreadable manifest.json in the extension package")]
    BadManifest,
    #[error("enter a Firefox Add-ons URL (addons.mozilla.org) or add-on slug")]
    BadSource,
    #[error("the extension archive contains a disallowed path or symlink")]
    UnsafeArchive,
    #[error("the downloaded extension failed its SHA-256 check")]
    HashMismatch,
}

/// Filesystem-safe identifier for an installed extension (`~/.local/share/browser-addons/<id>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AddonId(String);

impl AddonId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Derives a safe `AddonId` from `gecko_id` (if present) or the first 16 hex
    /// characters of `sha256`.
    pub fn from_manifest_or_hash(gecko_id: Option<&str>, sha256: &str) -> Self {
        if let Some(raw) = gecko_id {
            let mut clean: String = raw
                .trim()
                .chars()
                .map(|c| {
                    let lower = c.to_ascii_lowercase();
                    if lower.is_ascii_lowercase()
                        || lower.is_ascii_digit()
                        || matches!(lower, '-' | '_' | '.')
                    {
                        lower
                    } else {
                        '-'
                    }
                })
                .collect();
            while clean.contains("..") {
                clean = clean.replace("..", ".");
            }
            let trimmed = clean.trim_matches(['.', '-']);
            if !trimmed.is_empty() {
                let bounded: String = trimmed.chars().take(ADDON_ID_MAX).collect();
                if let Ok(id) = Self::try_from(bounded) {
                    return id;
                }
            }
        }
        let prefix: String = sha256
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(16)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let fallback = if prefix.is_empty() {
            "addon-unknown".to_owned()
        } else {
            format!("addon-{prefix}")
        };
        Self(fallback)
    }
}

impl TryFrom<String> for AddonId {
    type Error = AddonError;
    fn try_from(s: String) -> Result<Self, AddonError> {
        let ok = (1..=ADDON_ID_MAX).contains(&s.len())
            && !s.starts_with('.')
            && !s.ends_with('.')
            && !s.contains("..")
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.'));
        if ok { Ok(Self(s)) } else { Err(AddonError::BadId) }
    }
}

impl TryFrom<&str> for AddonId {
    type Error = AddonError;
    fn try_from(s: &str) -> Result<Self, AddonError> {
        Self::try_from(s.to_owned())
    }
}

impl From<AddonId> for String {
    fn from(id: AddonId) -> Self {
        id.0
    }
}

const fn on() -> bool {
    true
}

/// An extension installed in a profile's browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserAddon {
    pub id: AddonId,
    pub name: String,
    pub version: String,
    pub sha256: String,
    #[serde(default = "on")]
    pub enabled: bool,
}

/// Metadata extracted from an extension's `manifest.json` before install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonManifest {
    pub id: AddonId,
    pub name: String,
    pub version: String,
    pub permissions: Vec<String>,
    pub host_permissions: Vec<String>,
}

/// What the host asks the guest to do with browser extensions while the browser is closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum AddonAsk {
    /// Starts a chunked `.xpi` upload for `id`.
    Begin { id: AddonId, size: u64, sha256: String },
    /// Appends one chunk (at most [`ADDON_CHUNK_BYTES`]) to `transfer`.
    Chunk { transfer: u64, bytes: Bytes },
    /// Verifies SHA-256 and extracts `transfer` into `~/.local/share/browser-addons/<id>/`.
    Finish { transfer: u64 },
    /// Cancels an in-progress upload and removes its staging file.
    Cancel { transfer: u64 },
    /// Removes `~/.local/share/browser-addons/<id>/`.
    Remove { id: AddonId },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "done", rename_all = "snake_case")]
pub enum AddonAnswer {
    Transfer { transfer: u64 },
    Done,
}

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    crate::hex_util::hex_encode(&Sha256::digest(bytes))
}

/// Checks that `s` is a valid 64-char lowercase hex SHA-256 digest.
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && crate::hex_util::is_lower_hex(s)
}

/// Parses either a Firefox Add-ons URL (`https://addons.mozilla.org/.../addon/<slug>/...`)
/// or a plain add-on slug (`ublock-origin`).
pub fn parse_amo_slug(input: &str) -> Result<String, AddonError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AddonError::BadSource);
    }
    let slug = if let Some(rest) = trimmed.strip_prefix("https://") {
        let Some((host, path)) = rest.split_once('/') else {
            return Err(AddonError::BadSource);
        };
        if !host.eq_ignore_ascii_case("addons.mozilla.org") {
            return Err(AddonError::BadSource);
        }
        let path = path.split(['?', '#']).next().unwrap_or("");
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let Some(pos) = segments.iter().position(|s| *s == "addon") else {
            return Err(AddonError::BadSource);
        };
        *segments.get(pos + 1).ok_or(AddonError::BadSource)?
    } else if trimmed.contains("://") || trimmed.contains('/') {
        return Err(AddonError::BadSource);
    } else {
        trimmed
    };
    let ok = (1..=SLUG_MAX).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(slug.to_owned())
    } else {
        Err(AddonError::BadSource)
    }
}

/// Validates a relative path inside a ZIP/`.xpi` archive (anti-ZipSlip,
/// bounded length and nesting depth).
pub fn validate_archive_entry_path(raw: &str) -> Result<String, AddonError> {
    let path = raw.trim_end_matches('/');
    if path.is_empty()
        || path.len() > ADDON_PATH_MAX
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.contains('\\')
        || raw.contains('\0')
        || raw.contains(':')
    {
        return Err(AddonError::UnsafeArchive);
    }
    let mut depth = 0usize;
    for part in path.split('/') {
        depth += 1;
        if depth > ADDON_DEPTH_MAX || part.is_empty() || part == "." || part == ".." {
            return Err(AddonError::UnsafeArchive);
        }
    }
    Ok(path.to_owned())
}

/// The extension's own id (`browser_specific_settings.gecko.id`, or the older
/// `applications.gecko.id`) as the browser knows it, from `manifest.json` bytes:
/// `None` when it names none, or one the browser would not take as an id
/// (`{uuid}` or `name@domain`, so never a pattern such as `*`).
pub fn manifest_gecko_id(manifest_json: &[u8]) -> Option<String> {
    let clean = manifest_json
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(manifest_json);
    let val: serde_json::Value = serde_json::from_slice(clean).ok()?;
    gecko_id_of(&val).filter(|id| is_gecko_id(id)).map(str::to_owned)
}

fn gecko_id_in<'a>(m: &'a serde_json::Value, root: &str) -> Option<&'a str> {
    m.get(root)?
        .get("gecko")?
        .get("id")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn gecko_id_of(m: &serde_json::Value) -> Option<&str> {
    gecko_id_in(m, "browser_specific_settings").or_else(|| gecko_id_in(m, "applications"))
}

/// The browser's own rule for an extension id: a `{uuid}` or `name@domain`
/// of letters, digits, `-`, `.`, `_`.
fn is_gecko_id(id: &str) -> bool {
    let plain = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
    };
    if let Some(uuid) = id.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        return uuid.len() == 36 && uuid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    }
    id.len() <= ADDON_ID_MAX
        && id
            .split_once('@')
            .is_some_and(|(name, domain)| plain(name) && !domain.is_empty() && plain(domain))
}

/// Parses `manifest.json` bytes (optionally resolving `__MSG_key__` against
/// `messages_json` from `_locales/en/messages.json`).
pub fn parse_manifest(
    manifest_json: &[u8],
    messages_json: Option<&[u8]>,
    sha256: &str,
) -> Result<AddonManifest, AddonError> {
    let clean = manifest_json
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(manifest_json);
    let val: serde_json::Value = serde_json::from_slice(clean).map_err(|_| AddonError::BadManifest)?;
    let obj = val.as_object().ok_or(AddonError::BadManifest)?;
    let raw_name = obj
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .trim();
    let version = obj
        .get("version")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .trim();
    if raw_name.is_empty() || version.is_empty() {
        return Err(AddonError::BadManifest);
    }
    let resolved_name = resolve_msg(raw_name, messages_json).unwrap_or_else(|| raw_name.to_owned());
    let name: String = resolved_name.trim().chars().take(NAME_MAX).collect();
    let version: String = version.chars().take(VERSION_MAX).collect();
    // Our own extensions' ids are ours: one of the person's by that id would
    // stand in for them (and the tab list's native messaging host).
    let reserved = |root| {
        gecko_id_in(&val, root).is_some_and(|id| RESERVED_IDS.iter().any(|r| id.eq_ignore_ascii_case(r)))
    };
    if reserved("browser_specific_settings") || reserved("applications") {
        return Err(AddonError::BadId);
    }
    let id = AddonId::from_manifest_or_hash(gecko_id_of(&val), sha256);
    let mut permissions = Vec::new();
    let mut host_permissions = Vec::new();
    for entry in str_array(obj.get("permissions")) {
        if is_host_pattern(entry) {
            push_unique(&mut host_permissions, entry);
        } else {
            push_unique(&mut permissions, entry);
        }
    }
    for entry in str_array(obj.get("host_permissions")) {
        push_unique(&mut host_permissions, entry);
    }
    Ok(AddonManifest {
        id,
        name,
        version,
        permissions,
        host_permissions,
    })
}

fn str_array(v: Option<&serde_json::Value>) -> Vec<&str> {
    v.and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default()
}

fn is_host_pattern(perm: &str) -> bool {
    perm == "<all_urls>" || perm.contains("://")
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    let trimmed = item.trim();
    if !trimmed.is_empty() && list.len() < PERMS_MAX && !list.iter().any(|x| x == trimmed) {
        list.push(trimmed.to_owned());
    }
}

fn resolve_msg(name: &str, messages_json: Option<&[u8]>) -> Option<String> {
    let key = name.strip_prefix("__MSG_")?.strip_suffix("__")?;
    let bytes = messages_json?;
    let clean = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let msgs: serde_json::Value = serde_json::from_slice(clean).ok()?;
    let map = msgs.as_object()?;
    let entry = map.get(key).or_else(|| {
        map.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    })?;
    let text = entry.get("message")?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
#[path = "addons_tests.rs"]
mod tests;
