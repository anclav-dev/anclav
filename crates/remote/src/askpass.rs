//! The account's password for one login (ADR 0019), handed to ssh without a
//! command line, an environment or a file: ssh runs its askpass program (the
//! app's own `anclav`, [`askpass_reply`]), which reads the password from a
//! socket in the app's private run folder. The app answers there once; the
//! socket and its copy of the password go when the login ends.

use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use zeroize::Zeroizing;

use crate::agent;
use crate::command_login::ASKPASS_SOCKET;

const POLL: Duration = Duration::from_millis(20);
/// How long the askpass program waits for the app's answer.
const READ_LIMIT: Duration = Duration::from_secs(10);
/// No password is longer.
const ANSWER_MAX: u64 = 4096;

/// The app's side: answers the first connection with the password, then no one.
#[derive(Debug)]
pub(crate) struct OneAnswer {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl OneAnswer {
    pub(crate) fn serve(path: &Path, password: &str) -> io::Result<Self> {
        use std::os::unix::fs::PermissionsExt;
        agent::remove(path)?;
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let mut answer = Zeroizing::new(Vec::with_capacity(password.len() + 1));
        answer.extend_from_slice(password.as_bytes());
        answer.push(b'\n');
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut asker, _)) => {
                        let _ = asker.set_nonblocking(false);
                        let _ = asker.write_all(&answer);
                        return;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(POLL),
                    Err(_) => return,
                }
            }
        });
        Ok(Self {
            path: path.to_owned(),
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for OneAnswer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = agent::remove(&self.path);
    }
}

/// When ssh runs this program as its askpass (`ANCLAV_ASKPASS` names the
/// app's socket, the one argument is ssh's prompt): prints the app's answer
/// and gives the exit code. `None`: this is no askpass run.
pub fn askpass_reply() -> Option<u8> {
    let socket = std::env::var_os(ASKPASS_SOCKET)?;
    let mut args = std::env::args_os().skip(1);
    let prompt = args.next()?;
    if args.next().is_some() {
        return None;
    }
    let stdout = io::stdout();
    Some(reply(
        &prompt.to_string_lossy(),
        Path::new(&socket),
        &mut stdout.lock(),
    ))
}

/// Answers `prompt` with what the app says on `socket`: only a password, never
/// a question to confirm (ssh's yes/no) or a key's passphrase.
fn reply(prompt: &str, socket: &Path, out: &mut impl Write) -> u8 {
    let asked = prompt.to_ascii_lowercase();
    if asked.contains("yes/no") || asked.contains("passphrase") {
        return 1;
    }
    let Ok(stream) = UnixStream::connect(socket) else {
        return 1;
    };
    if stream.set_read_timeout(Some(READ_LIMIT)).is_err() {
        return 1;
    }
    let mut answer = Zeroizing::new(Vec::new());
    if stream.take(ANSWER_MAX).read_to_end(&mut answer).is_err() || answer.is_empty() {
        return 1;
    }
    if out.write_all(&answer).and_then(|()| out.flush()).is_err() {
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_password_is_answered_once_then_the_socket_goes() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let socket = dir.path().join("s.ask");
        let served = OneAnswer::serve(&socket, "correct horse").unwrap();
        let mut out = Vec::new();
        assert_eq!(reply("root@box's password: ", &socket, &mut out), 0);
        assert_eq!(out, b"correct horse\n");
        let mut again = Vec::new();
        assert_eq!(
            reply("(root@box) Password: ", &socket, &mut again),
            1,
            "only once"
        );
        assert!(again.is_empty());
        drop(served);
        assert!(!socket.exists(), "the socket goes with the login");
    }

    #[test]
    fn a_confirmation_or_a_passphrase_is_never_answered() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let socket = dir.path().join("s.ask");
        let _served = OneAnswer::serve(&socket, "secret").unwrap();
        for prompt in [
            "Are you sure you want to continue connecting (yes/no/[fingerprint])? ",
            "Enter passphrase for key '/home/me/.ssh/id_ed25519': ",
        ] {
            let mut out = Vec::new();
            assert_eq!(reply(prompt, &socket, &mut out), 1, "{prompt}");
            assert!(out.is_empty());
        }
        let mut out = Vec::new();
        assert_eq!(
            reply("Password: ", &socket, &mut out),
            0,
            "still there for the password"
        );
    }

    #[test]
    fn no_socket_no_answer() {
        let mut out = Vec::new();
        assert_eq!(reply("Password: ", Path::new("/nonexistent/s.ask"), &mut out), 1);
        assert!(out.is_empty());
    }
}
