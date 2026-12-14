//! Signing in to a harness's own account (ADR 0010): the command that does it in
//! the machine's terminal, and the file its token is kept in, whose presence says
//! whether the person signed in. Who is signed in is read in the machine
//! (`account`), never the token.

use super::Harness;

/// How a harness signs in, from the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignIn {
    /// Typed into the profile's terminal.
    pub login: &'static str,
    /// SSH-safe headless sign-in command (no local browser callback), when supported.
    pub headless_login: Option<&'static str>,
    /// Where its token is kept, under the user's home; `None`: not known.
    pub token: Option<&'static str>,
}

impl Harness {
    pub fn sign_in(self) -> SignIn {
        self.package().sign_in
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_harness_has_a_login_and_its_tokens_are_plain_paths_in_the_home() {
        for h in Harness::ALL {
            let s = h.sign_in();
            assert!(!s.login.is_empty(), "{h:?}");
            if let Some(path) = s.token {
                assert!(!path.starts_with('/') && !path.contains(".."), "{path}");
                assert!(
                    path.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b)),
                    "{path}"
                );
            }
        }
        assert_eq!(Harness::ClaudeCode.sign_in().login, "claude auth login");
        assert_eq!(Harness::Codex.sign_in().token, Some(".codex/auth.json"));
    }
}
