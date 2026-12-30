//! Reading a project's tree from disk. The scanner keeps the tree it read: a full
//! scan walks everything, a rescan only the paths a watcher named, so an edit costs
//! a few `lstat` calls whatever the project's size. A file is hashed only when its
//! size, mtime, ctime or inode changed (the cache survives restarts); the walk
//! lists the files first, then many are read at once (`scan_content`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fsops::link_stays_inside;
use crate::ignore::Ignore;
pub use crate::rules::{Rules, is_git_path_file};
use crate::tree::{Entry, Hash, Tree, parent, remove_under, take_under, take_under_set};

#[path = "scan_content.rs"]
mod content;
pub use content::mtime_ns;
use content::{ToRead, ctime_ns};

const CHUNK: usize = 256 * 1024;
const EXEC_BITS: u32 = 0o111;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cached {
    size: u64,
    mtime_ns: i64,
    #[serde(default)]
    ctime_ns: i64,
    ino: u64,
    hash: Hash,
    held: bool,
}

/// Paths whose entry (or held or unreadable state) changed in a scan.
pub type Changed = BTreeSet<String>;

#[derive(Debug)]
pub struct Scanner {
    root: PathBuf,
    ignore: Ignore,
    rules: Rules,
    cache: BTreeMap<String, Cached>,
    tree: Tree,
    /// Files kept from the guest because their content names the host.
    held: BTreeSet<String>,
    /// Paths that could not be read (or are not UTF-8, or links out of the
    /// project), left out.
    errors: BTreeSet<String>,
    external_links: BTreeSet<String>,
    /// Device and inode of the project folder, to detect a replacement at the same path.
    folder: Option<(u64, u64)>,
    /// What the last read found at the project's path.
    seen: Folder,
}

pub(crate) fn under(path: &str, top: &str) -> bool {
    top.is_empty() || path == top || path.strip_prefix(top).is_some_and(|r| r.starts_with('/'))
}

/// What is at the project's path, against the folder the tree was read from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Folder {
    /// That folder (or none was read yet).
    #[default]
    Same,
    /// Nothing readable: gone, renamed, unmounted, not a folder.
    Gone,
    /// Another folder: what it holds is not read into the tree.
    Other,
}

/// What one walk found, to be merged into the scanner's state.
#[derive(Default)]
struct Found {
    /// The walk could not enumerate the tree reliably.
    root_unreadable: bool,
    tree: Tree,
    held: BTreeSet<String>,
    external_links: BTreeSet<String>,
    errors: BTreeSet<String>,
    cache: BTreeMap<String, Cached>,
    /// Files to read once the walk is done.
    files: Vec<ToRead>,
}

impl Scanner {
    pub fn new(root: PathBuf, ignore: Ignore, rules: Rules) -> Self {
        Self {
            root,
            ignore,
            rules,
            cache: BTreeMap::new(),
            tree: Tree::new(),
            held: BTreeSet::new(),
            errors: BTreeSet::new(),
            external_links: BTreeSet::new(),
            folder: None,
            seen: Folder::Same,
        }
    }

    /// The project folder's identity now: a readable folder's (device, inode).
    pub fn identity(&self) -> Option<(u64, u64)> {
        let meta = self.root.symlink_metadata().ok()?;
        (meta.is_dir() && fs::read_dir(&self.root).is_ok()).then(|| (meta.dev(), meta.ino()))
    }

    /// What is at the project's path now, without reading it.
    pub fn look(&self) -> Folder {
        match self.identity() {
            None => Folder::Gone,
            Some(id) if self.folder.is_some_and(|f| f != id) => Folder::Other,
            Some(_) => Folder::Same,
        }
    }

    /// Only [`Folder::Same`] updates the tree. A missing folder is not a mass deletion.
    pub fn seen(&self) -> Folder {
        self.seen
    }

    /// The folder the tree was read from, or is to be (`None`: whatever is there).
    pub fn folder(&self) -> Option<(u64, u64)> {
        self.folder
    }

