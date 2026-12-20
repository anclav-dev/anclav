//! Low-level RFB 3.8 wire framing helpers (framebuffer updates, pixel format,
//! encoding negotiation, and server message polling).

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use zeroize::Zeroizing;

use crate::rfb_clipboard::{CutEvent, read_server_cut_text};

pub(crate) const IO_TIMEOUT: Duration = Duration::from_secs(8);
pub(crate) const MAX_FB_DIMENSION: u16 = 8192;
pub(crate) const ENCODING_RAW: i32 = 0;
pub(crate) const ENCODING_DESKTOP_SIZE: i32 = -223;
pub(crate) const ENCODING_EXTENDED_CLIPBOARD: i32 = -1_063_131_698; // 0xC0A1E5CE

/// RFB wire-protocol failure indicating a broken or desynchronized stream.
#[derive(Debug)]
pub(crate) struct WireError(String);

impl std::fmt::Display for WireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WireError {}

pub(crate) fn wire_err(msg: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(WireError(msg.into()))
}

pub(crate) fn handshake(stream: &mut UnixStream) -> Result<(u16, u16)> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    handshake_io(stream)
}

/// The RFB 3.8 handshake up to `ServerInit`: the framebuffer's size.
pub(crate) fn handshake_io(stream: &mut (impl Read + Write)) -> Result<(u16, u16)> {
    let mut version = [0u8; 12];
    stream.read_exact(&mut version).context("read RFB banner")?;
    if !version.starts_with(b"RFB 003.") {
        bail!("browser screen did not speak RFB 3.x");
    }
    stream.write_all(b"RFB 003.008\n")?;

    let mut count = [0u8; 1];
    stream.read_exact(&mut count)?;
    if count[0] == 0 {
        bail!("browser screen closed during security handshake");
    }
    let mut types = vec![0u8; usize::from(count[0])];
    stream.read_exact(&mut types)?;
    if !types.contains(&1) {
        bail!("browser screen requires unexpected VNC authentication");
    }
    stream.write_all(&[1])?;
    let mut sec_result = [0u8; 4];
    stream.read_exact(&mut sec_result)?;
    if sec_result != [0; 4] {
        bail!("browser screen rejected RFB security handshake");
    }

    // ClientInit: shared = 1 so noVNC and agent share the exact same live window.
    stream.write_all(&[1])?;
    let mut init = [0u8; 24];
    stream.read_exact(&mut init).context("read RFB ServerInit")?;
    let width = u16::from_be_bytes([init[0], init[1]]);
    let height = u16::from_be_bytes([init[2], init[3]]);
    validate_dimensions(width, height)?;
    let name_len = usize::try_from(u32::from_be_bytes([init[20], init[21], init[22], init[23]]))
        .context("unreasonable RFB desktop name length")?;
    if name_len > 4096 {
        bail!("unreasonable RFB desktop name length");
    }
    if name_len > 0 {
        let mut discard = vec![0u8; name_len];
        stream.read_exact(&mut discard)?;
    }
    Ok((width, height))
}

pub(crate) fn set_pixel_format_rgbx32(stream: &mut UnixStream) -> Result<()> {
    let msg: [u8; 20] = [
        0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0,
    ];
    stream.write_all(&msg).context("send SetPixelFormat")?;
    Ok(())
}

pub(crate) fn set_encodings(stream: &mut UnixStream) -> Result<()> {
    let encodings = [ENCODING_RAW, ENCODING_DESKTOP_SIZE, ENCODING_EXTENDED_CLIPBOARD];
    let count = u16::try_from(encodings.len()).unwrap_or(0);
    let mut msg = Vec::with_capacity(4 + encodings.len() * 4);
    msg.extend_from_slice(&[2, 0]);
    msg.extend_from_slice(&count.to_be_bytes());
    for enc in encodings {
        msg.extend_from_slice(&enc.to_be_bytes());
    }
    stream.write_all(&msg).context("send SetEncodings")?;
    stream.flush()?;
    Ok(())
}

pub(crate) fn request_full_frame(stream: &mut impl Write, width: u16, height: u16) -> Result<()> {
    let mut msg = [0u8; 10];
    msg[0] = 3;
    msg[1] = 0;
    msg[6..8].copy_from_slice(&width.to_be_bytes());
    msg[8..10].copy_from_slice(&height.to_be_bytes());
    stream.write_all(&msg).context("send FramebufferUpdateRequest")?;
    stream.flush()?;
    Ok(())
}

