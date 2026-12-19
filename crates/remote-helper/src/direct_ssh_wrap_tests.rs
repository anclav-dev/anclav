use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anclav_domain::{SecretValue, SecretVar};

use super::*;
use crate::direct_daemon::DirectConfig;
use crate::direct_session::{DirectSecrets, PROXY_ANTHROPIC_VAR, spawn_session_socket};

fn secret(name: &str, value: &str) -> SecretVar {
    SecretVar {
        name: name.to_owned(),
        value: SecretValue::try_from(value.to_owned()).unwrap(),
    }
}

#[test]
fn parse_direct_ssh_wrap_args_validates_socket_flag() {
    let ok = parse_direct_ssh_wrap_args(&["--socket".into(), "/run/anclav/session.sock".into()]).unwrap();
    assert_eq!(ok, PathBuf::from("/run/anclav/session.sock"));
    assert!(parse_direct_ssh_wrap_args(&[]).is_err());
    assert!(parse_direct_ssh_wrap_args(&["--socket".into()]).is_err());
    assert!(parse_direct_ssh_wrap_args(&["--socket".into(), String::new()]).is_err());
    assert!(parse_direct_ssh_wrap_args(&["--other".into(), "/tmp/s".into()]).is_err());
    assert!(parse_direct_ssh_wrap_args(&["--socket".into(), "/tmp/s".into(), "extra".into()]).is_err());
}

#[test]
#[allow(clippy::too_many_lines)]
fn direct_ssh_wrap_injects_ram_secrets_into_command_sftp_and_login_shell() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let run_dir = dir.path().join("run");
    let home = dir.path().join("home");
    fs::create_dir_all(&run_dir).unwrap();
    fs::create_dir_all(&home).unwrap();

    let cfg = Arc::new(Mutex::new(DirectConfig {
        profile_id: "p1".into(),
        proxy_token: "deadbeef".into(),
        ..DirectConfig::default()
    }));
    let secrets = Arc::new(Mutex::new(DirectSecrets::default()));
    secrets
        .lock()
        .unwrap()
        .apply_control(vec![secret("NEARAI_API_KEY", "sk-near-ram-only")]);
    let stop = Arc::new(AtomicBool::new(false));
    let sock = spawn_session_socket(
        &run_dir,
        Arc::clone(&cfg),
        Arc::clone(&secrets),
        19191,
        Arc::clone(&stop),
    )
    .unwrap();

    // 1. Non-empty SSH_ORIGINAL_COMMAND executes via /bin/sh -c with NEARAI_API_KEY and session sock var.
    let out = build_direct_ssh_wrap_command(
        &sock,
        Some(OsStr::new(
            "printf '%s|%s|%s' \"$NEARAI_API_KEY\" \"$ANCLAV_DIRECT_SESSION_SOCK\" \"$PATH\"",
        )),
        Some(OsStr::new("/bin/sh")),
        Some(&home),
        Some(OsStr::new("/usr/bin:/bin")),
        SFTP_SERVER_CANDIDATES,
    )
    .output()
    .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let expected_prefix = format!(
        "sk-near-ram-only|{}|{}",
        sock.display(),
        home.join(".local/bin").display()
    );
    assert!(stdout.starts_with(&expected_prefix), "got: {stdout}");

    // 2. SFTP requests dispatch to installed sftp-server with extra args and secrets.
    let fake_sftp = dir.path().join("sftp-server");
    fs::write(
        &fake_sftp,
        "#!/bin/sh\nprintf 'SFTP:%s:%s' \"$*\" \"$NEARAI_API_KEY\"\n",
    )
    .unwrap();
    fs::set_permissions(&fake_sftp, fs::Permissions::from_mode(0o755)).unwrap();
    let fake_sftp_str = fake_sftp.to_str().unwrap();
    let sftp_out = build_direct_ssh_wrap_command(
        &sock,
        Some(OsStr::new("internal-sftp -l INFO")),
        Some(OsStr::new("/bin/sh")),
        Some(&home),
        Some(OsStr::new("/usr/bin:/bin")),
        &[fake_sftp_str],
    )
    .output()
    .unwrap();
    assert!(sftp_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&sftp_out.stdout),
        "SFTP:-l INFO:sk-near-ram-only"
    );

    // Non-SFTP command mentioning sftp-server as an argument still runs via /bin/sh -c.
    let echo_out = build_direct_ssh_wrap_command(
        &sock,
        Some(OsStr::new("echo sftp-server")),
        Some(OsStr::new("/bin/sh")),
        Some(&home),
        Some(OsStr::new("/usr/bin:/bin")),
        &[fake_sftp_str],
    )
    .output()
    .unwrap();
    assert!(echo_out.status.success());
    assert_eq!(String::from_utf8_lossy(&echo_out.stdout).trim(), "sftp-server");

    // 3. Empty SSH_ORIGINAL_COMMAND launches a login shell (argv[0] = "-sh") with secrets.
    let mut login_child = build_direct_ssh_wrap_command(
        &sock,
        None,
        Some(OsStr::new("/bin/sh")),
        Some(&home),
        Some(OsStr::new("/usr/bin:/bin")),
        SFTP_SERVER_CANDIDATES,
    )
    .env("HOME", &home)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
    login_child
        .stdin
        .take()
        .unwrap()
        .write_all(b"printf 'LOGIN:%s:%s\\n' \"$0\" \"$NEARAI_API_KEY\"\n")
        .unwrap();
    let login_out = login_child.wait_with_output().unwrap();
    assert!(login_out.status.success());
    let login_stdout = String::from_utf8_lossy(&login_out.stdout);
    assert!(
        login_stdout.contains("LOGIN:-sh:sk-near-ram-only"),
        "got: {login_stdout}"
    );

    stop.store(true, Ordering::Relaxed);
}

