//! Where the harnesses keep their sign-ins for the machine's user (ADR 0010):
//! under the home, or in the folder a tool's own variable names
//! (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_CONFIG_HOME`, …; `SignIn::folder`).
//! The machine sets none of them; the person may, in their shell's startup
//! files, so those are read the way a login shell would export them (as Orca
//! reads `CODEX_HOME`: `shell-startup-env.ts`). Only a plain absolute path
//! counts; anything a shell would have to run or look up leaves the default.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anclav_domain::{Harness, SlotId};

use crate::fd_files::read_path_bounded;

/// The files bash reads at a login (the first of the three, which on Debian
/// reads `.bashrc` too) and for an interactive shell; a later one wins.
const STARTUP_FILES: [&str; 4] = [".profile", ".bash_profile", ".bash_login", ".bashrc"];
/// The most of a startup file read.
const STARTUP_MAX: u64 = 256 * 1024;
/// Variables read besides the catalog's folders: Cursor agent's own folder of
/// its settings, and the file `OpenCode` keeps its data in.
pub const CURSOR_CONFIG_DIR: &str = "CURSOR_CONFIG_DIR";
pub const OPENCODE_DB: &str = "OPENCODE_DB";

/// The user's home and the variables that move a tool's folder.
pub struct Places {
    home: PathBuf,
    vars: BTreeMap<&'static str, String>,
    /// The variables the person set themselves (not an account's folder).
    own: BTreeSet<&'static str>,
    /// Active (or explicitly chosen) account slot folder per harness when slot > 1
    /// and the person did not set an overriding folder variable.
    slot_dirs: BTreeMap<Harness, PathBuf>,
}

impl Places {
    /// As the user's shell would set them.
    pub fn read(home: &Path) -> Self {
        Self::read_with(home, None)
    }

    /// [`Places::read`], with `chosen`'s account of its harness in place of
    /// the one in use (ADR 0037).
    pub fn read_with(home: &Path, chosen: Option<(Harness, SlotId)>) -> Self {
        let texts: Vec<String> = STARTUP_FILES
            .iter()
            .filter_map(|f| startup_text(&home.join(f)))
            .collect();
        let mut vars = BTreeMap::new();
        for name in names() {
            let found = texts.iter().filter_map(|t| exported(t, name, home)).next_back();
            if let Some(value) = found {
                vars.insert(name, value);
            }
        }
        let own: BTreeSet<&'static str> = vars.keys().copied().collect();
        let mut slot_dirs = BTreeMap::new();
        // The account in use of a harness with several, where the person set
        // no folder of their own: what its launcher points it at (ADR 0037).
        crate::account_sets::point(home, &own, &mut slot_dirs, chosen);
        Self {
            home: home.to_owned(),
            vars,
            own,
            slot_dirs,
        }
    }

    #[cfg(test)]
    pub fn with(home: &Path, vars: &[(&'static str, &str)]) -> Self {
        Self {
            home: home.to_owned(),
            vars: vars.iter().map(|(n, v)| (*n, (*v).to_owned())).collect(),
            own: vars.iter().map(|(n, _)| *n).collect(),
            slot_dirs: BTreeMap::new(),
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Whether the person set `name` themselves in the shell's startup files.
    pub fn own(&self, name: &str) -> bool {
        self.own.contains(name)
    }

    /// The active account folder of `harness` when on slot 2..99.
    pub fn slot_dir(&self, harness: Harness) -> Option<&Path> {
        self.slot_dirs.get(&harness).map(PathBuf::as_path)
    }

    /// The variable's value as set, if it is.
    pub fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(String::as_str)
    }

    /// The folder the variable names: an absolute path only.
    pub fn dir(&self, name: &str) -> Option<&Path> {
        self.var(name).map(Path::new).filter(|p| p.is_absolute())
    }

    /// `file` (a path under the home in the catalog) where `harness` keeps it.
    pub fn file(&self, harness: Harness, file: &str) -> PathBuf {
        if let Some(slot_dir) = self.slot_dir(harness) {
            if let Some((_, rest)) = harness.sign_in().moved(file) {
                return slot_dir.join(rest);
            }
            if harness == Harness::Antigravity
                && let Some(rest) = file.strip_prefix(".gemini/")
            {
                return slot_dir.join(rest);
            }
        }
        harness
            .sign_in()
            .moved(file)
            .and_then(|(var, rest)| Some(self.dir(var)?.join(rest)))
            .unwrap_or_else(|| self.home.join(file))
    }

    /// Where `harness` keeps its token, if the catalog knows.
    pub fn token(&self, harness: Harness) -> Option<PathBuf> {
        harness.sign_in().token.map(|t| self.file(harness, t))
    }
}

/// Every variable read: the catalog's and the guest's own.
fn names() -> impl Iterator<Item = &'static str> {
    Harness::ALL
        .into_iter()
        .filter_map(|h| h.sign_in().folder.map(|f| f.var))
        .chain([CURSOR_CONFIG_DIR, OPENCODE_DB])
}

/// A startup file's text: a regular file only, so a pipe there never holds
/// the read up.
fn startup_text(path: &Path) -> Option<String> {
    let bytes = read_path_bounded(path, STARTUP_MAX)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The last `export NAME=value` of `text` with a value known without running
/// anything: quotes taken off, `~` and `$HOME` put in.
fn exported(text: &str, name: &str, home: &Path) -> Option<String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("export")?;
            let rest = rest.strip_prefix(char::is_whitespace)?.trim_start();
            let value = rest.strip_prefix(name)?.strip_prefix('=')?;
            word(value, home)
        })
        .next_back()
}

