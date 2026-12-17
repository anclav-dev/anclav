//! A machine's server link (ADR 0034, 0035): a process of its own, started with
//! the machine and ending with it, that reaches one of the person's servers the
//! way that server is kept now (directly, Tor, a proxy, WireGuard, another
//! server) for the machine's SSH exit or SSH entry hop. It listens on a socket
//! in the machine's run folder; the exit's `ssh` reaches it through the VMM's own
//! pipe ([`PIPE_FLAG`]), never a program named by data. When the server's way
//! changes, the link is made anew and every connection of the old one is cut:
//! nothing goes on the old way, nothing goes direct when the way fails.

use std::path::Path;

use crate::{LOCK_FILE, lock};

/// The exit link's socket in the run folder.
pub const EXIT_LINK_SOCKET: &str = "exit-link.sock";
/// The entry link's socket in the run folder: the entry's `ssh -N -D` reaches
/// its server through it.
pub const ENTRY_LINK_SOCKET: &str = "entry-link.sock";
/// The `anclav` command that runs a link.
pub const LINK_COMMAND: &str = "server-link";
/// `anclav-vmm <PIPE_FLAG> <socket>`: the VMM as the exit `ssh`'s `ProxyCommand`,
/// a pipe from its stdin and stdout to the link's socket.
pub const PIPE_FLAG: &str = "--link-pipe";

/// What a link is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRole {
    /// The SSH exit's server.
    Exit,
    /// The SSH entry hop's server (it also keeps the entry's `ssh -N -D`).
    Entry,
}

impl LinkRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exit => "exit",
            Self::Entry => "entry",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "exit" => Some(Self::Exit),
            "entry" => Some(Self::Entry),
            _ => None,
        }
    }

    pub const fn socket(self) -> &'static str {
        match self {
            Self::Exit => EXIT_LINK_SOCKET,
            Self::Entry => ENTRY_LINK_SOCKET,
        }
    }

    pub const fn pid_file(self) -> &'static str {
        match self {
            Self::Exit => "exit-link.pid",
            Self::Entry => "entry-link.pid",
        }
    }

    pub const fn log_file(self) -> &'static str {
        match self {
            Self::Exit => "exit-link.log",
            Self::Entry => "entry-link.log",
        }
    }
}

/// A link's arguments, in this order (the run folder may hold spaces).
pub fn link_args(run_dir: &Path, server: &str, role: LinkRole) -> Vec<std::ffi::OsString> {
    vec![
        LINK_COMMAND.into(),
        "--run".into(),
        run_dir.as_os_str().to_owned(),
        "--server".into(),
        server.into(),
        "--role".into(),
        role.as_str().into(),
    ]
}

/// Whether `args` (a process's command line) is `run_dir`'s link for `role`.
fn is_link_args(args: &str, run_dir: &Path, role: LinkRole) -> bool {
    let dir = run_dir.to_string_lossy();
    args.split_whitespace().any(|w| w == LINK_COMMAND)
        && args.contains(&format!(" --run {dir} --server "))
        && args.trim_end().ends_with(&format!("--role {}", role.as_str()))
}

fn is_our_link(pid: u32, run_dir: &Path, role: LinkRole) -> bool {
    let Ok(out) = std::process::Command::new("/bin/ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", "args="])
        .output()
    else {
        return false;
    };
    out.status.success() && is_link_args(&String::from_utf8_lossy(&out.stdout), run_dir, role)
}

/// The PID `run_dir`'s link for `role` runs as, when it does.
pub fn link_pid(run_dir: &Path, role: LinkRole) -> Option<u32> {
    let pid = std::fs::read_to_string(run_dir.join(role.pid_file()))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    (pid > 1 && is_our_link(pid, run_dir, role)).then_some(pid)
}

/// Ends `run_dir`'s link for `role` (only a process that is that link) and
/// removes its files; its connections end with it. Safe to call again.
pub fn stop_link(run_dir: &Path, role: LinkRole) {
    if let Some(pid) = link_pid(run_dir, role) {
        let _ = std::process::Command::new("/bin/kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
    let _ = std::fs::remove_file(run_dir.join(role.pid_file()));
    let _ = std::fs::remove_file(run_dir.join(role.socket()));
}

/// Ends both of `run_dir`'s links: the machine stopped.
pub fn cleanup_links(run_dir: &Path) {
    stop_link(run_dir, LinkRole::Exit);
    stop_link(run_dir, LinkRole::Entry);
}

/// Whether a VMM holds `run_dir` (its machine runs).
pub fn machine_runs(run_dir: &Path) -> bool {
    lock::is_held(&run_dir.join(LOCK_FILE)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_known_by_its_role_and_run_folder_only() {
        let dir = Path::new("/tmp/anclav-run/p1");
        let line = "/app/anclav server-link --run /tmp/anclav-run/p1 --server 0011223344556677 --role exit";
        assert!(is_link_args(line, dir, LinkRole::Exit));
        assert!(!is_link_args(line, dir, LinkRole::Entry));
        assert!(!is_link_args(
            line,
            Path::new("/tmp/anclav-run/p2"),
            LinkRole::Exit
        ));
        assert!(
            !is_link_args(line, Path::new("/tmp/anclav-run/p"), LinkRole::Exit),
            "a prefix is another folder"
        );
        let spaced = Path::new("/Users/u/Application Support/Anclav/run/p1");
        let line = "/app/anclav server-link --run /Users/u/Application Support/Anclav/run/p1 --server 00 --role entry";
        assert!(is_link_args(line, spaced, LinkRole::Entry));
        assert!(!is_link_args(
            "/usr/bin/ssh -D /tmp/anclav-run/p1/x --role exit",
            dir,
            LinkRole::Exit
        ));
        assert_eq!(LinkRole::parse("entry"), Some(LinkRole::Entry));
        assert_eq!(LinkRole::parse("other"), None);
    }
}
