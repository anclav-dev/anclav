//! The machine's files (ADR 0017): browsed, previewed, changed and moved to and
//! from this computer, all as the machine's user. Transfers go a chunk at a time,
//! the host asking for each: the bytes are counted here against the cap
//! whatever size the guest stated, and a transfer that does not finish is
//! cancelled in the machine and leaves nothing on either side.

use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use anclav_domain::{
    Bytes, CHUNK_BYTES, EntryName, FileAnswer, FileAsk, FileRefusal, GuestPath, Listing,
    METADATA_STRIP_MAX_BYTES, ProfileId, StripOutcome, TRANSFER_MAX, strip_file_metadata,
    supports_metadata_strip,
};

use crate::error::{AdapterError, AppError, StepExt};
use crate::harnesses::require_running;
use crate::ports::{HostFiles, MachineRuntime};

/// A download that brings less than [`STALL_BYTES`] in [`STALL_WINDOW`] ends: a
/// guest answering a byte at a time would keep it (and the CLI, which has no
/// cancel) going for weeks within every size limit.
const STALL_BYTES: u64 = 64 * 1024;
const STALL_WINDOW: Duration = Duration::from_secs(30);

/// How far a transfer is: bytes moved, of `total` when known (as stated).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Debug)]
pub struct FileService<'a, R, H> {
    pub runtime: &'a R,
    pub host: &'a H,
}

