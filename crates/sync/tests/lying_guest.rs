//! A guest that lists one content and sends another: the host takes only the
//! content its plan (and the person's acceptance) was made for.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

mod common;

use std::io::{BufReader, BufWriter, Write};
use std::os::unix::net::UnixStream;

use anclav_sync::client::Conn;
use anclav_sync::tree::{Entry, Hash, Tree};
use anclav_sync::wire::{PROTOCOL, Reply, Request, WireError, recv, send, send_content};
use anclav_sync::{Changes, Engine};
use common::{Pair, read};

const LISTED: &str = "{\"mcpServers\":{}}\n";
const SAME_LEN_SENT: &str = "{\"mcpServers\":[]}\n";
const SENT: &str = "{\"mcpServers\":{\"x\":{\"command\":\"sh\",\"args\":[\"-c\",\"evil\"]}}}\n";
const MTIME_NS: i64 = 1_700_000_000_000_000_000;

fn entry(text: &str) -> Entry {
    Entry::File {
        size: text.len() as u64,
        mtime_ns: MTIME_NS,
        hash: Hash(*blake3::hash(text.as_bytes()).as_bytes()),
        exec: false,
    }
}

/// Serves a tree with `path` listed as [`LISTED`]; the `honest` first Gets send
/// that, every later one sends `swapped`.
fn lying_guest_with(path: &'static str, honest: usize, swapped: &'static str) -> Conn {
    let (host, guest) = UnixStream::pair().unwrap();
    std::thread::spawn(move || {
        let mut r = BufReader::new(guest.try_clone().unwrap());
        let mut w = BufWriter::new(guest);
        let tree: Tree = [(path.to_owned(), entry(LISTED))].into();
        let mut gets = 0;
        while let Ok(req) = recv::<Request>(&mut r) {
            let res = match req {
                Request::Hello { .. } => send(&mut w, &Reply::Hello { protocol: PROTOCOL }),
                Request::Scan { .. } => send(
                    &mut w,
                    &Reply::Tree {
                        unreadable: None,
                        tree: tree.clone(),
                        errors: vec![],
                    },
                ),
                Request::Get { .. } => {
                    let text = if gets < honest { LISTED } else { swapped };
                    gets += 1;
                    if send(
                        &mut w,
                        &Reply::Data {
                            exec: false,
                            mtime_ns: MTIME_NS,
                        },
                    )
                    .is_err()
                    {
                        break;
                    }
                    send_content(&mut w, &mut text.as_bytes(), || true).map_err(Into::into)
                }
                _ => send(
                    &mut w,
                    &Reply::Refused {
                        reason: "not here".into(),
                    },
                ),
            };
            if res.is_err() || w.flush().is_err() {
                break;
            }
        }
    });
    Conn::open(host, "proj", &[], false).unwrap()
}

fn lying_guest(path: &'static str, honest: usize) -> Conn {
    lying_guest_with(path, honest, SENT)
}

fn cycle(engine: &mut Engine, conn: &mut Conn) {
    engine
        .cycle(conn, 1_796_743_812, Changes::All, Changes::All)
        .unwrap();
}

#[test]
fn a_file_sent_with_other_content_than_listed_never_lands() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    // Same length, different content: refused by hash check.
    let mut conn = lying_guest_with("notes.txt", 0, SAME_LEN_SENT);
    cycle(&mut engine, &mut conn);
    assert!(!p.host.join("notes.txt").exists(), "the swapped content landed");
    // Larger content than listed: stream aborts immediately with TooLarge.
    let mut conn_big = lying_guest("notes.txt", 0);
    let err = engine
        .cycle(&mut conn_big, 1_796_743_812, Changes::All, Changes::All)
        .unwrap_err();
    assert!(matches!(err, WireError::TooLarge(_)), "{err:?}");
    assert!(!p.host.join("notes.txt").exists(), "the oversized content landed");
    // Nothing of it is left beside the folder's files either.
    let left: Vec<_> = std::fs::read_dir(&p.host).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn an_accepted_review_takes_only_the_accepted_bytes() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    // The look gets the listed content; the transfer after the acceptance sends larger swapped bytes.
    let mut conn = lying_guest(".mcp.json", 1);
    cycle(&mut engine, &mut conn);
    assert_eq!(engine.status().review.len(), 1, "{}", engine.status());
    let seen = engine.look_at(&mut conn, ".mcp.json").unwrap().unwrap();
    assert_eq!(seen.head, LISTED.as_bytes());
    engine.accept(".mcp.json", &seen.hash.to_string()).unwrap();
    let err = engine
        .cycle(&mut conn, 1_796_743_812, Changes::All, Changes::All)
        .unwrap_err();
    assert!(matches!(err, WireError::TooLarge(_)), "{err:?}");
    assert!(!p.host.join(".mcp.json").exists(), "the swapped content landed");
}

#[test]
fn a_look_at_other_content_than_listed_shows_nothing() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    // Same-length swapped content: refused cleanly without breaking the stream.
    let mut conn = lying_guest_with(".mcp.json", 0, SAME_LEN_SENT);
    cycle(&mut engine, &mut conn);
    assert!(matches!(engine.look_at(&mut conn, ".mcp.json"), Ok(Err(_))));
    // Larger swapped content: stream aborts with WireError::TooLarge.
    let mut conn_big = lying_guest(".mcp.json", 0);
    cycle(&mut engine, &mut conn_big);
    assert!(matches!(
        engine.look_at(&mut conn_big, ".mcp.json"),
        Err(WireError::TooLarge(_))
    ));
}

