//! Pure-Rust, zero-unsafe RFB 3.8 client for zero-footprint control of the
//! profile's existing `Xvnc :1` Camoufox display over `<run_dir>/view.sock`
//! (ADR 0031).

use std::fmt;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use zeroize::Zeroizing;

pub use crate::rfb_clipboard::{EXT_CLIP_MAX_TEXT_BYTES, text_uses_clipboard};
use crate::rfb_clipboard::{ClipSession, hold_until, is_paste_chord, serve_requests, set_clipboard};
use crate::rfb_image::{ImageFormat, ScreenshotMeta, encode_rgb, resize_rgb};
use crate::rfb_keys::{CONTROL_L, SHIFT_L, char_keysym, needs_shift, parse_chord, resolve_modifiers};
use crate::rfb_wire;

/// Mouse button for `click`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MouseButton {
    #[default]
    Left,
    Middle,
    Right,
}

impl MouseButton {
    const fn mask(self) -> u8 {
        match self {
            Self::Left => 1 << 0,
            Self::Middle => 1 << 1,
            Self::Right => 1 << 2,
        }
    }
}

/// Captured screenshot bytes, MIME type, and native/image dimension metadata.
#[derive(Debug, Clone)]
pub struct CapturedScreenshot {
    pub bytes: Vec<u8>,
    pub mime_type: &'static str,
    pub meta: ScreenshotMeta,
}

/// Persistent shared RFB 3.8 connection to one profile's `Xvnc :1`.
pub struct RfbSession {
    stream: UnixStream,
    width: u16,
    height: u16,
    cursor: (u16, u16),
    ext_clipboard: bool,
    caps_checked: bool,
    clipboard_text: Option<Zeroizing<String>>,
    last_screenshot: Option<ScreenshotMeta>,
}

impl fmt::Debug for RfbSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RfbSession")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("cursor", &self.cursor)
            .field("ext_clipboard", &self.ext_clipboard)
            .field("caps_checked", &self.caps_checked)
            .field("has_clipboard", &self.clipboard_text.is_some())
            .field("last_screenshot", &self.last_screenshot)
            .finish_non_exhaustive()
    }
}

impl RfbSession {
    /// Connects to `<run_dir>/view.sock` as a shared RFB 3.8 client (`-AlwaysShared`).
    pub fn connect(socket: &Path) -> Result<Self> {
        let mut stream = UnixStream::connect(socket)
            .with_context(|| format!("connect to browser screen {}", socket.display()))?;
        let (width, height) = rfb_wire::handshake(&mut stream)?;
        rfb_wire::set_pixel_format_rgbx32(&mut stream)?;
        rfb_wire::set_encodings(&mut stream)?;
        Ok(Self {
            stream,
            width,
            height,
            cursor: (width / 2, height / 2),
            ext_clipboard: false,
            caps_checked: false,
            clipboard_text: None,
            last_screenshot: None,
        })
    }

    pub const fn screen_size(&self) -> (u16, u16) {
        (self.width, self.height)
    }

    pub const fn cursor(&self) -> (u16, u16) {
        self.cursor
    }

    pub const fn last_screenshot(&self) -> Option<ScreenshotMeta> {
        self.last_screenshot
    }

    pub(crate) fn restore_last_screenshot(&mut self, meta: ScreenshotMeta) {
        if self.screen_size() == (meta.screen_width, meta.screen_height) {
            self.last_screenshot = Some(meta);
        }
    }

    /// Performs a zero-wait non-blocking poll to check whether the socket is still open.
    pub(crate) fn is_alive(&mut self) -> bool {
        let ok = rfb_wire::poll_nonblocking(
            &mut self.stream,
            Duration::ZERO,
            &mut self.width,
            &mut self.height,
            &mut self.ext_clipboard,
            &mut self.clipboard_text,
        )
        .is_ok();
        if ok {
            self.cursor = self.clamp(self.cursor.0, self.cursor.1);
        }
        ok
    }

    pub const fn ext_clipboard(&self) -> bool {
        self.ext_clipboard
    }

    /// Requests a full non-incremental frame, handles dynamic `DesktopSize` updates,
    /// optionally downscales to `max_width`, and encodes to JPEG or PNG.
    pub fn screenshot(
        &mut self,
        max_width: Option<u16>,
        format: ImageFormat,
        quality: u8,
    ) -> Result<CapturedScreenshot> {
        let frame = rfb_wire::read_frame(
            &mut self.stream,
            &mut self.width,
            &mut self.height,
            &mut self.ext_clipboard,
            &mut self.clipboard_text,
        );
        // The size may have changed on the way, whether the frame came or not.
        self.cursor = self.clamp(self.cursor.0, self.cursor.1);
        let rgb = frame?;
        let (scaled, image_width, image_height) = resize_rgb(&rgb, self.width, self.height, max_width)?;
        let bytes = encode_rgb(&scaled, image_width, image_height, format, quality)?;
        let meta = ScreenshotMeta {
            image_width,
            image_height,
            screen_width: self.width,
            screen_height: self.height,
        };
        self.last_screenshot = Some(meta);
        Ok(CapturedScreenshot {
            bytes,
            mime_type: format.mime_type(),
            meta,
        })
    }

