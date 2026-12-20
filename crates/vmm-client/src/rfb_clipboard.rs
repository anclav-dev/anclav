//! `TigerVNC` Extended Clipboard UTF-8 wire framing (`CAPS` / `NOTIFY` /
//! `REQUEST` / `PROVIDE`), request-serving loops, and classic RFB
//! `ClientCutText` Latin-1 fallback.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use zeroize::Zeroizing;

use crate::rfb_keys::{CONTROL_L, KEY_INSERT, KeyChord, SHIFT_L};
use crate::rfb_wire;

pub(crate) const EXT_CLIP_FORMAT_TEXT: u32 = 1 << 0;
pub(crate) const EXT_CLIP_ACTION_CAPS: u32 = 1 << 24;
pub(crate) const EXT_CLIP_ACTION_REQUEST: u32 = 1 << 25;
pub(crate) const EXT_CLIP_ACTION_PEEK: u32 = 1 << 26;
pub(crate) const EXT_CLIP_ACTION_NOTIFY: u32 = 1 << 27;
pub(crate) const EXT_CLIP_ACTION_PROVIDE: u32 = 1 << 28;
pub(crate) const EXT_CLIP_CLIENT_CAPS: u32 = EXT_CLIP_ACTION_CAPS
    | EXT_CLIP_ACTION_REQUEST
    | EXT_CLIP_ACTION_PEEK
    | EXT_CLIP_ACTION_NOTIFY
    | EXT_CLIP_ACTION_PROVIDE
    | EXT_CLIP_FORMAT_TEXT;

/// Maximum UTF-8 clipboard payload accepted by the RFB client (256 KiB).
pub const EXT_CLIP_MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_SERVER_CUT_BYTES: usize = 2 * 1024 * 1024;
const CAPS_WAIT_TIMEOUT: Duration = Duration::from_millis(400);

/// Outcome of handling a single `ServerCutText` message.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CutEvent {
    pub(crate) provided: bool,
    pub(crate) lost_ownership: bool,
}

/// Borrowed RFB session state needed to serve `ExtendedClipboard` exchanges.
pub(crate) struct ClipSession<'a> {
    pub(crate) stream: &'a mut UnixStream,
    pub(crate) width: &'a mut u16,
    pub(crate) height: &'a mut u16,
    pub(crate) ext_clipboard: &'a mut bool,
    pub(crate) clipboard_text: &'a mut Option<Zeroizing<String>>,
}

/// Whether `type_text` will transfer `text` through clipboard + `Ctrl+V`.
pub fn text_uses_clipboard(text: &str, via_clipboard: Option<bool>) -> bool {
    via_clipboard.unwrap_or_else(|| {
        !text.is_ascii() || text.contains('\n') || text.contains('\r') || text.len() > 80
    })
}

pub(crate) fn is_paste_chord(chord: &KeyChord) -> bool {
    let ctrl_v = chord.modifiers.contains(&CONTROL_L)
        && (chord.key == u32::from(b'v') || chord.key == u32::from(b'V'));
    let shift_insert = chord.modifiers.contains(&SHIFT_L) && chord.key == KEY_INSERT;
    ctrl_v || shift_insert
}

fn write_ext_caps(stream: &mut impl Write) -> Result<()> {
    // 16-byte CAPS reply: size = 0 signals on-demand NOTIFY/REQUEST/PROVIDE.
    let mut reply = [0u8; 16];
    reply[0] = 6;
    reply[4..8].copy_from_slice(&(-8i32).to_be_bytes());
    reply[8..12].copy_from_slice(&EXT_CLIP_CLIENT_CAPS.to_be_bytes());
    stream.write_all(&reply).context("send Extended Clipboard CAPS")?;
    stream.flush()?;
    Ok(())
}

