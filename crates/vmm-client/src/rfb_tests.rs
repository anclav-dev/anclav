//! Unit tests for the pure-Rust RFB 3.8 client, Extended Clipboard UTF-8,
//! dynamic `DesktopSize` handling, and `RfbSessionPool` pause/opt-in guardrails.

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::thread;

use anclav_domain::ProfileId;

use crate::agent_browser::{RfbSessionPool, pause_agent, read_state, resume_agent};
use crate::rfb::{MouseButton, RfbSession};
use crate::rfb_image::{CoordinateSpace, ImageFormat};

#[derive(Default)]
struct MockEvents {
    pointers: Vec<(u8, u16, u16)>,
    keys: Vec<(bool, u32)>,
    cut_texts: Vec<Vec<u8>>,
    ext_clip_payloads: Vec<Vec<u8>>,
}

#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
fn spawn_mock_xvnc(
    path: &std::path::Path,
    initial_size: (u16, u16),
    resize_before_frame: Option<(u16, u16)>,
    advertise_ext_clip: bool,
) -> Arc<Mutex<MockEvents>> {
    let events = Arc::new(Mutex::new(MockEvents::default()));
    let captured = Arc::clone(&events);
    let listener = UnixListener::bind(path).unwrap();

    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let mut s = conn;
            let _ = s.write_all(b"RFB 003.008\n");
            let mut ver = [0u8; 12];
            if s.read_exact(&mut ver).is_err() {
                continue;
            }
            let _ = s.write_all(&[1, 1]); // 1 security type: None (1)
            let mut chosen = [0u8; 1];
            if s.read_exact(&mut chosen).is_err() {
                continue;
            }
            let _ = s.write_all(&[0; 4]); // SecurityResult OK
            let mut shared = [0u8; 1];
            if s.read_exact(&mut shared).is_err() {
                continue;
            }
            let (mut w, mut h) = initial_size;
            let mut init = Vec::with_capacity(24);
            init.extend_from_slice(&w.to_be_bytes());
            init.extend_from_slice(&h.to_be_bytes());
            init.extend_from_slice(&[0u8; 16]);
            init.extend_from_slice(&0u32.to_be_bytes());
            let _ = s.write_all(&init);

            let mut sent_resize = false;
            let mut sent_caps = false;
            let mut client_notified = false;

            loop {
                let mut kind = [0u8; 1];
                if s.read_exact(&mut kind).is_err() {
                    break;
                }
                match kind[0] {
                    0 => {
                        let mut body = [0u8; 19];
                        if s.read_exact(&mut body).is_err() {
                            break;
                        }
                    }
                    2 => {
                        let mut hdr = [0u8; 3];
                        if s.read_exact(&mut hdr).is_err() {
                            break;
                        }
                        let n = usize::from(u16::from_be_bytes([hdr[1], hdr[2]]));
                        let mut encs = vec![0u8; n * 4];
                        if s.read_exact(&mut encs).is_err() {
                            break;
                        }
                        if advertise_ext_clip && !sent_caps {
                            sent_caps = true;
                            let flags: u32 = 0x1f00_0001; // CAPS|REQUEST|PEEK|NOTIFY|PROVIDE|TEXT
                            let mut cap_msg = vec![3, 0, 0, 0];
                            cap_msg.extend_from_slice(&(-8i32).to_be_bytes());
                            cap_msg.extend_from_slice(&flags.to_be_bytes());
                            cap_msg.extend_from_slice(&0u32.to_be_bytes());
                            let _ = s.write_all(&cap_msg);
                        }
                    }
                    3 => {
                        let mut req = [0u8; 9];
                        if s.read_exact(&mut req).is_err() {
                            break;
                        }
                        if let Some((nw, nh)) = resize_before_frame
                            && !sent_resize
                        {
                            sent_resize = true;
                            w = nw;
                            h = nh;
                            let mut msg = vec![0, 0, 0, 1];
                            msg.extend_from_slice(&0u16.to_be_bytes());
                            msg.extend_from_slice(&0u16.to_be_bytes());
                            msg.extend_from_slice(&w.to_be_bytes());
                            msg.extend_from_slice(&h.to_be_bytes());
                            msg.extend_from_slice(&(-223i32).to_be_bytes());
                            let _ = s.write_all(&msg);
                            continue;
                        }
                        let mut msg = vec![0, 0, 0, 1];
                        msg.extend_from_slice(&0u16.to_be_bytes());
                        msg.extend_from_slice(&0u16.to_be_bytes());
                        msg.extend_from_slice(&w.to_be_bytes());
                        msg.extend_from_slice(&h.to_be_bytes());
                        msg.extend_from_slice(&0i32.to_be_bytes()); // Raw
                        let pixels = vec![0x42u8; usize::from(w) * usize::from(h) * 4];
                        msg.extend_from_slice(&pixels);
                        let _ = s.write_all(&msg);
                    }
                    4 => {
                        let mut k = [0u8; 7];
                        if s.read_exact(&mut k).is_err() {
                            break;
                        }
                        let down = k[0] != 0;
                        let sym = u32::from_be_bytes([k[3], k[4], k[5], k[6]]);
                        captured.lock().unwrap().keys.push((down, sym));
                        if advertise_ext_clip && client_notified && down && sym == u32::from(b'v') {
                            let req_flags: u32 = (1 << 25) | 1; // REQUEST | TEXT
                            let mut req_msg = vec![3, 0, 0, 0];
                            req_msg.extend_from_slice(&(-4i32).to_be_bytes());
                            req_msg.extend_from_slice(&req_flags.to_be_bytes());
                            let _ = s.write_all(&req_msg);
                        }
                    }
                    5 => {
                        let mut p = [0u8; 5];
                        if s.read_exact(&mut p).is_err() {
                            break;
                        }
                        let x = u16::from_be_bytes([p[1], p[2]]);
                        let y = u16::from_be_bytes([p[3], p[4]]);
                        captured.lock().unwrap().pointers.push((p[0], x, y));
                    }
                    6 => {
                        let mut hdr = [0u8; 7];
                        if s.read_exact(&mut hdr).is_err() {
                            break;
                        }
                        let signed_len = i32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]]);
                        if signed_len < 0 {
                            let len = signed_len.unsigned_abs() as usize;
                            let mut buf = vec![0u8; len];
                            if s.read_exact(&mut buf).is_err() {
                                break;
                            }
                            if buf.len() >= 4 {
                                let flags = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);
                                if (flags & (1 << 27)) != 0 && (flags & (1 << 24)) == 0 {
                                    client_notified = true;
                                }
                            }
                            captured.lock().unwrap().ext_clip_payloads.push(buf);
                        } else {
                            let len = usize::try_from(signed_len).unwrap_or(0);
                            let mut buf = vec![0u8; len];
                            if s.read_exact(&mut buf).is_err() {
                                break;
                            }
                            captured.lock().unwrap().cut_texts.push(buf);
                        }
                    }
                    _ => break,
                }
            }
        }
    });
    events
}

