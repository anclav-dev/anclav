//! The transfers open in the machine (ADR 0017): each a child as the user, its
//! pipe read or written a chunk per ask. Only the transfers' lane works on
//! them. One left alone for [`IDLE`] is ended when the next ask comes; at most
//! [`TRANSFERS_MAX`] are open. While one is open the machine is in use.

use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anclav_domain::{Bytes, CHUNK_BYTES, FileAnswer, FileRefusal, TRANSFERS_MAX};
use anyhow::{Context, Result, bail};

use crate::activity::{Activity, Work};
use crate::files::Refused;
use crate::files_stream::FRAME_HEADER;
use crate::pipe;
use crate::work::{Deadline, kill_group, wait_by};

/// A transfer nobody asked about for this long is over.
const IDLE: Duration = Duration::from_secs(60);
/// The longest line an upload's child says.
const LINE_MAX: usize = 4096;
/// `tar` says some files changed while it read them: the archive is whole.
const TAR_CHANGED: i32 = 1;

struct Transfer {
    child: Option<Child>,
    pipes: Pipes,
    touched: Instant,
    _in_use: Work,
}

enum Pipes {
    /// `tar`: a folder.
    Out { stdout: ChildStdout, tar: bool },
    In {
        stdin: Option<ChildStdin>,
        stdout: ChildStdout,
    },
}

impl Drop for Transfer {
    /// Ends the child and everything it started (`tar`), unless it ended.
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            kill_group(child.id());
            let _ = child.wait();
        }
    }
}

#[derive(Default)]
pub struct Transfers {
    next: u64,
    open: HashMap<u64, Transfer>,
}

impl Transfers {
    /// Ends the transfers left alone.
    pub fn sweep(&mut self) {
        self.open.retain(|_, t| t.touched.elapsed() < IDLE);
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    fn add(&mut self, child: Child, pipes: Pipes, activity: &Arc<Activity>) -> u64 {
        self.next += 1;
        let transfer = Transfer {
            child: Some(child),
            pipes,
            touched: Instant::now(),
            _in_use: activity.work(),
        };
        self.open.insert(self.next, transfer);
        self.next
    }

    fn room(&self) -> Result<()> {
        if self.open.len() >= TRANSFERS_MAX {
            return Err(Refused(FileRefusal::Busy).into());
        }
        Ok(())
    }

    fn get(&mut self, id: u64) -> Result<&mut Transfer> {
        let t = self.open.get_mut(&id).ok_or(Refused(FileRefusal::NoTransfer))?;
        t.touched = Instant::now();
        Ok(t)
    }

    /// Starts `cmd` (it writes the download to stdout); `size` as stated, none
    /// for a folder.
    pub fn download(
        &mut self,
        mut cmd: Command,
        size: Option<u64>,
        activity: &Arc<Activity>,
    ) -> Result<FileAnswer> {
        self.room()?;
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .context("start the download")?;
        let stdout = child.stdout.take().context("the download's pipe")?;
        pipe::nonblocking(&stdout)?;
        let tar = size.is_none();
        let transfer = self.add(child, Pipes::Out { stdout, tar }, activity);
        Ok(FileAnswer::Opened { transfer, size })
    }

    /// Starts `cmd` (it takes the upload's frames) and waits for it to say it
    /// could start.
    pub fn upload(
        &mut self,
        mut cmd: Command,
        activity: &Arc<Activity>,
        deadline: &Deadline,
    ) -> Result<FileAnswer> {
        self.room()?;
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .context("start the upload")?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            bail!("the upload's pipes");
        };
        pipe::nonblocking(&stdin)?;
        pipe::nonblocking(&stdout)?;
        let stdin = Some(stdin);
        let transfer = self.add(child, Pipes::In { stdin, stdout }, activity);
        match self.said(transfer, deadline) {
            Ok(()) => Ok(FileAnswer::Opened { transfer, size: None }),
            Err(e) => {
                self.open.remove(&transfer);
                Err(e)
            }
        }
    }

    /// What an upload's child said: done, or refused.
    fn said(&mut self, id: u64, deadline: &Deadline) -> Result<()> {
        let Pipes::In { stdout, .. } = &mut self.get(id)?.pipes else {
            return Err(Refused(FileRefusal::NoTransfer).into());
        };
        let line = pipe::read_line(stdout, LINE_MAX, deadline).context("hear the upload")?;
        let said: Result<FileAnswer, FileRefusal> =
            serde_json::from_slice(&line).context("read the upload")?;
        said.map(drop).map_err(|r| Refused(r).into())
    }

    /// A download's next chunk; at its end the child is gone and the transfer over.
    pub fn read(&mut self, id: u64, deadline: &Deadline) -> Result<FileAnswer> {
        let t = self.get(id)?;
        let Pipes::Out { stdout, tar } = &mut t.pipes else {
            return Err(Refused(FileRefusal::NoTransfer).into());
        };
        let (bytes, end) = pipe::read_chunk(stdout, CHUNK_BYTES, deadline).context("read the download")?;
        if end {
            let tar = *tar;
            let child = t.child.take().context("the download's child")?;
            self.open.remove(&id);
            let status = wait_by(child, deadline)?;
            let whole = status.success() || (tar && status.code() == Some(TAR_CHANGED));
            if !whole {
                bail!("the download's child failed");
            }
        }
        Ok(FileAnswer::Chunk {
            bytes: Bytes(bytes),
            end,
        })
    }

    pub fn write(&mut self, id: u64, bytes: &[u8], deadline: &Deadline) -> Result<FileAnswer> {
        self.frame_or_close(id, bytes, deadline)?;
        Ok(FileAnswer::Done)
    }

    /// The upload is complete: its child names the file and says how it went.
    pub fn finish(&mut self, id: u64, deadline: &Deadline) -> Result<FileAnswer> {
        self.frame_or_close(id, &[], deadline)?;
        if let Pipes::In { stdin, .. } = &mut self.get(id)?.pipes {
            stdin.take();
        }
        let said = self.said(id, deadline);
        let child = self.get(id)?.child.take().context("the upload's child")?;
        self.open.remove(&id);
        wait_by(child, deadline)?;
        said.map(|()| FileAnswer::Done)
    }

    pub fn cancel(&mut self, id: u64) -> FileAnswer {
        self.open.remove(&id);
        FileAnswer::Done
    }

    fn frame_or_close(&mut self, id: u64, bytes: &[u8], deadline: &Deadline) -> Result<()> {
        match self.frame(id, bytes, deadline) {
            Ok(()) => Ok(()),
            Err(frame_err) => {
                if frame_err.is::<Refused>() {
                    return Err(frame_err);
                }
                if let Ok(t) = self.get(id)
                    && let Pipes::In { stdin, .. } = &mut t.pipes
                {
                    stdin.take();
                }
                let err = match self.said(id, deadline) {
                    Err(said_err) if said_err.is::<Refused>() => said_err,
                    _ => frame_err,
                };
                self.open.remove(&id);
                Err(err)
            }
        }
    }

    fn frame(&mut self, id: u64, bytes: &[u8], deadline: &Deadline) -> Result<()> {
        let Pipes::In {
            stdin: Some(stdin), ..
        } = &mut self.get(id)?.pipes
        else {
            return Err(Refused(FileRefusal::NoTransfer).into());
        };
        let len = u32::try_from(bytes.len()).context("a chunk's length")?;
        let mut framed = Vec::with_capacity(FRAME_HEADER + bytes.len());
        framed.extend_from_slice(&len.to_le_bytes());
        framed.extend_from_slice(bytes);
        pipe::write_all(stdin, &framed, deadline).context("write the upload")
    }
}
