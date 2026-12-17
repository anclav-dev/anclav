//! A Restricted cargo build's own `CARGO_HOME` ([ADR 0030]). The person's
//! `~/.cargo` holds bare clones and checkouts of every git dependency of all their
//! projects (with remote URLs naming their organisations) and private registries'
//! indexes; a build's output goes back to the guest, so the build never reads it.
//! Before the sandbox starts, the runner (outside it) gives the build a fresh
//! `CARGO_HOME` holding only what the snapshot's `Cargo.lock` names from crates.io:
//! each crate's sparse-index entry and `.crate` file, cloned from the person's
//! cache (APFS copy-on-write, so instant), and the rustup proxies by exact file.
//! Cargo unpacks the crates itself, offline. Git dependencies and other
//! registries are refused up front: the guest vendors them (`cargo vendor`).

use std::fs;
use std::io::Read as _;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::HostBuildError;
use crate::snapshot_copy::create_private_dir;

/// Where a cargo build's crates are named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LockFile {
    /// The nearest `Cargo.lock`.
    File(PathBuf),
    /// No lock, and no manifest on the way names a dependency (a crate just made
    /// with `cargo new`): nothing to resolve, nothing to fetch.
    NothingToResolve,
    /// No lock, while a manifest names dependencies.
    Missing,
}

/// Manifest tables that name crates to resolve (or where to find them).
const DEPENDENCY_TABLES: &[&str] = &[
    "dependencies",
    "dev-dependencies",
    "dev_dependencies",
    "build-dependencies",
    "build_dependencies",
    "target",
    "workspace",
    "patch",
    "replace",
];

/// Lock-file sources that are crates.io (the git index of old, the sparse one now).
const CRATES_IO_SOURCES: &[&str] = &[
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
];
/// Cargo's folders for crates.io's sparse index under `registry/{index,cache}`.
const CRATES_IO_DIR_PREFIX: &str = "index.crates.io-";
/// Where a build sees a file or folder of the person's (its clone when it lies in
/// their home: [`crate::runner_place`]).
pub(crate) type Seen<'a> = &'a dyn Fn(&Path) -> PathBuf;
/// The programs of `~/.cargo/bin` a build may run: rustup's proxies, never the
/// person's other installed tools.
pub(crate) const RUSTUP_PROXIES: &[&str] = &[
    "cargo",
    "cargo-clippy",
    "cargo-fmt",
    "clippy-driver",
    "rustc",
    "rustdoc",
    "rustfmt",
    "rustup",
];
/// A lock file larger than this is not read (the guest writes it).
const LOCK_MAX: u64 = 16 * 1024 * 1024;
const NO_LOCK: &str = "this project names dependencies but has no Cargo.lock, and a Restricted host build \
resolves nothing from this computer: run cargo generate-lockfile in the machine first";
/// Lock entries are names and versions only: anything else is refused.
const LOCK_TEXT_MAX: usize = 64;
const GIT_OR_PRIVATE_REGISTRY: &str = "this project depends on git or private-registry crates, which a \
Restricted host build never reads from this computer: vendor them in the machine (cargo vendor) or use Full \
host bridge mode";

#[derive(Deserialize)]
struct Lock {
    #[serde(default)]
    package: Vec<Locked>,
}

#[derive(Deserialize)]
struct Locked {
    name: String,
    version: String,
    source: Option<String>,
}

/// What [`stage`] made: the `CARGO_HOME` and the proxies' real files, which the
/// sandbox must let the build read and run.
#[derive(Debug, Default)]
pub(crate) struct StagedCargoHome {
    pub(crate) home: PathBuf,
    pub(crate) bin: PathBuf,
    pub(crate) proxies: Vec<PathBuf>,
}

fn plain(text: &str, extra: &[u8]) -> bool {
    (1..=LOCK_TEXT_MAX).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
}