/// A shell word that needs nothing run or looked up; `None` otherwise.
fn word(raw: &str, home: &Path) -> Option<String> {
    let raw = raw.trim();
    let home = home.to_str()?;
    let (text, expand) = if let Some(inner) = raw.strip_prefix('\'') {
        (inner.strip_suffix('\'')?, false)
    } else if let Some(inner) = raw.strip_prefix('"') {
        (inner.strip_suffix('"')?, true)
    } else {
        // A comment after it goes; a space left inside means more than one word.
        let bare = raw.split_once(" #").map_or(raw, |(v, _)| v).trim_end();
        (bare, true)
    };
    let quoted = raw.starts_with(['\'', '"']);
    if text.is_empty() || (!quoted && text.contains(char::is_whitespace)) {
        return None;
    }
    let text = if expand {
        let tilde = match text.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
            _ => text.to_owned(),
        };
        let out = tilde.replace("${HOME}", home).replace("$HOME", home);
        if out.contains(['$', '`', '\\']) {
            return None;
        }
        out
    } else {
        text.to_owned()
    };
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(home: &Path, rel: &str, text: &str) {
        std::fs::write(home.join(rel), text).unwrap();
    }

    #[test]
    fn a_variable_exported_at_login_moves_the_tool_s_folder() {
        let dir = tempfile::tempdir().unwrap();
        let h = dir.path();
        put(
            h,
            ".profile",
            "# ~/.profile\nexport CODEX_HOME=\"$HOME/codex-alt\"\nexport KIMI_CODE_HOME=~/kimi\n",
        );
        put(
            h,
            ".bashrc",
            "export CODEX_HOME=/srv/codex # later wins\nexport CLAUDE_CONFIG_DIR='/c laude'\n\
             export COPILOT_HOME=$(pwd)/x\nexport XDG_CONFIG_HOME=relative/cfg\n",
        );
        let p = Places::read(h);
        assert_eq!(p.dir("CODEX_HOME"), Some(Path::new("/srv/codex")));
        assert_eq!(
            p.dir("KIMI_CODE_HOME").map(Path::to_path_buf),
            Some(h.join("kimi"))
        );
        assert_eq!(p.dir("CLAUDE_CONFIG_DIR"), Some(Path::new("/c laude")));
        assert_eq!(p.var("COPILOT_HOME"), None, "it would run a command");
        assert_eq!(p.dir("XDG_CONFIG_HOME"), None, "not an absolute path");
        assert_eq!(
            p.token(Harness::Codex),
            Some(PathBuf::from("/srv/codex/auth.json"))
        );
        assert_eq!(
            p.token(Harness::Cursor),
            Some(h.join(".config/cursor/auth.json")),
            "a relative variable leaves the default"
        );
        assert_eq!(
            p.token(Harness::Antigravity),
            Some(h.join(".gemini/antigravity-cli/antigravity-oauth-token"))
        );
    }

    #[test]
    fn without_startup_files_everything_is_under_the_home() {
        let dir = tempfile::tempdir().unwrap();
        let p = Places::read(dir.path());
        for h in Harness::ALL {
            let t = h.sign_in().token.unwrap();
            assert_eq!(p.token(h), Some(dir.path().join(t)), "{h:?}");
        }
    }

    #[test]
    fn only_plain_words_count() {
        let home = Path::new("/home/u");
        let w = |s: &str| word(s, home);
        assert_eq!(w("~"), Some("/home/u".to_owned()));
        assert_eq!(w("~/a"), Some("/home/u/a".to_owned()));
        assert_eq!(w("~other/a"), Some("~other/a".to_owned()), "not ours to look up");
        assert_eq!(
            w("'$HOME/a'"),
            Some("$HOME/a".to_owned()),
            "single quotes keep it"
        );
        assert_eq!(w("\"${HOME}/a\""), Some("/home/u/a".to_owned()));
        assert_eq!(w("${XDG:-/x}"), None);
        assert_eq!(w("/a b"), None, "two words");
        assert_eq!(w("\"/a\\\"b\""), None);
        assert_eq!(w(""), None);
    }
}
