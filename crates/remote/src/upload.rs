//! Verified remote file upload over `ControlMaster` SSH: per-process `.part.$$`
//! staging, distinct remote exit codes, and one automatic retry on transient
//! checksum/truncation mismatch.

use std::path::Path;
use std::process::{Output, Stdio};

use anclav_domain::Server;

use crate::bounded::{self, upload_limits};
use crate::command::{plain_remote, remote, send};
use crate::{Result, SshRemote};

/// Initial attempt plus one automatic retry on transient transfer mismatch.
const UPLOAD_ATTEMPTS: usize = 2;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UploadOutcome {
    Ok,
    RetryableMismatch(String),
    Fatal(String),
}

/// Builds the POSIX `sh` upload pipeline for a validated `plain_remote` path and
/// lowercase 64-hex `sha256`.
pub(crate) fn upload_script(remote_path: &str, sha256: &str) -> String {
    format!(
        "sh -c 'umask 077; p={remote_path}.part.$$; trap \"rm -f $p\" EXIT; \
         cat > \"$p\" || {{ rm -f \"$p\"; exit 4; }}; \
         s=$( (command -v sha256sum >/dev/null 2>&1 && sha256sum || shasum -a 256) < \"$p\" | cut -d\" \" -f1 ); \
         [ \"$s\" = {sha256} ] || {{ rm -f \"$p\"; exit 3; }}; \
         [ ! -d {remote_path} ] && mv \"$p\" {remote_path} || {{ rm -f \"$p\"; exit 5; }}'"
    )
}

/// Maps remote shell exit status and `stderr` to a retryable or fatal outcome.
pub(crate) fn classify_output(remote_path: &str, out: &Output) -> UploadOutcome {
    let stderr = String::from_utf8_lossy(&out.stderr);
    classify_status(remote_path, out.status.code(), stderr.trim())
}

fn classify_status(remote_path: &str, code: Option<i32>, stderr: &str) -> UploadOutcome {
    match code {
        Some(0) => UploadOutcome::Ok,
        Some(3) => {
            let msg = if stderr.is_empty() {
                format!("{remote_path}: the copy on the server differs; removed")
            } else {
                format!("{remote_path}: the copy on the server differs; removed ({stderr})")
            };
            UploadOutcome::RetryableMismatch(msg)
        }
        Some(4) => {
            let detail = if stderr.is_empty() { "write failed" } else { stderr };
            UploadOutcome::Fatal(format!("upload write {remote_path}: {detail}"))
        }
        Some(5) => {
            let detail = if stderr.is_empty() {
                "rename failed"
            } else {
                stderr
            };
            UploadOutcome::Fatal(format!("upload move {remote_path}: {detail}"))
        }
        other => {
            let msg = if stderr.is_empty() {
                format!("upload: exited with {other:?}")
            } else {
                format!("upload: {stderr}")
            };
            UploadOutcome::Fatal(msg)
        }
    }
}

/// Runs `attempt` up to [`UPLOAD_ATTEMPTS`] times, retrying only on
/// [`UploadOutcome::RetryableMismatch`] and resetting progress to `0` first.
pub(crate) fn run_with_retry<F>(sent: &mut dyn FnMut(u64), mut attempt: F) -> Result<()>
where
    F: FnMut(&mut dyn FnMut(u64)) -> Result<UploadOutcome>,
{
    let mut last_err = String::new();
    for try_idx in 0..UPLOAD_ATTEMPTS {
        if try_idx > 0 {
            sent(0);
        }
        match attempt(sent)? {
            UploadOutcome::Ok => return Ok(()),
            UploadOutcome::RetryableMismatch(msg) => last_err = msg,
            UploadOutcome::Fatal(msg) => return Err(msg.into()),
        }
    }
    Err(last_err.into())
}

