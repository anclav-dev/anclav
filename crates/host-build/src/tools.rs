//! Which programs of this computer the machine may run here ([ADR 0030]): its
//! developer tools, found by name in a few fixed places, never a list of tools.
//!
//! - the active developer directory (Xcode or the Command Line Tools): its
//!   `usr/bin` and its default toolchain's `usr/bin`;
//! - `/usr/bin/xcrun`, the launcher macOS keeps outside it to run that directory's tools;
//! - the person's Rust toolchain: rustup's own programs in their cargo home's `bin`
//!   (never other programs installed there).
//!
//! Not Homebrew, `/usr/local`, `/Applications` or the rest of `/usr/bin`: they hold
//! the person's own software and the system's tools (clipboard, keychain, screen),
//! which a question must neither reveal nor run. The sandbox allows reading and
//! running every one of these places already; nothing here widens it.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::cargo_home::RUSTUP_PROXIES;

/// Longest program name looked up (the guest protocol's limit).
const MAX_NAME_BYTES: usize = 64;
/// The developer directory's default toolchain (Xcode's), relative to it.
const DEFAULT_TOOLCHAIN_BIN: &str = "Toolchains/XcodeDefault.xctoolchain/usr/bin";
/// The launcher that runs the developer directory's tools.
const DEVELOPER_LAUNCHER: &str = "/usr/bin/xcrun";
/// Any execute bit.
const EXEC_BITS: u32 = 0o111;

/// A program found among the developer tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// The name it was asked by.
    pub name: String,
    /// Where it is (not resolved: rustup's proxies act by the name they start as).
    pub path: PathBuf,
    /// Part of the person's Rust toolchain: the build gets its own cargo and rustup homes.
    pub rust_toolchain: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// The folder holding programs.
    dir: PathBuf,
    /// What a program's real file must stay inside (links may point within it).
    root: PathBuf,
    /// Only these names, when set.
    only: Option<&'static [&'static str]>,
    rust_toolchain: bool,
}

/// The computer's developer tools: answers «is there a program called X?».
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeveloperTools {
    places: Vec<Place>,
}

impl DeveloperTools {
    /// The developer directory's tools and its launcher, and rustup's programs of `cargo_home`.
    pub fn new(developer_dir: Option<&Path>, cargo_home: Option<&Path>) -> Self {
        let mut places = Vec::new();
        if let Some(dev) = developer_dir.and_then(real_dir) {
            for dir in [dev.join("usr/bin"), dev.join(DEFAULT_TOOLCHAIN_BIN)] {
                places.push(Place {
                    dir,
                    root: dev.clone(),
                    only: None,
                    rust_toolchain: false,
                });
            }
            places.push(Place {
                dir: PathBuf::from("/usr/bin"),
                root: PathBuf::from(DEVELOPER_LAUNCHER),
                only: Some(&["xcrun"]),
                rust_toolchain: false,
            });
        }
        if let Some(home) = cargo_home.and_then(real_dir) {
            places.push(Place {
                dir: home.join("bin"),
                root: home,
                only: Some(RUSTUP_PROXIES),
                rust_toolchain: true,
            });
        }
        Self { places }
    }

    /// Adds a folder whose every program counts as a developer tool (a configured
    /// toolchain of the person's, or a test's).
    #[must_use]
    pub fn with_dir(mut self, dir: &Path) -> Self {
        if let Some(dir) = real_dir(dir) {
            self.places.push(Place {
                dir: dir.clone(),
                root: dir,
                only: None,
                rust_toolchain: false,
            });
        }
        self
    }

    /// The program called `name`, if the developer tools have one: an executable
    /// regular file whose real file stays inside its place.
    pub fn find(&self, name: &str) -> Option<Program> {
        if !is_plain_name(name) {
            return None;
        }
        self.places.iter().find_map(|place| {
            if place.only.is_some_and(|only| !only.contains(&name)) {
                return None;
            }
            let path = place.dir.join(name);
            let real = fs::canonicalize(&path).ok()?;
            let meta = fs::metadata(&real).ok()?;
            let runnable = meta.is_file() && meta.permissions().mode() & EXEC_BITS != 0;
            (runnable && real.starts_with(&place.root)).then(|| Program {
                name: name.to_owned(),
                path,
                rust_toolchain: place.rust_toolchain,
            })
        })
    }
}

/// A file name only: letters, digits and `._+-`, starting with a letter, a digit or `_`.
pub(crate) fn is_plain_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty()
        && b.len() <= MAX_NAME_BYTES
        && (b[0].is_ascii_alphanumeric() || b[0] == b'_')
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'+' | b'-'))
}

fn real_dir(dir: &Path) -> Option<PathBuf> {
    fs::canonicalize(dir).ok().filter(|d| d.is_dir())
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
