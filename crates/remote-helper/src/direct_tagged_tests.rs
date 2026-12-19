use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use super::*;

const KEY: &str = "ssh-ed25519 AAAAprofile";

fn keys_file(home: &Path) -> PathBuf {
    home.join(".ssh/authorized_keys")
}

/// The person's keys, one with a Latin-1 comment (not UTF-8) and no newline at
/// the end, as old tools leave them.
fn persons_keys() -> Vec<u8> {
    let mut keys = b"ssh-ed25519 AAAAserver anclav-server\n".to_vec();
    keys.extend_from_slice(b"ssh-rsa AAAAmine Jos\xe9's laptop");
    keys
}

#[test]
fn a_key_is_added_beside_every_existing_line_kept_byte_for_byte() {
    // `home` stands for a login user's home and for `/root` alike: only the
    // owner of `~/.ssh` counts, whoever it is.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(keys_file(home), persons_keys()).unwrap();
    fs::set_permissions(keys_file(home), fs::Permissions::from_mode(0o644)).unwrap();

    install_authorized_key(home, "p1", KEY).unwrap();

    let now = fs::read(keys_file(home)).unwrap();
    let mut want = persons_keys();
    want.extend_from_slice(format!("\n{KEY} # anclav-direct-key:p1\n").as_bytes());
    assert_eq!(now, want);
    let mode = fs::metadata(keys_file(home)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644, "the file keeps its mode");
}

#[test]
fn adding_the_same_key_again_writes_nothing_and_a_new_key_replaces_only_its_own_line() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    install_authorized_key(home, "p1", KEY).unwrap();
    install_authorized_key(home, "p2", "ssh-ed25519 AAAAother").unwrap();
    let first = fs::metadata(keys_file(home)).unwrap();
    install_authorized_key(home, "p1", KEY).unwrap();
    let again = fs::metadata(keys_file(home)).unwrap();
    assert_eq!(first.ino(), again.ino(), "an unchanged line is not written again");

    install_authorized_key(home, "p1", "ssh-ed25519 AAAAnew").unwrap();
    let text = fs::read_to_string(keys_file(home)).unwrap();
    assert_eq!(
        text,
        "ssh-ed25519 AAAAother # anclav-direct-key:p2\nssh-ed25519 AAAAnew # anclav-direct-key:p1\n"
    );
}

#[test]
fn an_unreadable_keys_file_fails_the_start_and_stays_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::create_dir(keys_file(home)).unwrap();
    assert!(install_authorized_key(home, "p1", KEY).is_err(), "not a file");
    fs::remove_dir(keys_file(home)).unwrap();

    fs::write(home.join("elsewhere"), persons_keys()).unwrap();
    std::os::unix::fs::symlink(home.join("elsewhere"), keys_file(home)).unwrap();
    assert!(install_authorized_key(home, "p1", KEY).is_err(), "a link");
    assert_eq!(fs::read(home.join("elsewhere")).unwrap(), persons_keys());
    fs::remove_file(keys_file(home)).unwrap();

    fs::write(keys_file(home), persons_keys()).unwrap();
    fs::set_permissions(keys_file(home), fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads it anyway: then the start goes on and the keys are kept.
    let readable_anyway = fs::read(keys_file(home)).is_ok();
    let res = install_authorized_key(home, "p1", KEY);
    fs::set_permissions(keys_file(home), fs::Permissions::from_mode(0o600)).unwrap();
    let now = fs::read(keys_file(home)).unwrap();
    if readable_anyway {
        res.unwrap();
        assert!(now.starts_with(&persons_keys()));
    } else {
        assert!(res.is_err(), "an unreadable file is never taken for an empty one");
        assert_eq!(now, persons_keys());
    }
}

#[test]
fn forgetting_the_key_keeps_the_other_lines_and_a_dotfiles_link() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(keys_file(home), persons_keys()).unwrap();
    install_authorized_key(home, "p1", KEY).unwrap();
    forget_authorized_key(home, "p1");
    let mut want = persons_keys();
    want.push(b'\n');
    assert_eq!(fs::read(keys_file(home)).unwrap(), want);

    let target = home.join("dotfiles-bashrc");
    fs::write(&target, b"export A=1\xe9\n").unwrap();
    std::os::unix::fs::symlink(&target, home.join(".bashrc")).unwrap();
    append_tagged_line(&home.join(".bashrc"), "# tag:p1", ". env # tag:p1\n");
    append_tagged_line(&home.join(".bashrc"), "# tag:p1", ". env # tag:p1\n");
    assert_eq!(fs::read(&target).unwrap(), b"export A=1\xe9\n. env # tag:p1\n");
    strip_tagged_line(&home.join(".bashrc"), "# tag:p1");
    assert!(
        fs::symlink_metadata(home.join(".bashrc"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&target).unwrap(), b"export A=1\xe9\n");
}

#[test]
fn a_profile_whose_id_starts_another_ones_never_takes_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    install_authorized_key(home, "work-2", "ssh-ed25519 AAAAsecond").unwrap();
    install_authorized_key(home, "work", KEY).unwrap();
    let both = "ssh-ed25519 AAAAsecond # anclav-direct-key:work-2\n\
                ssh-ed25519 AAAAprofile # anclav-direct-key:work\n";
    assert_eq!(fs::read_to_string(keys_file(home)).unwrap(), both);

    // A start of `work` again leaves both as they are.
    install_authorized_key(home, "work", KEY).unwrap();
    assert_eq!(fs::read_to_string(keys_file(home)).unwrap(), both);

    forget_authorized_key(home, "work");
    assert_eq!(
        fs::read_to_string(keys_file(home)).unwrap(),
        "ssh-ed25519 AAAAsecond # anclav-direct-key:work-2\n"
    );
}

