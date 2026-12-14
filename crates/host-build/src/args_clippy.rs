//! Strict lint-flag allowlist after `cargo clippy --`.

use crate::args::{extract_flag_value, reject};
use crate::error::HostBuildError;

const CLIPPY_LONG_LINT_FLAGS: &[&str] = &[
    "--deny",
    "--warn",
    "--allow",
    "--forbid",
    "--cap-lints",
    "--force-warn",
];
const CLIPPY_SHORT_LINT_FLAGS: &[&str] = &["-D", "-W", "-A", "-F"];

pub(crate) fn validate_clippy_tail(tail: &[String]) -> Result<(), HostBuildError> {
    let mut j = 0;
    while j < tail.len() {
        let arg = &tail[j];
        if let Some(val) = match_clippy_lint_flag(tail, j)? {
            validate_lint_name(val)?;
            let consumed_next = CLIPPY_LONG_LINT_FLAGS.contains(&arg.as_str())
                || CLIPPY_SHORT_LINT_FLAGS.contains(&arg.as_str());
            j += if consumed_next { 2 } else { 1 };
        } else {
            return Err(reject(arg, "only lint flags are allowed after `cargo clippy --`"));
        }
    }
    Ok(())
}

fn match_clippy_lint_flag(tail: &[String], idx: usize) -> Result<Option<&str>, HostBuildError> {
    let arg = &tail[idx];
    for &flag in CLIPPY_LONG_LINT_FLAGS {
        if arg == flag {
            return extract_flag_value(tail, idx, flag).map(Some);
        }
        if let Some(val) = arg.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
            return Ok(Some(val));
        }
    }
    for &flag in CLIPPY_SHORT_LINT_FLAGS {
        if arg == flag {
            return extract_flag_value(tail, idx, flag).map(Some);
        }
        if let Some(val) = arg.strip_prefix(flag)
            && !val.is_empty()
        {
            return Ok(Some(val));
        }
    }
    Ok(None)
}

fn validate_lint_name(val: &str) -> Result<(), HostBuildError> {
    if val.is_empty()
        || val.starts_with('-')
        || val.starts_with('@')
        || !val
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':'))
    {
        return Err(reject(val, "invalid clippy lint name"));
    }
    Ok(())
}
