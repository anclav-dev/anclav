//! A Safe-mode bridge's own place ([ADR 0030]): one fresh folder named by 32
//! random hex characters (`0o700`) under the scratch root, made at the bridge's
//! first run and removed with the runner. It holds the runs' work folders, so
//! a build's `pwd` names nothing stable about the person or the computer, and
//! APFS copy-on-write clones of every developer-tool folder or file that lies in
//! the person's home (rustup's toolchains and proxies, a tool folder of theirs,
//! a developer directory there): a build reads and runs the clones, so no path it
//! can resolve (`pwd -P`, `rustc --print sysroot`, a link) leads into the home.
//! A clone is made once and again only when its source changed.
//!
//! [ADR 0030]: ../../docs/adr/0030-host-build-bridge.md

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::cargo_home::RUSTUP_PROXIES;
use crate::error::HostBuildError;
use crate::runner::{LocalSandboxedMacConfig, canonicalize_if_exists};
use crate::runner_env::developer_root;
use crate::runner_place_links::{
    Home, Relink, drop_link, fingerprint, links, point, relink, strip_ci, within,
};
use crate::runner_place_record::{Record, sweep_stale_places};
use crate::snapshot_copy::{create_private_dir, remove_tree_force};

/// How many links into the home, one inside another's clone, are followed by
/// clones of their targets (`rustup toolchain link`); deeper ones are dropped.
const LINK_DEPTH: usize = 2;
/// Random bytes in the place's name (32 hex characters).
const NAME_BYTES: usize = 16;

/// One source in the home and its clone.
#[derive(Debug)]
struct Cloned {
    source: PathBuf,
    clone: PathBuf,
    stamp: Option<u64>,
    /// Made for a link of another clone: readable by the build in its own right.
    followed: bool,
    /// Neutral mount path inside a Linux bubblewrap cage (when cloned for Linux).
    cage_mount: Option<PathBuf>,
}

/// The bridge's place: its work folder and the clones.
#[derive(Debug)]
pub(crate) struct Place {
    root: PathBuf,
    clones: Vec<Cloned>,
    next: usize,
    /// Held while the place lives, so a sweep never removes it.
    _record: Option<Record>,
}

impl Place {
    /// Makes a fresh place under `base`, recorded in `records` (when given: the
    /// app's data folder) after the places a crashed VMM left are swept.
    pub(crate) fn new(base: &Path, records: Option<&Path>) -> Result<Self, HostBuildError> {
        if let Some(records) = records {
            sweep_stale_places(records, base);
        }
        fs::create_dir_all(base).map_err(|e| HostBuildError::io("create scratch root directory", e))?;
        let base = fs::canonicalize(base).map_err(|e| HostBuildError::io("canonicalize scratch root", e))?;
        let root = base.join(random_name()?);
        create_private_dir(&root, "create the bridge's own folder")?;
        let record = records.map(|r| Record::hold(r, &root)).transpose();
        let record = match record {
            Ok(record) => record,
            Err(e) => {
                remove_tree_force(&root);
                return Err(e);
            }
        };
        create_private_dir(&root.join("w"), "create the bridge's work folder")?;
        Ok(Self {
            root,
            clones: Vec::new(),
            next: 0,
            _record: record,
        })
    }

    /// Where the runs' work folders go.
    pub(crate) fn work(&self) -> PathBuf {
        self.root.join("w")
    }

    /// The whole place (redacted from what a build prints).
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// `path` as a build sees it: itself when it is outside `home`, else its
    /// clone, made now (or again when anything a few levels inside changed).
    pub(crate) fn view(&mut self, path: &Path, home: &Path) -> Result<PathBuf, HostBuildError> {
        self.view_at(path, home, 0, None)
    }

    /// Like [`Self::view`], for a Linux bubblewrap cage whose tool binds live
    /// under `cage_tools_root` (e.g. `/opt/tools`): followed home symlinks point
    /// to their neutral cage mount path rather than the host scratch path.
    pub(crate) fn view_for_cage(
        &mut self,
        path: &Path,
        home: &Path,
        cage_tools_root: &Path,
    ) -> Result<PathBuf, HostBuildError> {
        self.view_at(path, home, 0, Some(cage_tools_root))
    }

