//! Shared POSIX shell single-quote escaping and SQL string literal escaping.
//!
//! Both helpers explicitly reject NUL bytes (`\0`) because C-string argv and
//! `SQLite` CLI inputs silently truncate at NUL.

use thiserror::Error;

/// The input contained an embedded NUL byte (`\0`) and cannot be safely quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("value contains a NUL byte")]
pub struct NulByteError;

/// Quotes `s` as one single-quoted POSIX shell word (`'…'`), escaping inner
/// single quotes as `'\''`. Rejects embedded NUL bytes.
pub fn shell_quote_single(s: &str) -> Result<String, NulByteError> {
    if s.as_bytes().contains(&0) {
        return Err(NulByteError);
    }
    Ok(format!("'{}'", s.replace('\'', r"'\''")))
}

/// Formats `s` as one POSIX shell word: left unquoted when non-empty and made
/// only of safe ASCII word characters, otherwise single-quoted via
/// [`shell_quote_single`]. Rejects embedded NUL bytes.
pub fn shell_quote(s: &str) -> Result<String, NulByteError> {
    if s.as_bytes().contains(&0) {
        return Err(NulByteError);
    }
    let plain = !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./=:@,+".contains(&b));
    if plain {
        Ok(s.to_owned())
    } else {
        shell_quote_single(s)
    }
}

/// Formats `s` as one SQL single-quoted string literal (`'…'`), doubling inner
/// single quotes (`''`). Rejects embedded NUL bytes.
pub fn sql_quote_literal(s: &str) -> Result<String, NulByteError> {
    if s.as_bytes().contains(&0) {
        return Err(NulByteError);
    }
    Ok(format!("'{}'", s.replace('\'', "''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_quote_handles_plain_special_and_rejects_nul() {
        assert_eq!(shell_quote("-o").unwrap(), "-o");
        assert_eq!(shell_quote("/usr/bin/ssh").unwrap(), "/usr/bin/ssh");
        assert_eq!(shell_quote("").unwrap(), "''");
        assert_eq!(shell_quote("a b").unwrap(), "'a b'");
        assert_eq!(shell_quote("it's $HOME").unwrap(), r"'it'\''s $HOME'");
        assert_eq!(shell_quote_single("plain").unwrap(), "'plain'");
        assert_eq!(shell_quote_single("a'b").unwrap(), r"'a'\''b'");
        assert_eq!(shell_quote("a\0b"), Err(NulByteError));
        assert_eq!(shell_quote_single("a\0b"), Err(NulByteError));
    }

    #[test]
    fn sql_quote_literal_doubles_single_quotes_and_rejects_nul() {
        assert_eq!(sql_quote_literal("").unwrap(), "''");
        assert_eq!(sql_quote_literal("plain").unwrap(), "'plain'");
        assert_eq!(sql_quote_literal("O'Brien").unwrap(), "'O''Brien'");
        assert_eq!(sql_quote_literal("a''b").unwrap(), "'a''''b'");
        assert_eq!(
            sql_quote_literal(r#"[{"v":"x'y"}]"#).unwrap(),
            r#"'[{"v":"x''y"}]'"#
        );
        assert_eq!(sql_quote_literal("a\0b"), Err(NulByteError));
    }
}
