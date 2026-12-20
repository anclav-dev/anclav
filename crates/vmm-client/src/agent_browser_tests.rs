//! Unit tests for `RfbSessionPool` liveness checks, `last_screenshot`
//! preservation across reconnects, and validation vs transport error handling.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::ProfileId;

use crate::agent_browser::RfbSessionPool;
use crate::rfb::MouseButton;
use crate::rfb_image::{CoordinateSpace, ImageFormat};

#[derive(Clone, Copy)]
struct ConnBehavior {
    size: (u16, u16),
    drop_after_frames: Option<usize>,
    drop_on_frame: Option<usize>,
}

impl ConnBehavior {
    const fn steady(size: (u16, u16)) -> Self {
        Self {
            size,
            drop_after_frames: None,
            drop_on_frame: None,
        }
    }
}

#[derive(Default)]
struct PoolMockLog {
    connections: usize,
    pointers: Vec<(u8, u16, u16)>,
}

fn handshake_server(s: &mut UnixStream, (w, h): (u16, u16)) -> bool {
    let (mut ver, mut b1) = ([0u8; 12], [0u8; 1]);
    let mut init = [0u8; 24];
    init[0..2].copy_from_slice(&w.to_be_bytes());
    init[2..4].copy_from_slice(&h.to_be_bytes());
    s.write_all(b"RFB 003.008\n").is_ok()
        && s.read_exact(&mut ver).is_ok()
        && s.write_all(&[1, 1]).is_ok()
        && s.read_exact(&mut b1).is_ok()
        && s.write_all(&[0; 4]).is_ok()
        && s.read_exact(&mut b1).is_ok()
        && s.write_all(&init).is_ok()
}

fn send_raw_frame(s: &mut UnixStream, w: u16, h: u16) -> bool {
    let mut msg = vec![0, 0, 0, 1];
    msg.extend_from_slice(&0u16.to_be_bytes());
    msg.extend_from_slice(&0u16.to_be_bytes());
    msg.extend_from_slice(&w.to_be_bytes());
    msg.extend_from_slice(&h.to_be_bytes());
    msg.extend_from_slice(&0i32.to_be_bytes());
    msg.extend_from_slice(&vec![0x55u8; usize::from(w) * usize::from(h) * 4]);
    s.write_all(&msg).is_ok() && s.flush().is_ok()
}

fn spawn_pool_mock(
    path: &Path,
    behaviors: Vec<ConnBehavior>,
) -> (Arc<Mutex<PoolMockLog>>, mpsc::Receiver<usize>) {
    let log = Arc::new(Mutex::new(PoolMockLog::default()));
    let captured = Arc::clone(&log);
    let (closed_tx, closed_rx) = mpsc::channel();
    let listener = UnixListener::bind(path).unwrap();
    let mut queue: VecDeque<ConnBehavior> = behaviors.into();

    thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let conn_idx = {
                let mut guard = captured.lock().unwrap();
                guard.connections += 1;
                guard.connections
            };
            let cfg = queue
                .pop_front()
                .unwrap_or(ConnBehavior::steady((200, 100)));
            if !handshake_server(&mut s, cfg.size) {
                drop(s);
                let _ = closed_tx.send(conn_idx);
                continue;
            }
            let (w, h) = cfg.size;
            let mut frames_served = 0usize;
            let mut kind = [0u8; 1];
            while s.read_exact(&mut kind).is_ok() {
                match kind[0] {
                    0 => {
                        if s.read_exact(&mut [0u8; 19]).is_err() {
                            break;
                        }
                    }
                    2 => {
                        let mut hdr = [0u8; 3];
                        if s.read_exact(&mut hdr).is_err() {
                            break;
                        }
                        let n = usize::from(u16::from_be_bytes([hdr[1], hdr[2]]));
                        if s.read_exact(&mut vec![0u8; n * 4]).is_err() {
                            break;
                        }
                    }
                    3 => {
                        if s.read_exact(&mut [0u8; 9]).is_err() {
                            break;
                        }
                        let next_frame = frames_served + 1;
                        if cfg.drop_on_frame == Some(next_frame) {
                            break;
                        }
                        if !send_raw_frame(&mut s, w, h) {
                            break;
                        }
                        frames_served = next_frame;
                        if cfg.drop_after_frames == Some(frames_served) {
                            break;
                        }
                    }
                    4 => {
                        if s.read_exact(&mut [0u8; 7]).is_err() {
                            break;
                        }
                    }
                    5 => {
                        let mut pkt = [0u8; 5];
                        if s.read_exact(&mut pkt).is_err() {
                            break;
                        }
                        let x = u16::from_be_bytes([pkt[1], pkt[2]]);
                        let y = u16::from_be_bytes([pkt[3], pkt[4]]);
                        captured.lock().unwrap().pointers.push((pkt[0], x, y));
                    }
                    _ => break,
                }
            }
            drop(s);
            let _ = closed_tx.send(conn_idx);
        }
    });
    (log, closed_rx)
}