    /// Smoothly moves the pointer from its last position to `(x, y)` using ease-out steps.
    pub fn move_pointer(&mut self, x: u16, y: u16, steps: u8) -> Result<()> {
        let (x, y) = self.clamp(x, y);
        let n = steps.clamp(1, 25);
        let (sx, sy) = self.cursor;
        if n <= 1 || (sx == x && sy == y) {
            self.send_pointer(0, x, y)?;
            self.cursor = (x, y);
            return Ok(());
        }
        for i in 1..=n {
            let t = f64::from(i) / f64::from(n);
            let eased = 1.0 - (1.0 - t) * (1.0 - t);
            let px = lerp_u16(sx, x, eased);
            let py = lerp_u16(sy, y, eased);
            self.send_pointer(0, px, py)?;
            if i < n {
                thread::sleep(Duration::from_millis(8));
            }
        }
        self.cursor = (x, y);
        Ok(())
    }

    /// Moves to `(x, y)` and clicks `button` `count` times (`1..=3`) with optional modifiers.
    pub fn click(
        &mut self,
        x: u16,
        y: u16,
        button: MouseButton,
        count: u8,
        modifiers: &[String],
        steps: u8,
    ) -> Result<()> {
        let mod_syms = resolve_modifiers(modifiers)?;
        self.move_pointer(x, y, steps)?;
        let (cx, cy) = self.cursor;
        for &m in &mod_syms {
            self.send_key(m, true)?;
        }
        let clicks = count.clamp(1, 3);
        for i in 0..clicks {
            self.send_pointer(button.mask(), cx, cy)?;
            thread::sleep(Duration::from_millis(35));
            self.send_pointer(0, cx, cy)?;
            if i + 1 < clicks {
                thread::sleep(Duration::from_millis(55));
            }
        }
        for &m in mod_syms.iter().rev() {
            self.send_key(m, false)?;
        }
        if self.ext_clipboard && self.clipboard_text.is_some() {
            rfb_wire::poll_nonblocking(
                &mut self.stream,
                Duration::from_millis(5),
                &mut self.width,
                &mut self.height,
                &mut self.ext_clipboard,
                &mut self.clipboard_text,
            )?;
            self.cursor = self.clamp(self.cursor.0, self.cursor.1);
        }
        Ok(())
    }

    /// Scrolls at `(x, y)` using native X11 wheel buttons (4=up, 5=down, 6=left, 7=right).
    pub fn scroll(&mut self, x: u16, y: u16, delta_x: i16, delta_y: i16) -> Result<()> {
        self.move_pointer(x, y, 3)?;
        let (cx, cy) = self.cursor;
        let v_mask: u8 = if delta_y < 0 { 1 << 3 } else { 1 << 4 };
        for _ in 0..delta_y.unsigned_abs().min(30) {
            self.send_pointer(v_mask, cx, cy)?;
            self.send_pointer(0, cx, cy)?;
            thread::sleep(Duration::from_millis(12));
        }
        let h_mask: u8 = if delta_x < 0 { 1 << 5 } else { 1 << 6 };
        for _ in 0..delta_x.unsigned_abs().min(30) {
            self.send_pointer(h_mask, cx, cy)?;
            self.send_pointer(0, cx, cy)?;
            thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }

    /// Presses a named key or modifier chord (`Enter`, `Ctrl+L`, `Ctrl+Shift+T`, `Alt+Left`).
    pub fn press_key(&mut self, chord: &str) -> Result<()> {
        let parsed = parse_chord(chord)?;
        for &m in &parsed.modifiers {
            self.send_key(m, true)?;
        }
        self.send_key(parsed.key, true)?;
        thread::sleep(Duration::from_millis(25));
        self.send_key(parsed.key, false)?;
        for &m in parsed.modifiers.iter().rev() {
            self.send_key(m, false)?;
        }
        if self.ext_clipboard && self.clipboard_text.is_some() && is_paste_chord(&parsed) {
            self.serve_clipboard_requests(Duration::from_millis(400), Duration::from_millis(60))?;
        }
        Ok(())
    }

    /// Types text natively. Uses per-character RFB `KeyEvent` for short ASCII strings,
    /// and automatically uses clipboard + `Ctrl+V` for Cyrillic/CJK/emoji, multi-line,
    /// long strings, or when `via_clipboard == Some(true)`.
    pub fn type_text(&mut self, text: &str, via_clipboard: Option<bool>, delay_ms: u16) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        if text_uses_clipboard(text, via_clipboard) {
            self.clipboard_set(text)?;
            thread::sleep(Duration::from_millis(30));
            self.send_key(CONTROL_L, true)?;
            self.send_key(u32::from(b'v'), true)?;
            thread::sleep(Duration::from_millis(35));
            self.send_key(u32::from(b'v'), false)?;
            self.send_key(CONTROL_L, false)?;
            if self.ext_clipboard {
                self.serve_clipboard_requests(Duration::from_millis(600), Duration::from_millis(80))?;
            }
            return Ok(());
        }
        let step = Duration::from_millis(u64::from(delay_ms.min(200)));
        for ch in text.chars() {
            let sym = char_keysym(ch)?;
            let shift = needs_shift(ch);
            if shift {
                self.send_key(SHIFT_L, true)?;
            }
            self.send_key(sym, true)?;
            self.send_key(sym, false)?;
            if shift {
                self.send_key(SHIFT_L, false)?;
            }
            if !step.is_zero() {
                thread::sleep(step);
            }
        }
        Ok(())
    }

