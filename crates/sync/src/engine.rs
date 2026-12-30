//! One project on the host: a cycle reads what changed on each side (only the paths
//! the watchers named, or everything at the start), merges those against the base
//! and carries the plan out ([`crate::exec`]).

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::classify::{Folds, Limits, Marks, Sides, classify, total};
use crate::client::Conn;
use crate::exec::{CycleTrack, by_hash};
use crate::fsops::Root;
use crate::gitpolicy::{EntryKind, GitKind};
use crate::ignore::Ignore;
use crate::merge::{self, Action, Side};
use crate::recovery::Recovery;
use crate::retry::Retries;
use crate::scan::{Rules, Scanner};
use crate::state::State;
pub use crate::status::{Changes, Status, Stop, ToReview};
use crate::tree::{Entry, Hash, Tree, remove_under};
use crate::wire::WireError;

/// How often a cycle looks for a project folder that went.
const FOLDER_RECHECK: Duration = Duration::from_secs(2);
/// How often a changed base is written at most while cycles run. The state is the
/// whole base and hash cache (megabytes for a large project) and only a cache: one
/// that is behind after a crash costs rehashing and comparisons, never a copy, so
/// it is written rarely while an agent works, and always when the sync ends.
const SAVE_EVERY: Duration = Duration::from_secs(5 * 60);

/// A project as the host's engine sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The folder's name under the guest user's `~/work`.
    pub name: String,
    pub host_dir: PathBuf,
    /// The same folder's absolute path in the guest, for git's path files.
    pub guest_dir: String,
    pub ignore: Vec<String>,
    /// A file whose content contains one of these stays on the host (the host's
    /// home and user, a private key's header).
    pub markers: Vec<String>,
    /// Its folder is private: the project's recovery folder
    /// ([`Project::recovery_dir`]) is made beside it.
    pub state_file: PathBuf,
    /// Changes when the project is removed and added again.
    pub binding: String,
    pub limits: Limits,
    /// The person's `[user]` of the repository's config goes to the guest (by
    /// default its agents commit as the guest's own identity).
    pub keep_git_identity: bool,
    /// A content-free file kept while the last sync before a stop did not
    /// finish, where it stays readable when `state_file` is not (an encrypted
    /// container closed after the stop); none: the state file says it.
    pub unsynced_marker: Option<PathBuf>,
}

impl Project {
    /// Where the files the guest's changes remove or replace on the Mac are kept
    /// ([`crate::recovery`]): beside the project's sync state, never in its folder.
    pub fn recovery_dir(&self) -> PathBuf {
        self.state_file
            .with_file_name(format!("{}{}", crate::recovery::FOLDER_PREFIX, self.name))
    }
}

/// What one cycle did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cycle {
    pub changes: usize,
    /// Changes not made because a path changed meanwhile: another cycle follows.
    pub refused: usize,
    pub conflicts_settled: usize,
}

#[derive(Debug)]
pub struct Engine {
    pub(crate) project: Project,
    pub(crate) root: Root,
    pub(crate) rules: Rules,
    /// The host's tree, kept up to date.
    pub(crate) scanner: Scanner,
    /// The guest's tree as its scans and our changes left it.
    pub(crate) guest: Tree,
    pub(crate) guest_errors: BTreeSet<String>,
    pub(crate) guest_unreadable: Option<bool>,
    pub(crate) host_folds: Folds,
    pub(crate) guest_folds: Folds,
    pub(crate) marks: Marks,
    pub(crate) state: State,
    status: Status,
    /// Changes that were refused, and when to try them again.
    pub(crate) retries: Retries,
    /// What the Mac's own git config names inside the project, and its hooks.
    host_git: crate::hostgit::Watched,
    /// Guest versions of files to review that the person accepted, by content.
    pub(crate) accepted: HashMap<String, Hash>,
    pub(crate) kept: BTreeSet<String>,
    unresolved: BTreeSet<String>,
    /// The Mac's volume has less free space than the project's limit.
    pub(crate) low_space: bool,
    /// Whether both trees were read whole (a cycle before that reads everything).
    pub(crate) read: bool,
    pub(crate) dirty: bool,
    saved: Instant,
    /// Another folder at the project's path, refused or just taken for it.
    other: folder::OtherFolder,
    /// Many deletions at once on a side, waiting ([`crate::mass`]).
    pub(crate) mass: crate::mass::Guard,
    /// Git object deletions waiting for their replacements ([`crate::objects_hold`]).
    pub(crate) objects: crate::objects_hold::ObjectsHold,
}