fn click_image(
    pool: &mut RfbSessionPool,
    id: &ProfileId,
    sock: &Path,
    mods: &[String],
) -> anyhow::Result<(u16, u16)> {
    pool.click(
        id,
        sock,
        true,
        50,
        25,
        Some(CoordinateSpace::Image),
        MouseButton::Left,
        1,
        mods,
        1,
    )
}

fn wait_until(pred: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !pred() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn validation_error_keeps_cached_session_and_last_screenshot() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let (log, _closed_rx) = spawn_pool_mock(&sock, vec![ConnBehavior::steady((200, 100))]);

    let id = ProfileId::try_from("p-val").unwrap();
    let mut pool = RfbSessionPool::new();
    let shot = pool
        .screenshot(&id, &sock, true, Some(100), ImageFormat::Png, 80)
        .unwrap();
    assert_eq!((shot.meta.image_width, shot.meta.image_height), (100, 50));

    // Unknown modifier validation error must not evict or reconnect.
    let mod_err = click_image(&mut pool, &id, &sock, &["BogusMod".into()]).unwrap_err();
    assert!(mod_err.to_string().contains("unknown modifier"), "{mod_err}");

    // Unknown key validation error must not evict or reconnect.
    let key_err = pool
        .with_session(&id, &sock, true, "key", |rfb| rfb.press_key("NotAKey"))
        .unwrap_err();
    assert!(key_err.to_string().contains("unknown key"), "{key_err}");

    // Custom domain error must run `f` once and preserve `last_screenshot`.
    let mut attempts = 0usize;
    let dom_err = pool
        .with_session(&id, &sock, true, "click", |rfb| -> anyhow::Result<()> {
            attempts += 1;
            assert_eq!(rfb.last_screenshot(), Some(shot.meta));
            anyhow::bail!("x=999 out of bounds")
        })
        .unwrap_err();
    assert!(dom_err.to_string().contains("out of bounds"), "{dom_err}");
    assert_eq!(attempts, 1);

    // Subsequent click still runs on the original connection with image scaling intact.
    let (sx, sy) = click_image(&mut pool, &id, &sock, &[]).unwrap();
    assert!((100..=101).contains(&sx));
    assert!((50..=51).contains(&sy));
    assert_eq!(log.lock().unwrap().connections, 1);
}

#[test]
fn idle_disconnect_reconnects_before_action_and_preserves_last_screenshot() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let (log, closed_rx) = spawn_pool_mock(
        &sock,
        vec![
            ConnBehavior {
                size: (200, 100),
                drop_after_frames: Some(1),
                drop_on_frame: None,
            },
            ConnBehavior::steady((200, 100)),
        ],
    );

    let id = ProfileId::try_from("p-idle").unwrap();
    let mut pool = RfbSessionPool::new();
    let shot = pool
        .screenshot(&id, &sock, true, Some(100), ImageFormat::Png, 80)
        .unwrap();
    assert_eq!(shot.meta.screen_width, 200);
    assert_eq!(shot.meta.image_width, 100);

    // Wait until server has closed connection #1 while the pool is idle.
    assert_eq!(closed_rx.recv_timeout(Duration::from_secs(2)).unwrap(), 1);

    // Next mutating action transparently reconnects before invoking `f` once,
    // restoring `last_screenshot` so image-space coordinates still scale 2x.
    let mut attempts = 0usize;
    let (sx, sy) = pool
        .with_session(&id, &sock, true, "click", |rfb| {
            attempts += 1;
            assert_eq!(rfb.last_screenshot(), Some(shot.meta));
            let (sx, sy) = RfbSessionPool::resolve_xy(rfb, 50, 25, Some(CoordinateSpace::Image))?;
            rfb.click(sx, sy, MouseButton::Left, 1, &[], 1)?;
            Ok((sx, sy))
        })
        .unwrap();
    assert_eq!(attempts, 1);
    assert!((100..=101).contains(&sx));
    assert!((50..=51).contains(&sy));
    wait_until(|| {
        log.lock()
            .unwrap()
            .pointers
            .iter()
            .any(|&(mask, x, y)| mask == 1 && x == sx && y == sy)
    });
    let recorded = log.lock().unwrap();
    assert_eq!(recorded.connections, 2);
    assert!(
        recorded
            .pointers
            .iter()
            .any(|&(mask, x, y)| mask == 1 && x == sx && y == sy),
        "expected left-button press at scaled ({sx}, {sy}), got {:?}",
        recorded.pointers
    );
}

