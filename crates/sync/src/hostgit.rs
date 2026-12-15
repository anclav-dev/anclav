//! The Mac's own git, asked what it would run from inside the project: every value
//! of its effective config (the repository's and its submodules', their includes,
//! the global, XDG and system files, for each git found on the Mac) that names a
//! hook folder or a command, and the hooks it runs. What those values name inside
//! the project flows from the Mac only; the hooks are shown to the person.
//!
//! Asked again only when one of the files it read (or could read) changed.

use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::gitconfig::{Setting, expand, inside, is_include, named_paths, parse_answer, parse_file};

/// Config keys whose values git runs, or that name where it runs things from.
const KEYS: &str = r"^(core\.(hookspath|fsmonitor|worktree|sshcommand|editor|pager|askpass)|sequence\.editor|diff\.external|gpg\.(.+\.)?program|filter\..+\.(clean|smudge|process)|diff\..+\.(textconv|command)|merge\..+\.driver|alias\..+|credential\.(.+\.)?helper|pager\..+|interactive\.difffilter|include\.path|includeif\..+\.path)$";
/// A git that does not answer within this is left out.
const GIT_TIMEOUT: Duration = Duration::from_secs(5);
/// Gits asked at most (Homebrew's, the Xcode tools', one more on the PATH).
const MAX_GITS: usize = 3;
/// Cap on `git config --get-regexp` stdout so a huge config cannot blow RAM or deadlock pipes.
const MAX_ASK_BYTES: u64 = 4 * 1024 * 1024;
/// Bound recursion when walking `.git/modules/**` for nested submodules.
const MAX_MODULE_DEPTH: usize = 32;

/// What the Mac's git makes of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostGit {
    /// Paths inside the project its config names, relative and folded.
    pub host_only: Vec<String>,
    /// Hooks it runs (executable files in its hook folders), relative to the project
    /// when inside it.
    pub hooks: Vec<String>,
}

/// The gits on this Mac (not `/usr/bin/git`, which may ask to install the Xcode
/// tools: the one it runs is found directly).
pub fn gits() -> Vec<PathBuf> {
    let developer = std::fs::read_link("/var/db/xcode_select_link")
        .unwrap_or_else(|_| PathBuf::from("/Library/Developer/CommandLineTools"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut found: Vec<PathBuf> = Vec::new();
    let dirs = std::env::split_paths(&path)
        .chain(["/opt/homebrew/bin".into(), "/usr/local/bin".into()])
        .chain([developer.join("usr/bin")])
        .filter(|d| d != Path::new("/usr/bin"));
    for dir in dirs {
        let git = dir.join("git");
        let runs = git
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        let real = git.canonicalize().unwrap_or_else(|_| git.clone());
        if runs && !found.contains(&real) && found.len() < MAX_GITS {
            found.push(real);
        }
    }
    found
}

/// The gits older than 2.45.1, which run hooks from a repository's submodules when
/// they clone (CVE-2024-32002 and its kin), with their versions.
pub fn too_old() -> Vec<(PathBuf, String)> {
    gits()
        .into_iter()
        .filter_map(|git| {
            let out = Command::new(&git)
                .arg("--version")
                .stdin(Stdio::null())
                .output()
                .ok()?;
            let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            let numbers: Vec<u32> = text
                .split_whitespace()
                .nth(2)?
                .split('.')
                .map_while(|n| n.parse().ok())
                .collect();
            (numbers.len() >= 2 && numbers < vec![2, 45, 1]).then_some((git, text))
        })
        .collect()
}

fn walk_modules(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth >= MAX_MODULE_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        // `file_type()` does not follow symlinks.
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = e.path();
        if path.join("config").is_file() {
            out.push(path.clone());
            walk_modules(&path.join("modules"), out, depth + 1);
        } else {
            walk_modules(&path, out, depth + 1);
        }
    }
}

/// The project's git directories: its own, then its submodules' (`modules/…`, at any depth).
pub(crate) fn git_dirs(project: &Path) -> Vec<PathBuf> {
    let dot_git = project.join(".git");
    let main = if dot_git.is_dir() {
        dot_git
    } else {
        // A worktree or a submodule's checkout: `gitdir: <path>`.
        let Some(dir) = std::fs::read_to_string(&dot_git)
            .ok()
            .and_then(|t| t.trim().strip_prefix("gitdir:").map(|d| project.join(d.trim())))
        else {
            return Vec::new();
        };
        dir
    };
    let mut dirs = vec![main.clone()];
    walk_modules(&main.join("modules"), &mut dirs, 0);
    dirs
}

/// Runs `git config` for `git_dir` and reads its answer (`origin NUL key LF value NUL`).
fn ask(git: &Path, git_dir: &Path) -> Vec<Setting> {
    let mut cmd = Command::new(git);
    cmd.arg("--git-dir")
        .arg(git_dir)
        .args(["config", "--show-origin", "--null", "--get-regexp", KEYS])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for var in ["HOME", "XDG_CONFIG_HOME"] {
        if let Some(v) = std::env::var_os(var) {
            cmd.env(var, v);
        }
    }
    let Ok(mut child) = cmd.spawn() else {
        return Vec::new();
    };
    let reader = child.stdout.take().map(|stdout| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.take(MAX_ASK_BYTES).read_to_end(&mut out);
            out
        })
    });
    let deadline = Instant::now() + GIT_TIMEOUT;
    while child.try_wait().ok().flatten().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Vec::new();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let out = reader.and_then(|h| h.join().ok()).unwrap_or_default();
    parse_answer(&String::from_utf8_lossy(&out))
}