/// The crates.io packages `lock` names; refused when it names any other source.
fn crates_io_packages(lock: &str) -> Result<Vec<(String, String)>, HostBuildError> {
    let lock: Lock = toml::from_str(lock).map_err(|_| HostBuildError::InvalidArgument {
        arg: "Cargo.lock".to_owned(),
        reason: "Cargo.lock is not a valid lock file",
    })?;
    let mut out = Vec::new();
    for p in lock.package {
        let Some(source) = p.source else { continue };
        if !CRATES_IO_SOURCES.contains(&source.as_str()) {
            return Err(HostBuildError::RequiresFullMode {
                reason: GIT_OR_PRIVATE_REGISTRY,
            });
        }
        if !plain(&p.name, b"_-") || !plain(&p.version, b".+-") {
            return Err(HostBuildError::InvalidArgument {
                arg: p.name,
                reason: "a Cargo.lock entry is not a plain crate name and version",
            });
        }
        out.push((p.name, p.version));
    }
    Ok(out)
}

/// Where cargo's sparse index keeps a crate's entry (`ab/cd/abcdef`, `3/a/abc` …).
fn index_entry(name: &str) -> PathBuf {
    let lower = name.to_ascii_lowercase();
    match lower.len() {
        1 => Path::new("1").join(&lower),
        2 => Path::new("2").join(&lower),
        3 => Path::new("3").join(&lower[..1]).join(&lower),
        _ => Path::new(&lower[..2]).join(&lower[2..4]).join(&lower),
    }
}

/// The crates.io folders of `dir` (`registry/index` or `registry/cache`).
fn crates_io_dirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(CRATES_IO_DIR_PREFIX))
        .map(|e| e.path())
        .collect()
}

/// Clones `from` to `to` (making `to`'s folders) when `from` is a plain file.
fn clone_file(from: &Path, to: &Path) -> Result<(), HostBuildError> {
    if !fs::symlink_metadata(from).is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| HostBuildError::io("make the build's cargo home", e))?;
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| HostBuildError::io("copy a locked crate into the build's cargo home", e))
}

/// The nearest `Cargo.lock` from `cwd` up to `root`; without one, whether any
/// `Cargo.toml` on the way names something to resolve.
pub(crate) fn find_lock(root: &Path, cwd: &Path) -> LockFile {
    let up = || cwd.ancestors().take_while(|d| d.starts_with(root));
    let is_file = |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.is_file());
    if let Some(lock) = up().map(|d| d.join("Cargo.lock")).find(|p| is_file(p)) {
        return LockFile::File(lock);
    }
    let manifests: Vec<PathBuf> = up()
        .map(|d| d.join("Cargo.toml"))
        .filter(|p| is_file(p))
        .collect();
    if manifests.iter().any(|m| names_dependencies(m)) {
        LockFile::Missing
    } else {
        LockFile::NothingToResolve
    }
}

/// Whether `manifest` names crates to resolve; one that cannot be read whole as
/// TOML is taken to.
fn names_dependencies(manifest: &Path) -> bool {
    let mut text = String::new();
    let read = fs::File::open(manifest).and_then(|f| f.take(LOCK_MAX + 1).read_to_string(&mut text));
    if read.is_err() || u64::try_from(text.len()).unwrap_or(u64::MAX) > LOCK_MAX {
        return true;
    }
    let Ok(table) = toml::from_str::<toml::Table>(&text) else {
        return true;
    };
    DEPENDENCY_TABLES.iter().any(|name| {
        table
            .get(*name)
            .is_some_and(|v| v.as_table().is_none_or(|t| !t.is_empty()))
    })
}