impl Engine {
    pub fn new(project: Project) -> Self {
        let state = State::load(&project.state_file, &project.binding);
        let rules = Rules {
            rewrite: Some((
                project.host_dir.to_string_lossy().into_owned(),
                project.guest_dir.clone(),
            )),
            markers: project.markers.clone(),
            keep_git_identity: project.keep_git_identity,
        };
        let ignore = Ignore::with(&project.ignore);
        if let Some(state_dir) = project.state_file.parent() {
            crate::recovery::age_out_all(state_dir);
        }
        // What an interrupted write left on the Mac.
        crate::fsops::remove_leftovers(&project.host_dir, &ignore);
        let mut scanner = Scanner::new(project.host_dir.clone(), ignore, rules.clone());
        let mut state = state;
        // The scanner keeps the cache from now on; the state does not hold a copy.
        scanner.set_cache(std::mem::take(&mut state.host_cache));
        scanner.expect_folder(state.folder);
        Self {
            root: Root::host(
                &project.host_dir,
                Recovery::open(project.recovery_dir(), project.limits.min_free),
            ),
            rules,
            scanner,
            guest: Tree::new(),
            guest_errors: BTreeSet::new(),
            guest_unreadable: None,
            host_folds: Folds::default(),
            guest_folds: Folds::default(),
            marks: Marks::default(),
            state,
            status: Status::default(),
            retries: Retries::default(),
            host_git: crate::hostgit::Watched::default(),
            accepted: HashMap::new(),
            kept: BTreeSet::new(),
            unresolved: BTreeSet::new(),
            low_space: false,
            read: false,
            dirty: false,
            saved: Instant::now(),
            other: folder::OtherFolder::default(),
            mass: crate::mass::Guard::default(),
            objects: crate::objects_hold::ObjectsHold::default(),
            project,
        }
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// How soon a cycle is due without a watcher's notice: refused changes to
    /// try again, or a project folder that went to look for.
    pub fn next_try(&self) -> Option<Duration> {
        if matches!(self.status.error, Some(Stop::FolderGone | Stop::FolderReplaced)) {
            return Some(FOLDER_RECHECK);
        }
        let now = Instant::now();
        [self.retries.next(now), self.mass.next(now), self.objects.next()]
            .into_iter()
            .flatten()
            .min()
    }

    /// A new stream to the guest: its next scan is whole.
    pub fn reconnected(&mut self) {
        self.read = false;
    }

    /// Writes the base and the hash cache if they changed: at most every
    /// [`SAVE_EVERY`] while cycles run, and when the runner ends. A base that is
    /// behind is safe: what both sides hold the same counts as agreed, so it costs
    /// comparisons, at worst a needless conflict copy.
    pub fn save(&mut self) {
        if self.dirty
            && self
                .state
                .save_with(self.scanner.cache(), &self.project.state_file)
                .is_ok()
        {
            self.dirty = false;
        }
        self.saved = Instant::now();
    }

    /// Records whether the last sync before a stop finished.
    pub fn finished(&mut self, complete: bool) {
        self.state.last_sync_complete = Some(complete);
        self.dirty = true;
        self.save();
        if let Some(marker) = &self.project.unsynced_marker {
            let _ = if complete {
                std::fs::remove_file(marker)
            } else {
                std::fs::write(marker, b"")
            };
        }
    }

    pub fn set_error(&mut self, error: Option<Stop>) {
        self.status.error = error;
    }

    pub(crate) fn available_space(&self) -> Option<u64> {
        rustix::fs::statvfs(&self.project.host_dir)
            .ok()
            .map(|v| v.f_bavail.saturating_mul(v.f_frsize))
    }

    /// One cycle over what changed; `now_s` names conflict copies.
    pub fn cycle(
        &mut self,
        conn: &mut Conn,
        now_s: i64,
        host: Changes,
        guest: Changes,
    ) -> Result<Cycle, WireError> {
        if !self.folder_at_its_path() {
            return Ok(Cycle::default());
        }
        let only = self.read(conn, host, guest)?;
        if !self.folder_there() {
            return Ok(Cycle::default());
        }
        // A directory would displace the host file before its children arrive.
        if self.state.restore_pending {
            for (path, entry) in self.scanner.tree() {
                if !matches!(entry, Entry::Dir) && matches!(self.guest.get(path), Some(Entry::Dir)) {
                    self.status.error = Some(Stop::BothChanged { path: path.clone() });
                    return Ok(Cycle::default());
                }
            }
        }
        let only = only.filter(|_| !self.state.restore_pending);
        let (phases, agree, conflicts_settled) = self.plan(only.as_ref(), now_s);
        let changes = phases.iter().map(Vec::len).sum();
        self.status.pending = changes;
        self.status.made += u64::try_from(changes).unwrap_or(u64::MAX);
        let too_big = [self.scanner.tree(), &self.guest]
            .iter()
            .any(|t| total(t, self.project.limits.max_file) > self.project.limits.max_total);
        self.low_space = self
            .available_space()
            .is_some_and(|free| free < self.project.limits.min_free);
        let mut track = CycleTrack::default();
        if !too_big {
            let copies = (
                by_hash(self.scanner.tree(), Side::Host, &phases),
                by_hash(&self.guest, Side::Guest, &phases),
            );
            for phase in &phases {
                if !phase.is_empty() {
                    self.run_phase(conn, phase, &copies, &mut track)?;
                }
            }
            self.retry_cleared_folders(&track);
            if self
                .available_space()
                .is_some_and(|free| free < self.project.limits.min_free)
            {
                self.low_space = true;
            }
        }
        let refused = track.refused;
        for a in &agree {
            if let Action::Agree { path, entry } = a {
                match entry {
                    Some(e) => {
                        self.state.base.insert(path.clone(), e.clone());
                    }
                    None => remove_under(&mut self.state.base, path),
                }
                self.retries.succeeded(path);
                self.dirty = true;
            }
        }
        if self.saved.elapsed() >= SAVE_EVERY {
            self.save();
        }
        self.report(refused, too_big);
        // Commit the generation and its base together after a quiet pass.
        if self.state.restore_pending
            && changes == 0
            && !self.low_space
            && self.status.error.is_none()
            && !self.scanner.unreadable()
            && !self.guest_unreadable.unwrap_or(!self.guest_errors.is_empty())
            && self.status.too_large == 0
            && self.status.clashes == 0
            && self.status.review.is_empty()
        {
            self.state.restore_pending = false;
            self.dirty = true;
            self.save();
            self.state.restore_pending = self.dirty;
        }
        Ok(Cycle {
            changes,
            refused,
            conflicts_settled,
        })
    }

    /// The plan for `only` (all when `None`), as phases in the order they run:
    /// conflict renames, folders, files, refs (after the objects they name),
    /// removals, conflict copies; and what both sides already agree on.
    fn plan(
        &mut self,
        only: Option<&BTreeSet<String>>,
        now_s: i64,
    ) -> (Vec<Vec<Action>>, Vec<Action>, usize) {
        self.host_git.refresh(&self.project.host_dir);
        let (base, host_tree) = (&self.state.base, self.scanner.tree());
        let all: BTreeSet<String>;
        let paths = if let Some(o) = only {
            o
        } else {
            all = base
                .keys()
                .chain(host_tree.keys())
                .chain(self.guest.keys())
                .cloned()
                .collect();
            &all
        };
        let sides = Sides {
            base,
            host: host_tree,
            guest: &self.guest,
            host_folds: &self.host_folds,
            guest_folds: &self.guest_folds,
            host_only: &self.host_git.now.host_only,
            accepted: &self.accepted,
        };
        let (mut skip, to_guest) = classify(paths.iter(), &sides, &self.project.limits, &mut self.marks);
        skip.extend(
            self.marks
                .clash
                .iter()
                .chain(&self.marks.too_large)
                .chain(&self.marks.review)
                .cloned(),
        );
        skip.extend(self.scanner.held().iter().chain(self.scanner.errors()).cloned());
        skip.extend(self.guest_errors.iter().cloned());
        skip.extend(self.retries.waiting(Instant::now()).cloned());
        let ref_path = |p: &str| sides.kind(p, EntryKind::File) == GitKind::Ref;
        let conflicts = merge::Conflicts {
            no_copy: &ref_path,
            prefer_host: self.state.restore_pending,
        };
        let mut plan =
            merge::plan_with_conflicts(base, host_tree, &self.guest, &skip, now_s, only, conflicts);
        self.mass.hold(&mut plan.deletes, base, Instant::now());
        self.objects
            .hold(&mut plan.deletes, &plan.files, host_tree, &self.guest);
        for p in paths {
            self.unresolved.remove(p);
        }
        self.unresolved.extend(plan.unresolved.drain(..));
        let host_only: Vec<String> = to_guest
            .iter()
            .filter_map(|a| match a {
                Action::Send { path, .. } => Some(path.clone()),
                _ => None,
            })
            .collect();
        let (to_guest_dirs, to_guest_files): (Vec<Action>, Vec<Action>) =
            to_guest.into_iter().partition(|a| {
                matches!(
                    a,
                    Action::Send {
                        entry: Entry::Dir,
                        ..
                    }
                )
            });
        let (refs, files): (Vec<Action>, Vec<Action>) = plan
            .files
            .drain(..)
            .chain(to_guest_files)
            .partition(|a| matches!(a, Action::Send { path, .. } if ref_path(path)));
        let dirs: Vec<Action> = plan.dirs.drain(..).chain(to_guest_dirs).collect();
        // What only the host gives is never in the base.
        for path in host_only {
            self.state.base.remove(&path);
        }
        let settled = plan.conflicts();
        let phases = vec![plan.renames, dirs, files, refs, plan.deletes, plan.copies];
        (phases, plan.agree, settled)
    }
}

#[path = "engine_folder.rs"]
mod folder;
#[path = "engine_report.rs"]
mod report;
