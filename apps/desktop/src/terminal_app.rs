//! The system's terminal app, for «Open in Terminal»: macOS Terminal through
//! `open`; on Linux the desktop's terminal (`x-terminal-emulator`, the system's
//! choice on Debian and Ubuntu), else the first of the common ones installed.

use std::path::Path;
#[cfg(any(not(target_os = "macos"), test))]
use std::path::PathBuf;
use std::process::Command;

use crate::error::{Code, CommandError, CommandResult};

/// Linux terminals in the order tried, with the option before the program
/// they run (none: the program follows the terminal's own options).
#[cfg(any(not(target_os = "macos"), test))]
const LINUX_TERMINALS: &[(&str, Option<&str>)] = &[
    ("x-terminal-emulator", Some("-e")),
    ("gnome-terminal", Some("--")),
    ("konsole", Some("-e")),
    ("xfce4-terminal", Some("-x")),
    ("kitty", None),
    ("alacritty", Some("-e")),
    ("foot", None),
    ("xterm", Some("-e")),
];

/// macOS Terminal, where the system keeps it.
#[cfg(target_os = "macos")]
const MAC_TERMINAL: &str = "/System/Applications/Utilities/Terminal.app";

/// The command that opens the system's terminal running `script`; `None`
/// when no terminal is installed.
pub fn command(script: &Path) -> Option<Command> {
    #[cfg(target_os = "macos")]
    {
        Path::new(MAC_TERMINAL).is_dir().then(|| {
            let mut open = Command::new("/usr/bin/open");
            open.arg("-a").arg(MAC_TERMINAL).arg(script);
            open
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).filter(|d| d.is_absolute()).collect();
        linux_command(&dirs, script)
    }
}

/// The first of [`LINUX_TERMINALS`] found in `dirs`, running `script`.
#[cfg(any(not(target_os = "macos"), test))]
fn linux_command(dirs: &[PathBuf], script: &Path) -> Option<Command> {
    LINUX_TERMINALS.iter().find_map(|(name, option)| {
        let program = dirs.iter().map(|d| d.join(name)).find(|p| is_program(p))?;
        let mut cmd = crate::host_program::command(program);
        cmd.args(option.iter()).arg(script);
        Some(cmd)
    })
}

#[cfg(any(not(target_os = "macos"), test))]
fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Starts the terminal for the person ([`crate::host_program::launch`]).
pub fn launch(cmd: Command) -> CommandResult<()> {
    crate::host_program::launch(cmd, || CommandError::new(Code::TerminalAppFailed))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn program(dir: &Path, name: &str) {
        let p = dir.join(name);
        std::fs::write(&p, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn argv(cmd: &Command) -> Vec<String> {
        std::iter::once(cmd.get_program())
            .chain(cmd.get_args())
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_desktop_s_terminal_comes_first_then_the_common_ones() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = vec![dir.path().to_path_buf()];
        let script = Path::new("/data/terminal/p1.command");
        assert!(linux_command(&dirs, script).is_none(), "no terminal installed");

        program(dir.path(), "xterm");
        std::fs::write(dir.path().join("konsole"), "not a program").unwrap();
        let xterm = dir.path().join("xterm").display().to_string();
        assert_eq!(
            argv(&linux_command(&dirs, script).unwrap()),
            [&xterm, "-e", "/data/terminal/p1.command"]
        );

        program(dir.path(), "kitty");
        let kitty = dir.path().join("kitty").display().to_string();
        assert_eq!(
            argv(&linux_command(&dirs, script).unwrap()),
            [&kitty, "/data/terminal/p1.command"]
        );

        program(dir.path(), "x-terminal-emulator");
        let x = dir.path().join("x-terminal-emulator").display().to_string();
        assert_eq!(
            argv(&linux_command(&dirs, script).unwrap()),
            [&x, "-e", "/data/terminal/p1.command"]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_opens_terminal_with_the_script() {
        let cmd = command(Path::new("/d/p1.command")).unwrap();
        assert_eq!(argv(&cmd), ["/usr/bin/open", "-a", MAC_TERMINAL, "/d/p1.command"]);
    }
}