impl SshRemote {
    pub(crate) fn upload_file(
        &self,
        server: &Server,
        local: &Path,
        remote_path: &str,
        sha256: &str,
        sent: &mut dyn FnMut(u64),
    ) -> Result<()> {
        plain_remote(remote_path)?;
        if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("not a sha256".into());
        }
        let expected = sha256.to_ascii_lowercase();
        let script = upload_script(remote_path, &expected);
        run_with_retry(sent, |progress| {
            self.upload_once(server, local, remote_path, &script, progress)
        })
    }

    fn upload_once(
        &self,
        server: &Server,
        local: &Path,
        remote_path: &str,
        script: &str,
        sent: &mut dyn FnMut(u64),
    ) -> Result<UploadOutcome> {
        self.master(server)?;
        let mut file = std::fs::File::open(local)?;
        let size = file.metadata()?.len();
        let call = self.call(server, &[]);
        let child = call
            .command()
            .arg(remote(script))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let feed: bounded::Feed = Box::new(move |input, told| send(&mut file, input, told));
        let out = bounded::finish(child, upload_limits(size), feed, sent)?;
        drop(call);
        Ok(classify_output(remote_path, &out))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    use super::*;

    const WRONG_SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    fn sha256_hex(bytes: &[u8]) -> String {
        let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
        anclav_domain::hex_encode(digest.as_ref())
    }

    fn run_local_script(remote_path: &str, sha: &str, payload: &[u8]) -> Output {
        let script = upload_script(remote_path, sha);
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg(&script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(payload).unwrap();
        child.wait_with_output().unwrap()
    }

    fn has_part_files(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(std::result::Result::ok)
            .any(|e| e.file_name().to_string_lossy().contains(".part."))
    }

    #[test]
    fn upload_script_uses_unique_pid_temp_file_and_distinct_exit_codes() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("part.tar.gz");
        let target_str = target.to_str().unwrap();
        let hello_sha = sha256_hex(b"hello-upload");

        let script = upload_script(target_str, &hello_sha);
        assert!(script.contains(".part.$$"), "{script}");
        assert!(script.contains("$( (command -v sha256sum"), "{script}");

        // 1. Matching sha256 succeeds, creates 0600 file, leaves no .part.* files.
        let out = run_local_script(target_str, &hello_sha, b"hello-upload");
        assert_eq!(classify_output(target_str, &out), UploadOutcome::Ok);
        assert_eq!(std::fs::read(&target).unwrap(), b"hello-upload");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(!has_part_files(dir.path()));

        // 2. Checksum mismatch returns RetryableMismatch (exit 3) and removes temp file.
        let bad = dir.path().join("bad.tar.gz");
        let bad_str = bad.to_str().unwrap();
        let out = run_local_script(bad_str, WRONG_SHA, b"hello-upload");
        assert_eq!(out.status.code(), Some(3));
        assert!(matches!(
            classify_output(bad_str, &out),
            UploadOutcome::RetryableMismatch(_)
        ));
        assert!(!bad.exists());
        assert!(!has_part_files(dir.path()));

        // 3. Write failure (missing parent dir) exits 4 (Fatal) with stderr, not exit 3.
        let missing = dir.path().join("no-such-dir").join("file.tar.gz");
        let missing_str = missing.to_str().unwrap();
        let out = run_local_script(missing_str, &hello_sha, b"hello-upload");
        assert_eq!(out.status.code(), Some(4));
        assert!(matches!(
            classify_output(missing_str, &out),
            UploadOutcome::Fatal(ref msg) if msg.contains("upload write")
        ));

        // 4. Rename failure (target is a non-empty directory) exits 5 (Fatal) and cleans up .part.$$.
        let dir_target = dir.path().join("occupied-dir");
        std::fs::create_dir(&dir_target).unwrap();
        std::fs::write(dir_target.join("keep"), b"x").unwrap();
        let dir_target_str = dir_target.to_str().unwrap();
        let out = run_local_script(dir_target_str, &hello_sha, b"hello-upload");
        assert_eq!(out.status.code(), Some(5));
        assert!(matches!(
            classify_output(dir_target_str, &out),
            UploadOutcome::Fatal(ref msg) if msg.contains("upload move")
        ));
        assert!(!has_part_files(dir.path()));
    }

    #[test]
    fn retry_runs_once_on_mismatch_and_never_on_fatal() {
        let mut progress = Vec::new();
        let mut calls = 0usize;
        let ok = run_with_retry(&mut |n| progress.push(n), |sent| {
            calls += 1;
            sent(100);
            if calls == 1 {
                Ok(UploadOutcome::RetryableMismatch("mismatch".into()))
            } else {
                Ok(UploadOutcome::Ok)
            }
        });
        assert!(ok.is_ok());
        assert_eq!(calls, 2);
        assert_eq!(progress, vec![100, 0, 100]);

        // Two mismatches fail with the mismatch message.
        let mut calls = 0usize;
        let err = run_with_retry(&mut |_| {}, |_| {
            calls += 1;
            Ok(UploadOutcome::RetryableMismatch("still differs".into()))
        })
        .unwrap_err();
        assert_eq!(calls, 2);
        assert!(err.to_string().contains("still differs"));

        // Fatal errors (e.g. exit 4/5) do not retry.
        let mut calls = 0usize;
        let err = run_with_retry(&mut |_| {}, |_| {
            calls += 1;
            Ok(UploadOutcome::Fatal("disk full".into()))
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert!(err.to_string().contains("disk full"));
    }
}
