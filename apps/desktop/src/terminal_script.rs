//! The profile's ssh command to copy, and «Open in Terminal»: the same command
//! opened in the system's Terminal. What it leaves there: a script that
//! shows the profile's greeting and runs ssh, and the greeting beside it as a
//! file. The script holds the ssh line and nothing else of the profile: the
//! greeting is a file it prints by a path derived from its own name, so no name
//! or fact of the profile is ever put into shell text.

use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::AppHandle;

use crate::Shared;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

/// The scripts directory holds private scripts and greetings: owner only.
const DIR_MODE: u32 = 0o700;
/// The script runs; nobody else may read or change it.
const SCRIPT_MODE: u32 = 0o700;
/// The greeting holds the profile's facts: for its owner only.
const GREETING_MODE: u32 = 0o600;

const SCRIPT_EXT: &str = "command";
const GREETING_EXT: &str = "greeting";

/// The files of one profile in `dir`: the script and its greeting.
pub struct Files {
    pub script: PathBuf,
    greeting: PathBuf,
}

impl Files {
    pub fn new(dir: &Path, profile_id: &str) -> Self {
        Self {
            script: dir.join(format!("{profile_id}.{SCRIPT_EXT}")),
            greeting: dir.join(format!("{profile_id}.{GREETING_EXT}")),
        }
    }

    /// Writes the script for `line` (the ssh command) and the greeting (none:
    /// the setting is off, and an earlier one goes).
    pub fn write(&self, line: &str, greeting: Option<&str>) -> io::Result<()> {
        match greeting {
            Some(text) => write_private(&self.greeting, text, GREETING_MODE)?,
            None => match std::fs::remove_file(&self.greeting) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            },
        }
        write_private(&self.script, &script(line), SCRIPT_MODE)
    }

    /// Removes both (a deleted profile's greeting names its machine and exit).
    pub fn remove(&self) -> io::Result<()> {
        for path in [&self.greeting, &self.script] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}

fn write_private(path: &Path, text: &str, mode: u32) -> io::Result<()> {
    // Removed first so the file is made with its mode, never wider for a moment.
    let _ = std::fs::remove_file(path);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    io::Write::write_all(&mut file, text.as_bytes())?;
    // The umask may have narrowed the mode, never widened it; this settles it.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// The script: the greeting if its file is there (the path is the script's own
/// with the other extension), then ssh. The line may start with variables
/// (`TERM=… ssh …`), which `exec` would take for the program's name: `env` sets
/// them, then runs the command.
fn script(line: &str) -> String {
    format!("#!/bin/sh\nclear\ncat \"${{0%.{SCRIPT_EXT}}}.{GREETING_EXT}\" 2>/dev/null\nexec env {line}\n")
}

/// The ssh command for the profile, to paste into any terminal.
#[tauri::command]
pub async fn ssh_command(app: AppHandle, id: String) -> CommandResult<String> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        Ok(shared.core.login(&profile)?.shell_line()?)
    })
    .await
}

/// Opens the system's terminal app with the same command: a script it runs, so
/// no permission to control it is needed.
#[tauri::command]
pub async fn open_in_terminal(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| open_outside(shared, &id)).await
}

fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(DIR_MODE)
        .create(dir)?;
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "terminal scripts path is not a directory",
        ));
    }
    if meta.permissions().mode() & 0o777 != DIR_MODE {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(DIR_MODE))?;
    }
    Ok(())
}

fn open_outside(shared: &Shared, id: &str) -> CommandResult<()> {
    let profile = shared.core.profile(id)?;
    let line = shared.core.login(&profile)?.shell_line()?;
    // No secrets there: the key stays in the profile, the script names its path.
    let dir = shared.core.layout.terminal_scripts();
    ensure_private_dir(&dir)?;
    // The page made the greeting just before (none when the setting is off).
    let greeting = shared.screens.greetings.take(id);
    let files = Files::new(&dir, &profile.id.to_string());
    // No terminal app: nothing is written.
    let terminal = crate::terminal_app::command(&files.script)
        .ok_or_else(|| CommandError::new(Code::TerminalAppFailed))?;
    files.write(&line, greeting.as_deref())?;
    crate::terminal_app::launch(terminal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_names_only_fixed_paths_and_the_ssh_line() {
        let text = script("TERM=xterm ssh -p 22 dev@host");
        assert_eq!(
            text,
            "#!/bin/sh\nclear\ncat \"${0%.command}.greeting\" 2>/dev/null\nexec env TERM=xterm ssh -p 22 dev@host\n"
        );
        assert!(
            text.find("cat").unwrap() < text.find("exec").unwrap(),
            "the greeting first"
        );
    }

    #[test]
    fn the_greeting_is_a_private_file_beside_the_script_and_goes_when_it_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::new(dir.path(), "p1");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let text = "\u{1b}[1mWork\u{1b}[0m\r\n";

        files.write("ssh dev@host", Some(text)).unwrap();
        let greeting = dir.path().join("p1.greeting");
        assert_eq!(std::fs::read_to_string(&greeting).unwrap(), text);
        assert_eq!(mode(&greeting), GREETING_MODE);
        assert_eq!(mode(&files.script), SCRIPT_MODE);
        assert_eq!(files.script, dir.path().join("p1.command"));
        assert!(!std::fs::read_to_string(&files.script).unwrap().contains("Work"));

        files.write("ssh dev@host", None).unwrap();
        assert!(!greeting.exists(), "an earlier greeting does not stay");
        files.write("ssh dev@host", None).unwrap();

        files.write("ssh dev@host", Some(text)).unwrap();
        files.remove().unwrap();
        assert!(
            !greeting.exists() && !files.script.exists(),
            "a deleted profile's go"
        );
        files.remove().unwrap();
    }

    #[test]
    fn terminal_scripts_dir_uses_private_mode_and_tightens_existing() {
        let root = tempfile::tempdir().unwrap();
        let mode = |p: &Path| std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;

        let fresh = root.path().join("nested").join("terminal_scripts");
        ensure_private_dir(&fresh).unwrap();
        assert_eq!(mode(&fresh), DIR_MODE);

        // Existing directory with wider permissions is tightened to 0o700.
        std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(mode(&fresh), 0o755);
        ensure_private_dir(&fresh).unwrap();
        assert_eq!(mode(&fresh), DIR_MODE);

        // Symlink at dir path is refused without altering its target permissions.
        let target = root.path().join("outside");
        std::fs::create_dir(&target).unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = root.path().join("scripts_link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(ensure_private_dir(&link).is_err());
        assert_eq!(mode(&target), 0o755);
    }
}