    /// Followed clones created with [`Self::view_for_cage`], as `(host_clone, cage_mount)`.
    pub(crate) fn followed_cage_binds(&self) -> Vec<(PathBuf, PathBuf)> {
        self.clones
            .iter()
            .filter(|c| c.followed)
            .filter_map(|c| c.cage_mount.as_ref().map(|m| (c.clone.clone(), m.clone())))
            .collect()
    }

    /// [`Self::view`], `depth` clones deep (a link into the home is followed by a
    /// clone of its target, at most [`LINK_DEPTH`] times).
    fn view_at(
        &mut self,
        path: &Path,
        home: &Path,
        depth: usize,
        cage_tools_root: Option<&Path>,
    ) -> Result<PathBuf, HostBuildError> {
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !within(&path, home) {
            return Ok(path);
        }
        let stamp = fingerprint(&path);
        if let Some(known) = self.clones.iter().find(|c| {
            c.source == path && c.stamp == stamp && c.cage_mount.is_some() == cage_tools_root.is_some()
        }) {
            return Ok(known.clone.clone());
        }
        // Changed since: the old clone goes.
        for old in self.clones.iter().filter(|c| c.source == path) {
            remove_tree_force(old.clone.parent().unwrap_or(&old.clone));
        }
        self.clones.retain(|c| c.source != path);
        let slot = format!("c{}", self.next);
        self.next += 1;
        let folder = self.root.join(&slot);
        create_private_dir(&folder, "create a tool clone folder")?;
        let name = clone_name(&path);
        let clone = folder.join(&name);
        clone_tree(&path, &clone)?;
        // Changed while it was cloned: a mixture, so once more.
        if fingerprint(&path) != stamp {
            remove_tree_force(&clone);
            clone_tree(&path, &clone)?;
        }
        let cage_mount = cage_tools_root.map(|root| root.join(&slot).join(&name));
        // Registered first, so a link back into this source finds it.
        self.clones.push(Cloned {
            source: path.clone(),
            clone: clone.clone(),
            stamp,
            followed: false,
            cage_mount,
        });
        let who = Home::of(home);
        for (at, in_source, target) in links(&clone, &path) {
            match relink(&in_source, &target, &path, &who) {
                Relink::Keep => {}
                Relink::To(to) => point(&at, &to)?,
                Relink::Follow(to) if depth < LINK_DEPTH => {
                    let seen = self.view_at(&to, home, depth + 1, cage_tools_root)?;
                    let link_target = if let Some(followed) = self.clones.iter_mut().find(|c| c.clone == seen)
                    {
                        followed.followed = true;
                        followed.cage_mount.clone().unwrap_or(seen)
                    } else {
                        seen
                    };
                    point(&at, &link_target)?;
                }
                Relink::Follow(_) | Relink::Drop => drop_link(&at)?,
            }
        }
        Ok(clone)
    }