pub(crate) fn read_framebuffer_update(
    stream: &mut impl Read,
    width: &mut u16,
    height: &mut u16,
    rgb: &mut [u8],
    got_pixels: &mut bool,
) -> Result<bool> {
    let mut hdr = [0u8; 3];
    stream.read_exact(&mut hdr)?;
    let rects = u16::from_be_bytes([hdr[1], hdr[2]]);
    let mut resized = false;
    for _ in 0..rects {
        let mut rhdr = [0u8; 12];
        stream.read_exact(&mut rhdr)?;
        let rx = u16::from_be_bytes([rhdr[0], rhdr[1]]);
        let ry = u16::from_be_bytes([rhdr[2], rhdr[3]]);
        let rw = u16::from_be_bytes([rhdr[4], rhdr[5]]);
        let rh = u16::from_be_bytes([rhdr[6], rhdr[7]]);
        let enc = i32::from_be_bytes([rhdr[8], rhdr[9], rhdr[10], rhdr[11]]);
        match enc {
            ENCODING_DESKTOP_SIZE => {
                validate_dimensions(rw, rh)?;
                *width = rw;
                *height = rh;
                resized = true;
            }
            ENCODING_RAW => {
                if rw > MAX_FB_DIMENSION || rh > MAX_FB_DIMENSION {
                    return Err(wire_err(format!("RFB raw rectangle dimensions out of bounds ({rw}x{rh})")));
                }
                let row_bytes = usize::from(rw) * 4;
                let mut row_buf = vec![0u8; row_bytes];
                let fb_w = usize::from(*width);
                let fb_h = usize::from(*height);
                for dy in 0..usize::from(rh) {
                    stream.read_exact(&mut row_buf)?;
                    let y = usize::from(ry) + dy;
                    if y >= fb_h {
                        continue;
                    }
                    for dx in 0..usize::from(rw) {
                        let x = usize::from(rx) + dx;
                        if x >= fb_w {
                            continue;
                        }
                        let src = dx * 4;
                        let dst = (y * fb_w + x) * 3;
                        if dst + 2 < rgb.len() {
                            rgb[dst..dst + 3].copy_from_slice(&row_buf[src..src + 3]);
                        }
                    }
                }
                *got_pixels = true;
            }
            other => return Err(wire_err(format!("unexpected RFB rectangle encoding {other}"))),
        }
    }
    Ok(resized)
}

pub(crate) fn drain_colour_map(stream: &mut impl Read) -> Result<()> {
    let mut hdr = [0u8; 5];
    stream.read_exact(&mut hdr)?;
    let count = usize::from(u16::from_be_bytes([hdr[3], hdr[4]]));
    let mut discard = vec![0u8; count * 6];
    stream.read_exact(&mut discard)?;
    Ok(())
}

