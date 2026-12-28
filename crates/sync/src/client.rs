//! The host's end of a sync stream: hello, scans, and batches of changes sent
//! without waiting for each answer (a writer thread asks, this thread reads).

use std::io::{self, BufReader, BufWriter, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use crate::classify::Limits;
use crate::fsops::{Refusal, Root};
use crate::scan::Rules;
use crate::transfer::{Arriving, HashingWriter, Planned, receive_file, send_file};
use crate::tree::{Entry, Hash, Tree};
use crate::wire::{PROTOCOL, Reply, Request, WireError, recv, recv_content, send};

/// Bounded read/write timeout on cycle RPC streams (and the initial watch handshake)
/// so a wedged guest or dropped tunnel never stalls a sync loop indefinitely.
const CYCLE_IO_TIMEOUT: Duration = Duration::from_secs(45);

/// One change on the guest's side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// A request without content (directories, links, removals, moves, local copies).
    Plain(Request),
    /// The host's file at `path` (which must still be `source`) to the guest.
    Put {
        path: String,
        source: Entry,
        expect: Option<Entry>,
    },
    /// The guest's file at `path` (which must still be `source`) to the host.
    Get {
        path: String,
        source: Entry,
        expect: Option<Entry>,
    },
}

/// A guest file as the person looks at it: its first bytes, its whole size and hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub head: Vec<u8>,
    pub size: u64,
    pub hash: Hash,
}

/// Keeps the first `limit` bytes written and counts the rest.
struct Capped {
    seen: Vec<u8>,
    limit: usize,
    size: u64,
}

impl Write for Capped {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let room = self.limit.saturating_sub(self.seen.len());
        self.seen.extend_from_slice(&buf[..room.min(buf.len())]);
        self.size += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What is at the path afterwards, or why nothing was done.
pub type OpResult = Result<Option<Entry>, String>;

#[derive(Debug)]
pub struct Conn {
    stream: UnixStream,
    r: BufReader<UnixStream>,
    w: BufWriter<UnixStream>,
}

/// The guest's answer to a scan.
#[derive(Debug)]
pub enum GuestScan {
    /// The whole tree (the stream's first scan).
    Full {
        tree: Tree,
        errors: Vec<String>,
        unreadable: Option<bool>,
    },
    /// What changed since the previous scan.
    Changes {
        changed: Tree,
        removed: Vec<String>,
        errors: Vec<String>,
        unreadable: Option<bool>,
    },
}

impl Conn {
    /// Says hello for `project`; a `watch` stream only carries change notices.
    pub fn open(
        stream: UnixStream,
        project: &str,
        ignore: &[String],
        watch: bool,
    ) -> Result<Self, WireError> {
        stream.set_read_timeout(Some(CYCLE_IO_TIMEOUT))?;
        stream.set_write_timeout(Some(CYCLE_IO_TIMEOUT))?;
        let mut conn = Self {
            r: BufReader::new(stream.try_clone()?),
            w: BufWriter::new(stream.try_clone()?),
            stream,
        };
        let hello = Request::Hello {
            protocol: PROTOCOL,
            project: project.to_owned(),
            ignore: ignore.to_vec(),
            watch,
        };
        send(&mut conn.w, &hello)?;
        conn.w.flush()?;
        match recv(&mut conn.r)? {
            Reply::Hello { .. } => {
                if watch {
                    // Long-lived change-notice streams wait indefinitely for guest events.
                    conn.stream.set_read_timeout(None)?;
                }
                Ok(conn)
            }
            Reply::Error { message } => Err(WireError::Io(io::Error::other(message))),
            _ => Err(WireError::Unexpected),
        }
    }

    /// Asks for a scan (of `paths` only, when given); the guest scans while the host
    /// does its own.
    pub fn ask_scan(&mut self, paths: Option<Vec<String>>) -> Result<(), WireError> {
        send(&mut self.w, &Request::Scan { paths })?;
        Ok(self.w.flush()?)
    }

