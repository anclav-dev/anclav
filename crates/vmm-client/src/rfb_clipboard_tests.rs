//! Unit tests for `TigerVNC` Extended Clipboard (`CAPS` / `NOTIFY` / `REQUEST` /
//! `PROVIDE`), persistent `RfbSessionPool` paste chords, `hold_clipboard`, and
//! classic Latin-1 fallback.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anclav_domain::ProfileId;
use flate2::read::ZlibDecoder;

use crate::agent_browser::RfbSessionPool;
use crate::rfb::RfbSession;
use crate::rfb_clipboard::{
    EXT_CLIP_ACTION_CAPS, EXT_CLIP_ACTION_NOTIFY, EXT_CLIP_ACTION_PEEK, EXT_CLIP_ACTION_PROVIDE,
    EXT_CLIP_ACTION_REQUEST, EXT_CLIP_CLIENT_CAPS, EXT_CLIP_FORMAT_TEXT,
};
use crate::rfb_image::ImageFormat;

#[derive(Default)]
struct ClipMockLog {
    ext_packets: Vec<(i32, Vec<u8>)>,
    classic_cuts: Vec<Vec<u8>>,
    provided_texts: Vec<String>,
}

#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
struct ClipMockConfig {
    advertise_caps: bool,
    send_stale_notify_after_caps: bool,
    request_on_paste_key: bool,
    request_delay_ms: u64,
    lose_ownership_after_provide: bool,
}

impl Default for ClipMockConfig {
    fn default() -> Self {
        Self {
            advertise_caps: true,
            send_stale_notify_after_caps: false,
            request_on_paste_key: true,
            request_delay_ms: 0,
            lose_ownership_after_provide: false,
        }
    }
}

fn decode_provide_utf8(body: &[u8]) -> Option<String> {
    if body.len() < 5 {
        return None;
    }
    let flags = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
    if flags != (EXT_CLIP_ACTION_PROVIDE | EXT_CLIP_FORMAT_TEXT) {
        return None;
    }
    let mut decoder = ZlibDecoder::new(&body[4..]);
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw).ok()?;
    if raw.len() < 5 {
        return None;
    }
    let len_with_nul = usize::try_from(u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])).ok()?;
    assert_eq!(raw.len(), 4 + len_with_nul, "length prefix must include NUL");
    assert_eq!(raw.last().copied(), Some(0), "UTF-8 payload must end with NUL");
    String::from_utf8(raw[4..4 + len_with_nul - 1].to_vec()).ok()
}

fn send_server_ext(stream: &mut UnixStream, flags: u32, extra: &[u8]) {
    let len = i32::try_from(4 + extra.len()).unwrap();
    let mut msg = vec![3, 0, 0, 0];
    msg.extend_from_slice(&(-len).to_be_bytes());
    msg.extend_from_slice(&flags.to_be_bytes());
    msg.extend_from_slice(extra);
    let _ = stream.write_all(&msg);
    let _ = stream.flush();
}

fn rfb_server_handshake(s: &mut UnixStream) -> bool {
    let (mut ver, mut b1, mut init) = ([0u8; 12], [0u8; 1], [0u8; 24]);
    init[0..2].copy_from_slice(&8u16.to_be_bytes());
    init[2..4].copy_from_slice(&8u16.to_be_bytes());
    s.write_all(b"RFB 003.008\n").is_ok()
        && s.read_exact(&mut ver).is_ok()
        && s.write_all(&[1, 1]).is_ok()
        && s.read_exact(&mut b1).is_ok()
        && s.write_all(&[0; 4]).is_ok()
        && s.read_exact(&mut b1).is_ok()
        && s.write_all(&init).is_ok()
}