impl<R: MachineRuntime, H: HostFiles> FileService<'_, R, H> {
    pub fn home(&self, id: &ProfileId) -> Result<GuestPath, AppError> {
        require_running(self.runtime, id)?;
        match self.ask(id, FileAsk::Home)? {
            FileAnswer::Home { path } => Ok(path),
            _ => Err(unexpected()),
        }
    }

    pub fn list(&self, id: &ProfileId, path: GuestPath) -> Result<Listing, AppError> {
        require_running(self.runtime, id)?;
        match self.ask(id, FileAsk::List { path })? {
            FileAnswer::Listing { listing } => Ok(listing),
            _ => Err(unexpected()),
        }
    }

    /// Up to a chunk of a file from `offset`, and the file's size.
    pub fn peek(&self, id: &ProfileId, path: GuestPath, offset: u64) -> Result<(Vec<u8>, u64), AppError> {
        match self.ask(id, FileAsk::Peek { path, offset })? {
            FileAnswer::Peeked { bytes, size } if bytes.0.len() <= CHUNK_BYTES => Ok((bytes.0, size)),
            _ => Err(unexpected()),
        }
    }

    pub fn make_folder(&self, id: &ProfileId, path: GuestPath) -> Result<(), AppError> {
        self.done(id, FileAsk::MakeFolder { path })
    }

    /// Copies a file (or a folder, as a tar) of the machine to `to`, a place the
    /// person chose. `go_on` hears the progress before each chunk; false
    /// cancels: `None` then, and nothing is left.
    pub fn download(
        &self,
        id: &ProfileId,
        path: GuestPath,
        to: &Path,
        go_on: &dyn Fn(Progress) -> bool,
    ) -> Result<Option<u64>, AppError> {
        self.download_paced(id, path, to, go_on, STALL_WINDOW)
    }

    /// [`Self::download`], ended when less than [`STALL_BYTES`] come in `window`.
    fn download_paced(
        &self,
        id: &ProfileId,
        path: GuestPath,
        to: &Path,
        go_on: &dyn Fn(Progress) -> bool,
        window: Duration,
    ) -> Result<Option<u64>, AppError> {
        require_running(self.runtime, id)?;
        let FileAnswer::Opened { transfer, size } = self.ask(id, FileAsk::Download { path })? else {
            return Err(unexpected());
        };
        let open = Open::new(self, id, transfer);
        let mut file = self.host.create(to).step("create the downloaded file")?;
        let total = size.map(|s| s.min(TRANSFER_MAX));
        let mut done = 0u64;
        let (mut window_at, mut window_done) = (Instant::now(), 0u64);
        loop {
            if window_at.elapsed() >= window {
                if done - window_done < STALL_BYTES {
                    return Err(unexpected());
                }
                (window_at, window_done) = (Instant::now(), done);
            }
            if !go_on(Progress { done, total }) {
                return Ok(None);
            }
            let FileAnswer::Chunk { bytes, end } = self.ask(id, FileAsk::Read { transfer })? else {
                return Err(unexpected());
            };
            // A chunk that brings nothing and does not end the file would keep the
            // transfer going forever: only the last chunk may be empty.
            if bytes.0.is_empty() && !end {
                return Err(unexpected());
            }
            done += bytes.0.len() as u64;
            if done > TRANSFER_MAX || bytes.0.len() > CHUNK_BYTES {
                return Err(FileRefusal::TooLarge.into());
            }
            file.write(&bytes.0).step("write the downloaded file")?;
            if end {
                open.finished();
                file.keep().step("keep the downloaded file")?;
                go_on(Progress {
                    done,
                    total: Some(done),
                });
                return Ok(Some(done));
            }
        }
    }

    /// Copies `from`, a file of this computer, into `folder` of the machine as
    /// `name`; an existing entry is replaced only with `overwrite`. `go_on` as
    /// for a download.
    #[allow(
        clippy::too_many_arguments,
        reason = "the machine, both ends, the overwrite and the progress"
    )]
    pub fn upload(
        &self,
        id: &ProfileId,
        from: &Path,
        folder: GuestPath,
        name: EntryName,
        overwrite: bool,
        go_on: &dyn Fn(Progress) -> bool,
    ) -> Result<Option<u64>, AppError> {
        self.upload_with_strip(id, from, folder, name, overwrite, false, go_on)
    }

    /// Copies `from`, a file of this computer, into `folder` of the machine as
    /// `name`; an existing entry is replaced only with `overwrite`. When
    /// `strip_metadata` is true and the file is a supported format within
    /// [`METADATA_STRIP_MAX_BYTES`], scrubs identity metadata in memory without
    /// modifying `from` on this computer.
    #[allow(
        clippy::too_many_arguments,
        reason = "the machine, both ends, overwrite, metadata policy, and progress"
    )]
    pub fn upload_with_strip(
        &self,
        id: &ProfileId,
        from: &Path,
        folder: GuestPath,
        name: EntryName,
        overwrite: bool,
        strip_metadata: bool,
        go_on: &dyn Fn(Progress) -> bool,
    ) -> Result<Option<u64>, AppError> {
        require_running(self.runtime, id)?;
        let (size, mut reader) = self.host.open(from).step("open the file to upload")?;
        if strip_metadata
            && let Some(filename) = strip_filename(from, name.as_str())
            && u64::try_from(METADATA_STRIP_MAX_BYTES).is_ok_and(|cap| size <= cap)
        {
            let cap = METADATA_STRIP_MAX_BYTES as u64;
            let mut raw = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
            reader
                .by_ref()
                .take(cap + 1)
                .read_to_end(&mut raw)
                .map_err(AdapterError::from)
                .step("read the file to upload")?;
            if raw.len() <= METADATA_STRIP_MAX_BYTES {
                let bytes = match strip_file_metadata(filename, &raw) {
                    StripOutcome::Stripped { bytes, .. } => bytes,
                    StripOutcome::Unchanged => raw,
                };
                let mut cursor = std::io::Cursor::new(bytes.as_slice());
                return self.upload_stream(
                    id,
                    bytes.len() as u64,
                    &mut cursor,
                    folder,
                    name,
                    overwrite,
                    go_on,
                );
            }
            let total = size.max(raw.len() as u64);
            let mut chained = std::io::Cursor::new(raw).chain(reader);
            return self.upload_stream(id, total, &mut chained, folder, name, overwrite, go_on);
        }
        self.upload_stream(id, size, &mut *reader, folder, name, overwrite, go_on)
    }

    /// Uploads in-memory bytes (for example, a metadata-scrubbed copy) into
    /// `folder` of the machine as `name`.
    #[allow(
        clippy::too_many_arguments,
        reason = "the machine, the bytes, the target, the overwrite and the progress"
    )]
    pub fn upload_bytes(
        &self,
        id: &ProfileId,
        bytes: &[u8],
        folder: GuestPath,
        name: EntryName,
        overwrite: bool,
        go_on: &dyn Fn(Progress) -> bool,
    ) -> Result<Option<u64>, AppError> {
        require_running(self.runtime, id)?;
        let mut cursor = std::io::Cursor::new(bytes);
        self.upload_stream(
            id,
            bytes.len() as u64,
            &mut cursor,
            folder,
            name,
            overwrite,
            go_on,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "shared streaming loop for host files and in-memory bytes"
    )]
    fn upload_stream(
        &self,
        id: &ProfileId,
        size: u64,
        reader: &mut dyn Read,
        folder: GuestPath,
        name: EntryName,
        overwrite: bool,
        go_on: &dyn Fn(Progress) -> bool,
    ) -> Result<Option<u64>, AppError> {
        if size > TRANSFER_MAX {
            return Err(FileRefusal::TooLarge.into());
        }
        let ask = FileAsk::Upload {
            folder,
            name,
            overwrite,
        };
        let FileAnswer::Opened { transfer, .. } = self.ask(id, ask)? else {
            return Err(unexpected());
        };
        let open = Open::new(self, id, transfer);
        let total = Some(size);
        let mut done = 0u64;
        loop {
            if !go_on(Progress { done, total }) {
                return Ok(None);
            }
            let bytes = chunk(reader)
                .map_err(AdapterError::from)
                .step("read the file to upload")?;
            if bytes.is_empty() {
                break;
            }
            done += bytes.len() as u64;
            if done > TRANSFER_MAX {
                return Err(FileRefusal::TooLarge.into());
            }
            self.expect_done(
                id,
                FileAsk::Write {
                    transfer,
                    bytes: Bytes(bytes),
                },
            )?;
        }
        self.expect_done(id, FileAsk::Finish { transfer })?;
        open.finished();
        go_on(Progress {
            done,
            total: Some(done),
        });
        Ok(Some(done))
    }

    fn done(&self, id: &ProfileId, ask: FileAsk) -> Result<(), AppError> {
        require_running(self.runtime, id)?;
        self.expect_done(id, ask)
    }

    fn expect_done(&self, id: &ProfileId, ask: FileAsk) -> Result<(), AppError> {
        match self.ask(id, ask)? {
            FileAnswer::Done => Ok(()),
            _ => Err(unexpected()),
        }
    }

    fn ask(&self, id: &ProfileId, ask: FileAsk) -> Result<FileAnswer, AppError> {
        let step = ask.what();
        Ok(self.runtime.files(id, ask).step(step)??)
    }
}