    /// Writes `text` into the guest X11 clipboard via `TigerVNC` `ExtendedClipboard`
    /// `NOTIFY` when negotiated, falling back to classic RFB `ClientCutText` (Latin-1).
    pub fn clipboard_set(&mut self, text: &str) -> Result<()> {
        let mut caps_checked = self.caps_checked;
        let mut sess = self.clip_session();
        let res = set_clipboard(&mut sess, &mut caps_checked, text);
        self.caps_checked = caps_checked;
        self.cursor = self.clamp(self.cursor.0, self.cursor.1);
        res
    }

    /// Reads RFB server messages to serve `ExtendedClipboard` `REQUEST -> PROVIDE`
    /// exchanges until `max_wait` elapses, clipboard ownership is lost, or
    /// `grace_after_provide` elapses after at least one `PROVIDE` was sent.
    pub fn serve_clipboard_requests(
        &mut self,
        max_wait: Duration,
        grace_after_provide: Duration,
    ) -> Result<bool> {
        let mut sess = self.clip_session();
        let provided = serve_requests(&mut sess, max_wait, grace_after_provide)?;
        self.cursor = self.clamp(self.cursor.0, self.cursor.1);
        Ok(provided)
    }

    /// Blocks serving `ExtendedClipboard` `REQUEST -> PROVIDE` until clipboard
    /// ownership is lost, the server disconnects, or `max_idle` elapses.
    pub fn hold_clipboard(&mut self, max_idle: Duration) {
        self.hold_clipboard_until(max_idle, Duration::from_millis(250), || false);
    }

    /// Like [`Self::hold_clipboard`], also exiting when `should_stop` returns `true`
    /// (checked at most once every `poll_interval`).
    pub fn hold_clipboard_until(
        &mut self,
        max_idle: Duration,
        poll_interval: Duration,
        should_stop: impl FnMut() -> bool,
    ) {
        let mut sess = self.clip_session();
        hold_until(&mut sess, max_idle, poll_interval, should_stop);
    }

    fn clip_session(&mut self) -> ClipSession<'_> {
        ClipSession {
            stream: &mut self.stream,
            width: &mut self.width,
            height: &mut self.height,
            ext_clipboard: &mut self.ext_clipboard,
            clipboard_text: &mut self.clipboard_text,
        }
    }

    fn send_pointer(&mut self, button_mask: u8, x: u16, y: u16) -> Result<()> {
        let [x1, x2] = x.to_be_bytes();
        let [y1, y2] = y.to_be_bytes();
        self.stream.write_all(&[5, button_mask, x1, x2, y1, y2]).context("send RFB PointerEvent")?;
        self.stream.flush()?;
        Ok(())
    }

    fn send_key(&mut self, keysym: u32, down: bool) -> Result<()> {
        let [a, b, c, d] = keysym.to_be_bytes();
        self.stream.write_all(&[4, u8::from(down), 0, 0, a, b, c, d]).context("send RFB KeyEvent")?;
        self.stream.flush()?;
        Ok(())
    }

    fn clamp(&self, x: u16, y: u16) -> (u16, u16) {
        (
            x.min(self.width.saturating_sub(1)),
            y.min(self.height.saturating_sub(1)),
        )
    }
}

fn lerp_u16(start: u16, end: u16, t: f64) -> u16 {
    let val = (f64::from(start) + (f64::from(end) - f64::from(start)) * t)
        .round()
        .clamp(0.0, f64::from(u16::MAX));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        val as u16
    }
}
