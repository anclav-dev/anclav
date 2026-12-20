//! Persistent background RFB `ExtendedClipboard` owner for one-shot CLI
//! `anclav browser clipboard-set <id> <text>` commands.
//!
//! `TigerVNC` `Xvnc` clears X11 `CLIPBOARD` ownership the instant the RFB client
//! that sent `NOTIFY` disconnects. The CLI therefore spawns a tiny detached
//! `anclav browser clipboard-hold <view.sock>` helper (handled before `Ctx::new()`
//! so it never opens Vault/Keychain), feeds the UTF-8 payload over stdin (zero
//! secrets in argv or on disk), waits for `"OK\n"`, and returns immediately while
//! the helper stays connected to serve `REQUEST -> PROVIDE` until replaced,
//! superseded by a guest copy (`NOTIFY`), disconnected, or idle for 5 minutes.

use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anclav_vmm_client::rfb::{EXT_CLIP_MAX_TEXT_BYTES, RfbSession};
use anyhow::{Context, Result, bail};
use zeroize::Zeroizing;

const HOLD_CTL_SOCKET: &str = "clip.ctl";
const HOLD_MAX_IDLE: Duration = Duration::from_secs(5 * 60);
const HOLD_POLL_INTERVAL: Duration = Duration::from_millis(150);
const STOP_WAIT_TIMEOUT: Duration = Duration::from_millis(400);
const READY_OK: &str = "OK";
const READY_ERR_PREFIX: &str = "ERR: ";

/// Derives `<run_dir>/clip.ctl` alongside `view.sock`.
pub(crate) fn control_socket_path(view_socket: &Path) -> PathBuf {
    view_socket.parent().map_or_else(
        || PathBuf::from(HOLD_CTL_SOCKET),
        |dir| dir.join(HOLD_CTL_SOCKET),
    )
}

struct CtlSocketGuard {
    path: PathBuf,
    dev: u64,
    ino: u64,
}

impl Drop for CtlSocketGuard {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.path)
            && meta.dev() == self.dev
            && meta.ino() == self.ino
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Signals any running background `clipboard-hold` owner for `view_socket` to
/// drop its RFB connection and exit cleanly before a new clipboard owner starts.
pub(crate) fn stop_clipboard_holder(view_socket: &Path) {
    let ctl_path = control_socket_path(view_socket);
    let Ok(meta) = fs::symlink_metadata(&ctl_path) else {
        return;
    };
    if !meta.file_type().is_socket() {
        return;
    }
    if let Ok(mut stream) = UnixStream::connect(&ctl_path) {
        let _ = stream.set_read_timeout(Some(STOP_WAIT_TIMEOUT));
        let mut buf = [0u8; 1];
        // Wait until the old holder drops its RFB socket, unlinks `ctl_path`,
        // and closes this stop connection.
        let _ = stream.read(&mut buf);
    } else {
        let _ = fs::remove_file(&ctl_path);
    }
}