/// Picks the filename whose extension determines metadata stripping: prefers the
/// uploaded target name, falling back to the source path's file name when renamed.
fn strip_filename<'a>(from: &'a Path, dest_name: &'a str) -> Option<&'a str> {
    if supports_metadata_strip(dest_name) {
        Some(dest_name)
    } else {
        from.file_name()
            .and_then(|n| n.to_str())
            .filter(|n| supports_metadata_strip(n))
    }
}

/// An answer of another ask's kind: the guest is not to be trusted with it.
fn unexpected() -> AppError {
    FileRefusal::Failed.into()
}

/// Up to a chunk of `reader`: short only at its end.
fn chunk(reader: &mut dyn Read) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(CHUNK_BYTES);
    reader.take(CHUNK_BYTES as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// A transfer open in the machine: cancelled there unless it finished.
struct Open<'s, 'a, R: MachineRuntime, H: HostFiles> {
    files: &'s FileService<'a, R, H>,
    id: &'s ProfileId,
    transfer: Option<u64>,
}

impl<'s, 'a, R: MachineRuntime, H: HostFiles> Open<'s, 'a, R, H> {
    fn new(files: &'s FileService<'a, R, H>, id: &'s ProfileId, transfer: u64) -> Self {
        Self {
            files,
            id,
            transfer: Some(transfer),
        }
    }

    fn finished(mut self) {
        self.transfer = None;
    }
}

impl<R: MachineRuntime, H: HostFiles> Drop for Open<'_, '_, R, H> {
    fn drop(&mut self) {
        if let Some(transfer) = self.transfer {
            // Ended in the machine either way: it ends transfers left alone.
            let _ = self.files.runtime.files(self.id, FileAsk::Cancel { transfer });
        }
    }
}

#[path = "files_change.rs"]
mod change;

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