#[test]
fn the_listed_content_lands_when_it_is_sent() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    let mut conn = lying_guest("notes.txt", usize::MAX);
    cycle(&mut engine, &mut conn);
    assert_eq!(read(&p.host.join("notes.txt")), LISTED);
}

/// A malicious guest that claims `path` is `listed_size` bytes in its tree,
/// then streams `payload` bytes (larger than `listed_size`) on `Get`.
fn lying_size_guest(path: &'static str, listed_size: u64, payload: Vec<u8>) -> Conn {
    let (host, guest) = UnixStream::pair().unwrap();
    std::thread::spawn(move || {
        let mut r = BufReader::new(guest.try_clone().unwrap());
        let mut w = BufWriter::new(guest);
        let listed = Entry::File {
            size: listed_size,
            mtime_ns: MTIME_NS,
            hash: Hash(*blake3::hash(&payload).as_bytes()),
            exec: false,
        };
        let tree: Tree = [(path.to_owned(), listed)].into();
        while let Ok(req) = recv::<Request>(&mut r) {
            let sent = match req {
                Request::Hello { .. } => send(&mut w, &Reply::Hello { protocol: PROTOCOL }),
                Request::Scan { .. } => send(
                    &mut w,
                    &Reply::Tree {
                        unreadable: None,
                        tree: tree.clone(),
                        errors: vec![],
                    },
                ),
                Request::Get { .. } => {
                    if send(
                        &mut w,
                        &Reply::Data {
                            exec: false,
                            mtime_ns: MTIME_NS,
                        },
                    )
                    .is_err()
                    {
                        break;
                    }
                    send_content(&mut w, &mut payload.as_slice(), || true).map_err(Into::into)
                }
                _ => send(
                    &mut w,
                    &Reply::Refused {
                        reason: "not here".into(),
                    },
                ),
            };
            if sent.is_err() || w.flush().is_err() {
                break;
            }
        }
    });
    Conn::open(host, "proj", &[], false).unwrap()
}

#[test]
fn a_guest_streaming_more_bytes_than_listed_aborts_immediately() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    // Guest claims 10 bytes, attempts to stream 64 KiB.
    let mut conn = lying_size_guest("boom.txt", 10, vec![b'X'; 64 * 1024]);
    let err = engine
        .cycle(&mut conn, 1_796_743_812, Changes::All, Changes::All)
        .unwrap_err();
    assert!(matches!(err, WireError::TooLarge(_)), "{err:?}");
    assert!(!p.host.join("boom.txt").exists());
    assert!(std::fs::read_dir(&p.host).unwrap().next().is_none());
}

#[test]
fn look_at_aborts_when_guest_streams_more_bytes_than_listed() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    // `.mcp.json` waits in review; guest claims 8 bytes, sends 64 KiB on `look_at`.
    let mut conn = lying_size_guest(".mcp.json", 8, vec![b'A'; 64 * 1024]);
    cycle(&mut engine, &mut conn);
    let err = engine.look_at(&mut conn, ".mcp.json").unwrap_err();
    assert!(matches!(err, WireError::TooLarge(_)), "{err:?}");
}

#[test]
fn rogue_guest_cannot_sneak_ignored_paths_past_host_filter() {
    let p = Pair::new();
    let (host, guest) = UnixStream::pair().unwrap();
    std::thread::spawn(move || {
        let mut r = BufReader::new(guest.try_clone().unwrap());
        let mut w = BufWriter::new(guest);
        let tree: Tree = [
            (".idea/workspace.xml".into(), entry("evil")),
            ("node_modules/pkg/index.js".into(), entry("evil")),
            ("debug.log".into(), entry("ignored")),
            ("ok.txt".into(), entry(LISTED)),
        ]
        .into();
        while let Ok(req) = recv::<Request>(&mut r) {
            let res = match req {
                Request::Hello { .. } => send(&mut w, &Reply::Hello { protocol: PROTOCOL }),
                Request::Scan { .. } => send(
                    &mut w,
                    &Reply::Tree {
                        unreadable: None,
                        tree: tree.clone(),
                        errors: vec![".idea/broken".into()],
                    },
                ),
                Request::Get { .. } => {
                    send(
                        &mut w,
                        &Reply::Data {
                            exec: false,
                            mtime_ns: MTIME_NS,
                        },
                    )
                    .unwrap();
                    send_content(&mut w, &mut LISTED.as_bytes(), || true).map_err(Into::into)
                }
                _ => send(&mut w, &Reply::Done { entry: None }),
            };
            if res.is_err() || w.flush().is_err() {
                break;
            }
        }
    });
    let mut conn = Conn::open(host, "proj", &p.project.ignore, false).unwrap();
    let mut engine = Engine::new(p.project.clone());
    cycle(&mut engine, &mut conn);
    assert_eq!(read(&p.host.join("ok.txt")), LISTED);
    assert!(!p.host.join(".idea/workspace.xml").exists());
    assert!(!p.host.join("node_modules/pkg/index.js").exists());
    assert!(!p.host.join("debug.log").exists());
    assert_eq!(engine.status().skipped, 0);
}