fn write_clipboard_provide(stream: &mut impl Write, text: &str) -> Result<()> {
    if text.len() > EXT_CLIP_MAX_TEXT_BYTES {
        bail!("clipboard text exceeds {EXT_CLIP_MAX_TEXT_BYTES} byte limit");
    }
    let mut payload = Zeroizing::new(Vec::with_capacity(text.len() + 5));
    let len_with_nul = u32::try_from(text.len() + 1).context("clipboard too large")?;
    payload.extend_from_slice(&len_with_nul.to_be_bytes());
    payload.extend_from_slice(text.as_bytes());
    payload.push(0);

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&payload)?;
    let compressed = Zeroizing::new(encoder.finish()?);

    let flags = EXT_CLIP_ACTION_PROVIDE | EXT_CLIP_FORMAT_TEXT;
    let total_len = i32::try_from(4 + compressed.len()).context("clipboard packet too large")?;
    let mut msg = Zeroizing::new(Vec::with_capacity(12 + compressed.len()));
    msg.extend_from_slice(&[6, 0, 0, 0]);
    msg.extend_from_slice(&(-total_len).to_be_bytes());
    msg.extend_from_slice(&flags.to_be_bytes());
    msg.extend_from_slice(&compressed);
    stream
        .write_all(&msg)
        .context("send Extended Clipboard PROVIDE")?;
    stream.flush()?;
    Ok(())
}

fn write_ext_flags(stream: &mut impl Write, flags: u32, ctx: &'static str) -> Result<()> {
    let mut msg = [0u8; 12];
    msg[0] = 6;
    msg[4..8].copy_from_slice(&(-4i32).to_be_bytes());
    msg[8..12].copy_from_slice(&flags.to_be_bytes());
    stream.write_all(&msg).context(ctx)?;
    stream.flush()?;
    Ok(())
}

/// Announces clipboard ownership via `ExtendedClipboard` `NOTIFY` when negotiated,
/// or pushes classic RFB `ClientCutText` (Latin-1) otherwise.
pub(crate) fn write_clipboard_announce(
    stream: &mut impl Write,
    ext_clipboard: bool,
    text: &str,
) -> Result<()> {
    if text.len() > EXT_CLIP_MAX_TEXT_BYTES {
        bail!("clipboard text exceeds {EXT_CLIP_MAX_TEXT_BYTES} byte limit");
    }
    if ext_clipboard {
        return write_ext_flags(
            stream,
            EXT_CLIP_ACTION_NOTIFY | EXT_CLIP_FORMAT_TEXT,
            "send Extended Clipboard NOTIFY",
        );
    }
    let latin1 = Zeroizing::new(
        text.chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
            .collect::<Vec<u8>>(),
    );
    let len = u32::try_from(latin1.len()).context("clipboard too large")?;
    let mut msg = Zeroizing::new(Vec::with_capacity(8 + latin1.len()));
    msg.extend_from_slice(&[6, 0, 0, 0]);
    msg.extend_from_slice(&len.to_be_bytes());
    msg.extend_from_slice(&latin1);
    stream.write_all(&msg).context("send ClientCutText")?;
    stream.flush()?;
    Ok(())
}

/// Reads a `ServerCutText` body (after message type byte `3`), negotiating `CAPS`,
/// answering `REQUEST` with `PROVIDE` when `clipboard_text` is held, and flagging
/// `lost_ownership` when the server announces a new clipboard via `NOTIFY`.
pub(crate) fn read_server_cut_text(
    stream: &mut (impl Read + Write),
    ext_clipboard: &mut bool,
    clipboard_text: Option<&str>,
) -> Result<CutEvent> {
    let mut hdr = [0u8; 7];
    stream.read_exact(&mut hdr)?;
    let signed_len = i32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]]);
    if signed_len < 0 {
        let ext_len = usize::try_from(signed_len.unsigned_abs()).unwrap_or(0);
        if ext_len > MAX_SERVER_CUT_BYTES {
            return Err(rfb_wire::wire_err("extended clipboard message too large"));
        }
        let mut body = vec![0u8; ext_len];
        stream.read_exact(&mut body)?;
        let mut ev = CutEvent::default();
        if body.len() >= 4 {
            let flags = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
            if (flags & EXT_CLIP_ACTION_CAPS) != 0 {
                if (flags & EXT_CLIP_FORMAT_TEXT) != 0 {
                    *ext_clipboard = true;
                    write_ext_caps(stream)?;
                }
            } else if (flags & EXT_CLIP_ACTION_REQUEST) != 0 {
                if (flags & EXT_CLIP_FORMAT_TEXT) != 0
                    && let Some(text) = clipboard_text
                {
                    write_clipboard_provide(stream, text)?;
                    ev.provided = true;
                } else {
                    write_ext_flags(
                        stream,
                        EXT_CLIP_ACTION_PROVIDE,
                        "send empty Extended Clipboard PROVIDE",
                    )?;
                }
            } else if (flags & EXT_CLIP_ACTION_PEEK) != 0 {
                let reply_flags = if clipboard_text.is_some() {
                    EXT_CLIP_ACTION_NOTIFY | EXT_CLIP_FORMAT_TEXT
                } else {
                    EXT_CLIP_ACTION_NOTIFY
                };
                write_ext_flags(stream, reply_flags, "send Extended Clipboard PEEK reply")?;
            } else if (flags & EXT_CLIP_ACTION_NOTIFY) != 0 {
                ev.lost_ownership = true;
            }
        }
        return Ok(ev);
    }
    let len = usize::try_from(signed_len).unwrap_or(0);
    if len > MAX_SERVER_CUT_BYTES {
        return Err(rfb_wire::wire_err("ServerCutText too large"));
    }
    let mut discard = vec![0u8; len];
    stream.read_exact(&mut discard)?;
    Ok(CutEvent::default())
}

