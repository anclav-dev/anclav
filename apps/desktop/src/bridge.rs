//! The page's byte streams to something on this computer: a terminal's shell (ssh
//! in a pseudo-terminal) and a browser's screen (the machine's `view.sock`). What
//! the peer sends is pumped to the page on a thread of its own ([`pump`], raw
//! bytes over a channel, [`send_bytes`]); what the page sends is written by
//! another thread, fed through a short queue. A peer that stops reading holds up its own stream only, never
//! the window, another stream, or the list of streams.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use portable_pty::PtySize;
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody, IpcResponse};

use crate::error::{Code, CommandError, CommandResult};

/// What may wait for a peer that is not reading: a terminal's page sends its next
/// keys only once these are queued, so this is a few writes at most.
const QUEUED: usize = 16;

/// What goes to a peer, in order.
#[derive(Debug)]
pub enum Input {
    Bytes(Vec<u8>),
    /// A terminal's new size.
    Size(PtySize),
}

/// Applies a new size to a pseudo-terminal.
pub type Resize = Box<dyn FnMut(PtySize) + Send>;
/// Ends the peer (kills the shell, shuts the socket).
pub type End = Box<dyn FnMut() + Send>;

/// What a full queue means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhenFull {
    /// The page waits (keys typed into a shell that is busy).
    Wait,
    /// The stream is closed: a peer that stopped reading (a screen whose display
    /// server hangs) must not keep the page's input piling up.
    Close,
}

struct Stream {
    owner: String,
    input: Option<SyncSender<Input>>,
    end: End,
    full: WhenFull,
}

/// The open streams of one kind, by key.
pub struct Bridges {
    next: AtomicU64,
    streams: Mutex<HashMap<u64, Stream>>,
    /// What the page hears when it writes to a stream that is gone.
    ended: Code,
}

impl std::fmt::Debug for Bridges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bridges").finish_non_exhaustive()
    }
}

impl Bridges {
    pub fn new(ended: Code) -> Self {
        Self {
            next: AtomicU64::new(0),
            streams: Mutex::default(),
            ended,
        }
    }

    fn ended(&self) -> CommandError {
        CommandError::new(self.ended)
    }

    fn streams(&self) -> MutexGuard<'_, HashMap<u64, Stream>> {
        self.streams.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps a stream of `owner` (a profile): the page's input is written to
    /// `writer` by a thread of its own until the stream ends or is closed.
    /// Returns its key.
    pub fn add(
        &self,
        owner: &str,
        mut writer: Box<dyn Write + Send>,
        mut resize: Option<Resize>,
        end: End,
        full: WhenFull,
    ) -> CommandResult<u64> {
        let (input, queue) = sync_channel::<Input>(QUEUED);
        std::thread::Builder::new()
            .name("stream-input".into())
            .spawn(move || {
                for next in queue {
                    match next {
                        Input::Bytes(bytes) => {
                            if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                                break;
                            }
                        }
                        Input::Size(size) => {
                            if let Some(r) = resize.as_mut() {
                                r(size);
                            }
                        }
                    }
                }
            })
            .map_err(CommandError::failed)?;
        let key = self.next.fetch_add(1, Ordering::Relaxed);
        let stream = Stream {
            owner: owner.to_owned(),
            input: Some(input),
            end,
            full,
        };
        self.streams().insert(key, stream);
        Ok(key)
    }

    /// Tracks an externally-driven stream (e.g. a loopback `WebSocket` VNC bridge)
    /// under `owner` so `close_owned`, `close_owned_prefix`, and `close_all` end it
    /// synchronously without spawning an unused input thread.
    pub fn track(&self, owner: &str, end: End) -> u64 {
        let key = self.next.fetch_add(1, Ordering::Relaxed);
        let stream = Stream {
            owner: owner.to_owned(),
            input: None,
            end,
            full: WhenFull::Close,
        };
        self.streams().insert(key, stream);
        key
    }

    /// Queues `input` for the stream. A full queue waits, holding nothing else
    /// up, or closes the stream, as it was added.
    pub fn send(&self, key: u64, input: Input) -> CommandResult<()> {
        let (queue, full) = self
            .streams()
            .get(&key)
            .and_then(|s| s.input.clone().map(|q| (q, s.full)))
            .ok_or_else(|| self.ended())?;
        match full {
            WhenFull::Wait => queue.send(input).map_err(|_| self.ended()),
            WhenFull::Close => match queue.try_send(input) {
                Ok(()) => Ok(()),
                Err(TrySendError::Full(_)) => {
                    self.close(key);
                    Err(self.ended())
                }
                Err(TrySendError::Disconnected(_)) => Err(self.ended()),
            },
        }
    }

    /// [`Bridges::send`] to a stream of `owner` only: a page reaches the streams
    /// of its own profile, never another's by guessing a key.
    pub fn send_as(&self, owner: &str, key: u64, input: Input) -> CommandResult<()> {
        if !self.owns(owner, key) {
            return Err(self.ended());
        }
        self.send(key, input)
    }

    /// [`Bridges::close`] for a stream of `owner` only.
    pub fn close_as(&self, owner: &str, key: u64) {
        if self.owns(owner, key) {
            self.close(key);
        }
    }

    fn owns(&self, owner: &str, key: u64) -> bool {
        self.streams().get(&key).is_some_and(|s| s.owner == owner)
    }

    /// Returns the owner (profile id) of `key`, if the stream is still open.
    pub fn owner(&self, key: u64) -> Option<String> {
        self.streams().get(&key).map(|s| s.owner.clone())
    }

    /// Ends every stream of `owner` (the page that showed them is gone).
    pub fn close_owned(&self, owner: &str) {
        let mine: Vec<Stream> = {
            let mut all = self.streams();
            let keys: Vec<u64> = all
                .iter()
                .filter(|(_, s)| s.owner == owner)
                .map(|(k, _)| *k)
                .collect();
            keys.into_iter().filter_map(|k| all.remove(&k)).collect()
        };
        for mut s in mine {
            (s.end)();
        }
    }

    /// Ends every stream whose owner starts with `prefix` (e.g. every view opened
    /// by the main window when it reloads).
    pub fn close_owned_prefix(&self, prefix: &str) {
        let mine: Vec<Stream> = {
            let mut all = self.streams();
            let keys: Vec<u64> = all
                .iter()
                .filter(|(_, s)| s.owner.starts_with(prefix))
                .map(|(k, _)| *k)
                .collect();
            keys.into_iter().filter_map(|k| all.remove(&k)).collect()
        };
        for mut s in mine {
            (s.end)();
        }
    }

    /// Ends the stream; its input thread stops with the queue.
    pub fn close(&self, key: u64) {
        let stream = self.streams().remove(&key);
        if let Some(mut s) = stream {
            (s.end)();
        }
    }

    /// Forgets a stream that ended by itself.
    pub fn forget(&self, key: u64) {
        self.streams().remove(&key);
    }

    /// Ends every stream (the app is quitting, or the page that showed them is
    /// gone); returns their owners.
    pub fn close_all(&self) -> Vec<String> {
        let all: Vec<Stream> = self.streams().drain().map(|(_, s)| s).collect();
        all.into_iter()
            .map(|mut s| {
                (s.end)();
                s.owner
            })
            .collect()
    }
}

