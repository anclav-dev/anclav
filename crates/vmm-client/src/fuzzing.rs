//! Entry points for the fuzz targets in `fuzz/` (feature `fuzzing`, never on in
//! a build of the app): the browser screen's side of an RFB session, which the
//! machine's display server writes.

use std::io::{self, Read, Write};

use crate::rfb_wire;

/// A frame as the client read it from a session.
#[derive(Debug)]
pub struct Frame {
    pub width: u16,
    pub height: u16,
    pub rgb_len: usize,
}

/// The client's session with a display server: the handshake and what it
/// sent unasked (`before`), then, once the client found nothing more waiting
/// and asked for a frame, the rest (`after`).
pub fn screen_session(before: &[u8], after: &[u8]) -> Option<Frame> {
    let mut peer = Peer {
        now: before,
        later: Some(after),
    };
    let (mut width, mut height) = rfb_wire::handshake_io(&mut peer).ok()?;
    let mut ext_clipboard = false;
    let mut clipboard_text = None;
    rfb_wire::read_pending(
        &mut peer,
        &mut width,
        &mut height,
        &mut ext_clipboard,
        &mut clipboard_text,
    )
    .ok()?;
    let rgb = rfb_wire::read_frame(
        &mut peer,
        &mut width,
        &mut height,
        &mut ext_clipboard,
        &mut clipboard_text,
    )
    .ok()?;
    Some(Frame {
        width,
        height,
        rgb_len: rgb.len(),
    })
}

/// The largest side a framebuffer may claim.
pub const MAX_FB_DIMENSION: u16 = rfb_wire::MAX_FB_DIMENSION;

/// A server that sent `now`, then nothing for a while (a read would block),
/// then `later`; what the client writes goes nowhere.
struct Peer<'a> {
    now: &'a [u8],
    later: Option<&'a [u8]>,
}

impl Read for Peer<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.now.is_empty()
            && let Some(later) = self.later.take()
        {
            self.now = later;
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.now.read(buf)
    }
}

impl Write for Peer<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
