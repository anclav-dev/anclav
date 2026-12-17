//! SSH server entry tunnel tracking and PID-reuse-safe cleanup (ADR 0029).
//!
//! Tracks `ssh -N -D <run_dir/entry-ssh.sock>` via `ENTRY_SSH_PID` and verifies
//! the live process's full argv with `/bin/ps -ww` before sending `SIGTERM`.

use std::path::Path;
use std::time::Duration;

use crate::{LOCK_FILE, lock};

/// Local SOCKS5 Unix socket created by `ssh -N -D` when SSH server entry is active (ADR 0029).
pub const ENTRY_SSH_SOCKET: &str = "entry-ssh.sock";
/// PID file of the `ssh -N -D` process for SSH server entry, cleaned up when the VM stops.
pub const ENTRY_SSH_PID: &str = "entry-ssh.pid";
/// What the `ssh -N -D` process for SSH server entry says (its stderr): a file
/// rather than a pipe to the process that started it, which may end first.
pub const ENTRY_SSH_LOG: &str = "entry-ssh.log";

/// Checks that `needle` appears in `args` bounded on both sides by start/end or whitespace
/// so a socket path cannot match a longer prefix path (e.g. `entry-ssh.sock.bak`).
fn has_flag_value(args: &str, needle: &str) -> bool {
    let mut rest = args;
    while let Some(idx) = rest.find(needle) {
        let before_ok = idx == 0 || rest[..idx].ends_with(char::is_whitespace);
        let after = &rest[idx + needle.len()..];
        let after_ok = after.is_empty() || after.starts_with(char::is_whitespace);
        if before_ok && after_ok {
            return true;
        }
        rest = &rest[idx + 1..];
    }
    false
}

/// Verifies `/bin/ps -ww -p <pid> -o args=` output matches our `ssh -N -D <sock_path>`
/// entry tunnel so a recycled PID can never receive `SIGTERM`.
fn is_entry_ssh_args(args: &str, sock_path: &Path) -> bool {
    let args = args.trim();
    let Some(program) = args.split_whitespace().next() else {
        return false;
    };
    let is_ssh = Path::new(program).file_name().is_some_and(|n| n == "ssh");
    let sock = sock_path.to_string_lossy();
    is_ssh && (has_flag_value(args, &format!("-D {sock}")) || has_flag_value(args, &format!("-D{sock}")))
}

fn is_our_entry_ssh(pid: u32, sock_path: &Path) -> bool {
    // `-ww` disables column truncation (~80 cols when piped on macOS) so long
    // hardened `ssh -o ... -D <sock>` command lines are always read in full.
    let Ok(out) = std::process::Command::new("/bin/ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", "args="])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    is_entry_ssh_args(&String::from_utf8_lossy(&out.stdout), sock_path)
}

