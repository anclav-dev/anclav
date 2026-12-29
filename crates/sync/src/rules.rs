//! What the host checks and changes in content on the way to the guest (the guest
//! uses none): git's path files get the guest's path, git's config loses its
//! credentials, and a file that names the host (or holds a private key) stays.

use crate::gitpolicy::{is_git_config, without_credentials};
use crate::names::fold;

/// A git path file larger than this is not read whole to be rewritten: it is held
/// back (git writes them small; a large one is not git's).
pub const MAX_REWRITE: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// In git's own path files, `from` (the host folder) becomes `to` (the guest's).
    pub rewrite: Option<(String, String)>,
    /// A file containing one of these (after the rewrite) is held back.
    pub markers: Vec<String>,
    /// Git's `[user]` (the person's name and email) goes to the guest too.
    pub keep_git_identity: bool,
}

/// Git files that name absolute paths: rewritten instead of held back.
/// Never matches inside synced git data trees (`objects/`, `logs/`, `refs/`).
pub fn is_git_path_file(path: &str) -> bool {
    let folded: Vec<String> = path.split('/').map(fold).collect();
    let Some(name) = folded.last() else { return false };
    let Some(git_pos) = folded[..folded.len() - 1].iter().rposition(|p| p == ".git") else {
        return name == ".git";
    };
    let rel = &folded[git_pos + 1..];
    if rel.first().map(String::as_str) == Some("modules") {
        let rest = &rel[1..];
        let Some((last, parents)) = rest.split_last() else {
            return false;
        };
        if parents.is_empty()
            || parents.windows(2).any(|w| {
                matches!(
                    (w[0].as_str(), w[1].as_str()),
                    ("refs", "heads" | "tags" | "remotes") | ("logs", "refs")
                )
            })
        {
            return false;
        }
        return matches!(
            last.as_str(),
            "config" | "config.worktree" | "gitdir" | "commondir"
        );
    }
    if matches!(
        rel.first().map(String::as_str),
        Some("objects" | "logs" | "refs" | "hooks")
    ) {
        return false;
    }
    match rel {
        [f] => matches!(f.as_str(), "config" | "config.worktree" | "gitdir" | "commondir"),
        [dir, _, f] if dir == "worktrees" => {
            matches!(f.as_str(), "config" | "config.worktree" | "gitdir" | "commondir")
        }
        _ => false,
    }
}

impl Rules {
    /// The content as the guest sees it.
    pub fn to_guest(&self, path: &str, data: Vec<u8>) -> Vec<u8> {
        let data = self.map(path, data, true);
        if is_git_config(path)
            && let Ok(text) = std::str::from_utf8(&data)
        {
            return without_credentials(text, self.keep_git_identity).into_bytes();
        }
        data
    }

    /// Content from the guest as the host keeps it.
    pub fn to_host(&self, path: &str, data: Vec<u8>) -> Vec<u8> {
        self.map(path, data, false)
    }

    fn map(&self, path: &str, data: Vec<u8>, inward: bool) -> Vec<u8> {
        match &self.rewrite {
            Some((host, guest)) if is_git_path_file(path) => {
                let (from, to) = if inward { (host, guest) } else { (guest, host) };
                match String::from_utf8(data) {
                    Ok(text) => text.replace(from.as_str(), to).into_bytes(),
                    Err(e) => e.into_bytes(),
                }
            }
            _ => data,
        }
    }

    pub fn holds(&self, data: &[u8]) -> bool {
        self.markers
            .iter()
            .any(|m| !m.is_empty() && memchr::memmem::find(data, m.as_bytes()).is_some())
    }

    pub fn longest_marker(&self) -> usize {
        self.markers.iter().map(String::len).max().unwrap_or(0)
    }
}

/// Found in every PEM or OpenSSH private key (`-----BEGIN … PRIVATE KEY-----`).
pub const PRIVATE_KEY_MARKER: &str = "PRIVATE KEY-----";