/// Asks every git on the Mac about `project`.
pub fn look(project: &Path) -> HostGit {
    look_with(project, &gits()).0
}

/// What `gits` make of `project`, and the config files they read.
pub(crate) fn look_with(project: &Path, gits: &[PathBuf]) -> (HostGit, Vec<PathBuf>) {
    let mut out = HostGit::default();
    let mut read: Vec<PathBuf> = Vec::new();
    let mut hook_dirs: Vec<PathBuf> = Vec::new();
    for (i, dir) in git_dirs(project).into_iter().enumerate() {
        let mut values = parse_file(&dir.join("config"));
        for git in gits {
            values.extend(ask(git, &dir));
        }
        // Where relative values start: the top of this repository's working tree.
        let top = if i == 0 {
            project.to_owned()
        } else {
            values
                .iter()
                .find(|v| v.key == "core.worktree")
                .map_or_else(|| project.to_owned(), |v| dir.join(&v.value))
        };
        let mut hooks = dir.join("hooks");
        read.extend(values.iter().filter_map(|v| v.origin.clone()));
        for v in &values {
            let from_file = v.origin.as_deref().and_then(Path::parent);
            let base = if is_include(&v.key) {
                from_file.unwrap_or(&top)
            } else {
                &top
            };
            if let Some(origin) = v
                .origin
                .as_deref()
                .and_then(|o| inside(project, &top, &o.to_string_lossy()))
            {
                out.host_only.push(origin);
            }
            for p in named_paths(&v.key, &v.value) {
                out.host_only.extend(inside(project, base, &p));
            }
            if v.key == "core.hookspath" {
                hooks = expand(base, &v.value).unwrap_or(hooks);
            }
        }
        hook_dirs.push(hooks);
    }
    for dir in hook_dirs {
        out.hooks.extend(active_hooks(project, &dir));
    }
    for list in [&mut out.host_only, &mut out.hooks] {
        list.sort();
        list.dedup();
    }
    read.sort();
    read.dedup();
    (out, read)
}

/// Executable files in a hooks folder (not git's `*.sample`), as shown.
fn active_hooks(project: &Path, dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            Path::new(&name).extension().is_none_or(|x| x != "sample")
                && e.metadata().is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
        })
        .map(|e| {
            let p = e.path();
            p.strip_prefix(project)
                .map_or_else(|_| p.display().to_string(), |r| r.display().to_string())
        })
        .collect()
}

/// A file and its modification time, size and inode (`None`: not there).
type Stamp = (PathBuf, Option<(i64, u64, u64)>);

/// What the answers depend on: every config file git read or could read, and the
/// hook folders; compared before asking again.
#[derive(Debug, Default)]
pub struct Watched {
    seen: Vec<Stamp>,
    /// Files the last answers came from (includes anywhere, the system's file).
    read: Vec<PathBuf>,
    pub now: HostGit,
}

impl Watched {
    /// Asks again when something it depends on changed.
    pub fn refresh(&mut self, project: &Path) {
        let seen = stamps(project, &self.read);
        if seen != self.seen {
            (self.now, self.read) = look_with(project, &gits());
            // The files just read are watched from now on.
            self.seen = stamps(project, &self.read);
        }
    }
}

fn stamps(project: &Path, read: &[PathBuf]) -> Vec<Stamp> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    let mut files: Vec<PathBuf> = vec![
        project.join(".git"),
        home.join(".gitconfig"),
        xdg.join("git/config"),
        "/etc/gitconfig".into(),
        "/opt/homebrew/etc/gitconfig".into(),
        "/usr/local/etc/gitconfig".into(),
    ];
    for dir in git_dirs(project) {
        files.push(dir.join("config"));
        files.push(dir.join("hooks"));
        // Included files: whatever the repository's own file names.
        for v in parse_file(&dir.join("config")) {
            if is_include(&v.key) {
                files.push(dir.join(&v.value));
            }
        }
    }
    files.extend(read.iter().cloned());
    files
        .into_iter()
        .map(|f| {
            let stamp = f
                .metadata()
                .ok()
                .map(|m| (m.mtime_nsec() + m.mtime() * 1_000_000_000, m.size(), m.ino()));
            (f, stamp)
        })
        .collect()
}

#[cfg(test)]
#[path = "hostgit_tests.rs"]
mod tests;
