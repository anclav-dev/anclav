//! The browser's screen (ADR 0009): the host's view joined to the display
//! server's socket, and the browser closed as the person would close it, with
//! Ctrl+Q on that screen, so it writes its session, cookies and site data
//! before it ends. A signal would end it at once (it neither saves its session
//! nor finishes its writes), and ending the display server first takes its
//! window from under it.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};

/// Each connection to the screen's vsock port is joined to the display server's
/// socket, both ways, for as long as both stay open.
#[cfg(target_os = "linux")]
pub fn serve() -> Result<()> {
    use anclav_guest_protocol::VIEW_PORT;
    use anyhow::Context;
    use vsock::{VMADDR_CID_ANY, VsockListener};

    use crate::browser_plan::VIEW_SOCKET;

    let listener =
        VsockListener::bind_with_cid_port(VMADDR_CID_ANY, VIEW_PORT).context("listen for the screen")?;
    std::thread::Builder::new().name("screen".into()).spawn(move || {
        for host in listener.incoming().flatten() {
            let Ok(screen) = UnixStream::connect(VIEW_SOCKET) else {
                continue;
            };
            let (Ok(mut h2), Ok(mut s2)) = (host.try_clone(), screen.try_clone()) else {
                continue;
            };
            let (mut h, mut s) = (host, screen);
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut h, &mut s2);
                let _ = s2.shutdown(std::net::Shutdown::Write);
            });
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut s, &mut h2);
                let _ = h2.shutdown(std::net::Shutdown::Write);
            });
        }
    })?;
    Ok(())
}

/// How long the display server may take to answer.
const ANSWER: Duration = Duration::from_secs(2);
const CONTROL_L: u32 = 0xffe3;
const Q: u32 = 0x71;

/// Presses Ctrl+Q on the screen at `socket`, the pointer on the screen's middle
/// first: with no window manager, the keys go to the window under it.
pub fn quit(socket: &Path) -> Result<()> {
    let mut s = UnixStream::connect(socket)?;
    s.set_read_timeout(Some(ANSWER))?;
    s.set_write_timeout(Some(ANSWER))?;
    let mut version = [0u8; 12];
    s.read_exact(&mut version)?;
    if !version.starts_with(b"RFB 003.") {
        bail!("not a screen");
    }
    s.write_all(b"RFB 003.008\n")?;
    let mut count = [0u8; 1];
    s.read_exact(&mut count)?;
    let mut types = vec![0u8; usize::from(count[0])];
    s.read_exact(&mut types)?;
    // None: the socket is the user's and root's alone.
    if !types.contains(&1) {
        bail!("the screen asks for a password");
    }
    s.write_all(&[1])?;
    let mut result = [0u8; 4];
    s.read_exact(&mut result)?;
    if result != [0; 4] {
        bail!("the screen refused");
    }
    // Shared: the window's own view stays.
    s.write_all(&[1])?;
    let mut init = [0u8; 4];
    s.read_exact(&mut init)?;
    let mut init_tail = [0u8; 20];
    s.read_exact(&mut init_tail)?;
    let (width, height) = (
        u16::from_be_bytes([init[0], init[1]]),
        u16::from_be_bytes([init[2], init[3]]),
    );
    s.write_all(&pointer(width / 2, height / 2))?;
    for (keysym, down) in [(CONTROL_L, true), (Q, true), (Q, false), (CONTROL_L, false)] {
        s.write_all(&key(keysym, down))?;
    }
    let _ = s.shutdown(std::net::Shutdown::Write);
    Ok(())
}

fn key(keysym: u32, down: bool) -> [u8; 8] {
    let [a, b, c, d] = keysym.to_be_bytes();
    [4, u8::from(down), 0, 0, a, b, c, d]
}

fn pointer(x: u16, y: u16) -> [u8; 6] {
    let ([x1, x2], [y1, y2]) = (x.to_be_bytes(), y.to_be_bytes());
    [5, 0, x1, x2, y1, y2]
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;

    use super::*;

    #[test]
    fn ctrl_q_is_pressed_on_the_middle_of_the_screen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("screen");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            c.write_all(b"RFB 003.008\n").unwrap();
            let mut version = [0u8; 12];
            c.read_exact(&mut version).unwrap();
            c.write_all(&[1, 1]).unwrap();
            let mut chosen = [0u8; 1];
            c.read_exact(&mut chosen).unwrap();
            c.write_all(&[0; 4]).unwrap();
            let mut shared = [0u8; 1];
            c.read_exact(&mut shared).unwrap();
            // 1440×900, then the pixel format and an empty name.
            let mut init = vec![0x05, 0xa0, 0x03, 0x84];
            init.extend([0; 16]);
            init.extend([0; 4]);
            c.write_all(&init).unwrap();
            let mut rest = Vec::new();
            c.read_to_end(&mut rest).unwrap();
            (chosen[0], shared[0], rest)
        });
        quit(&path).unwrap();
        let (chosen, shared, rest) = server.join().unwrap();
        assert_eq!((chosen, shared), (1, 1));
        let mut want = vec![5, 0, 0x02, 0xd0, 0x01, 0xc2];
        for (keysym, down) in [(0xffe3, 1), (0x71, 1), (0x71, 0), (0xffe3, 0)] {
            want.extend([4, down, 0, 0]);
            want.extend(u32::to_be_bytes(keysym));
        }
        assert_eq!(rest, want);
    }

    #[test]
    fn a_screen_with_a_password_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("screen");
        let listener = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            c.write_all(b"RFB 003.008\n").unwrap();
            let mut version = [0u8; 12];
            c.read_exact(&mut version).unwrap();
            c.write_all(&[1, 2]).unwrap();
            std::thread::sleep(Duration::from_millis(200));
        });
        assert!(quit(&path).is_err());
    }
}