#[test]
fn screenshot_handles_dynamic_desktop_size_and_coordinate_scaling() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let events = spawn_mock_xvnc(&sock, (100, 50), Some((200, 100)), true);

    let id = ProfileId::try_from("p1").unwrap();
    let mut pool = RfbSessionPool::new();
    let shot = pool
        .screenshot(&id, &sock, true, Some(100), ImageFormat::Png, 80)
        .unwrap();
    assert_eq!(shot.meta.screen_width, 200);
    assert_eq!(shot.meta.screen_height, 100);
    assert_eq!(shot.meta.image_width, 100);
    assert_eq!(shot.meta.image_height, 50);
    assert!(shot.bytes.starts_with(&[0x89, b'P', b'N', b'G']));

    // Image coordinate (50, 25) scales to native screen (~101, ~51).
    let (sx, sy) = pool
        .click(
            &id,
            &sock,
            true,
            50,
            25,
            Some(CoordinateSpace::Image),
            MouseButton::Left,
            1,
            &[],
            1,
        )
        .unwrap();
    assert!((100..=101).contains(&sx));
    assert!((50..=51).contains(&sy));

    // Cyrillic text triggers TigerVNC Extended Clipboard UTF-8 + Ctrl+V.
    pool.with_session(&id, &sock, true, "type", |rfb| {
        rfb.type_text("Привет мир", None, 0)
    })
    .unwrap();
    let ev = events.lock().unwrap();
    assert!(!ev.pointers.is_empty());
    assert!(
        ev.ext_clip_payloads.len() >= 3,
        "caps reply + NOTIFY + UTF-8 PROVIDE"
    );
    assert!(ev.keys.iter().any(|&(down, sym)| down && sym == u32::from(b'v')));
}