/// Passes what `from` sends on in chunks of up to `chunk` bytes until it ends
/// or `send` says the page is gone. True when the page is gone.
pub fn pump(mut from: impl Read, chunk: usize, mut send: impl FnMut(&[u8]) -> bool) -> bool {
    let mut buf = vec![0u8; chunk];
    while let Ok(n) = from.read(&mut buf) {
        if n == 0 {
            break;
        }
        if !send(&buf[..n]) {
            return true;
        }
    }
    false
}

/// Reads a peer ahead of [`pump_merged`]'s page: this many reads at most.
const READ_AHEAD: usize = 16;

/// [`pump`] for a peer that hands its output over in small reads (a
/// pseudo-terminal gives at most 1 KiB at a time on macOS): a thread of its own
/// reads ahead, a few reads at most, and what has piled up while the page took
/// the last goes on as one message of about `chunk` bytes at most. A busy shell is then
/// a few messages per megabyte, not a thousand; a quiet one's every key echo
/// still goes at once.
pub fn pump_merged(
    from: impl Read + Send + 'static,
    chunk: usize,
    mut send: impl FnMut(&[u8]) -> bool,
) -> bool {
    let (read, reads) = sync_channel::<Vec<u8>>(READ_AHEAD);
    let reader = std::thread::Builder::new()
        .name("stream-output".into())
        .spawn(move || pump(from, chunk, |data| read.send(data.to_vec()).is_ok()));
    if reader.is_err() {
        return false;
    }
    let mut merged = Vec::with_capacity(chunk);
    while let Ok(first) = reads.recv() {
        merged.clear();
        merged.extend_from_slice(&first);
        while merged.len() < chunk {
            match reads.try_recv() {
                Ok(more) => merged.extend_from_slice(&more),
                Err(_) => break,
            }
        }
        if !send(&merged) {
            return true;
        }
    }
    false
}

/// Bytes to the page's stream as they are: an `ArrayBuffer` there, no text
/// encoding on either side. In order with the stream's events
/// ([`send_event`]). False once the page is gone.
pub fn send_bytes(events: &Channel, bytes: Vec<u8>) -> bool {
    events.send(InvokeResponseBody::Raw(bytes)).is_ok()
}

/// One of the stream's other events (its end, a move), as JSON. False once
/// the page is gone.
pub fn send_event(events: &Channel, event: impl Serialize) -> bool {
    event.body().and_then(|body| events.send(body)).is_ok()
}

/// Bytes as a `data:` address carries them: base64.
pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

#[cfg(test)]
#[path = "bridge_tests.rs"]
mod tests;
