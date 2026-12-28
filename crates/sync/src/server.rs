//! The guest's side of a sync stream: scans the project and changes it as the host
//! asks. It runs as the guest's user, so everything it makes is theirs, and it keeps
//! nothing of its own on disk (its hash cache lives as long as the stream).

use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use crate::fsops::{Refusal, Root, remove_leftovers};
use crate::ignore::Ignore;
use crate::scan::{Folder, Rules, Scanner};
use crate::transfer::{Arriving, HashingWriter, receive_file, send_file};
use crate::tree::{Entry, Hash, Tree};
use crate::watch::{POLL_INSTEAD, Watch};
use crate::wire::{PROTOCOL, Reply, Request, WireError, recv, send};

/// The folder that holds the projects, under the user's home.
pub const WORK_DIR: &str = "work";

/// A project's folder name: plain, visible, short.
pub fn valid_project_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Serves one stream until the host closes it.
pub fn serve(input: impl Read + Send, output: impl Write, home: &Path) -> Result<(), WireError> {
    serve_with_ready(input, output, home, |_| {})
}

/// Like [`serve`], invoking `on_project_dir` right after a non-watch project
/// directory (`<home>/work/<project>`) is created.
pub fn serve_with_ready(
    input: impl Read + Send,
    output: impl Write,
    home: &Path,
    mut on_project_dir: impl FnMut(&Path),
) -> Result<(), WireError> {
    let mut r = BufReader::new(input);
    let mut w = BufWriter::new(output);
    let Request::Hello {
        protocol,
        project,
        ignore,
        watch,
    } = recv(&mut r)?
    else {
        return fail(&mut w, "the host did not say hello");
    };
    if protocol != PROTOCOL {
        return fail(
            &mut w,
            &format!("guest speaks sync protocol {PROTOCOL}, host {protocol}"),
        );
    }
    if !valid_project_name(&project) {
        return fail(&mut w, "not a project name");
    }
    let dir = home.join(WORK_DIR).join(&project);
    fs::create_dir_all(&dir)?;
    if !watch {
        on_project_dir(&dir);
    }
    let ignore = Ignore::with(&ignore);
    if !watch {
        // What an interrupted write left (only the cycle stream writes).
        remove_leftovers(&dir, &ignore);
    }
    send(&mut w, &Reply::Hello { protocol: PROTOCOL })?;
    w.flush()?;
    if watch {
        let Ok(watch) = Watch::new(&dir, &ignore) else {
            // No watch (the system's limit is reached): a full read now and then,
            // so the sync carries on instead of ending its notices.
            return poll_instead(r, &mut w, POLL_INSTEAD);
        };
        let stopper = watch.stopper();
        std::thread::scope(|s| {
            // The host closing the stream ends the watch.
            s.spawn(move || {
                let _ = io::copy(&mut r, &mut io::sink());
                stopper.stop();
            });
            watch.run(&ignore, |paths| {
                send(&mut w, &Reply::Changed { paths }).is_ok() && w.flush().is_ok()
            });
        });
        return Ok(());
    }
    let mut side = Side {
        root: Root::new(&dir),
        scanner: Scanner::new(dir, ignore, Rules::default()),
        scanned: false,
    };
    loop {
        let req = match recv::<Request>(&mut r) {
            Err(WireError::Closed) => return Ok(()),
            other => other?,
        };
        side.handle(req, &mut r, &mut w)?;
        // Answers go out once no request waits: a burst gets them in few writes.
        if r.buffer().is_empty() {
            w.flush()?;
        }
    }
}

/// Asks the host for a full read `every` while it keeps the stream open.
fn poll_instead(mut r: impl Read + Send, w: &mut impl Write, every: Duration) -> Result<(), WireError> {
    let (closed_tx, closed) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|s| {
        s.spawn(move || {
            let _ = io::copy(&mut r, &mut io::sink());
            let _ = closed_tx.send(());
        });
        while let Err(RecvTimeoutError::Timeout) = closed.recv_timeout(every) {
            send(w, &Reply::Changed { paths: None })?;
            w.flush()?;
        }
        Ok(())
    })
}

fn fail(w: &mut impl Write, message: &str) -> Result<(), WireError> {
    send(
        w,
        &Reply::Error {
            message: message.to_owned(),
        },
    )?;
    w.flush()?;
    Ok(())
}

struct Side {
    root: Root,
    scanner: Scanner,
    /// The host has the whole tree; later scans send only what changed.
    scanned: bool,
}

fn done(result: Result<Option<Entry>, Refusal>) -> Reply {
    match result {
        Ok(entry) => Reply::Done { entry },
        Err(Refusal(reason)) => Reply::Refused { reason },
    }
}

impl Side {
    /// The host learns this side's own changes from the answers: the scanner records
    /// them, so the next scan does not report them again.
    fn remember(&mut self, path: &str, entry: Option<&Entry>) {
        self.scanner.record(path, entry);
    }