#[test]
fn finds_only_own_opencode_desktop_service_pids_and_tracks_secret_changes() {
    let dir = tempfile::tempdir().unwrap();
    let proc_root = dir.path().join("proc");
    let home = Path::new("/root");
    let caller_uid = rustix::process::getuid().as_raw();
    let self_pid = 9999;

    let write_proc = |pid: u32, cmdline: &[u8]| {
        let p = proc_root.join(pid.to_string());
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("cmdline"), cmdline).unwrap();
    };
    write_proc(
        1,
        b"/root/.opencode/desktop-ssh/1.2.3/opencode\0serve\0--service\0",
    );
    write_proc(
        self_pid,
        b"/root/.opencode/desktop-ssh/1.2.3/opencode\0serve\0--service\0",
    );
    write_proc(
        4242,
        b"/root/.opencode/desktop-ssh/1.2.3/opencode\0serve\0--service\0",
    );
    write_proc(4243, b"/root/.opencode/desktop-ssh/1.2.3/opencode\0--version\0");
    write_proc(4244, b"/usr/local/bin/opencode\0serve\0--service\0");
    write_proc(4245, b"/root/.opencode/desktop-ssh-other/1.0/opencode\0serve\0");
    write_proc(4246, b"/root/.opencode/desktop-ssh/1.2.3/helper\0serve\0");

    let mut pids = find_stale_opencode_desktop_pids(&proc_root, home, caller_uid, self_pid);
    pids.sort_unstable();
    assert_eq!(pids, vec![4242]);

    // Verify DirectSecrets::apply_control detects real changes vs no-op repeats.
    let mut state = DirectSecrets::default();
    let (_, changed1) = state.apply_control(vec![
        secret(PROXY_ANTHROPIC_VAR, "1"),
        secret("NEARAI_API_KEY", "sk-v1"),
    ]);
    assert!(changed1);
    let (_, changed2) = state.apply_control(vec![
        secret(PROXY_ANTHROPIC_VAR, "1"),
        secret("NEARAI_API_KEY", "sk-v1"),
    ]);
    assert!(!changed2, "identical secret set must not trigger restart");
    let (_, changed3) = state.apply_control(vec![
        secret(PROXY_ANTHROPIC_VAR, "1"),
        secret("NEARAI_API_KEY", "sk-v2"),
    ]);
    assert!(changed3);
}
