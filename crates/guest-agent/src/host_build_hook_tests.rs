#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::process::Command;

use tempfile::TempDir;

use super::*;

const DEBIAN_BASHRC: &str = "# System-wide .bashrc file\n[ -z \"$PS1\" ] && return\n";
/// Debian's `/etc/zsh/zshenv`: a bare `PATH` (zsh's compiled default) is repaired.
const DEBIAN_ZSHENV: &str = "# /etc/zsh/zshenv: system-wide .zshenv file for zsh(1).\n\
    if [[ -z \"$PATH\" || \"$PATH\" == \"/bin:/usr/bin\" ]]\nthen\n\
    \texport PATH=\"/usr/local/bin:/usr/bin:/bin:/usr/games\"\nfi\n";

fn root_with_shells() -> TempDir {
    let root = TempDir::new().unwrap();
    fs::create_dir_all(root.path().join("etc/zsh")).unwrap();
    fs::create_dir_all(root.path().join("etc/apt/apt.conf.d")).unwrap();
    fs::write(root.path().join("etc/bash.bashrc"), DEBIAN_BASHRC).unwrap();
    fs::write(root.path().join("etc/zsh/zshenv"), DEBIAN_ZSHENV).unwrap();
    root
}

#[test]
fn on_puts_the_hook_in_every_shell_and_off_takes_it_all_away() {
    let root = root_with_shells();
    let r = root.path();
    sync_in(r, true, None).unwrap();
    sync_in(r, true, None).unwrap();

    assert_eq!(fs::read_to_string(r.join(HOOK_FILE)).unwrap(), hook_text());
    let line = source_line();
    for (file, _) in SHELL_START_FILES {
        let text = fs::read_to_string(r.join(file)).unwrap();
        assert_eq!(
            text.lines().filter(|l| *l == line).count(),
            1,
            "{file}: once, {text}"
        );
    }
    let bashrc = fs::read_to_string(r.join("etc/bash.bashrc")).unwrap();
    assert_eq!(
        bashrc,
        format!("{line}\n{DEBIAN_BASHRC}"),
        "first, before the early return; the shell's own lines stay as they were"
    );
    assert_eq!(
        fs::read_to_string(r.join("etc/zsh/zshenv")).unwrap(),
        format!("{DEBIAN_ZSHENV}{line}\n"),
        "last, after Debian's repair of a bare PATH"
    );
    assert_eq!(fs::read_to_string(r.join(APT_KEEP_FILE)).unwrap(), APT_KEEP_TEXT);
    assert!(r.join(FALLBACK_DIR).is_dir());

    sync_in(r, false, None).unwrap();
    assert!(!r.join(HOOK_FILE).exists());
    assert!(!r.join(FALLBACK_DIR).exists());
    assert_eq!(
        fs::read_to_string(r.join("etc/bash.bashrc")).unwrap(),
        DEBIAN_BASHRC
    );
    assert_eq!(
        fs::read_to_string(r.join("etc/zsh/zshenv")).unwrap(),
        DEBIAN_ZSHENV
    );
    assert!(!r.join(APT_KEEP_FILE).exists());
}

/// What is already as it should be is not written again: dpkg and the person
/// see the files of the last change, not of every boot.
#[test]
fn a_boot_that_changes_nothing_writes_nothing() {
    use std::os::unix::fs::MetadataExt;
    let root = root_with_shells();
    let r = root.path();
    sync_in(r, true, None).unwrap();
    let files = [HOOK_FILE, APT_KEEP_FILE, "etc/bash.bashrc", "etc/zsh/zshenv"];
    let stamp = |file: &str| {
        let m = fs::metadata(r.join(file)).unwrap();
        (m.ino(), m.mtime(), m.mtime_nsec())
    };
    let before: Vec<_> = files.iter().map(|f| stamp(f)).collect();
    std::thread::sleep(std::time::Duration::from_millis(20));
    sync_in(r, true, None).unwrap();
    let after: Vec<_> = files.iter().map(|f| stamp(f)).collect();
    assert_eq!(before, after);
}

