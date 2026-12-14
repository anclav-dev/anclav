//! What git's files may do. The guest is not trusted: git on the Mac runs commands
//! from a repository's config (`core.fsmonitor`, filters, aliases), its hooks, its
//! attributes and its submodules, and editors run a folder's tasks; so nothing of that
//! kind ever comes from the guest unless the person accepts it. Git's data (objects,
//! refs, logs, HEAD) syncs both ways; each side keeps its own index.
//!
//! Names are compared as the Mac compares them ([`crate::names::fold`]): `.GIT`,
//! `Head` or `.Git` are what git on the Mac reads as `.git` and `HEAD`. Files other
//! tools run unasked are listed in [`crate::autorun`]; paths the Mac's own git config
//! names come from [`crate::hostgit`].

use crate::names::fold;

/// How a path is synced because of git (or an editor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitKind {
    /// Not git's, or git's data: both ways, as any file.
    Both,
    /// A ref: both ways, sent after the objects; a conflict is an error, not a copy.
    Ref,
    /// The host's only (config, hooks, info, `objects/info`, a `.git` file pointing
    /// elsewhere, a `HEAD` outside a repository, what the Mac's git config names,
    /// editor folders): to the guest, never back; what the guest has there is held.
    HostOnly,
    /// Both ways, but what the guest changes waits for the person to accept it: files
    /// tools on the Mac run unasked ([`crate::autorun`]).
    Review,
    /// Never synced: each side's index, lock files.
    Never,
}

const REF_FILES: [&str; 7] = [
    "head",
    "orig_head",
    "fetch_head",
    "merge_head",
    "cherry_pick_head",
    "revert_head",
    "packed-refs",
];
const DATA_FILES: [&str; 5] = [
    "commit_editmsg",
    "merge_msg",
    "description",
    "shallow",
    "squash_msg",
];

/// What a path's kind depends on besides its name.
#[derive(Default)]
pub struct GitContext<'a> {
    /// Whether a folder (relative) is a repository git would accept: a `HEAD` file,
    /// `objects` and `refs` in it, in any case.
    pub is_repo: Option<&'a dyn Fn(&str) -> bool>,
    /// Paths inside the project that the Mac's git config names (hooks folder,
    /// fsmonitor, filters, aliases …), relative and folded ([`crate::hostgit`]).
    pub host_only: &'a [String],
}

impl std::fmt::Debug for GitContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitContext")
            .field("host_only", &self.host_only)
            .finish_non_exhaustive()
    }
}

/// Inside a git directory, `rel` (folded) being the path below it.
fn inside(rel: &[String]) -> GitKind {
    let rel: Vec<&str> = rel.iter().map(String::as_str).collect();
    // Names are folded (lower case) already.
    let lock = |name: &&str| {
        std::path::Path::new(name)
            .extension()
            .is_some_and(|e| e == "lock")
    };
    match rel.as_slice() {
        // A submodule's own git directory: the same rules inside it.
        ["modules", _name, rest @ ..] => inside(&rest.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()),
        r if r == ["index"] || r.last().is_some_and(lock) => GitKind::Never,
        // `alternates` would point git at objects anywhere on the Mac.
        ["objects", "info", ..] => GitKind::HostOnly,
        [] | ["modules"] | ["objects" | "logs", ..] => GitKind::Both,
        ["refs", ..] => GitKind::Ref,
        [name] if REF_FILES.contains(name) => GitKind::Ref,
        [name] if DATA_FILES.contains(name) => GitKind::Both,
        // config, hooks, info (attributes, exclude), worktrees, and anything new.
        _ => GitKind::HostOnly,
    }
}

/// What kind of filesystem entry is being classified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
}