/// Polls for one incoming RFB server message with `timeout` on the leading
/// message-type byte (using non-blocking mode when `timeout.is_zero()`),
/// restoring blocking `IO_TIMEOUT` before reading the message body.
pub(crate) fn poll_server_message(
    stream: &mut UnixStream,
    timeout: Duration,
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
    clipboard_text: Option<&str>,
) -> Result<Option<CutEvent>> {
    let mut msg = [0u8; 1];
    let res = if timeout.is_zero() {
        stream.set_nonblocking(true)?;
        let r = stream.read_exact(&mut msg);
        stream.set_nonblocking(false)?;
        r
    } else {
        stream.set_read_timeout(Some(timeout))?;
        let r = stream.read_exact(&mut msg);
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        r
    };
    match res {
        Ok(()) => match msg[0] {
            0 => {
                let mut got = false;
                let _ = read_framebuffer_update(stream, width, height, &mut [], &mut got)?;
                Ok(Some(CutEvent::default()))
            }
            1 => {
                drain_colour_map(stream)?;
                Ok(Some(CutEvent::default()))
            }
            2 => Ok(Some(CutEvent::default())),
            3 => Ok(Some(read_server_cut_text(stream, ext_clipboard, clipboard_text)?)),
            other => Err(wire_err(format!("unsupported RFB server message type {other}"))),
        },
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Waits up to `max_wait` in short slices for `ExtendedClipboard` `CAPS` after
/// `SetEncodings`, returning immediately once received.
pub(crate) fn wait_for_ext_clipboard_caps(
    stream: &mut UnixStream,
    max_wait: Duration,
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
) -> Result<()> {
    let deadline = Instant::now() + max_wait;
    let was_ext = *ext_clipboard;
    while !*ext_clipboard {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else {
            break;
        };
        let slice = remaining.min(Duration::from_millis(25));
        let _ = poll_server_message(stream, slice, width, height, ext_clipboard, None)?;
    }
    // `TigerVNC` immediately sends an initial `NOTIFY` after receiving client `CAPS`
    // if X11 already has a selection; drain it before announcing our own clipboard.
    if !was_ext && *ext_clipboard {
        drain_server_messages(stream, Duration::from_millis(20), 8, width, height, ext_clipboard)?;
    }
    Ok(())
}

/// Drains up to `max_msgs` queued server messages with `clipboard_text = None`
/// (each read uses `timeout` only on the 1-byte message type header).
pub(crate) fn drain_server_messages(
    stream: &mut UnixStream,
    timeout: Duration,
    max_msgs: usize,
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
) -> Result<()> {
    for _ in 0..max_msgs {
        if poll_server_message(stream, timeout, width, height, ext_clipboard, None)?.is_none() {
            break;
        }
    }
    Ok(())
}

pub(crate) fn poll_nonblocking(
    stream: &mut UnixStream,
    timeout: Duration,
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
    clipboard_text: &mut Option<Zeroizing<String>>,
) -> Result<()> {
    for _ in 0..8 {
        let clip = clipboard_text.as_deref().map(String::as_str);
        let Some(ev) = poll_server_message(stream, timeout, width, height, ext_clipboard, clip)? else {
            break;
        };
        if ev.lost_ownership {
            *clipboard_text = None;
        }
    }
    Ok(())
}

/// Up to 8 server messages already sent, until none is waiting.
#[cfg(feature = "fuzzing")]
pub(crate) fn read_pending(
    stream: &mut (impl Read + Write),
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
    clipboard_text: &mut Option<Zeroizing<String>>,
) -> Result<()> {
    for _ in 0..8 {
        let mut msg = [0u8; 1];
        match stream.read_exact(&mut msg) {
            Ok(()) => match msg[0] {
                1 => drain_colour_map(stream)?,
                2 => {}
                3 => {
                    let clip = clipboard_text.as_deref().map(String::as_str);
                    if read_server_cut_text(stream, ext_clipboard, clip)?.lost_ownership {
                        *clipboard_text = None;
                    }
                }
                0 => {
                    let mut got = false;
                    let _ = read_framebuffer_update(stream, width, height, &mut [], &mut got)?;
                }
                _ => break,
            },
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// Asks for a whole frame and reads server messages until its pixels came,
/// following size changes on the way: the frame as RGB.
pub(crate) fn read_frame(
    stream: &mut (impl Read + Write),
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
    clipboard_text: &mut Option<Zeroizing<String>>,
) -> Result<Vec<u8>> {
    let frame_len = |w: u16, h: u16| usize::from(w) * usize::from(h) * 3;
    let mut rgb = vec![0u8; frame_len(*width, *height)];
    request_full_frame(stream, *width, *height)?;
    let mut got_pixels = false;
    for _ in 0..32 {
        let mut msg_type = [0u8; 1];
        stream.read_exact(&mut msg_type).context("read RFB server message")?;
        match msg_type[0] {
            0 => {
                if read_framebuffer_update(stream, width, height, &mut rgb, &mut got_pixels)? {
                    rgb = vec![0u8; frame_len(*width, *height)];
                    got_pixels = false;
                    request_full_frame(stream, *width, *height)?;
                    continue;
                }
                if got_pixels {
                    return Ok(rgb);
                }
            }
            1 => drain_colour_map(stream)?,
            2 => {}
            3 => {
                let clip = clipboard_text.as_deref().map(String::as_str);
                if read_server_cut_text(stream, ext_clipboard, clip)?.lost_ownership {
                    *clipboard_text = None;
                }
            }
            other => return Err(wire_err(format!("unsupported RFB server message type {other}"))),
        }
    }
    Err(wire_err("browser screen did not return framebuffer pixels"))
}

fn validate_dimensions(width: u16, height: u16) -> Result<()> {
    if width == 0 || height == 0 || width > MAX_FB_DIMENSION || height > MAX_FB_DIMENSION {
        return Err(wire_err(format!(
            "invalid RFB framebuffer dimensions {width}x{height} (max {MAX_FB_DIMENSION})"
        )));
    }
    Ok(())
}