    /// The answer to [`Conn::ask_scan`].
    pub fn scanned(&mut self) -> Result<GuestScan, WireError> {
        match recv(&mut self.r)? {
            Reply::Tree {
                tree,
                errors,
                unreadable,
            } => Ok(GuestScan::Full {
                tree,
                errors,
                unreadable,
            }),
            Reply::TreeChanges {
                changed,
                removed,
                errors,
                unreadable,
            } => Ok(GuestScan::Changes {
                changed,
                removed,
                errors,
                unreadable,
            }),
            _ => Err(WireError::Unexpected),
        }
    }

    /// The guest's file at `path`, which must still be `source`: its first `limit`
    /// bytes, size and hash (the inner error: why it was not read).
    pub fn look_at(
        &mut self,
        path: &str,
        source: &Entry,
        limit: usize,
        max_file: u64,
    ) -> Result<Result<Seen, String>, WireError> {
        let Some(planned) = Planned::of(source) else {
            return Ok(Err(format!("{path} is not a file")));
        };
        let cap = planned.size.min(max_file);
        let req = Request::Get {
            path: path.to_owned(),
            expect: Some(source.clone()),
        };
        send(&mut self.w, &req)?;
        self.w.flush()?;
        match recv(&mut self.r)? {
            Reply::Data { .. } => {
                let mut capped = Capped {
                    seen: Vec::new(),
                    limit,
                    size: 0,
                };
                let mut hashing = HashingWriter::new(&mut capped);
                let whole = recv_content(&mut self.r, &mut hashing, cap)?;
                let hash = hashing.finish();
                if !whole {
                    return Ok(Err(format!("{path} changed while it was read")));
                }
                // The person sees the version the guest listed, or nothing.
                if source.hash() != Some(hash) {
                    return Ok(Err(format!("{path} came with other content than listed")));
                }
                Ok(Ok(Seen {
                    head: capped.seen,
                    size: capped.size,
                    hash,
                }))
            }
            Reply::Refused { reason } => Ok(Err(reason)),
            Reply::Error { message } => Err(WireError::Io(io::Error::other(message))),
            _ => Err(WireError::Unexpected),
        }
    }

    /// Reads change notices (the paths, or `None` for too many to list) until the
    /// stream ends or `changed` returns false.
    pub fn notices(mut self, mut changed: impl FnMut(Option<Vec<String>>) -> bool) {
        while let Ok(Reply::Changed { paths }) = recv::<Reply>(&mut self.r) {
            if !changed(paths) {
                return;
            }
        }
    }