    /// `config` as a build sees it: every developer-tool folder or file in the
    /// person's home replaced by its clone here, `PATH` folders inside such a
    /// folder moved with it (the real cargo bin stays: the staged one replaces
    /// it); with `rust`, the views of rustup's toolchains and proxies.
    pub(crate) fn seen_config(
        &mut self,
        config: &LocalSandboxedMacConfig,
        rust: bool,
    ) -> Result<(LocalSandboxedMacConfig, BTreeMap<PathBuf, PathBuf>), HostBuildError> {
        let home = canonicalize_if_exists(&config.host_home);
        let mut cfg = config.clone();
        for dirs in [&mut cfg.tool_dirs, &mut cfg.extra_readonly_roots] {
            let mut mapped = Vec::with_capacity(dirs.len());
            for d in dirs.drain(..) {
                let real = canonicalize_if_exists(&d);
                if within(&real, &home) || within(&d, &home) {
                    if real.exists() {
                        mapped.push(self.view(&real, &home)?);
                    }
                } else {
                    mapped.push(real);
                }
            }
            *dirs = mapped;
        }
        if let Some(dev) = cfg.developer_dir.take() {
            let dev = canonicalize_if_exists(&dev);
            let root = developer_root(&dev);
            let rel = dev.strip_prefix(&root).map(Path::to_path_buf).unwrap_or_default();
            cfg.developer_dir = Some(self.view(&root, &home)?.join(rel));
        }
        let mut seen = BTreeMap::new();
        if rust {
            let wanted = config
                .cargo_home_readonly
                .iter()
                .flat_map(|real| RUSTUP_PROXIES.iter().map(move |n| real.join("bin").join(n)))
                .chain(config.rustup_home_readonly.iter().map(|r| r.join("toolchains")));
            for path in wanted {
                if let Ok(real) = fs::canonicalize(&path) {
                    let view = self.view(&real, &home)?;
                    seen.insert(real, view);
                }
            }
        }
        // `PATH`: a folder inside a clone's source is the same folder of the clone;
        // the real cargo bin stays (the staged one replaces it); other home folders go.
        let cargo_bin = config
            .cargo_home_readonly
            .as_ref()
            .map(|c| canonicalize_if_exists(&c.join("bin")));
        cfg.tool_search_path = cfg
            .tool_search_path
            .split(':')
            .filter_map(|entry| {
                let entry_path = Path::new(entry);
                let real = canonicalize_if_exists(entry_path);
                let in_home = within(&real, &home) || within(entry_path, &home);
                if !in_home || Some(&real) == cargo_bin.as_ref() {
                    Some(entry.to_owned())
                } else {
                    self.within(&real).map(|p| p.display().to_string())
                }
            })
            .collect::<Vec<_>>()
            .join(":");
        // What links of the clones were followed to (a linked toolchain) is read too.
        cfg.extra_readonly_roots
            .extend(self.clones.iter().filter(|c| c.followed).map(|c| c.clone.clone()));
        Ok((cfg, seen))
    }

    /// `path` inside a source cloned already: the same place in its clone; `None`
    /// when no clone holds it.
    pub(crate) fn within(&self, path: &Path) -> Option<PathBuf> {
        self.clones
            .iter()
            .find_map(|c| strip_ci(path, &c.source).map(|rel| c.clone.join(rel)))
    }
}

/// The bridge's place in `slot`, made at its first run under `scratch_root`
/// (recorded in `anclav_home`'s [`crate::PLACE_RECORDS`] when given).
pub(crate) fn ensure_place<'a>(
    slot: &'a mut Option<Place>,
    scratch_root: &Path,
    anclav_home: Option<&Path>,
) -> Result<&'a mut Place, HostBuildError> {
    if slot.is_none() {
        let records = anclav_home.map(|h| h.join(crate::PLACE_RECORDS));
        *slot = Some(Place::new(scratch_root, records.as_deref())?);
    }
    slot.as_mut()
        .ok_or_else(|| HostBuildError::io("hold the bridge's place", std::io::Error::other("missing")))
}

impl Drop for Place {
    fn drop(&mut self) {
        remove_tree_force(&self.root);
    }
}

/// A clone's own name: a file keeps its name (rustup's proxies act by it), a
/// folder only its extension (a developer directory's `.app`), never a name of
/// the person's.
fn clone_name(source: &Path) -> String {
    if source.is_dir() {
        source
            .extension()
            .and_then(|e| e.to_str())
            .map_or_else(|| "d".to_owned(), |ext| format!("d.{ext}"))
    } else {
        source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("f")
            .to_owned()
    }
}

/// APFS copy-on-write clone of a file or a whole folder (`cp -c`), links kept as links.
fn clone_tree(source: &Path, clone: &Path) -> Result<(), HostBuildError> {
    let flags = if cfg!(target_os = "macos") { "-cRP" } else { "-RP" };
    let status = Command::new("/bin/cp")
        .arg(flags)
        .arg(source)
        .arg(clone)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| HostBuildError::io("clone a developer tool", e))?;
    if status.success() {
        Ok(())
    } else {
        Err(HostBuildError::io(
            "clone a developer tool",
            std::io::Error::other("cp failed"),
        ))
    }
}

/// 32 random hex characters.
fn random_name() -> Result<String, HostBuildError> {
    let mut bytes = [0u8; NAME_BYTES];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| HostBuildError::io("read random bytes", e))?;
    Ok(hex::encode(bytes))
}

#[cfg(test)]
#[path = "runner_place_tests.rs"]
mod tests;
