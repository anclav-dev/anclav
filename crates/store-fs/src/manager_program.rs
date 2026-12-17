//! Runs a password manager's command-line program (`op`, `bw`) the one safe way
//! (ADR 0021): secrets go in through its stdin only, never as an argument; what
//! it prints is held in memory that is wiped when dropped, and its error output is
//! only ever classified, never shown or logged (it may quote an item). The
//! program is found and run as every host program is ([`anclav_host_program`]).

use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use anclav_app::{StoreError, StoreKind};
pub use anclav_host_program::ProgramDirs;
pub(crate) use anclav_host_program::host_command;
use anclav_host_program::{
    RunError, RunLimits, child_path, run_bounded_zeroizing, run_bounded_zeroizing_with_stdin,
};
use zeroize::Zeroizing;

/// Where a manager's app asks the person to confirm (Touch ID, the master
/// password): long enough for that, short enough not to hang a start. One
/// deadline for the whole call.
const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// Upper bound on stdout captured from a password manager CLI (16 MiB).
const STDOUT_CAP: usize = 16 * 1024 * 1024;
/// Upper bound on stderr captured from a password manager CLI (1 MiB).
const STDERR_CAP: usize = 1024 * 1024;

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
        let path = self.path().ok_or(StoreError::NoProgram(self.kind))?;
        let mut command = Command::new(&path);
        command.args(args).env("PATH", child_path(&path));
        for name in unset {
            command.env_remove(name);
        }
        for (name, value) in env {
            command.env(name, value);
        }
        let limits = RunLimits::new(ANSWER_WITHIN, STDOUT_CAP, STDERR_CAP);
        let ran = match input {
            Some(bytes) => {
                let payload = Zeroizing::new(bytes.to_vec());
                run_bounded_zeroizing_with_stdin(&mut command, limits, move |mut stdin| {
                    drop(stdin.write_all(&payload));
                })
            }
            None => run_bounded_zeroizing(&mut command, limits),
        };
        let out = match ran {
            Ok(out) => out,
            Err(RunError::Spawn(_)) => return Err(self.failed("its program did not start")),
            Err(RunError::Wait(_)) => return Err(self.failed("its program could not be waited for")),
            Err(RunError::TimedOut) => return Err(StoreError::Late(self.kind)),
        };
        Ok(Ran {
            ok: out.status.success(),
            code: out.status.code(),
            out: out.stdout,
            err: lossy_ascii_lowercase(&out.stderr),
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

/// Decodes stderr bytes lossily and ASCII-lowercases directly into a single
/// pre-sized `Zeroizing<String>` (never allocating an unscrubbed `Cow::Owned`).
fn lossy_ascii_lowercase(bytes: &[u8]) -> Zeroizing<String> {
    let cap: usize = bytes
        .utf8_chunks()
        .map(|chunk| {
            chunk.valid().len()
                + usize::from(!chunk.invalid().is_empty()) * char::REPLACEMENT_CHARACTER.len_utf8()
        })
        .sum();
    let mut out = Zeroizing::new(String::with_capacity(cap));
    for chunk in bytes.utf8_chunks() {
        for ch in chunk.valid().chars() {
            out.push(ch.to_ascii_lowercase());
        }
        if !chunk.invalid().is_empty() {
            out.push(char::REPLACEMENT_CHARACTER);
        }
    }
    out
}

/// Only `dir`: where a test puts its fake programs.
#[cfg(test)]
pub fn dirs_of(dir: &std::path::Path) -> ProgramDirs {
    ProgramDirs::only(vec![dir.to_path_buf()])
}

#[cfg(test)]
mod tests {
    use super::lossy_ascii_lowercase;

    #[test]
    fn lossy_ascii_lowercase_handles_valid_and_invalid_utf8_without_reallocation() {
        let valid = lossy_ascii_lowercase(b"Vault Is LOCKED\n");
        assert_eq!(valid.as_str(), "vault is locked\n");

        let mixed = lossy_ascii_lowercase(b"ERR:\xff\xfeSecret\x80OK");
        assert_eq!(mixed.as_str(), "err:\u{FFFD}\u{FFFD}secret\u{FFFD}ok");
        assert_eq!(mixed.capacity(), mixed.len());
    }
}
