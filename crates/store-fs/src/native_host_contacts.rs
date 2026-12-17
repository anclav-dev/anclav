//! Which browsers' extensions have talked to the native host, in which version
//! and when last: the extension names its browser and its version in what it
//! sends (on install, at browser start, hourly and when its popup opens), the
//! host keeps the last of each here, and Settings tells from it whether the
//! extension is in a browser, up to date, and still heard from (one removed
//! from its browser falls silent). Only a known browser and a plain version
//! are kept; the file is written when the version changes or the last time
//! kept is older than [`CONTACT_REFRESH_SECS`].

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{Map, Value, json};

use super::status::read_regular_manifest;
use super::{NativeHostError, atomic_write, browser_app};
use crate::json::PRIVATE_FILE;

/// The data directory's record of the browsers the extension talked from.
pub const CONTACTS_FILE: &str = "browser-extension-contacts.json";
/// How stale the kept time of a contact may get before a new one is written
/// (the extension talks at least hourly while its browser runs).
pub const CONTACT_REFRESH_SECS: u64 = 60 * 60;
const MAX_VERSION_PARTS: usize = 4;
const MAX_PART_DIGITS: usize = 5;

/// What the extension in one browser last said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionContact {
    /// The version it named.
    pub version: String,
    /// When, in seconds since the Unix epoch.
    pub seen_unix: u64,
}

/// Browser id ([`super::BROWSER_APPS`]) to what its extension last said. An
/// entry an older app wrote (a version alone) counts as heard when the file
/// was last written.
#[must_use]
pub fn extension_contacts(data_dir: &Path) -> BTreeMap<String, ExtensionContact> {
    let path = data_dir.join(CONTACTS_FILE);
    let Some(Value::Object(fields)) = read_regular_manifest(&path) else {
        return BTreeMap::new();
    };
    let written = fs::symlink_metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    fields
        .into_iter()
        .filter_map(|(browser, v)| {
            let contact = match v {
                Value::String(version) => ExtensionContact {
                    version,
                    seen_unix: written,
                },
                Value::Object(o) => ExtensionContact {
                    version: o.get("version")?.as_str()?.to_owned(),
                    seen_unix: o.get("seen")?.as_u64()?,
                },
                _ => return None,
            };
            Some((browser, contact))
        })
        .filter(|(browser, c)| is_known(browser) && is_version(&c.version))
        .collect()
}

/// Keeps that the extension in `browser` talked in `version` at `now_unix`;
/// `true` when the file was written. An unknown browser or a version not made
/// of 1 to 4 numbers is refused.
pub fn record_extension_contact(
    data_dir: &Path,
    browser: &str,
    version: &str,
    now_unix: u64,
) -> Result<bool, NativeHostError> {
    if !is_known(browser) || !is_version(version) {
        return Err(NativeHostError::InvalidPath(format!(
            "not a browser and extension version: {browser} {version}"
        )));
    }
    let mut kept = extension_contacts(data_dir);
    if kept
        .get(browser)
        .is_some_and(|c| c.version == version && now_unix.saturating_sub(c.seen_unix) < CONTACT_REFRESH_SECS)
    {
        return Ok(false);
    }
    kept.insert(
        browser.to_owned(),
        ExtensionContact {
            version: version.to_owned(),
            seen_unix: now_unix,
        },
    );
    let fields: Map<String, Value> = kept
        .into_iter()
        .map(|(b, c)| (b, json!({ "version": c.version, "seen": c.seen_unix })))
        .collect();
    let mut text = serde_json::to_string_pretty(&Value::Object(fields))
        .map_err(|e| NativeHostError::Io(io::Error::other(e)))?;
    text.push('\n');
    atomic_write(&data_dir.join(CONTACTS_FILE), text.as_bytes(), PRIVATE_FILE)?;
    Ok(true)
}

fn is_known(browser: &str) -> bool {
    browser_app(browser).is_some()
}

fn is_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() <= MAX_VERSION_PARTS
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= MAX_PART_DIGITS && p.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn version_of(data: &Path, browser: &str) -> Option<String> {
        extension_contacts(data).get(browser).map(|c| c.version.clone())
    }

    #[test]
    fn a_known_browser_and_version_are_kept_with_their_time_and_written_only_when_due() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        assert!(extension_contacts(data).is_empty());
        assert!(record_extension_contact(data, "chrome", "0.2.0.4173", NOW).unwrap());
        assert!(!record_extension_contact(data, "chrome", "0.2.0.4173", NOW + 60).unwrap());
        assert!(record_extension_contact(data, "firefox", "0.2.0", NOW).unwrap());
        assert!(record_extension_contact(data, "chrome", "0.2.1.9", NOW + 120).unwrap());
        let kept = extension_contacts(data);
        assert_eq!(
            kept.get("chrome"),
            Some(&ExtensionContact {
                version: "0.2.1.9".into(),
                seen_unix: NOW + 120
            })
        );
        assert_eq!(version_of(data, "firefox").as_deref(), Some("0.2.0"));
        assert_eq!(kept.len(), 2);
        // The same version again, an hour on: the time moves forward.
        let later = NOW + 120 + CONTACT_REFRESH_SECS;
        assert!(record_extension_contact(data, "chrome", "0.2.1.9", later).unwrap());
        assert_eq!(extension_contacts(data)["chrome"].seen_unix, later);
    }

    #[test]
    fn an_older_apps_record_counts_as_heard_when_it_was_written() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        fs::write(data.join(CONTACTS_FILE), r#"{"brave":"0.2.0.5"}"#).unwrap();
        let written = fs::metadata(data.join(CONTACTS_FILE))
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let brave = &extension_contacts(data)["brave"];
        assert_eq!((brave.version.as_str(), brave.seen_unix), ("0.2.0.5", written));
    }

    #[test]
    fn anything_else_is_refused_and_a_damaged_record_reads_as_none() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        for (browser, version) in [
            ("netscape", "1.0"),
            ("chrome", ""),
            ("chrome", "1..0"),
            ("chrome", "1.0.0.0.0"),
            ("chrome", "1.0-beta"),
            ("chrome", "123456"),
            ("../x", "1"),
        ] {
            assert!(
                record_extension_contact(data, browser, version, NOW).is_err(),
                "{browser} {version}"
            );
        }
        assert!(!data.join(CONTACTS_FILE).exists());
        fs::write(
            data.join(CONTACTS_FILE),
            r#"{"chrome":"x","brave":"1.2","netscape":"1","edge":{"version":"1.3"},"vivaldi":{"version":"1.4","seen":5}}"#,
        )
        .unwrap();
        let kept: Vec<_> = extension_contacts(data)
            .into_iter()
            .map(|(b, c)| (b, c.version))
            .collect();
        assert_eq!(
            kept,
            [
                ("brave".to_owned(), "1.2".to_owned()),
                ("vivaldi".to_owned(), "1.4".to_owned())
            ]
        );
        fs::write(data.join(CONTACTS_FILE), "not json").unwrap();
        assert!(extension_contacts(data).is_empty());
    }
}
