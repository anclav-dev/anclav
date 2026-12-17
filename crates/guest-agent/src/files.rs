//! The machine's files for the host (ADR 0017). The agent never touches them
//! itself: each ask runs in a child of this binary as the profile's user
//! (`files_user`, `files_stream`) or in `tar` as the user, killed at its deadline.
//! Browsing and changes go on one lane, transfers on another; each answer goes
//! to the host when its job ends, and the journal gets the ask's kind only.

use std::fmt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use anclav_domain::{FileAnswer, FileAsk, FileRefusal, GuestPath};
use anclav_guest_protocol::{GuestMessage, send};
use anyhow::{Context, Result, bail};
use vsock::VsockStream;

use crate::activity::Activity;
use crate::as_user::AsUser;
use crate::files_stream::{IN_ARG, OUT_ARG};
use crate::files_transfer::Transfers;
use crate::files_user::FILES_ARG;
use crate::work::{Deadline, Lane, output_by};

/// A listing, a preview, a new folder, a rename, a download's start.
const BROWSE_LIMIT: Duration = Duration::from_secs(30);
/// A delete: a large folder takes a while. The host waits a little longer.
const DELETE_LIMIT: Duration = Duration::from_secs(5 * 60);
/// A chunk, read or written; an upload's start.
const CHUNK_LIMIT: Duration = Duration::from_secs(60);
/// An upload's end: its file written out and named.
const FINISH_LIMIT: Duration = Duration::from_secs(2 * 60);
const TAR: &str = "/usr/bin/tar";
/// How often transfers left alone are looked for while any is open.
const SWEEP_EVERY: Duration = Duration::from_secs(30);

/// What the machine refused, as the host hears it.
#[derive(Debug, Clone, Copy)]
pub struct Refused(pub FileRefusal);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Refused {}

pub struct Files {
    user: AsUser,
    browse: Lane,
    moves: Lane,
    transfers: Mutex<Transfers>,
    writer: Arc<Mutex<VsockStream>>,
    activity: Arc<Activity>,
    /// A thread ends transfers left alone while any is open.
    watching: AtomicBool,
}