#[allow(clippy::too_many_lines)]
fn spawn_clip_mock(path: &Path, cfg: ClipMockConfig) -> Arc<Mutex<ClipMockLog>> {
    let log = Arc::new(Mutex::new(ClipMockLog::default()));
    let captured = Arc::clone(&log);
    let listener = UnixListener::bind(path).unwrap();

    thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            if !rfb_server_handshake(&mut s) {
                continue;
            }
            let mut client_notified = false;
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
                        if cfg.advertise_caps {
                            send_server_ext(&mut s, EXT_CLIP_CLIENT_CAPS, &0u32.to_be_bytes());
                        }
                    }
                    3 => {
                        if s.read_exact(&mut [0u8; 9]).is_err() {
                            break;
                        }
                        let mut msg = vec![0, 0, 0, 1, 0, 0, 0, 0, 0, 8, 0, 8, 0, 0, 0, 0];
                        msg.extend_from_slice(&[0x42u8; 8 * 8 * 4]);
                        let _ = s.write_all(&msg);
                    }
                    4 => {
                        let mut k = [0u8; 7];
                        if s.read_exact(&mut k).is_err() {
                            break;
                        }
                        let down = k[0] != 0;
                        let sym = u32::from_be_bytes([k[3], k[4], k[5], k[6]]);
                        let is_paste = sym == u32::from(b'v') || sym == 0xff63;
                        if cfg.request_on_paste_key && client_notified && down && is_paste {
                            if cfg.request_delay_ms > 0 {
                                thread::sleep(Duration::from_millis(cfg.request_delay_ms));
                            }
                            send_server_ext(&mut s, EXT_CLIP_ACTION_REQUEST | EXT_CLIP_FORMAT_TEXT, &[]);
                        }
                    }
                    6 => {
                        let mut hdr = [0u8; 7];
                        if s.read_exact(&mut hdr).is_err() {
                            break;
                        }
                        let signed_len = i32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]]);
                        let len = usize::try_from(signed_len.unsigned_abs()).unwrap();
                        let mut buf = vec![0u8; len];
                        if s.read_exact(&mut buf).is_err() {
                            break;
                        }
                        if signed_len >= 0 {
                            captured.lock().unwrap().classic_cuts.push(buf);
                            continue;
                        }
                        let flags = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);
                        if (flags & EXT_CLIP_ACTION_CAPS) != 0 {
                            if cfg.send_stale_notify_after_caps {
                                send_server_ext(&mut s, EXT_CLIP_ACTION_NOTIFY | EXT_CLIP_FORMAT_TEXT, &[]);
                            }
                        } else if (flags & EXT_CLIP_ACTION_NOTIFY) != 0 {
                            client_notified = true;
                            if !cfg.request_on_paste_key {
                                send_server_ext(&mut s, EXT_CLIP_ACTION_REQUEST | EXT_CLIP_FORMAT_TEXT, &[]);
                            }
                        } else if let Some(text) = decode_provide_utf8(&buf) {
                            captured.lock().unwrap().provided_texts.push(text);
                            if cfg.lose_ownership_after_provide {
                                send_server_ext(&mut s, EXT_CLIP_ACTION_NOTIFY | EXT_CLIP_FORMAT_TEXT, &[]);
                            }
                        }
                        captured.lock().unwrap().ext_packets.push((signed_len, buf));
                    }
                    _ => break,
                }
            }
        }
    });
    log
}

#[test]
fn bit_constants_match_rfb_extended_clipboard_spec() {
    assert_eq!(EXT_CLIP_FORMAT_TEXT, 1 << 0);
    assert_eq!(EXT_CLIP_ACTION_CAPS, 1 << 24);
    assert_eq!(EXT_CLIP_ACTION_REQUEST, 1 << 25);
    assert_eq!(EXT_CLIP_ACTION_PEEK, 1 << 26);
    assert_eq!(EXT_CLIP_ACTION_NOTIFY, 1 << 27);
    assert_eq!(EXT_CLIP_ACTION_PROVIDE, 1 << 28);
    assert_eq!(EXT_CLIP_CLIENT_CAPS, 0x1f00_0001);
}

fn wait_until(pred: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !pred() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
}

fn temp_mock(cfg: ClipMockConfig) -> (tempfile::TempDir, std::path::PathBuf, Arc<Mutex<ClipMockLog>>) {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("view.sock");
    let log = spawn_clip_mock(&sock, cfg);
    (dir, sock, log)
}

#[test]
fn caps_negotiation_and_notify_request_provide_roundtrip_utf8_markdown() {
    let (_dir, sock, log) = temp_mock(ClipMockConfig {
        send_stale_notify_after_caps: true,
        request_on_paste_key: false,
        ..ClipMockConfig::default()
    });

    let sample = "# Заголовок\nПривет мир — 中文测试\n- строка 1\n- строка 2";
    let mut sess = RfbSession::connect(&sock).unwrap();
    sess.clipboard_set(sample).unwrap();
    assert!(sess.ext_clipboard());
    assert!(
        sess.serve_clipboard_requests(Duration::from_millis(500), Duration::from_millis(40))
            .unwrap()
    );

    wait_until(|| log.lock().unwrap().provided_texts.len() == 1);
    let recorded = log.lock().unwrap();
    assert!(recorded.ext_packets.len() >= 3, "CAPS + NOTIFY + PROVIDE");
    let (caps_len, caps_body) = &recorded.ext_packets[0];
    assert_eq!(*caps_len, -8);
    assert_eq!(caps_body.as_slice(), &[0x1f, 0x00, 0x00, 0x01, 0, 0, 0, 0]);
    let (notify_len, notify_body) = &recorded.ext_packets[1];
    assert_eq!(*notify_len, -4);
    assert_eq!(
        u32::from_be_bytes([notify_body[0], notify_body[1], notify_body[2], notify_body[3]]),
        EXT_CLIP_ACTION_NOTIFY | EXT_CLIP_FORMAT_TEXT
    );
    assert_eq!(recorded.provided_texts, vec![sample.to_owned()]);
}