/// Makes `home` the build's `CARGO_HOME` from the person's `real` one, holding
/// only what `lock` (the snapshot's lock file) names from crates.io: nothing when
/// there is nothing to resolve.
pub(crate) fn stage(
    real: &Path,
    home: &Path,
    lock: &LockFile,
    seen: Seen<'_>,
) -> Result<StagedCargoHome, HostBuildError> {
    let packages = match lock {
        LockFile::Missing => return Err(HostBuildError::RequiresFullMode { reason: NO_LOCK }),
        LockFile::NothingToResolve => Vec::new(),
        LockFile::File(lock) => {
            let mut text = String::new();
            fs::File::open(lock)
                .and_then(|f| f.take(LOCK_MAX + 1).read_to_string(&mut text))
                .map_err(|e| HostBuildError::io("read Cargo.lock", e))?;
            if u64::try_from(text.len()).unwrap_or(u64::MAX) > LOCK_MAX {
                return Err(HostBuildError::InvalidArgument {
                    arg: "Cargo.lock".to_owned(),
                    reason: "Cargo.lock is larger than 16 MiB",
                });
            }
            crates_io_packages(&text)?
        }
    };
    create_private_dir(home, "make the build's cargo home")?;
    for index in crates_io_dirs(&real.join("registry/index")) {
        let mine = home
            .join("registry/index")
            .join(index.file_name().unwrap_or_default());
        clone_file(&index.join("config.json"), &mine.join("config.json"))?;
        for (name, _) in &packages {
            let entry = Path::new(".cache").join(index_entry(name));
            clone_file(&index.join(&entry), &mine.join(&entry))?;
        }
    }
    for cache in crates_io_dirs(&real.join("registry/cache")) {
        let mine = home
            .join("registry/cache")
            .join(cache.file_name().unwrap_or_default());
        for (name, version) in &packages {
            let file = format!("{name}-{version}.crate");
            clone_file(&cache.join(&file), &mine.join(&file))?;
        }
    }
    let bin = home.join("bin");
    create_private_dir(&bin, "make the build's cargo bin")?;
    let mut proxies = Vec::new();
    for name in RUSTUP_PROXIES {
        let Ok(real_file) = fs::canonicalize(real.join("bin").join(name)) else {
            continue;
        };
        let file = seen(&real_file);
        symlink(&file, bin.join(name)).map_err(|e| HostBuildError::io("link a rustup proxy", e))?;
        proxies.push(file);
    }
    Ok(StagedCargoHome {
        home: home.to_path_buf(),
        bin,
        proxies,
    })
}

/// Makes `home` the build's `RUSTUP_HOME` from the person's `real` one: their
/// installed toolchains (linked; what the sandbox may read) and a settings file
/// naming only their default toolchain. Their own `settings.toml` lists the
/// folders of every project they set an override in, so it is never read by the
/// build. Returns the toolchains folder.
pub(crate) fn stage_rustup(real: &Path, home: &Path, seen: Seen<'_>) -> Result<PathBuf, HostBuildError> {
    #[derive(Deserialize)]
    struct Settings {
        default_toolchain: Option<String>,
    }
    create_private_dir(home, "make the build's rustup home")?;
    let toolchains =
        seen(&fs::canonicalize(real.join("toolchains")).unwrap_or_else(|_| real.join("toolchains")));
    symlink(&toolchains, home.join("toolchains"))
        .map_err(|e| HostBuildError::io("link the toolchains", e))?;
    let default = fs::read_to_string(real.join("settings.toml"))
        .ok()
        .and_then(|t| toml::from_str::<Settings>(&t).ok())
        .and_then(|s| s.default_toolchain)
        .filter(|t| plain(t, b"._-"));
    let mut settings = String::from("version = \"12\"\nprofile = \"minimal\"\n");
    if let Some(t) = default {
        settings.push_str("default_toolchain = \"");
        settings.push_str(&t);
        settings.push_str("\"\n");
    }
    fs::write(home.join("settings.toml"), settings)
        .map_err(|e| HostBuildError::io("write rustup settings", e))?;
    Ok(toolchains)
}

#[cfg(test)]
#[path = "cargo_home_tests.rs"]
mod tests;