impl Files {
    pub fn new(user: &str, writer: &Arc<Mutex<VsockStream>>, activity: &Arc<Activity>) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            user: AsUser::new(user)?,
            browse: Lane::new("files-lane")?,
            moves: Lane::new("transfer-lane")?,
            transfers: Mutex::new(Transfers::default()),
            writer: Arc::clone(writer),
            activity: Arc::clone(activity),
            watching: AtomicBool::new(false),
        }))
    }

    /// Queues `ask` on its lane; its outcome goes to the host as `request`'s answer.
    pub fn ask(self: &Arc<Self>, request: u64, ask: FileAsk) {
        let (lane, limit) = match &ask {
            FileAsk::Delete { .. } => (&self.browse, DELETE_LIMIT),
            FileAsk::Home
            | FileAsk::List { .. }
            | FileAsk::Peek { .. }
            | FileAsk::MakeFolder { .. }
            | FileAsk::Rename { .. }
            | FileAsk::Move { .. } => (&self.browse, BROWSE_LIMIT),
            FileAsk::Download { .. } | FileAsk::Cancel { .. } => (&self.moves, BROWSE_LIMIT),
            FileAsk::Upload { .. } | FileAsk::Read { .. } | FileAsk::Write { .. } => {
                (&self.moves, CHUNK_LIMIT)
            }
            FileAsk::Finish { .. } => (&self.moves, FINISH_LIMIT),
        };
        let me = Arc::clone(self);
        lane.push(ask.what(), limit, move |deadline| {
            let opens = matches!(ask, FileAsk::Download { .. } | FileAsk::Upload { .. });
            let (result, outcome) = match me.work(ask, deadline) {
                Ok(answer) => (Ok(answer), Ok(())),
                Err(e) => (Err(refusal(&e)), Err(e)),
            };
            let mut w = me.writer.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = send(&mut *w, &GuestMessage::Files { request, result });
            drop(w);
            if opens && outcome.is_ok() {
                me.watch();
            }
            outcome
        });
    }

    /// While transfers are open, ends the ones left alone on a thread of its
    /// own: a host that went away mid-transfer (the app quit) never keeps the
    /// machine in use. The thread ends with the last transfer.
    fn watch(self: &Arc<Self>) {
        if self.watching.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("transfer-watch".into())
            .spawn(move || {
                loop {
                    thread::sleep(SWEEP_EVERY);
                    let mut transfers = me.transfers();
                    transfers.sweep();
                    if transfers.is_empty() {
                        me.watching.store(false, Ordering::SeqCst);
                        return;
                    }
                }
            });
        if spawned.is_err() {
            self.watching.store(false, Ordering::SeqCst);
        }
    }

    fn work(&self, ask: FileAsk, deadline: &Deadline) -> Result<FileAnswer> {
        deadline.left()?;
        match ask {
            FileAsk::Home => {
                let home = self.user.home().to_str().context("the home's name")?;
                Ok(FileAnswer::Home {
                    path: GuestPath::try_from(home)?,
                })
            }
            FileAsk::Download { path } => {
                let FileAnswer::Opened { size, .. } =
                    self.as_user(&FileAsk::Download { path: path.clone() }, deadline)?
                else {
                    bail!("the files child answered another ask");
                };
                let cmd = match size {
                    Some(_) => self.child([OUT_ARG, path.as_str()]),
                    None => self.tar(&path)?,
                };
                let mut transfers = self.transfers();
                transfers.sweep();
                transfers.download(cmd, size, &self.activity)
            }
            FileAsk::Upload {
                folder,
                name,
                overwrite,
            } => {
                let overwrite = if overwrite { "1" } else { "0" };
                let cmd = self.child([IN_ARG, folder.as_str(), name.as_str(), overwrite]);
                let mut transfers = self.transfers();
                transfers.sweep();
                transfers.upload(cmd, &self.activity, deadline)
            }
            FileAsk::Read { transfer } => self.transfers().read(transfer, deadline),
            FileAsk::Write { transfer, bytes } => self.transfers().write(transfer, &bytes.0, deadline),
            FileAsk::Finish { transfer } => self.transfers().finish(transfer, deadline),
            FileAsk::Cancel { transfer } => Ok(self.transfers().cancel(transfer)),
            FileAsk::Delete { ref path }
            | FileAsk::Rename { ref path, .. }
            | FileAsk::Move { ref path, .. } => {
                let home = self.user.home().to_str().context("the home's name")?;
                let home = GuestPath::try_from(home)?;
                if path.is_protected_root(&home) {
                    return Err(Refused(FileRefusal::Denied).into());
                }
                self.as_user(&ask, deadline)
            }
            ask => self.as_user(&ask, deadline),
        }
    }

    fn transfers(&self) -> std::sync::MutexGuard<'_, Transfers> {
        self.transfers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One ask answered by a child as the user.
    fn as_user(&self, ask: &FileAsk, deadline: &Deadline) -> Result<FileAnswer> {
        let input = serde_json::to_vec(ask)?;
        let out =
            output_by(&mut self.child([FILES_ARG]), Some(input), deadline).context("run the files child")?;
        if !out.status.success() {
            bail!("the files child failed");
        }
        let said: Result<FileAnswer, FileRefusal> =
            serde_json::from_slice(&out.stdout).context("read the files child")?;
        said.map_err(|r| Refused(r).into())
    }

    /// This binary as the user, with `args`.
    fn child<const N: usize>(&self, args: [&str; N]) -> Command {
        self.user.this(args)
    }

    /// A folder as a tar, made as the user: links stay links, files it cannot
    /// read are left out, nothing past the folder's file system.
    fn tar(&self, path: &GuestPath) -> Result<Command> {
        let (Some(parent), Some(name)) = (path.parent(), path.name()) else {
            return Err(Refused(FileRefusal::Denied).into());
        };
        let mut cmd = self.user.command(TAR.as_ref());
        cmd.args([
            "--create",
            "--file=-",
            "--ignore-failed-read",
            "--one-file-system",
        ])
        .args(["--directory", parent.as_str(), "--", name.as_str()]);
        Ok(cmd)
    }
}

/// What the host hears of a failed ask: the machine's refusal, else that it failed.
fn refusal(e: &anyhow::Error) -> FileRefusal {
    e.downcast_ref::<Refused>().map_or(FileRefusal::Failed, |r| r.0)
}