#[test]
fn type_text_serves_delayed_request_provide_during_ctrl_v() {
    let (_dir, sock, log) = temp_mock(ClipMockConfig {
        request_delay_ms: 45,
        ..ClipMockConfig::default()
    });

    let payload = "Привет, Camoufox! 日本語テスト\nвторая строка";
    let mut sess = RfbSession::connect(&sock).unwrap();
    sess.type_text(payload, None, 0).unwrap();
    wait_until(|| log.lock().unwrap().provided_texts.len() == 1);
    assert_eq!(log.lock().unwrap().provided_texts, vec![payload.to_owned()]);
}

#[test]
fn press_key_paste_chords_serve_provide_on_persistent_mcp_pool() {
    let (_dir, sock, log) = temp_mock(ClipMockConfig::default());
    let id = ProfileId::try_from("mcp1").unwrap();
    let mut pool = RfbSessionPool::new();
    let payload = "Копипаст — 中文 + Markdown **ok**";
    pool.with_session(&id, &sock, true, "clipboard_set", |rfb| rfb.clipboard_set(payload))
        .unwrap();
    pool.with_session(&id, &sock, true, "key", |rfb| rfb.press_key("Ctrl+v"))
        .unwrap();
    pool.with_session(&id, &sock, true, "key", |rfb| rfb.press_key("Shift+Insert"))
        .unwrap();
    wait_until(|| log.lock().unwrap().provided_texts.len() == 2);
    assert_eq!(
        log.lock().unwrap().provided_texts,
        vec![payload.to_owned(), payload.to_owned()]
    );
}

#[test]
fn hold_clipboard_exits_cleanly_on_lost_ownership_notify() {
    let (_dir, sock, log) = temp_mock(ClipMockConfig {
        request_on_paste_key: false,
        lose_ownership_after_provide: true,
        ..ClipMockConfig::default()
    });

    let mut sess = RfbSession::connect(&sock).unwrap();
    sess.clipboard_set("Привет, владелец").unwrap();
    let started = Instant::now();
    sess.hold_clipboard(Duration::from_secs(10));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(log.lock().unwrap().provided_texts, vec!["Привет, владелец".to_owned()]);
}

#[test]
fn falls_back_to_latin1_when_server_never_advertises_caps() {
    let (_dir, sock, log) = temp_mock(ClipMockConfig {
        advertise_caps: false,
        ..ClipMockConfig::default()
    });

    let mut sess = RfbSession::connect(&sock).unwrap();
    sess.clipboard_set("café мир").unwrap();
    assert!(!sess.ext_clipboard());

    let second_start = Instant::now();
    sess.clipboard_set("ok").unwrap();
    assert!(second_start.elapsed() < Duration::from_millis(150));
    drop(sess);
    wait_until(|| log.lock().unwrap().classic_cuts.len() == 2);

    let recorded = log.lock().unwrap();
    assert!(recorded.ext_packets.is_empty());
    assert_eq!(recorded.classic_cuts, vec![b"caf\xe9 ???".to_vec(), b"ok".to_vec()]);
}

#[test]
fn screenshot_caps_and_stale_notify_do_not_cancel_next_clipboard_set() {
    let (_dir, sock, log) = temp_mock(ClipMockConfig {
        send_stale_notify_after_caps: true,
        lose_ownership_after_provide: true,
        ..ClipMockConfig::default()
    });

    let id = ProfileId::try_from("mcp2").unwrap();
    let mut pool = RfbSessionPool::new();
    // 1. screenshot() negotiates CAPS inside read_frame; mock queues a stale NOTIFY.
    pool.screenshot(&id, &sock, true, None, ImageFormat::Png, 80)
        .unwrap();
    // 2. clipboard_set must drain that stale NOTIFY before claiming ownership.
    pool.with_session(&id, &sock, true, "clipboard_set", |rfb| {
        rfb.clipboard_set("После скриншота — 中文")
    })
    .unwrap();
    pool.with_session(&id, &sock, true, "key", |rfb| rfb.press_key("Ctrl+v"))
        .unwrap();
    // 3. Mock sent another NOTIFY after PROVIDE (guest copy); next clipboard_set must also win.
    pool.with_session(&id, &sock, true, "clipboard_set", |rfb| {
        rfb.clipboard_set("После копирования гостя")
    })
    .unwrap();
    pool.with_session(&id, &sock, true, "key", |rfb| rfb.press_key("Ctrl+v"))
        .unwrap();
    wait_until(|| log.lock().unwrap().provided_texts.len() == 2);
    assert_eq!(
        log.lock().unwrap().provided_texts,
        vec![
            "После скриншота — 中文".to_owned(),
            "После копирования гостя".to_owned(),
        ]
    );
}