/// Lazily negotiates `ExtendedClipboard` `CAPS` once per session, drains any
/// stale queued server `NOTIFY` frames, stores `text`, and announces ownership.
pub(crate) fn set_clipboard(sess: &mut ClipSession<'_>, caps_checked: &mut bool, text: &str) -> Result<()> {
    if text.len() > EXT_CLIP_MAX_TEXT_BYTES {
        bail!("clipboard text exceeds {EXT_CLIP_MAX_TEXT_BYTES} byte limit");
    }
    if !*sess.ext_clipboard && !*caps_checked {
        rfb_wire::wait_for_ext_clipboard_caps(
            sess.stream,
            CAPS_WAIT_TIMEOUT,
            sess.width,
            sess.height,
            sess.ext_clipboard,
        )?;
    } else if *sess.ext_clipboard {
        // Drain any post-CAPS or guest-copy `NOTIFY` sitting in the socket
        // buffer (e.g. after `screenshot()` negotiated `CAPS`) before claiming
        // ownership so a stale `NOTIFY` cannot wipe `clipboard_text`.
        let drain_timeout = if *caps_checked {
            Duration::from_millis(5)
        } else {
            Duration::from_millis(20)
        };
        rfb_wire::drain_server_messages(
            sess.stream,
            drain_timeout,
            16,
            sess.width,
            sess.height,
            sess.ext_clipboard,
        )?;
    }
    *caps_checked = true;
    *sess.clipboard_text = sess.ext_clipboard.then(|| Zeroizing::new(text.to_owned()));
    write_clipboard_announce(sess.stream, *sess.ext_clipboard, text)
}

pub(crate) fn serve_requests(
    sess: &mut ClipSession<'_>,
    max_wait: Duration,
    grace_after_provide: Duration,
) -> Result<bool> {
    if !*sess.ext_clipboard || sess.clipboard_text.is_none() {
        return Ok(false);
    }
    let mut deadline = Instant::now() + max_wait;
    let mut provided = false;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        let slice = remaining.min(Duration::from_millis(25));
        let Some(ev) = rfb_wire::poll_server_message(
            sess.stream,
            slice,
            sess.width,
            sess.height,
            sess.ext_clipboard,
            sess.clipboard_text.as_deref().map(String::as_str),
        )?
        else {
            continue;
        };
        if ev.provided {
            provided = true;
            deadline = deadline.min(Instant::now() + grace_after_provide);
        }
        if ev.lost_ownership {
            *sess.clipboard_text = None;
            break;
        }
    }
    Ok(provided)
}

pub(crate) fn hold_until(
    sess: &mut ClipSession<'_>,
    max_idle: Duration,
    poll_interval: Duration,
    mut should_stop: impl FnMut() -> bool,
) {
    if !*sess.ext_clipboard || sess.clipboard_text.is_none() {
        return;
    }
    let mut last_activity = Instant::now();
    let step = poll_interval.max(Duration::from_millis(10));
    while last_activity.elapsed() < max_idle {
        if should_stop() {
            break;
        }
        let remaining = max_idle.saturating_sub(last_activity.elapsed());
        let slice = remaining.min(step);
        if slice.is_zero() {
            break;
        }
        match rfb_wire::poll_server_message(
            sess.stream,
            slice,
            sess.width,
            sess.height,
            sess.ext_clipboard,
            sess.clipboard_text.as_deref().map(String::as_str),
        ) {
            Ok(Some(ev)) => {
                if ev.provided {
                    last_activity = Instant::now();
                }
                if ev.lost_ownership {
                    *sess.clipboard_text = None;
                    break;
                }
            }
            Ok(None) => {}
            Err(_) => break,
        }
    }
}
