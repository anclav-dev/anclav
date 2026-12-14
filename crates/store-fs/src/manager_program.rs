//! Runs a password manager's command-line program (`op`, `bw`) the one safe way
//! (ADR 0021): secrets go in through its stdin only, never as an argument; what
//! it prints is held in memory that is wiped when dropped, and its error output is
//! only ever classified, never shown or logged (it may quote an item). The
//! program is found in absolute folders only and runs with a fixed `PATH`, so a
//! folder of the moment (`.`, a project's `node_modules/.bin`) never stands in
//! for it or for what it runs (Homebrew's `bw` is a script that runs `node`).

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anclav_app::{StoreError, StoreKind};
use zeroize::Zeroizing;

/// Where a manager's app asks the person to confirm (Touch ID, the master
/// password): long enough for that, short enough not to hang a start. One
/// deadline for the whole call.
const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// How often a running program is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// Where Homebrew and the managers' own installers put the programs: an app
/// started from the Finder has a short `PATH`.
const USUAL_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
/// The system's own programs, always on the child's `PATH`.
const SYSTEM_DIRS: [&str; 2] = ["/usr/bin", "/bin"];

/// The folders a program is looked for in, in order: absolute ones only.
#[derive(Debug, Clone)]
pub struct ProgramDirs(Vec<PathBuf>);

impl ProgramDirs {
    /// The absolute folders of `PATH`, then the usual install folders.
    pub fn from_env() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).filter(|d| d.is_absolute()).collect();
        dirs.extend(USUAL_DIRS.iter().map(PathBuf::from));
        Self(dirs)
    }

    /// Only these folders (tests, with fake programs).
    pub fn only(dirs: Vec<PathBuf>) -> Self {
        Self(dirs.into_iter().filter(|d| d.is_absolute()).collect())
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        self.0.iter().map(|d| d.join(name)).find(|p| is_program(p))
    }
}

fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The child's `PATH`: the program's own folder, the system's, Homebrew's.
fn child_path(program: &Path) -> OsString {
    let mut dirs: Vec<PathBuf> = program.parent().map(Path::to_path_buf).into_iter().collect();
    dirs.extend(SYSTEM_DIRS.iter().chain(&USUAL_DIRS).map(PathBuf::from));
    dirs.dedup();
    std::env::join_paths(dirs).unwrap_or_default()
}

/// What a run printed; `out` may hold secrets and is wiped when dropped.
pub struct Ran {
    pub ok: bool,
    pub code: Option<i32>,
    pub out: Zeroizing<Vec<u8>>,
    /// Lower case, for classifying only.
    pub err: Zeroizing<String>,
}

impl std::fmt::Debug for Ran {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ran")
            .field("ok", &self.ok)
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

impl Ran {
    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.out).unwrap_or_default()
    }
}

/// One manager's program.
#[derive(Debug, Clone)]
pub struct Program {
    pub kind: StoreKind,
    name: &'static str,
    dirs: ProgramDirs,
}

/// A pipe read to its end on a thread of its own.
fn drain(
    pipe: Option<impl Read + Send + 'static>,
    tx: mpsc::Sender<(bool, Zeroizing<Vec<u8>>)>,
    is_out: bool,
) {
    std::thread::spawn(move || {
        let mut got = Zeroizing::new(Vec::new());
        if let Some(mut pipe) = pipe {
            drop(pipe.read_to_end(&mut got));
        }
        drop(tx.send((is_out, got)));
    });
}

impl Program {
    pub fn new(kind: StoreKind, name: &'static str, dirs: ProgramDirs) -> Self {
        Self { kind, name, dirs }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.dirs.find(self.name)
    }

    pub fn failed(&self, what: &str) -> StoreError {
        StoreError::Failed(self.kind, what.to_owned())
    }

    /// Runs it with `args` (never a secret), `input` on its stdin, and `env` added
    /// to (and `unset` taken from) its environment; [`ANSWER_WITHIN`] at most for
    /// all of it, then it is stopped.
    pub fn run(
        &self,
        args: &[&str],
        input: Option<&[u8]>,
        env: &[(&str, &str)],
        unset: &[&str],
    ) -> Result<Ran, StoreError> {
        let deadline = Instant::now() + ANSWER_WITHIN;
        let path = self.path().ok_or(StoreError::NoProgram(self.kind))?;
        let mut command = Command::new(&path);
        command
            .args(args)
            .env("PATH", child_path(&path))
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in unset {
            command.env_remove(name);
        }
        for (name, value) in env {
            command.env(name, value);
        }
        let mut child = command
            .spawn()
            .map_err(|_| self.failed("its program did not start"))?;
        if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
            let input = Zeroizing::new(input.to_vec());
            // Its own thread: a program that answers before reading all of it
            // never leaves us both waiting.
            std::thread::spawn(move || drop(stdin.write_all(&input)));
        }
        let (tx, rx) = mpsc::channel();
        drain(child.stdout.take(), tx.clone(), true);
        drain(child.stderr.take(), tx, false);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(LOOK_EVERY),
                Ok(None) => {
                    drop(child.kill());
                    drop(child.wait());
                    return Err(StoreError::Late(self.kind));
                }
                Err(_) => return Err(self.failed("its program could not be waited for")),
            }
        };
        let (mut out, mut err) = (Zeroizing::new(Vec::new()), Zeroizing::new(Vec::new()));
        for _ in 0..2 {
            // A child of the program may still hold its output: not past the deadline.
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok((true, got)) => out = got,
                Ok((false, got)) => err = got,
                Err(_) => return Err(StoreError::Late(self.kind)),
            }
        }
        Ok(Ran {
            ok: status.success(),
            code: status.code(),
            out,
            err: Zeroizing::new(String::from_utf8_lossy(&err).to_lowercase()),
        })
    }

    /// The first line its `--version` prints.
    pub fn version(&self) -> Result<String, StoreError> {
        let ran = self.run(&["--version"], None, &[], &[])?;
        Ok(ran.text().lines().next().unwrap_or_default().trim().to_owned())
    }

    /// A run that did not succeed, in our words.
    pub fn exited(&self, ran: &Ran) -> StoreError {
        let code = ran.code.map_or_else(|| "a signal".to_owned(), |c| c.to_string());
        self.failed(&format!("its program ended with {code}"))
    }
}

/// Only `dir`: where a test puts its fake programs.
#[cfg(test)]
pub fn dirs_of(dir: &Path) -> ProgramDirs {
    ProgramDirs::only(vec![dir.to_path_buf()])
}
