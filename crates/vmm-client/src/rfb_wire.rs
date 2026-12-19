//! Low-level RFB 3.8 wire framing helpers (framebuffer updates, `TigerVNC`
//! Extended Clipboard UTF-8, pixel format, and encoding negotiation).

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use flate2::Compression;
use flate2::write::ZlibEncoder;

pub(crate) const IO_TIMEOUT: Duration = Duration::from_secs(8);
pub(crate) const MAX_FB_DIMENSION: u16 = 8192;
pub(crate) const ENCODING_RAW: i32 = 0;
pub(crate) const ENCODING_DESKTOP_SIZE: i32 = -223;
pub(crate) const ENCODING_EXTENDED_CLIPBOARD: i32 = -1_063_131_698; // 0xC0A1E5CE

const EXT_CLIP_FORMAT_TEXT: u32 = 1 << 0;
const EXT_CLIP_ACTION_CAPS: u32 = 1 << 24;
const EXT_CLIP_ACTION_PROVIDE: u32 = 1 << 27;
pub(crate) const EXT_CLIP_MAX_TEXT_BYTES: usize = 256 * 1024;
const EXT_CLIP_MAX_TEXT_U32: u32 = 256 * 1024;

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

pub(crate) fn write_clipboard(stream: &mut UnixStream, ext_clipboard: bool, text: &str) -> Result<()> {
    if text.len() > EXT_CLIP_MAX_TEXT_BYTES {
        bail!("clipboard text exceeds {EXT_CLIP_MAX_TEXT_BYTES} byte limit");
    }
    if ext_clipboard {
        let mut payload = Vec::with_capacity(text.len() + 5);
        let len_with_nul = u32::try_from(text.len() + 1).context("clipboard too large")?;
        payload.extend_from_slice(&len_with_nul.to_be_bytes());
        payload.extend_from_slice(text.as_bytes());
        payload.push(0);
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&payload)?;
        let compressed = encoder.finish()?;

        let flags = EXT_CLIP_ACTION_PROVIDE | EXT_CLIP_FORMAT_TEXT;
        let total_len = i32::try_from(4 + compressed.len()).context("clipboard packet too large")?;
        let mut msg = Vec::with_capacity(8 + 4 + compressed.len());
        msg.extend_from_slice(&[6, 0, 0, 0]);
        msg.extend_from_slice(&(-total_len).to_be_bytes());
        msg.extend_from_slice(&flags.to_be_bytes());
        msg.extend_from_slice(&compressed);
        stream.write_all(&msg).context("send Extended Clipboard UTF-8")?;
        stream.flush()?;
        return Ok(());
    }
    let latin1: Vec<u8> = text
        .chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect();
    let len = u32::try_from(latin1.len()).context("clipboard too large")?;
    let mut msg = Vec::with_capacity(8 + latin1.len());
    msg.extend_from_slice(&[6, 0, 0, 0]);
    msg.extend_from_slice(&len.to_be_bytes());
    msg.extend_from_slice(&latin1);
    stream.write_all(&msg).context("send ClientCutText")?;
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
                    bail!("RFB raw rectangle dimensions out of bounds ({rw}x{rh})");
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
                            rgb[dst] = row_buf[src];
                            rgb[dst + 1] = row_buf[src + 1];
                            rgb[dst + 2] = row_buf[src + 2];
                        }
                    }
                }
                *got_pixels = true;
            }
            other => bail!("unexpected RFB rectangle encoding {other}"),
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

pub(crate) fn read_server_cut_text(stream: &mut (impl Read + Write), ext_clipboard: &mut bool) -> Result<()> {
    let mut hdr = [0u8; 7];
    stream.read_exact(&mut hdr)?;
    let signed_len = i32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]]);
    if signed_len < 0 {
        let ext_len = usize::try_from(signed_len.unsigned_abs()).unwrap_or(0);
        if ext_len > 2 * 1024 * 1024 {
            bail!("extended clipboard message too large");
        }
        let mut body = vec![0u8; ext_len];
        stream.read_exact(&mut body)?;
        if body.len() >= 4 {
            let flags = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
            if (flags & EXT_CLIP_ACTION_CAPS) != 0 && (flags & EXT_CLIP_FORMAT_TEXT) != 0 {
                *ext_clipboard = true;
                let client_flags = EXT_CLIP_ACTION_CAPS | EXT_CLIP_ACTION_PROVIDE | EXT_CLIP_FORMAT_TEXT;
                let mut reply = Vec::with_capacity(16);
                reply.extend_from_slice(&[6, 0, 0, 0]);
                reply.extend_from_slice(&(-8i32).to_be_bytes());
                reply.extend_from_slice(&client_flags.to_be_bytes());
                reply.extend_from_slice(&EXT_CLIP_MAX_TEXT_U32.to_be_bytes());
                let _ = stream.write_all(&reply);
                let _ = stream.flush();
            }
        }
        return Ok(());
    }
    let len = usize::try_from(signed_len).unwrap_or(0);
    if len > 2 * 1024 * 1024 {
        bail!("ServerCutText too large");
    }
    let mut discard = vec![0u8; len];
    stream.read_exact(&mut discard)?;
    Ok(())
}

pub(crate) fn poll_nonblocking(
    stream: &mut UnixStream,
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(5)))?;
    let res = read_pending(stream, width, height, ext_clipboard);
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    res
}

/// Up to 8 server messages already sent, until none is waiting.
pub(crate) fn read_pending(
    stream: &mut (impl Read + Write),
    width: &mut u16,
    height: &mut u16,
    ext_clipboard: &mut bool,
) -> Result<()> {
    for _ in 0..8 {
        let mut msg = [0u8; 1];
        match stream.read_exact(&mut msg) {
            Ok(()) => match msg[0] {
                1 => drain_colour_map(stream)?,
                2 => {}
                3 => read_server_cut_text(stream, ext_clipboard)?,
                0 => {
                    let mut got = false;
                    let _ = read_framebuffer_update(stream, width, height, &mut [], &mut got)?;
                }
                _ => break,
            },
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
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
) -> Result<Vec<u8>> {
    let frame_len = |w: u16, h: u16| usize::from(w) * usize::from(h) * 3;
    let mut rgb = vec![0u8; frame_len(*width, *height)];
    request_full_frame(stream, *width, *height)?;
    let mut got_pixels = false;
    for _ in 0..32 {
        let mut msg_type = [0u8; 1];
        stream
            .read_exact(&mut msg_type)
            .context("read RFB server message")?;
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
            3 => read_server_cut_text(stream, ext_clipboard)?,
            other => bail!("unsupported RFB server message type {other}"),
        }
    }
    bail!("browser screen did not return framebuffer pixels")
}

fn validate_dimensions(width: u16, height: u16) -> Result<()> {
    if width == 0 || height == 0 || width > MAX_FB_DIMENSION || height > MAX_FB_DIMENSION {
        bail!("invalid RFB framebuffer dimensions {width}x{height} (max {MAX_FB_DIMENSION})");
    }
    Ok(())
}