/// Terminates the SSH server entry process tracked by `ENTRY_SSH_PID` (if any)
/// after verifying the PID still belongs to our `ssh -D <run_dir/entry-ssh.sock>`,
/// and removes its PID and socket files. Safe to call repeatedly.
pub fn cleanup_entry_ssh(run_dir: &Path) {
    let pid_path = run_dir.join(ENTRY_SSH_PID);
    let sock_path = run_dir.join(ENTRY_SSH_SOCKET);
    if let Ok(text) = std::fs::read_to_string(&pid_path)
        && let Ok(pid) = text.trim().parse::<u32>()
        && pid > 1
        && is_our_entry_ssh(pid, &sock_path)
    {
        let _ = std::process::Command::new("/bin/kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
    let _ = std::fs::remove_file(pid_path);
    let _ = std::fs::remove_file(sock_path);
    let _ = std::fs::remove_file(run_dir.join(ENTRY_SSH_LOG));
}

/// How long a start's entry tunnel waits for its machine's VMM to appear; the
/// start's supervisor stops it past that.
pub const ENTRY_BOOT_GRACE: Duration = Duration::from_secs(120);

/// Ends `run_dir`'s entry tunnel when no VMM holds the directory and the tunnel
/// is older than [`ENTRY_BOOT_GRACE`]: a start that ended before its VMM was
/// spawned left it, and its supervisor went with it. A younger one is a start's
/// under way; one a VMM holds is the running machine's.
pub fn cleanup_orphan_entry_ssh(run_dir: &Path) {
    let old = std::fs::metadata(run_dir.join(ENTRY_SSH_PID))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age >= ENTRY_BOOT_GRACE);
    if old && !lock::is_held(&run_dir.join(LOCK_FILE)).unwrap_or(true) {
        cleanup_entry_ssh(run_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn entry_ssh_args_enforces_exact_token_boundaries() {
        let sock = Path::new("/tmp/anclav-run/p1/entry-ssh.sock");
        let other_sock = Path::new("/tmp/anclav-run/p2/entry-ssh.sock");
        let space_sock = Path::new("/Users/u/Application Support/anclav/p1/entry-ssh.sock");
        assert!(is_entry_ssh_args(
            "/usr/bin/ssh -F none -N -o ExitOnForwardFailure=yes -D /tmp/anclav-run/p1/entry-ssh.sock user@host",
            sock,
        ));
        assert!(is_entry_ssh_args(
            "ssh -N -D/tmp/anclav-run/p1/entry-ssh.sock",
            sock,
        ));
        assert!(is_entry_ssh_args(
            "/usr/bin/ssh -N -D /Users/u/Application Support/anclav/p1/entry-ssh.sock user@host",
            space_sock,
        ));
        // Prefix of a longer path must NOT match.
        assert!(!is_entry_ssh_args(
            "/usr/bin/ssh -N -D /tmp/anclav-run/p1/entry-ssh.sock.bak user@host",
            sock,
        ));
        assert!(!is_entry_ssh_args(
            "/usr/bin/ssh -N -D/tmp/anclav-run/p1/entry-ssh.sock2 user@host",
            sock,
        ));
        assert!(!is_entry_ssh_args(
            "/usr/bin/ssh -N --foo-D /tmp/anclav-run/p1/entry-ssh.sock user@host",
            sock,
        ));
        assert!(!is_entry_ssh_args(
            "/usr/bin/python3 -D /tmp/anclav-run/p1/entry-ssh.sock",
            sock,
        ));
        assert!(!is_entry_ssh_args("", sock));
        assert!(!is_entry_ssh_args(
            "/usr/bin/ssh -N -D /tmp/anclav-run/p1/entry-ssh.sock user@host",
            other_sock,
        ));
    }

    #[test]
    fn ps_ww_reads_untruncated_long_argv_and_cleanup_never_kills_reused_pids() {
        let dir = std::env::temp_dir().join(format!("anclav-pid-ww-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake_ssh = dir.join("ssh");
        std::os::unix::fs::symlink("/bin/sh", &fake_ssh).unwrap();

        let sock = dir.join(ENTRY_SSH_SOCKET);
        let pad = "a".repeat(160);
        // The stand-in says «ready» once it runs as itself (its argv is in place
        // from then on) and waits on its stdin: no fixed wait, nothing left behind.
        let mut child = Command::new(&fake_ssh)
            .args([
                "-c",
                "echo ready; read _",
                "ssh",
                "-F",
                "none",
                "-o",
                &format!("UserKnownHostsFile=/tmp/{pad}/known_hosts"),
                "-N",
                "-D",
                &sock.to_string_lossy(),
                "tunnel@example.com",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(child.stdout.take().unwrap()),
            &mut ready,
        )
        .unwrap();
        assert_eq!(ready, "ready\n");

        let pid = child.id();
        assert!(
            is_our_entry_ssh(pid, &sock),
            "ps -ww must read >160-char argv without truncating -D <sock>"
        );
        assert!(!is_our_entry_ssh(pid, &dir.join("entry-ssh.soc")));
        assert!(!is_our_entry_ssh(pid, &dir.join("other.sock")));

        // Writing our own PID (not an `ssh -D <sock>` process) must NOT kill us,
        // while still cleaning up the stale PID and socket files.
        let pid_file = dir.join(ENTRY_SSH_PID);
        std::fs::write(&pid_file, std::process::id().to_string()).unwrap();
        std::fs::write(&sock, b"").unwrap();
        cleanup_entry_ssh(&dir);
        assert!(!pid_file.exists());
        assert!(!sock.exists());

        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_an_old_tunnel_no_vmm_holds_is_an_orphan() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join(ENTRY_SSH_PID);
        let sock = dir.path().join(ENTRY_SSH_SOCKET);
        let tunnel = |age: Duration| {
            // A pid no process has: nothing is signalled, the files still go.
            std::fs::write(&pid_file, "2147483000").unwrap();
            std::fs::write(&sock, b"").unwrap();
            let then = std::time::SystemTime::now() - age;
            std::fs::File::options()
                .write(true)
                .open(&pid_file)
                .unwrap()
                .set_modified(then)
                .unwrap();
        };
        tunnel(Duration::from_secs(5));
        cleanup_orphan_entry_ssh(dir.path());
        assert!(pid_file.exists(), "a start's tunnel under way went");
        tunnel(ENTRY_BOOT_GRACE * 2);
        let vmm = lock::try_lock(&dir.path().join(LOCK_FILE)).unwrap().unwrap();
        cleanup_orphan_entry_ssh(dir.path());
        assert!(pid_file.exists(), "a running machine's tunnel went");
        drop(vmm);
        cleanup_orphan_entry_ssh(dir.path());
        assert!(!pid_file.exists() && !sock.exists(), "the orphan stayed");
    }
}
