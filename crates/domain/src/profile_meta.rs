//! Profile metadata validation and normalization (`notes` and `tags`).
//!
//! Pure domain logic: validates and normalizes user-entered notes and tags
//! before persistence, and provides lenient deserializers so older or
//! hand-edited on-disk profile files always load cleanly.

use std::collections::HashSet;

use serde::{Deserialize, Deserializer};
use thiserror::Error;

/// Maximum length of a profile's free-form notes in Unicode scalar values.
pub const PROFILE_NOTES_MAX: usize = 2_000;
/// Maximum number of tags attached to a single profile.
pub const PROFILE_TAGS_MAX: usize = 12;
/// Maximum length of a single tag in Unicode scalar values.
pub const PROFILE_TAG_MAX: usize = 32;

/// Typed validation errors for profile notes and tags.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProfileMetaError {
    #[error("profile notes must be at most {max} characters")]
    NotesTooLong { max: usize },
    #[error("a profile can have at most {max} tags")]
    TooManyTags { max: usize },
    #[error("a tag cannot be empty")]
    TagEmpty,
    #[error("a tag must be at most {max} characters")]
    TagTooLong { max: usize },
    #[error("a tag cannot contain commas or control characters")]
    TagInvalid,
}

/// Strips control characters except `\n` and `\t`, normalizing CRLF/CR to LF.
fn clean_notes_chars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else if c == '\n' || c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// Validates and normalizes profile notes:
/// - normalizes `\r\n` / `\r` to `\n` and strips control chars except `\n` / `\t`;
/// - trims surrounding whitespace;
/// - clears empty/whitespace-only input to `None`;
/// - enforces [`PROFILE_NOTES_MAX`] Unicode scalar values.
pub fn normalize_notes(raw: Option<&str>) -> Result<Option<String>, ProfileMetaError> {
    let Some(text) = raw else {
        return Ok(None);
    };
    let cleaned = clean_notes_chars(text);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > PROFILE_NOTES_MAX {
        return Err(ProfileMetaError::NotesTooLong {
            max: PROFILE_NOTES_MAX,
        });
    }
    Ok(Some(trimmed.to_owned()))
}

/// Validates and normalizes a single tag: trimmed, lowercase, `1..=32` chars,
/// no control characters or commas.
pub fn normalize_tag(raw: &str) -> Result<String, ProfileMetaError> {
    if raw.chars().any(|c| c.is_control() || c == ',') {
        return Err(ProfileMetaError::TagInvalid);
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProfileMetaError::TagEmpty);
    }
    let lowered = trimmed.to_lowercase();
    if lowered.chars().count() > PROFILE_TAG_MAX {
        return Err(ProfileMetaError::TagTooLong { max: PROFILE_TAG_MAX });
    }
    Ok(lowered)
}

/// Validates, normalizes, and deduplicates a profile's tags while preserving order.
pub fn normalize_tags<I, S>(raw: I) -> Result<Vec<String>, ProfileMetaError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for item in raw {
        let tag = normalize_tag(item.as_ref())?;
        if seen.insert(tag.clone()) {
            out.push(tag);
            if out.len() > PROFILE_TAGS_MAX {
                return Err(ProfileMetaError::TooManyTags {
                    max: PROFILE_TAGS_MAX,
                });
            }
        }
    }
    Ok(out)
}

/// Parses a comma-separated tag string (e.g. from CLI `--tags "work, rust"`).
/// Empty or whitespace-only input produces an empty tag list.
pub fn parse_tags_csv(raw: &str) -> Result<Vec<String>, ProfileMetaError> {
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    normalize_tags(raw.split(','))
}

/// Leniently normalizes notes loaded from disk: strips forbidden control chars,
/// trims, clears empty strings to `None`, and truncates to [`PROFILE_NOTES_MAX`].
pub(crate) fn sanitize_stored_notes(raw: Option<String>) -> Option<String> {
    let text = raw?;
    let cleaned = clean_notes_chars(&text);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded: String = trimmed.chars().take(PROFILE_NOTES_MAX).collect();
    Some(bounded)
}

/// Leniently normalizes tags loaded from disk: drops empty/invalid entries,
/// lowercases, deduplicates preserving order, and caps at [`PROFILE_TAGS_MAX`].
pub(crate) fn sanitize_stored_tags(raw: Vec<String>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for item in raw {
        if let Ok(tag) = normalize_tag(&item)
            && seen.insert(tag.clone())
        {
            out.push(tag);
            if out.len() == PROFILE_TAGS_MAX {
                break;
            }
        }
    }
    out
}