#[test]
fn enforces_opt_in_and_instant_user_pause() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let _events = spawn_mock_xvnc(&sock, (80, 60), None, false);

    let id = ProfileId::try_from("p2").unwrap();
    let mut pool = RfbSessionPool::new();

    // Disabled opt-in must refuse.
    let err = pool
        .screenshot(&id, &sock, false, None, ImageFormat::Jpeg, 80)
        .unwrap_err();
    assert!(err.to_string().contains("disabled"), "{err}");

    // Enabled works and records last_action.
    let direct = RfbSession::connect(&sock).unwrap();
    assert_eq!(direct.screen_size(), (80, 60));
    drop(direct);

    pool.screenshot(&id, &sock, true, None, ImageFormat::Jpeg, 80)
        .unwrap();
    assert_eq!(read_state(&sock).last_action.as_deref(), Some("screenshot"));

    // Pausing immediately blocks the next call and drops the cached session.
    pause_agent(&sock).unwrap();
    let paused_err = pool
        .screenshot(&id, &sock, true, None, ImageFormat::Jpeg, 80)
        .unwrap_err();
    assert!(paused_err.to_string().contains("paused"), "{paused_err}");

    // Resuming restores access.
    resume_agent(&sock).unwrap();
    pool.screenshot(&id, &sock, true, None, ImageFormat::Jpeg, 80)
        .unwrap();
}

#[test]
fn rejects_oversized_or_zero_framebuffer_dimensions_on_handshake_and_resize() {
    let dir = tempfile::tempdir().unwrap();

    // 1. Oversized ServerInit (9000x9000) and zero width (0x100) rejected on connect.
    for (idx, dims) in [(9000u16, 9000u16), (0u16, 100u16)].into_iter().enumerate() {
        let sock = dir.path().join(format!("bad-init-{idx}.sock"));
        let _events = spawn_mock_xvnc(&sock, dims, None, false);
        let err = RfbSession::connect(&sock).unwrap_err();
        assert!(err.to_string().contains("dimensions"), "{dims:?}: {err}");
    }

    // 2. Oversized ENCODING_DESKTOP_SIZE rejected on screenshot before allocating RGB buffer.
    for (idx, resize) in [(9000u16, 9000u16), (0u16, 0u16)].into_iter().enumerate() {
        let sock = dir.path().join(format!("bad-resize-{idx}.sock"));
        let _events = spawn_mock_xvnc(&sock, (100, 100), Some(resize), false);
        let mut session = RfbSession::connect(&sock).unwrap();
        let err = session.screenshot(None, ImageFormat::Png, 80).unwrap_err();
        assert!(err.to_string().contains("dimensions"), "{resize:?}: {err}");
    }
}

#[test]
fn concurrent_agent_browser_state_updates_preserve_valid_json_and_leave_no_tmp() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let mut handles = Vec::new();
    for i in 0..8 {
        let s = sock.clone();
        handles.push(thread::spawn(move || {
            for step in 0..10 {
                if (i + step) % 2 == 0 {
                    let _ = pause_agent(&s);
                } else {
                    let _ = resume_agent(&s);
                }
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let state_raw = std::fs::read_to_string(dir.path().join("agent-browser.json")).unwrap();
    let _: crate::agent_browser::AgentBrowserState = serde_json::from_str(&state_raw).unwrap();
    let leftover_tmps: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftover_tmps.is_empty(), "leftover tmp files: {leftover_tmps:?}");
}