    fn scan(&mut self, paths: Option<&[String]>) -> Reply {
        // Another folder at the project's path inside the machine (cloned again,
        // moved away and made anew) is the project now: the host gets it whole.
        if self.scanner.look() == Folder::Other {
            self.scanner.expect_folder(None);
            self.scanned = false;
        }
        let changed = match paths {
            Some(p) if self.scanned => self.scanner.rescan(p),
            _ => self.scanner.scan(),
        };
        let unreadable = Some(self.scanner.unreadable());
        let errors: Vec<String> = self.scanner.errors().iter().cloned().collect();
        if !self.scanned {
            self.scanned = true;
            return Reply::Tree {
                tree: self.scanner.tree().clone(),
                errors,
                unreadable,
            };
        }
        let tree = self.scanner.tree();
        let mut entries = Tree::new();
        let mut removed = Vec::new();
        for p in changed {
            match tree.get(&p) {
                Some(e) => {
                    entries.insert(p, e.clone());
                }
                None => removed.push(p),
            }
        }
        Reply::TreeChanges {
            changed: entries,
            removed,
            errors,
            unreadable,
        }
    }

    fn handle(&mut self, req: Request, r: &mut impl Read, w: &mut impl Write) -> Result<(), WireError> {
        let reply = match req {
            Request::Hello { .. } => Reply::Refused {
                reason: "hello was said already".into(),
            },
            Request::Scan { paths } => self.scan(paths.as_deref()),
            Request::Get { path, expect } => return self.get(&path, expect.as_ref(), w),
            Request::Put {
                path,
                exec,
                mtime_ns,
                expect,
            } => {
                let file = Arriving {
                    path: &path,
                    exec,
                    mtime_ns,
                    expect: expect.as_ref(),
                    planned: None,
                };
                let result = receive_file(&self.root, r, &file, None, u64::MAX)?;
                if let Ok(e) = &result {
                    self.remember(&path, Some(e));
                }
                done(result.map(Some))
            }
            Request::Copy {
                from,
                hash,
                path,
                exec,
                mtime_ns,
                expect,
            } => {
                let result = self.copy(&from, hash, &path, exec, mtime_ns, expect.as_ref());
                if let Ok(e) = &result {
                    self.remember(&path, Some(e));
                }
                done(result.map(Some))
            }
            Request::Mkdir { path, expect } => {
                let result = self.root.mkdir(&path, expect.as_ref());
                if let Ok(e) = &result {
                    self.remember(&path, Some(e));
                }
                done(result.map(Some))
            }
            Request::Symlink { path, target, expect } => {
                let result = self.root.symlink(&path, &target, expect.as_ref());
                if let Ok(e) = &result {
                    self.remember(&path, Some(e));
                }
                done(result.map(Some))
            }
            Request::Remove { path, expect } => match expect {
                Some(e) => {
                    let result = self.root.remove(&path, &e);
                    if result.is_ok() {
                        self.remember(&path, None);
                    }
                    done(result.map(|()| None))
                }
                None => Reply::Done { entry: None },
            },
            Request::Rename { from, to, expect } => match expect {
                Some(e) => {
                    let result = self.root.rename(&from, &to, &e);
                    if result.is_ok() {
                        self.remember(&from, None);
                        self.remember(&to, Some(&e));
                    }
                    done(result.map(|()| None))
                }
                None => Reply::Refused {
                    reason: "nothing to move aside".into(),
                },
            },
        };
        send(w, &reply)
    }

    fn get(&mut self, path: &str, expect: Option<&Entry>, w: &mut impl Write) -> Result<(), WireError> {
        match self.root.open(path, expect) {
            Ok((mut f, meta)) => {
                let exec = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0;
                send(
                    w,
                    &Reply::Data {
                        exec,
                        mtime_ns: crate::scan::mtime_ns(&meta),
                    },
                )?;
                send_file(w, &mut f, &meta, path, None)?;
                Ok(())
            }
            Err(Refusal(reason)) => send(w, &Reply::Refused { reason }),
        }
    }

    fn copy(
        &self,
        from: &str,
        hash: Hash,
        path: &str,
        exec: bool,
        mtime_ns: i64,
        expect: Option<&Entry>,
    ) -> Result<Entry, Refusal> {
        let (mut src, _) = self.root.open(from, None)?;
        self.root.write_file(path, exec, mtime_ns, expect, |f| {
            let mut hashing = HashingWriter::new(f);
            io::copy(&mut src, &mut hashing)?;
            let got = hashing.finish();
            Ok((got, got == hash))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixStream;

    use super::*;

    #[test]
    fn without_a_watch_the_guest_asks_for_full_reads_until_the_host_closes() {
        let (host, guest) = UnixStream::pair().unwrap();
        let reader = guest.try_clone().unwrap();
        let polling = std::thread::spawn(move || {
            let mut out = guest;
            poll_instead(reader, &mut out, Duration::from_millis(20))
        });
        let mut from_guest = BufReader::new(host.try_clone().unwrap());
        for _ in 0..3 {
            let reply: Reply = recv(&mut from_guest).unwrap();
            assert_eq!(reply, Reply::Changed { paths: None });
        }
        host.shutdown(std::net::Shutdown::Write).unwrap();
        polling.join().unwrap().unwrap();
    }
}