    /// Runs `ops` in order; results line up with them.
    pub fn batch(
        &mut self,
        ops: &[Op],
        host: &Root,
        rules: &Rules,
        limits: &Limits,
    ) -> Result<Vec<OpResult>, WireError> {
        let Self { stream, r, w, .. } = self;
        let (tx, rx) = mpsc::channel::<Option<String>>();
        std::thread::scope(|s| {
            let writer = s.spawn(move || -> Result<(), WireError> {
                for op in ops {
                    let skipped = match op {
                        Op::Plain(req) => {
                            send(w, req)?;
                            None
                        }
                        Op::Get { path, source, .. } => {
                            let req = Request::Get {
                                path: path.clone(),
                                expect: Some(source.clone()),
                            };
                            send(w, &req)?;
                            None
                        }
                        Op::Put { path, source, expect } => {
                            put(w, host, rules, path, source, expect.as_ref())?
                        }
                    };
                    if tx.send(skipped).is_err() {
                        break;
                    }
                }
                // Sent as the buffer fills: one write per file made the guest take
                // a message, and the machine an exit, per file.
                w.flush()?;
                Ok(())
            });
            let read = read_replies(r, &rx, ops, host, rules, limits);
            if read.is_err() {
                // Unblocks the writer: the guest would stop reading once we stop.
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
            drop(rx);
            let wrote = writer.join().unwrap_or(Err(WireError::Unexpected));
            let results = read?;
            wrote?;
            Ok(results)
        })
    }
}

/// Sends one host file; `Some(reason)` when it changed since the scan (nothing sent).
fn put(
    w: &mut impl Write,
    host: &Root,
    rules: &Rules,
    path: &str,
    source: &Entry,
    expect: Option<&Entry>,
) -> Result<Option<String>, WireError> {
    let Entry::File { exec, mtime_ns, .. } = source else {
        return Ok(Some(format!("{path} is not a file")));
    };
    let (mut file, meta) = match host.open(path, Some(source)) {
        Ok(f) => f,
        Err(Refusal(reason)) => return Ok(Some(reason)),
    };
    let req = Request::Put {
        path: path.to_owned(),
        exec: *exec,
        mtime_ns: *mtime_ns,
        expect: expect.cloned(),
    };
    send(w, &req)?;
    send_file(w, &mut file, &meta, path, Some(rules))?;
    Ok(None)
}

fn has_space_for(dir: &std::path::Path, incoming: u64, min_free: u64) -> bool {
    rustix::fs::statvfs(dir).map_or(true, |v| {
        let free = v.f_bavail.saturating_mul(v.f_frsize);
        free >= min_free && free.saturating_sub(incoming) >= min_free
    })
}

fn read_replies(
    r: &mut BufReader<UnixStream>,
    sent: &mpsc::Receiver<Option<String>>,
    ops: &[Op],
    host: &Root,
    rules: &Rules,
    limits: &Limits,
) -> Result<Vec<OpResult>, WireError> {
    let mut results = Vec::with_capacity(ops.len());
    for op in ops {
        match sent.recv() {
            Ok(None) => {}
            Ok(Some(reason)) => {
                results.push(Err(reason));
                continue;
            }
            // The writer stopped; its error is the one reported.
            Err(_) => return Ok(results),
        }
        let result = match (op, recv::<Reply>(r)?) {
            (Op::Get { path, source, expect }, Reply::Data { exec, mtime_ns }) => {
                // The guest may answer with anything: only the content the plan was
                // made for (for a review, the one the person accepted) is taken.
                let Some(planned) = Planned::of(source) else {
                    recv_content(r, &mut io::sink(), 0)?;
                    results.push(Err(format!("{path} was not planned as a file")));
                    continue;
                };
                if !has_space_for(host.dir(), planned.size, limits.min_free) {
                    recv_content(r, &mut io::sink(), planned.size.min(limits.max_file))?;
                    results.push(Err("this computer's disk is nearly full".to_owned()));
                    continue;
                }
                let file = Arriving {
                    path,
                    exec,
                    mtime_ns,
                    expect: expect.as_ref(),
                    planned: Some(planned),
                };
                receive_file(host, r, &file, Some(rules), limits.max_file)?
                    .map(Some)
                    .map_err(|Refusal(reason)| reason)
            }
            (_, Reply::Done { entry }) => Ok(entry),
            (_, Reply::Refused { reason }) => Err(reason),
            (_, Reply::Error { message }) => return Err(WireError::Io(io::Error::other(message))),
            _ => return Err(WireError::Unexpected),
        };
        results.push(result);
    }
    Ok(results)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;

    fn open_pair(watch: bool) -> (Conn, mpsc::Sender<()>, std::thread::JoinHandle<()>) {
        let (client, mut server) = UnixStream::pair().unwrap();
        let (done_tx, done_rx) = mpsc::channel();
        let t = std::thread::spawn(move || {
            let mut r = BufReader::new(server.try_clone().unwrap());
            let _req: Request = recv(&mut r).unwrap();
            send(&mut server, &Reply::Hello { protocol: PROTOCOL }).unwrap();
            let _ = done_rx.recv();
        });
        let conn = Conn::open(client, "app", &[], watch).unwrap();
        (conn, done_tx, t)
    }

    #[test]
    fn cycle_stream_sets_bounded_io_timeouts_while_watch_clears_read_timeout() {
        let (cycle, cycle_done, cycle_t) = open_pair(false);
        assert_eq!(cycle.stream.read_timeout().unwrap(), Some(CYCLE_IO_TIMEOUT));
        assert_eq!(cycle.stream.write_timeout().unwrap(), Some(CYCLE_IO_TIMEOUT));
        drop(cycle_done);
        cycle_t.join().unwrap();

        let (watch, watch_done, watch_t) = open_pair(true);
        assert_eq!(watch.stream.read_timeout().unwrap(), None);
        assert_eq!(watch.stream.write_timeout().unwrap(), Some(CYCLE_IO_TIMEOUT));
        drop(watch_done);
        watch_t.join().unwrap();
    }
}
