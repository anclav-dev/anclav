//! The system's `diff`: how a file on this computer differs from the machine's
//! version of it (a project file held for review, ADR 0006).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use anclav_app::{AdapterError, TextDiff};

/// The system's `diff`.
const DIFF: &str = "/usr/bin/diff";
/// `diff`'s status when the files differ (0: the same, 2: trouble).
const DIFF_DIFFERENT: i32 = 1;

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemDiff;

impl TextDiff for SystemDiff {
    fn unified(&self, here: &Path, path: &str, text: &str) -> Result<String, AdapterError> {
        let local_arg = match here.symlink_metadata() {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!("{path} on this computer is a symlink").into());
            }
            Ok(m) if m.file_type().is_file() => here,
            _ => Path::new("/dev/null"),
        };
        let mut diff = Command::new(DIFF)
            .args([
                "-u",
                "--label",
                &format!("computer/{path}"),
                "--label",
                &format!("machine/{path}"),
            ])
            .arg(local_arg)
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = diff.stdin.take();
        let out = std::thread::scope(|s| -> std::io::Result<std::process::Output> {
            // Write stdin concurrently while reading stdout so diffs >64 KiB never deadlock.
            let writer = s.spawn(move || {
                if let Some(mut input) = stdin {
                    let _ = input.write_all(text.as_bytes());
                }
            });
            let out = diff.wait_with_output();
            let _ = writer.join();
            out
        })?;
        match out.status.code() {
            Some(0 | DIFF_DIFFERENT) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
            _ => Err(format!("diff could not compare {path}").into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_diff_shows_the_machines_version_against_the_file_here() {
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join(".mcp.json");
        std::fs::write(&here, "{}\n").unwrap();
        let diff = SystemDiff
            .unified(&here, ".mcp.json", "{\"servers\": 1}\n")
            .unwrap();
        assert!(diff.starts_with("--- computer/.mcp.json"), "{diff}");
        assert!(diff.contains("+++ machine/.mcp.json"), "{diff}");
        assert!(diff.contains("-{}\n+{\"servers\": 1}\n"), "{diff}");
        // A file this computer does not have yet: all of it is new.
        let new = SystemDiff
            .unified(&dir.path().join("none"), "none", "x\n")
            .unwrap();
        assert!(new.ends_with("+x\n"), "{new}");
        assert_eq!(SystemDiff.unified(&here, ".mcp.json", "{}\n").unwrap(), "");
    }

    #[test]
    fn diff_refuses_symlinks_and_handles_large_inputs_without_deadlock() {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret.txt");
        std::fs::write(&secret, "top-secret\n").unwrap();
        let link = dir.path().join(".mcp.json");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        assert!(SystemDiff.unified(&link, ".mcp.json", "{}\n").is_err());

        // >128 KiB differing text exceeds OS pipe buffer (64 KiB) and must not deadlock.
        let big_here = dir.path().join("big.json");
        let mut old = String::new();
        let mut new = String::new();
        for i in 0..4000 {
            use std::fmt::Write as _;
            let _ = writeln!(old, "old-line-{i:05}");
            let _ = writeln!(new, "new-line-{i:05}");
        }
        std::fs::write(&big_here, &old).unwrap();
        let diff = SystemDiff.unified(&big_here, "big.json", &new).unwrap();
        assert!(diff.contains("-old-line-00000\n"));
        assert!(diff.contains("+new-line-03999\n"));
    }
}