    /// Reads only the folder of identity `id` from now on.
    pub fn expect_folder(&mut self, id: Option<(u64, u64)>) {
        self.folder = id;
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn rules(&self) -> &Rules {
        &self.rules
    }
    pub fn ignore(&self) -> &Ignore {
        &self.ignore
    }
    pub fn tree(&self) -> &Tree {
        &self.tree
    }
    pub fn held(&self) -> &BTreeSet<String> {
        &self.held
    }
    /// External links are deliberately skipped. Other errors can hide guest work.
    pub(crate) fn unreadable(&self) -> bool {
        self.seen != Folder::Same || self.errors.len() != self.external_links.len()
    }
    pub(crate) fn external_link_count(&self) -> usize {
        self.external_links.len()
    }
    pub fn errors(&self) -> &BTreeSet<String> {
        &self.errors
    }
    pub fn cache(&self) -> &BTreeMap<String, Cached> {
        &self.cache
    }
    pub fn set_cache(&mut self, cache: BTreeMap<String, Cached>) {
        self.cache = cache;
    }

    /// Reads the whole tree again.
    pub fn scan(&mut self) -> Changed {
        self.replace(&[String::new()])
    }

    /// Reads again only `paths` (and everything under those that are folders), as a
    /// watcher reported them; a path that is gone is removed with what was under it.
    pub fn rescan(&mut self, paths: &[String]) -> Changed {
        self.replace(&self.rescan_roots(paths))
    }

    fn rescan_roots(&self, paths: &[String]) -> Vec<String> {
        let mut tops: Vec<&String> = paths
            .iter()
            .filter(|p| !p.split('/').any(|n| self.ignore.skips(n)))
            .collect();
        // Compare components so src and src/lib.rs stay together even when
        // the watcher also reports src.rs. Each subtree then forms one run.
        tops.sort_unstable_by(|a, b| a.split('/').cmp(b.split('/')));
        tops.dedup_by(|path, root| under(path, root));
        tops.into_iter().cloned().collect()
    }

    fn replace(&mut self, tops: &[String]) -> Changed {
        let mut changed = Changed::new();
        self.seen = self.look();
        let Some(id) = self.identity().filter(|_| self.seen == Folder::Same) else {
            return changed;
        };
        let mut read = Vec::with_capacity(tops.len());
        for top in tops {
            let mut found = Found::default();
            self.read_top(top, &mut found);
            if found.root_unreadable {
                self.seen = Folder::Gone;
                return changed;
            }
            read.push((top, found));
        }
        // Moved away (and maybe another made in its place) while it was read: what
        // was read is no one folder's.
        if self.identity() != Some(id) {
            self.seen = Folder::Gone;
            return changed;
        }
        self.folder = Some(id);
        for (top, found) in read {
            let old: Tree = take_under(&mut self.tree, top);
            if top.is_empty() {
                // Entries of files no longer there go with a full scan.
                self.cache.clear();
            }
            for (p, e) in &old {
                if found.tree.get(p) != Some(e) {
                    changed.insert(p.clone());
                }
                self.cache.remove(p);
            }
            for (p, e) in &found.tree {
                if old.get(p) != Some(e) {
                    changed.insert(p.clone());
                }
            }
            for set in [&mut self.held, &mut self.errors, &mut self.external_links] {
                for p in take_under_set(set, top) {
                    self.cache.remove(&p);
                    changed.insert(p);
                }
            }
            changed.extend(found.held.iter().chain(&found.errors).cloned());
            self.tree.extend(found.tree);
            self.held.extend(found.held);
            self.errors.extend(found.errors);
            self.external_links.extend(found.external_links);
            self.cache.extend(found.cache);
        }
        changed
    }

    /// Reads `top` (the whole project when empty) into `out`, with any folders on
    /// the way to it that the tree lacks.
    fn read_top(&self, top: &str, out: &mut Found) {
        self.find(top, out);
        let files = std::mem::take(&mut out.files);
        for (f, read) in files.iter().zip(self.read_all(&files)) {
            match read {
                Ok(c) => {
                    if c.held {
                        out.held.insert(f.path.clone());
                    } else {
                        let e = Entry::File {
                            size: c.size,
                            mtime_ns: c.mtime_ns,
                            hash: c.hash,
                            exec: f.meta.mode() & EXEC_BITS != 0,
                        };
                        out.tree.insert(f.path.clone(), e);
                    }
                    out.cache.insert(f.path.clone(), c);
                }
                Err(_) => {
                    out.errors.insert(f.path.clone());
                }
            }
        }
    }

    /// Finds what is at `top` and under it; files are only listed, to be read.
    fn find(&self, top: &str, out: &mut Found) {
        if top.is_empty() {
            self.walk(&self.root.clone(), "", out);
            return;
        }
        let mut ancestors = Vec::new();
        let mut up = parent(top);
        while let Some(dir) = up {
            ancestors.push(dir);
            up = parent(dir);
        }
        for dir in ancestors.into_iter().rev() {
            match self.root.join(dir).symlink_metadata() {
                Ok(m) if m.file_type().is_dir() => {
                    if !self.tree.contains_key(dir) {
                        out.tree.insert(dir.to_owned(), Entry::Dir);
                    }
                }
                // Never traverse through a symlink, non-directory, or missing ancestor.
                _ => return,
            }
        }
        let full = self.root.join(top);
        if let Ok(meta) = full.symlink_metadata() {
            self.entry(top, &full, &meta, out);
        }
    }

    fn walk(&self, dir: &Path, rel: &str, out: &mut Found) {
        let mut dirs = vec![(dir.to_owned(), rel.to_owned())];
        while let Some((dir, rel)) = dirs.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                if rel.is_empty() {
                    out.root_unreadable = true;
                } else {
                    out.errors.insert(rel);
                }
                continue;
            };
            for entry in entries {
                let Ok(e) = entry else {
                    out.root_unreadable = true;
                    return;
                };
                let Some(name) = e.file_name().to_str().map(str::to_owned) else {
                    out.errors.insert(format!("{rel}/<not UTF-8>"));
                    continue;
                };
                if self.ignore.skips(&name) {
                    continue;
                }
                let path = if rel.is_empty() {
                    name
                } else {
                    format!("{rel}/{name}")
                };
                match e.path().symlink_metadata() {
                    Ok(meta) if meta.is_dir() => {
                        out.tree.insert(path.clone(), Entry::Dir);
                        dirs.push((e.path(), path));
                    }
                    Ok(meta) => self.entry(&path, &e.path(), &meta, out),
                    Err(_) => {
                        out.errors.insert(path);
                    }
                }
            }
        }
    }

    fn entry(&self, path: &str, full: &Path, meta: &fs::Metadata, out: &mut Found) {
        let kind = meta.file_type();
        if kind.is_dir() {
            out.tree.insert(path.to_owned(), Entry::Dir);
            self.walk(full, path, out);
        } else if kind.is_symlink() {
            match fs::read_link(full).map(|t| t.to_str().map(str::to_owned)) {
                Ok(Some(target)) if link_stays_inside(path, &target) => {
                    out.tree.insert(path.to_owned(), Entry::Symlink { target });
                }
                target => {
                    if matches!(target, Ok(Some(_))) {
                        out.external_links.insert(path.to_owned());
                    }
                    out.errors.insert(path.to_owned());
                }
            }
        } else if kind.is_file() {
            out.files.push(ToRead {
                path: path.to_owned(),
                full: full.to_owned(),
                meta: meta.clone(),
            });
        }
    }

    /// Records a change this side just made (`None`: removed, with what was under
    /// it), so the tree is right before a watcher reports it and the file is not
    /// read again.
    pub fn record(&mut self, path: &str, entry: Option<&Entry>) {
        match entry {
            None => {
                remove_under(&mut self.tree, path);
                remove_under(&mut self.cache, path);
            }
            Some(e) => {
                self.tree.insert(path.to_owned(), e.clone());
                if let (Some(hash), Ok(meta)) = (e.hash(), self.root.join(path).symlink_metadata()) {
                    let c = Cached {
                        size: meta.len(),
                        mtime_ns: mtime_ns(&meta),
                        ctime_ns: ctime_ns(&meta),
                        ino: meta.ino(),
                        hash,
                        held: false,
                    };
                    self.cache.insert(path.to_owned(), c);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