/// Spawns a detached background `anclav browser clipboard-hold` process that
/// keeps the RFB `ExtendedClipboard` connection alive after the CLI exits.
pub(crate) fn spawn_clipboard_holder(view_socket: &Path, text: &str) -> Result<()> {
    if text.len() > EXT_CLIP_MAX_TEXT_BYTES {
        bail!("clipboard text exceeds {EXT_CLIP_MAX_TEXT_BYTES} byte limit");
    }
    stop_clipboard_holder(view_socket);
    let exe = std::env::current_exe().context("locate anclav executable")?;
    let mut cmd = Command::new(exe);
    cmd.args(["browser", "clipboard-hold", "--"])
        .arg(view_socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = cmd.spawn().context("spawn clipboard holder")?;

    let write_res = child
        .stdin
        .take()
        .map_or(Ok(()), |mut stdin| stdin.write_all(text.as_bytes()));
    let mut line = String::new();
    let read_res = if let Some(stdout) = child.stdout.take() {
        BufReader::new(stdout)
            .take(4096)
            .read_line(&mut line)
            .map(|_| ())
    } else {
        Err(io::Error::other("clipboard holder stdout unavailable"))
    };
    let status = line.trim();
    if write_res.is_ok() && read_res.is_ok() && status == READY_OK {
        return Ok(());
    }
    let _ = child.kill();
    let exit = child.wait().ok();
    if let Some(msg) = status.strip_prefix(READY_ERR_PREFIX) {
        bail!("{msg}");
    }
    write_res.context("write text to clipboard holder stdin")?;
    read_res.context("read clipboard holder readiness status")?;
    bail!("clipboard holder exited before taking ownership ({exit:?})")
}

/// Entry point for the hidden `anclav browser clipboard-hold <view.sock>` helper.
pub(crate) fn run_holder(view_socket: &Path) -> Result<()> {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    run_holder_io(view_socket, &mut stdin, &mut stdout, HOLD_MAX_IDLE)
}

fn run_holder_io(
    view_socket: &Path,
    stdin: &mut impl Read,
    stdout: &mut impl Write,
    max_idle: Duration,
) -> Result<()> {
    let (mut session, ctl_listener, ctl_guard) = match setup_holder(view_socket, stdin) {
        Ok(ready) => {
            writeln!(stdout, "{READY_OK}")?;
            stdout.flush()?;
            ready
        }
        Err(err) => {
            let _ = writeln!(stdout, "{READY_ERR_PREFIX}{err:#}");
            let _ = stdout.flush();
            return Err(err);
        }
    };

    if session.ext_clipboard() {
        let mut stop_peer: Option<UnixStream> = None;
        session.hold_clipboard_until(max_idle, HOLD_POLL_INTERVAL, || {
            match ctl_listener.accept() {
                Ok((conn, _)) => {
                    stop_peer = Some(conn);
                    true
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => false,
                Err(_) => true,
            }
        });
        // Close RFB before unblocking `stop_clipboard_holder` so `Xvnc` processes
        // our disconnect before the next clipboard owner announces `NOTIFY`.
        drop(session);
        drop(ctl_listener);
        drop(ctl_guard);
        drop(stop_peer);
    }
    Ok(())
}

fn setup_holder(
    view_socket: &Path,
    stdin: &mut impl Read,
) -> Result<(RfbSession, UnixListener, CtlSocketGuard)> {
    let limit = u64::try_from(EXT_CLIP_MAX_TEXT_BYTES + 1).unwrap_or(u64::MAX);
    let mut raw = Zeroizing::new(Vec::new());
    stdin
        .take(limit)
        .read_to_end(&mut raw)
        .context("read clipboard text from stdin")?;
    if raw.len() > EXT_CLIP_MAX_TEXT_BYTES {
        bail!("clipboard text exceeds {EXT_CLIP_MAX_TEXT_BYTES} byte limit");
    }
    let text = Zeroizing::new(
        String::from_utf8(std::mem::take(&mut *raw)).context("clipboard text is not valid UTF-8")?,
    );
    let ctl_path = control_socket_path(view_socket);
    let (ctl_listener, ctl_guard) = bind_ctl_socket(&ctl_path)?;
    let mut session = RfbSession::connect(view_socket)?;
    session.clipboard_set(&text)?;
    Ok((session, ctl_listener, ctl_guard))
}

fn bind_ctl_socket(ctl_path: &Path) -> Result<(UnixListener, CtlSocketGuard)> {
    if let Ok(meta) = fs::symlink_metadata(ctl_path) {
        if !meta.file_type().is_socket() {
            bail!("refusing to replace non-socket {}", ctl_path.display());
        }
        let _ = fs::remove_file(ctl_path);
    }
    let listener = UnixListener::bind(ctl_path)
        .with_context(|| format!("bind {}", ctl_path.display()))?;
    let meta = fs::symlink_metadata(ctl_path)
        .with_context(|| format!("stat {}", ctl_path.display()))?;
    let guard = CtlSocketGuard {
        path: ctl_path.to_path_buf(),
        dev: meta.dev(),
        ino: meta.ino(),
    };
    fs::set_permissions(ctl_path, fs::Permissions::from_mode(0o600))
        .with_context(|| format!("chmod 0600 {}", ctl_path.display()))?;
    listener.set_nonblocking(true)?;
    Ok((listener, guard))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread;

    use super::*;

    struct NotifyWriter {
        tx: mpsc::Sender<String>,
        buf: Vec<u8>,
    }

    impl Write for NotifyWriter {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.buf.extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            let text = String::from_utf8_lossy(&self.buf).into_owned();
            let _ = self.tx.send(text);
            Ok(())
        }
    }

    fn spawn_mock_ext_xvnc(sock: &Path) -> Arc<Mutex<Vec<Vec<u8>>>> {
        let provides = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&provides);
        let listener = UnixListener::bind(sock).unwrap();
        thread::spawn(move || {
            let Ok((mut s, _)) = listener.accept() else {
                return;
            };
            let mut b12 = [0u8; 12];
            let mut b1 = [0u8; 1];
            let mut init = [0u8; 24];
            init[0..2].copy_from_slice(&640u16.to_be_bytes());
            init[2..4].copy_from_slice(&480u16.to_be_bytes());
            if s.write_all(b"RFB 003.008\n").is_err()
                || s.read_exact(&mut b12).is_err()
                || s.write_all(&[1, 1]).is_err()
                || s.read_exact(&mut b1).is_err()
                || s.write_all(&[0; 4]).is_err()
                || s.read_exact(&mut b1).is_err()
                || s.write_all(&init).is_err()
            {
                return;
            }
            while s.read_exact(&mut b1).is_ok() {
                match b1[0] {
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
                        let mut caps = vec![3, 0, 0, 0];
                        caps.extend_from_slice(&(-8i32).to_be_bytes());
                        caps.extend_from_slice(&0x1f00_0001u32.to_be_bytes());
                        caps.extend_from_slice(&0u32.to_be_bytes());
                        let _ = s.write_all(&caps);
                    }
                    6 => {
                        let mut hdr = [0u8; 7];
                        if s.read_exact(&mut hdr).is_err() {
                            break;
                        }
                        let signed = i32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]]);
                        if signed >= 0 {
                            break;
                        }
                        let mut body = vec![0u8; usize::try_from(signed.unsigned_abs()).unwrap()];
                        if s.read_exact(&mut body).is_err() {
                            break;
                        }
                        let flags = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                        if flags == ((1 << 27) | 1) {
                            let mut req = vec![3, 0, 0, 0];
                            req.extend_from_slice(&(-4i32).to_be_bytes());
                            req.extend_from_slice(&((1u32 << 25) | 1).to_be_bytes());
                            let _ = s.write_all(&req);
                        } else if flags == ((1 << 28) | 1) {
                            captured.lock().unwrap().push(body);
                        }
                    }
                    _ => break,
                }
            }
        });
        provides
    }

    #[test]
    fn holder_announces_serves_provide_and_stops_via_ctl_socket() {
        let dir = tempfile::tempdir().unwrap();
        let view = dir.path().join("view.sock");
        let ctl = control_socket_path(&view);
        let provides = spawn_mock_ext_xvnc(&view);

        let (tx, rx) = mpsc::channel();
        let view_bg = view.clone();
        let handle = thread::spawn(move || {
            let mut input = io::Cursor::new("Привет мир — 中文".as_bytes());
            let mut out = NotifyWriter { tx, buf: Vec::new() };
            run_holder_io(&view_bg, &mut input, &mut out, Duration::from_secs(10))
        });

        let ready = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(ready.trim(), READY_OK);
        let mode = fs::symlink_metadata(&ctl).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        // Give the holder a moment to serve the server's REQUEST -> PROVIDE.
        for _ in 0..40 {
            if !provides.lock().unwrap().is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(provides.lock().unwrap().len(), 1);

        stop_clipboard_holder(&view);
        handle.join().unwrap().unwrap();
        assert!(fs::symlink_metadata(&ctl).is_err(), "ctl socket must be cleaned up");
    }

    #[test]
    fn stop_removes_stale_socket_and_refuses_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let view = dir.path().join("view.sock");
        let ctl = control_socket_path(&view);

        // Stale socket is cleaned up.
        let listener = UnixListener::bind(&ctl).unwrap();
        drop(listener);
        assert!(fs::symlink_metadata(&ctl).is_ok());
        stop_clipboard_holder(&view);
        assert!(fs::symlink_metadata(&ctl).is_err());

        // Regular file is untouched by stop and rejected by bind.
        fs::write(&ctl, b"not-a-socket").unwrap();
        stop_clipboard_holder(&view);
        assert!(ctl.is_file());
        assert!(bind_ctl_socket(&ctl).is_err());
    }
}