#[test]
fn screen_resize_on_reconnect_and_drop_profile_clear_last_screenshot() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let (_log, closed_rx) = spawn_pool_mock(
        &sock,
        vec![
            ConnBehavior {
                size: (200, 100),
                drop_after_frames: Some(1),
                drop_on_frame: None,
            },
            ConnBehavior::steady((400, 200)),
            ConnBehavior::steady((400, 200)),
        ],
    );

    let id = ProfileId::try_from("p-resize").unwrap();
    let mut pool = RfbSessionPool::new();
    pool.screenshot(&id, &sock, true, Some(100), ImageFormat::Png, 80)
        .unwrap();
    assert_eq!(closed_rx.recv_timeout(Duration::from_secs(2)).unwrap(), 1);

    // Reconnect sees new screen size (400x200 != 200x100): must NOT restore stale meta.
    pool.with_session(&id, &sock, true, "move", |rfb| {
        assert_eq!(rfb.screen_size(), (400, 200));
        assert!(rfb.last_screenshot().is_none());
        Ok(())
    })
    .unwrap();

    // Capture a fresh screenshot at 400x200, then drop_profile must clear remembered meta.
    pool.screenshot(&id, &sock, true, Some(200), ImageFormat::Png, 80)
        .unwrap();
    pool.drop_profile(&id);
    pool.with_session(&id, &sock, true, "move", |rfb| {
        assert_eq!(rfb.screen_size(), (400, 200));
        assert!(rfb.last_screenshot().is_none());
        Ok(())
    })
    .unwrap();
}

#[test]
fn mid_action_transport_error_skips_mutating_replay_but_retries_screenshot() {
    let dir = tempfile::tempdir().unwrap();

    // 1. Mutating action failing mid-action with an I/O error must NOT replay `f`,
    //    must evict the dead session, and must still remember `last_screenshot` for the next call.
    let sock_mut = dir.path().join("mut.sock");
    let (log_mut, _closed_mut) = spawn_pool_mock(
        &sock_mut,
        vec![
            ConnBehavior::steady((200, 100)),
            ConnBehavior::steady((200, 100)),
        ],
    );
    let id_mut = ProfileId::try_from("p-mut").unwrap();
    let mut pool = RfbSessionPool::new();
    pool.screenshot(&id_mut, &sock_mut, true, Some(100), ImageFormat::Png, 80)
        .unwrap();

    let mut mut_calls = 0usize;
    let err = pool
        .with_session(&id_mut, &sock_mut, true, "click", |rfb| {
            mut_calls += 1;
            rfb.move_pointer(10, 10, 1)?;
            Err::<(), _>(io::Error::new(io::ErrorKind::BrokenPipe, "mid-click socket drop").into())
        })
        .unwrap_err();
    assert!(err.to_string().contains("mid-click socket drop"), "{err}");
    assert_eq!(mut_calls, 1, "mutating action must not be replayed");
    assert_eq!(log_mut.lock().unwrap().connections, 1);

    // Subsequent call reconnects on a fresh socket and preserves image-space scaling.
    let (sx, sy) = click_image(&mut pool, &id_mut, &sock_mut, &[]).unwrap();
    assert!((100..=101).contains(&sx));
    assert!((50..=51).contains(&sy));
    assert_eq!(log_mut.lock().unwrap().connections, 2);

    // 2. Idempotent `screenshot` failing mid-action with EOF retries once on a fresh connection.
    let sock_shot = dir.path().join("shot.sock");
    let (log_shot, _closed_shot) = spawn_pool_mock(
        &sock_shot,
        vec![
            ConnBehavior {
                size: (200, 100),
                drop_after_frames: None,
                drop_on_frame: Some(2),
            },
            ConnBehavior::steady((200, 100)),
        ],
    );
    let id_shot = ProfileId::try_from("p-shot").unwrap();
    pool.screenshot(&id_shot, &sock_shot, true, Some(100), ImageFormat::Png, 80)
        .unwrap();

    let mut shot_calls = 0usize;
    let retried = pool
        .with_session(&id_shot, &sock_shot, true, "screenshot", |rfb| {
            shot_calls += 1;
            rfb.screenshot(Some(100), ImageFormat::Png, 80)
        })
        .unwrap();
    assert_eq!(shot_calls, 2, "idempotent screenshot must retry once on transport EOF");
    assert_eq!(log_shot.lock().unwrap().connections, 2);
    assert_eq!((retried.meta.image_width, retried.meta.image_height), (100, 50));
}