/// How `path` (relative, `/`-separated) syncs for `entry_kind`.
pub fn git_kind(path: &str, entry_kind: EntryKind, ctx: &GitContext<'_>) -> GitKind {
    let is_dir = entry_kind == EntryKind::Dir;
    let is_symlink = entry_kind == EntryKind::Symlink;
    let parts: Vec<&str> = path.split('/').collect();
    let folded: Vec<String> = parts.iter().map(|p| fold(p)).collect();
    let named = |p: &String| {
        if p.is_empty() {
            return false;
        }
        let p: Vec<&str> = p.split('/').collect();
        if is_symlink {
            let len = folded.len().min(p.len());
            folded[..len].iter().zip(&p[..len]).all(|(a, b)| a == b)
        } else {
            folded.len() >= p.len() && folded.iter().zip(&p).all(|(a, b)| a == b)
        }
    };
    if ctx.host_only.iter().any(named) {
        return GitKind::HostOnly;
    }
    // The innermost repository the path is in: a `.git` folder, or any folder git
    // would take for one (a bare repository, a submodule's).
    let mut repo = None;
    for i in 0..folded.len() {
        let last = i + 1 == folded.len();
        if folded[i] == ".git" {
            if last && !is_dir {
                // `gitdir: …` or a `.git` symlink: would point git on the Mac at a folder the guest chose.
                return GitKind::HostOnly;
            }
            repo = Some((i, true));
        } else if (!last || is_dir || is_symlink) && ctx.is_repo.is_some_and(|f| f(&parts[..=i].join("/"))) {
            repo = Some((i, false));
        }
    }
    if let Some((i, dot_git)) = repo {
        let rel = &folded[i + 1..];
        // A repository not named `.git` exists on the Mac only with a HEAD from the
        // Mac: one the guest makes there (config first, HEAD last) never becomes one.
        if !dot_git && rel.len() == 1 && rel[0] == "head" {
            return GitKind::HostOnly;
        }
        let kind = inside(rel);
        // Never sync symlinks inside a repository (e.g. `.git/objects -> ../x`).
        if is_symlink && kind != GitKind::Never {
            return GitKind::HostOnly;
        }
        return kind;
    }
    if is_symlink && crate::autorun::is_protected_symlink(&folded) {
        return GitKind::HostOnly;
    }
    if let Some(kind) = crate::autorun::kind(&folded, is_dir) {
        return kind;
    }
    match folded.last().map(String::as_str) {
        // Outside a repository, a HEAD from the guest could make one.
        Some("head") if !is_dir => GitKind::HostOnly,
        _ => GitKind::Both,
    }
}

/// Git's config files, which the guest gets without credentials.
pub fn is_git_config(path: &str) -> bool {
    let folded: Vec<String> = path.split('/').map(fold).collect();
    folded.iter().rposition(|p| p == ".git").is_some_and(|i| {
        let mut rel = &folded[i + 1..];
        while rel.len() > 2 && rel[0] == "modules" {
            rel = &rel[2..];
        }
        match rel {
            [name] => matches!(name.as_str(), "config" | "config.worktree"),
            [dir, _, name] if dir == "worktrees" => name == "config.worktree",
            _ => false,
        }
    })
}

/// Whether a git config line ends with an unescaped trailing `\` continuation.
fn ends_with_continuation(line: &str) -> bool {
    let trailing_backslashes = line.bytes().rev().take_while(|&b| b == b'\\').count();
    trailing_backslashes % 2 == 1
}

/// A git config as the guest gets it: no `[credential]` sections, no `[url]`
/// rewrites that carry a login, no extra HTTP headers, no login in remote URLs; and
/// without `[user]` unless the person keeps the identity (the guest's agents then
/// commit as the guest's own).
pub fn without_credentials(config: &str, keep_user: bool) -> String {
    let mut out = String::with_capacity(config.len());
    let mut dropping = false;
    let mut dropping_continuation = false;
    for line in config.lines() {
        if dropping_continuation {
            dropping_continuation = ends_with_continuation(line);
            continue;
        }
        let t = line.trim_start();
        if t.starts_with('[') {
            let header = t.to_ascii_lowercase();
            dropping = header.starts_with("[credential")
                || (header.starts_with("[url") && t.contains('@'))
                || (!keep_user && header.starts_with("[user"));
        }
        let key = t.split('=').next().unwrap_or("").trim().to_ascii_lowercase();
        if dropping || key == "extraheader" {
            dropping_continuation = ends_with_continuation(line);
            continue;
        }
        out.push_str(&strip_userinfo(line));
        out.push('\n');
    }
    out
}

/// `scheme://user:pass@host/…` → `scheme://host/…`, wherever it appears in a line.
fn strip_userinfo(line: &str) -> String {
    let Some(scheme_end) = line.find("://") else {
        return line.to_owned();
    };
    let rest = &line[scheme_end + 3..];
    let host_end = rest.find(['/', ' ', '"']).unwrap_or(rest.len());
    match rest[..host_end].rfind('@') {
        Some(at) => format!("{}{}", &line[..scheme_end + 3], &rest[at + 1..]),
        None => line.to_owned(),
    }
}

#[cfg(test)]
#[path = "gitpolicy_tests.rs"]
mod tests;