/// A zsh started with a bare environment gets Debian's full `PATH`, then the
/// fallback folder after it (bash reads zsh's file here: the same `[[ ]]`).
#[test]
fn zsh_repairs_a_bare_path_before_the_hook_extends_it() {
    let root = root_with_shells();
    let r = root.path();
    let zshenv = r.join("etc/zsh/zshenv");
    let hook = r.join(HOOK_FILE);
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, hook_text()).unwrap();
    let line = format!("[ -r {0} ] && . {0}", hook.display());
    edit_line(&zshenv, &line, Some(Place::Last)).unwrap();
    let out = Command::new("/bin/bash")
        .arg("-c")
        .arg(format!(
            "PATH=/bin:/usr/bin; . '{}'; echo \"$PATH\"",
            zshenv.display()
        ))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!(
            "/usr/local/bin:/usr/bin:/bin:/usr/games:{}\n",
            fallback_dir().display()
        )
    );
}

/// A command over ssh: bash reads `/etc/bash.bashrc`, not `BASH_ENV`, and Debian's
/// file returns at once for a shell that is not interactive.
#[test]
fn the_hook_is_read_before_the_start_files_early_return() {
    let root = root_with_shells();
    let r = root.path();
    let bashrc = r.join("etc/bash.bashrc");
    let hook = r.join(HOOK_FILE);
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "hooked() { :; }\n").unwrap();
    // Left at the end by an earlier boot: moved first.
    let old_line = format!("[ -r {0} ] && . {0}", hook.display());
    fs::write(&bashrc, format!("{DEBIAN_BASHRC}{old_line}\n")).unwrap();
    edit_line(&bashrc, &old_line, Some(Place::First)).unwrap();
    assert_eq!(
        fs::read_to_string(&bashrc).unwrap(),
        format!("{old_line}\n{DEBIAN_BASHRC}")
    );
    let out = Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("unset PS1; . '{}'; command -v hooked", bashrc.display()))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "hooked\n");
}

#[test]
fn a_shell_that_is_not_installed_is_not_created() {
    let root = TempDir::new().unwrap();
    sync_in(root.path(), true, None).unwrap();
    for (file, _) in SHELL_START_FILES {
        assert!(!root.path().join(file).exists(), "{file}");
    }
    assert!(!root.path().join(APT_KEEP_FILE).exists(), "no apt, no setting");
    assert!(bash_env().is_some_and(|v| v.to_string() == format!("BASH_ENV=/{HOOK_FILE}")));
}

#[test]
fn every_boot_starts_with_an_empty_fallback_folder_and_names_fill_it_one_by_one() {
    let root = root_with_shells();
    let dir = root.path().join(FALLBACK_DIR);
    sync_in(root.path(), true, None).unwrap();
    remember_in(&dir, "xcodebuild").unwrap();
    remember_in(&dir, "xcodebuild").unwrap();
    let launcher = dir.join("xcodebuild");
    assert_eq!(
        fs::read_to_string(&launcher).unwrap(),
        launcher_text("xcodebuild")
    );
    assert_eq!(
        fs::metadata(&launcher).unwrap().permissions().mode() & 0o777,
        PUBLIC_MODE
    );
    for bad in ["../x", "/bin/sh", "-x", "a b", ""] {
        assert!(remember_in(&dir, bad).is_err(), "{bad}");
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

    sync_in(root.path(), true, None).unwrap();
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "answers are per run");
}

/// The hook as `sh` reads it: the fallback folder goes last on `PATH`, once,
/// and a missing command reaches the forwarder with its arguments.
#[test]
fn the_hook_puts_the_folder_last_and_hands_missing_commands_on() {
    let text = hook_text().replace(FORWARDER, "echo forwarded");
    let script = format!(
        "PATH=/usr/bin:/bin\n{text}\n{text}\necho \"$PATH\"\ncommand_not_found_handle mytool a 'b c'\n"
    );
    let out = Command::new("/bin/sh").arg("-c").arg(script).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let dir = fallback_dir();
    assert_eq!(
        stdout,
        format!(
            "/usr/bin:/bin:{}\nforwarded --missing mytool a b c\n",
            dir.display()
        )
    );
}
