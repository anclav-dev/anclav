//! Signing in to a harness's own account (ADR 0010): the command that does it in
//! the machine's terminal, and the files its token is kept in, whose presence says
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
    /// Other files under the home the same sign-in may be kept in: read and
    /// forgotten with [`SignIn::token`].
    pub also: &'static [&'static str],
    /// The variable that moves the folder its files are in, when it reads one.
    pub folder: Option<SignInFolder>,
    /// Whether it may have several accounts in a profile (ADR 0037), each in
    /// its own folder chosen by the tool's variable or CLI flag.
    pub accounts_apart: bool,
}

/// A variable a tool reads for the folder it keeps its sign-in in: set to an
/// absolute path, that path stands for `dir` (under the home) in its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInFolder {
    pub var: &'static str,
    pub dir: &'static str,
}

impl SignIn {
    /// Every file its sign-in may be kept in, the token's first; none when
    /// where it keeps its token is not known.
    pub fn files(self) -> impl Iterator<Item = &'static str> {
        let also = if self.token.is_some() { self.also } else { &[] };
        self.token.into_iter().chain(also.iter().copied())
    }

    /// `file` (under the home) split into the variable that may move it and
    /// the rest of its path inside the moved folder; `None` when no variable
    /// moves it.
    pub fn moved(self, file: &str) -> Option<(&'static str, &str)> {
        let folder = self.folder?;
        let rest = file.strip_prefix(folder.dir)?.strip_prefix('/')?;
        Some((folder.var, rest))
    }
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
            assert!(s.token.is_some() || s.also.is_empty(), "{h:?}");
            for path in s.files() {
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

    #[test]
    fn every_harness_says_where_its_sign_in_is_kept() {
        let token = |h: Harness| h.sign_in().token;
        for h in Harness::ALL {
            assert!(token(h).is_some(), "{h:?}");
        }
        assert_eq!(token(Harness::ClaudeCode), Some(".claude/.credentials.json"));
        assert_eq!(token(Harness::Copilot), Some(".copilot/config.json"));
        assert_eq!(token(Harness::Cursor), Some(".config/cursor/auth.json"));
        assert_eq!(
            token(Harness::Kimi),
            Some(".kimi-code/credentials/kimi-code.json")
        );
        assert_eq!(
            token(Harness::OpenCode),
            Some(".local/share/opencode/opencode.db")
        );
        let antigravity: Vec<_> = Harness::Antigravity.sign_in().files().collect();
        assert_eq!(
            antigravity,
            [
                ".gemini/antigravity-cli/antigravity-oauth-token",
                ".gemini/antigravity-cli/antigravity-oauth-token-unified"
            ]
        );
    }

    #[test]
    fn each_tool_s_own_variable_moves_its_folder() {
        let moved = |h: Harness| h.sign_in().token.and_then(|t| h.sign_in().moved(t));
        assert_eq!(
            moved(Harness::ClaudeCode),
            Some(("CLAUDE_CONFIG_DIR", ".credentials.json"))
        );
        assert_eq!(moved(Harness::Codex), Some(("CODEX_HOME", "auth.json")));
        assert_eq!(moved(Harness::Copilot), Some(("COPILOT_HOME", "config.json")));
        assert_eq!(
            moved(Harness::Cursor),
            Some(("XDG_CONFIG_HOME", "cursor/auth.json"))
        );
        assert_eq!(
            moved(Harness::Kimi),
            Some(("KIMI_CODE_HOME", "credentials/kimi-code.json"))
        );
        assert_eq!(
            moved(Harness::OpenCode),
            Some(("XDG_DATA_HOME", "opencode/opencode.db"))
        );
        assert_eq!(moved(Harness::Antigravity), None, "always under ~/.gemini");
        let claude = Harness::ClaudeCode.sign_in();
        assert_eq!(claude.moved(".claudex/x"), None, "only the folder itself");
    }
}