#[test]
fn a_profiles_rc_line_is_added_and_removed_beside_one_whose_id_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let rc = dir.path().join(".bashrc");
    let second = ". env-work-2 # anclav-direct-env:work-2\n";
    let first = ". env-work # anclav-direct-env:work\n";
    append_tagged_line(&rc, "# anclav-direct-env:work-2", second);
    append_tagged_line(&rc, "# anclav-direct-env:work", first);
    append_tagged_line(&rc, "# anclav-direct-env:work", first);
    assert_eq!(fs::read_to_string(&rc).unwrap(), format!("{second}{first}"));

    strip_tagged_line(&rc, "# anclav-direct-env:work");
    assert_eq!(fs::read_to_string(&rc).unwrap(), second);
    strip_tagged_line(&rc, "# anclav-direct-env:work-2");
    assert_eq!(fs::read_to_string(&rc).unwrap(), "");
}

#[test]
fn a_marker_counts_only_as_the_whole_end_of_a_line() {
    let marker = "# anclav-direct-key:work";
    assert!(is_tagged(b"ssh-ed25519 AAAA # anclav-direct-key:work", marker));
    assert!(is_tagged(b"ssh-ed25519 AAAA # anclav-direct-key:work \r", marker));
    assert!(is_tagged(b"# anclav-direct-key:work", marker));
    assert!(!is_tagged(b"ssh-ed25519 AAAA # anclav-direct-key:work-2", marker));
    assert!(!is_tagged(b"ssh-ed25519 AAAA x# anclav-direct-key:work", marker));
    assert!(!is_tagged(b"# anclav-direct-key:work then more", marker));
}

fn unescape_openssh_command_option(line: &str) -> String {
    let rest = line.strip_prefix("command=\"").unwrap();
    let mut out = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'"') {
            out.push(chars.next().unwrap());
        } else if ch == '"' {
            return out;
        } else {
            out.push(ch);
        }
    }
    unreachable!("unterminated command option: {line}");
}

#[test]
fn wrapped_authorized_key_executes_direct_ssh_wrap_and_falls_back_cleanly() {
    use std::process::Command;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let exe_dir = dir.path().join("bin dir");
    let sock_dir = dir.path().join("run dir");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&exe_dir).unwrap();
    fs::create_dir_all(&sock_dir).unwrap();

    let fake_exe = exe_dir.join("anclav-remote");
    let sock = sock_dir.join("session.sock");
    fs::write(
        &fake_exe,
        "#!/bin/sh\nprintf 'WRAP:%s|%s|%s|%s' \"$1\" \"$2\" \"$3\" \"$SSH_ORIGINAL_COMMAND\"\n",
    )
    .unwrap();
    fs::set_permissions(&fake_exe, fs::Permissions::from_mode(0o755)).unwrap();

    // Upgrading an existing unwrapped key replaces only the tagged line.
    install_authorized_key(&home, "p1", KEY).unwrap();
    install_authorized_key_wrapped(&home, "p1", KEY, &fake_exe, &sock).unwrap();
    let first_ino = fs::metadata(keys_file(&home)).unwrap().ino();
    install_authorized_key_wrapped(&home, "p1", KEY, &fake_exe, &sock).unwrap();
    assert_eq!(first_ino, fs::metadata(keys_file(&home)).unwrap().ino());

    let content = fs::read_to_string(keys_file(&home)).unwrap();
    let line = content.trim_end_matches('\n');
    assert!(line.starts_with("command=\""), "{line}");
    assert!(line.ends_with(&format!("{KEY} # anclav-direct-key:p1")), "{line}");
    let shell_cmd = unescape_openssh_command_option(line);

    // 1. When anclav-remote is present, executes direct-ssh-wrap with single-quoted paths with spaces.
    let out = Command::new("/bin/sh")
        .arg("-c")
        .arg(&shell_cmd)
        .env("SSH_ORIGINAL_COMMAND", "opencode serve --service")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "WRAP:direct-ssh-wrap|--socket|{}|opencode serve --service",
            sock.display()
        )
    );

    // 2. When anclav-remote is removed, falls back cleanly to SSH_ORIGINAL_COMMAND.
    fs::remove_file(&fake_exe).unwrap();
    let fb = Command::new("/bin/sh")
        .arg("-c")
        .arg(&shell_cmd)
        .env("SSH_ORIGINAL_COMMAND", "printf 'FALLBACK:%s' ok")
        .output()
        .unwrap();
    assert!(
        fb.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&fb.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&fb.stdout), "FALLBACK:ok");

    // 3. Rejects control chars / newlines / quotes in paths.
    assert!(install_authorized_key_wrapped(&home, "p1", KEY, Path::new("/tmp/a\nb"), &sock).is_err());
    assert!(install_authorized_key_wrapped(&home, "p1", KEY, &fake_exe, Path::new("/tmp/a\0b")).is_err());
    assert!(install_authorized_key_wrapped(&home, "p1", KEY, Path::new("/tmp/a'b"), &sock).is_err());

    // 4. forget_authorized_key strips the wrapped line cleanly.
    forget_authorized_key(&home, "p1");
    assert_eq!(fs::read_to_string(keys_file(&home)).unwrap(), "");
}
