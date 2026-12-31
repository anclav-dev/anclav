//! What the host keeps between cycles and runs, per project: the base (the tree both
//! sides had after the last cycle) and the host's hash cache. A restart reconciles
//! against the base, so nothing is copied again that both sides already have.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use anclav_domain::Project;
use serde::{Deserialize, Serialize};

use crate::scan::Cached;
use crate::tree::Tree;

const PRIVATE_FILE: u32 = 0o600;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct State {
    /// The binding this state belongs to: a project removed and added again starts
    /// from nothing, not from an old base.
    pub binding: String,
    #[serde(default)]
    pub restore_pending: bool,
    pub base: Tree,
    pub host_cache: BTreeMap<String, Cached>,
    /// Whether the last sync before the machine stopped finished (`None`: still
    /// running, or never stopped through a stop that syncs).
    #[serde(default)]
    pub last_sync_complete: Option<bool>,
    /// The project folder the base was read from (device, inode): another one at
    /// its path is taken for the project only when it holds the project's files.
    #[serde(default)]
    pub folder: Option<(u64, u64)>,
}

impl State {
    /// The saved state of `binding`, or an empty one (first run, other binding, or
    /// an unreadable file: a base that is missing only costs conflict checks).
    pub fn load(path: &Path, binding: &str) -> Self {
        let saved = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            // After a guest restore we still need the old folder identity
            // and file list to recognize a replaced host folder. The engine
            // resets the base once it has verified the folder.
            .filter(|s| Project::binding_id(&s.binding) == Project::binding_id(binding));
        let mut state = saved.unwrap_or_default();
        if state.binding != binding {
            state.restore_pending = Project::binding_id(binding) != binding;
            binding.clone_into(&mut state.binding);
        }
        state
    }

    /// Writes the state with `cache` as the host's cache (the scanner's own, not a
    /// copy), streamed to the file: a large project's state is megabytes.
    pub fn save_with(&self, cache: &BTreeMap<String, Cached>, path: &Path) -> io::Result<()> {
        #[derive(Serialize)]
        struct Saved<'a> {
            binding: &'a str,
            restore_pending: bool,
            base: &'a Tree,
            host_cache: &'a BTreeMap<String, Cached>,
            last_sync_complete: Option<bool>,
            folder: Option<(u64, u64)>,
        }
        let tmp = path.with_extension("tmp");
        let f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(PRIVATE_FILE)
            .open(&tmp)?;
        let mut w = BufWriter::new(f);
        let saved = Saved {
            binding: &self.binding,
            restore_pending: self.restore_pending,
            base: &self.base,
            host_cache: cache,
            last_sync_complete: self.last_sync_complete,
            folder: self.folder,
        };
        serde_json::to_writer(&mut w, &saved)?;
        w.flush()?;
        // On the disk before it replaces the old one: a power cut leaves one whole.
        w.get_ref().sync_all()?;
        drop(w);
        fs::rename(tmp, path)
    }
}