/// Serde deserializer for stored/portable notes that never fails on legacy files.
pub(crate) fn deserialize_notes<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(sanitize_stored_notes(raw))
}

/// Serde deserializer for stored/portable tags that never fails on legacy files.
pub(crate) fn deserialize_tags<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<String>::deserialize(deserializer)?;
    Ok(sanitize_stored_tags(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_trim_strip_controls_keep_newlines_and_tabs_and_cap_length() {
        assert_eq!(normalize_notes(None), Ok(None));
        assert_eq!(normalize_notes(Some("   \n\t  ")), Ok(None));
        assert_eq!(
            normalize_notes(Some("  line 1\r\n\tline 2\x00\x07\x1b  ")),
            Ok(Some("line 1\n\tline 2".to_owned()))
        );
        let exact = "a".repeat(PROFILE_NOTES_MAX);
        assert_eq!(normalize_notes(Some(&exact)), Ok(Some(exact)));
        let too_long = "a".repeat(PROFILE_NOTES_MAX + 1);
        assert_eq!(
            normalize_notes(Some(&too_long)),
            Err(ProfileMetaError::NotesTooLong {
                max: PROFILE_NOTES_MAX
            })
        );
    }

    #[test]
    fn tags_normalize_dedup_preserve_order_and_reject_invalid() {
        assert_eq!(
            normalize_tags(["  Work ", "rust", "WORK", "Prod-1"]),
            Ok(vec!["work".into(), "rust".into(), "prod-1".into()])
        );
        assert_eq!(normalize_tags(["  "]), Err(ProfileMetaError::TagEmpty));
        assert_eq!(normalize_tags(["a,b"]), Err(ProfileMetaError::TagInvalid));
        assert_eq!(normalize_tags(["a\nb"]), Err(ProfileMetaError::TagInvalid));
        assert_eq!(normalize_tags(["a\x00b"]), Err(ProfileMetaError::TagInvalid));
        let exact = "x".repeat(PROFILE_TAG_MAX);
        assert_eq!(normalize_tags([exact.as_str()]), Ok(vec![exact]));
        let long = "x".repeat(PROFILE_TAG_MAX + 1);
        assert_eq!(
            normalize_tags([long.as_str()]),
            Err(ProfileMetaError::TagTooLong { max: PROFILE_TAG_MAX })
        );

        let too_many: Vec<String> = (0..=PROFILE_TAGS_MAX).map(|i| format!("tag-{i}")).collect();
        assert_eq!(
            normalize_tags(&too_many),
            Err(ProfileMetaError::TooManyTags {
                max: PROFILE_TAGS_MAX
            })
        );
        // Duplicates do not count against the cap.
        let mut with_dups: Vec<String> = (0..PROFILE_TAGS_MAX).map(|i| format!("tag-{i}")).collect();
        with_dups.push("TAG-0".into());
        assert_eq!(normalize_tags(&with_dups).unwrap().len(), PROFILE_TAGS_MAX);
    }

    #[test]
    fn parse_tags_csv_handles_empty_and_multiple() {
        assert_eq!(parse_tags_csv(""), Ok(vec![]));
        assert_eq!(parse_tags_csv("   "), Ok(vec![]));
        assert_eq!(
            parse_tags_csv("Work, rust, WORK"),
            Ok(vec!["work".into(), "rust".into()])
        );
        assert_eq!(parse_tags_csv("work,"), Err(ProfileMetaError::TagEmpty));
    }

    #[test]
    fn lenient_sanitizers_handle_oversized_and_dirty_stored_values() {
        let huge = "z".repeat(PROFILE_NOTES_MAX + 50);
        assert_eq!(
            sanitize_stored_notes(Some(huge)).unwrap().chars().count(),
            PROFILE_NOTES_MAX
        );
        assert_eq!(sanitize_stored_notes(Some("\x00\x07  ".into())), None);

        let dirty = vec![
            "Work".into(),
            "bad,tag".into(),
            "bad\nline".into(),
            String::new(),
            "work".into(),
            "x".repeat(PROFILE_TAG_MAX + 1),
            "Rust".into(),
        ];
        assert_eq!(sanitize_stored_tags(dirty), vec!["work", "rust"]);
    }
}
