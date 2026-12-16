use std::ffi::OsString;
use std::fs::{self, Permissions};
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, test_kill_process};
use zeroize::Zeroizing;

use super::*;

const TEST_ED25519_BLOB: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
const TEST_ED25519_FP: &str = "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU";
const TEST_RSA_BLOB: &str = "AAAAB3NzaC1yc2EAAAADAQABAAAAgQC0g+ZTxC7weoIJluafOgrm";

fn sample_cfg(passphrase: Option<&str>) -> SshTunnelConfig {
    SshTunnelConfig {
        host: "example.com".to_owned(),
        port: 2222,
        user: "deploy".to_owned(),
        known_hosts_line: format!("[example.com]:2222 ssh-ed25519 {TEST_ED25519_BLOB}"),
        private_key: Zeroizing::new("-----BEGIN OPENSSH PRIVATE KEY-----\nTESTKEY".to_owned()),
        passphrase: passphrase.map(|p| Zeroizing::new(p.to_owned())),
    }
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o700)).unwrap();
    path
}

fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

fn args_text(args: &[OsString]) -> String {
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_invalid<T>(res: &Result<T, SshTunnelError>) -> bool {
    matches!(res, Err(SshTunnelError::InvalidConfig(_)))
}

fn run_dir() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("run");
    fs::create_dir(&base).unwrap();
    (tmp, base)
}

fn start_mock(base: &Path, cfg: &SshTunnelConfig, bin: &Path) -> Result<SshTunnel, SshTunnelError> {
    SshTunnel::start_inner(base, cfg, None, bin.as_os_str(), Duration::from_secs(5), None)
}

/// A loopback listener that answers every `SOCKS5` greeting like `ssh -D` (or,
/// with `socks == false`, closes every connection unanswered).
fn mock_listener(socks: bool) -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut hello = [0_u8; 3];
            if socks && stream.read_exact(&mut hello).is_ok() && hello == [5, 1, 0] {
                let _ = stream.write_all(&[5, 0]);
            }
        }
    });
    port
}

#[test]
fn readiness_refuses_a_listener_that_is_not_socks5() {
    let (tmp, base) = run_dir();
    let port = mock_listener(false);
    let bin = write_script(tmp.path(), "fake-ssh-wait", "#!/bin/sh\nexec sleep 60\n");
    let (cfg, t) = (sample_cfg(None), Duration::from_millis(800));
    let err = SshTunnel::start_inner(&base, &cfg, None, bin.as_os_str(), t, Some(port));
    assert!(matches!(err, Err(SshTunnelError::StartupTimeout)));
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn key_path_percent_is_escaped_and_hosts_users_are_strict() {
    let args = build_ssh_args(
        &sample_cfg(None),
        1,
        Path::new("/r/a%h/id_key"),
        Path::new("/r/kh"),
    );
    assert!(args_text(&args).contains("-i /r/a%%h/id_key "));
    for h in ["*.example.com", "[::1]", "a?b", "-x.com", "a..b", "a_b.com"] {
        assert!(is_invalid(&validate_host_port(h, 22)), "{h}");
    }
    for h in [
        "203.0.113.10",
        "2001:db8::1",
        "vps.example.com",
        "vps.example.com.",
    ] {
        assert!(validate_host_port(h, 22).is_ok(), "{h}");
    }
    let mut cfg = sample_cfg(None);
    cfg.user = "a:b".to_owned();
    assert!(is_invalid(&validate_config(&cfg)));
}

#[test]
fn build_ssh_args_sets_all_hardening_flags_and_batch_mode() {
    let cfg = sample_cfg(None);
    let line = args_text(&build_ssh_args(
        &cfg,
        41234,
        Path::new("/tmp/id_key"),
        Path::new("/tmp/known_hosts"),
    ));
    assert!(line.starts_with("-F none -N -T -D 127.0.0.1:41234 -p 2222 -i /tmp/id_key "));
    let required_opts = "ExitOnForwardFailure=yes IdentitiesOnly=yes IdentityAgent=none BatchMode=yes \
        PubkeyAuthentication=yes PasswordAuthentication=no KbdInteractiveAuthentication=no \
        ForwardAgent=no ForwardX11=no PermitLocalCommand=no Tunnel=no UpdateHostKeys=no \
        ServerAliveInterval=15 ServerAliveCountMax=3 ConnectTimeout=15 StrictHostKeyChecking=yes \
        UserKnownHostsFile=/tmp/known_hosts GlobalKnownHostsFile=/dev/null \
        ControlMaster=no ControlPath=none ControlPersist=no";
    for opt in required_opts.split_whitespace() {
        let needle = format!("-o {opt}");
        assert!(line.contains(&needle), "missing {needle} in: {line}");
    }
    assert!(line.ends_with(" -- deploy@example.com"), "bad tail: {line}");
    assert!(!line.contains("StrictHostKeyChecking=no"));
    assert!(!line.contains("ClearAllForwardings=yes"));

    let with_pass = sample_cfg(Some("s3cr3t"));
    let pass_line = args_text(&build_ssh_args(
        &with_pass,
        41234,
        Path::new("/tmp/id_key"),
        Path::new("/Users/me/Application Support/a%b/known_hosts"),
    ));
    assert!(!pass_line.contains("BatchMode=yes"));
    assert!(pass_line.contains(r#"UserKnownHostsFile="/Users/me/Application Support/a%%b/known_hosts""#));
}

#[test]
fn debug_redacts_private_key_and_passphrase() {
    let dbg = format!("{:?}", sample_cfg(Some("super-secret-passphrase")));
    assert!(
        !dbg.contains("TESTKEY") && !dbg.contains("super-secret-passphrase") && dbg.contains("[REDACTED]")
    );
}

#[test]
fn rejects_option_injection_and_invalid_config() {
    let bad_hosts = [
        "",
        "-oProxyCommand=id",
        "a b",
        "a;b",
        "a%b",
        "a\"b",
        "a'b",
        "a\nb",
        "a\rb",
    ];
    for h in bad_hosts {
        let mut cfg = sample_cfg(None);
        cfg.host = h.to_owned();
        assert!(is_invalid(&validate_config(&cfg)));
        assert!(is_invalid(&probe_ssh_host_key(h, 22)));
    }
    for u in ["", "-oProxyCommand=id", "a b", "u@h", "u/h", "u=1", "u;id", "u%n"] {
        let mut cfg = sample_cfg(None);
        cfg.user = u.to_owned();
        assert!(is_invalid(&validate_config(&cfg)));
    }
    let mut cfg = sample_cfg(None);
    cfg.port = 0;
    assert!(is_invalid(&validate_config(&cfg)));
    assert!(is_invalid(&probe_ssh_host_key("example.com", 0)));
    for kh in [
        "",
        "# comment",
        "a ssh-ed25519 AAAA\nb ssh-rsa BBBB",
        "only-two fields",
    ] {
        let mut cfg = sample_cfg(None);
        cfg.known_hosts_line = kh.to_owned();
        assert!(is_invalid(&validate_config(&cfg)));
    }
    let mut empty_key = sample_cfg(None);
    empty_key.private_key = Zeroizing::new("   ".to_owned());
    assert!(is_invalid(&validate_config(&empty_key)));
}

#[test]
fn parse_keyscan_output_prefers_ed25519_and_computes_exact_fingerprint() {
    let sample = format!(
        "# [127.0.0.1]:2222 SSH-2.0-OpenSSH_9.6\n\
         [127.0.0.1]:2222 ssh-rsa {TEST_RSA_BLOB}\n\
         [127.0.0.1]:2222 ssh-ed25519 {TEST_ED25519_BLOB}\n"
    );
    let key = ops::parse_keyscan_output(&sample).unwrap();
    assert_eq!(key.key_type, "ssh-ed25519");
    assert_eq!(key.host_key, format!("ssh-ed25519 {TEST_ED25519_BLOB}"));
    assert_eq!(key.fingerprint, TEST_ED25519_FP);

    let rsa_only = format!("# banner\nexample.com ssh-rsa {TEST_RSA_BLOB}\n");
    assert_eq!(ops::parse_keyscan_output(&rsa_only).unwrap().key_type, "ssh-rsa");
    assert!(matches!(
        ops::parse_keyscan_output("# only comments\nexample.com ssh-ed25519 !!!bad!!!\n"),
        Err(SshTunnelError::InvalidHostKey(_))
    ));
}

#[test]
fn fast_failure_cleans_work_dir_and_redacts_private_key_lines() {
    let (tmp, base) = run_dir();
    let bin = write_script(
        tmp.path(),
        "fake-ssh-fail",
        "#!/bin/sh\necho '-----BEGIN OPENSSH PRIVATE KEY-----' >&2\necho 'Host key verification failed.' >&2\nexit 255\n",
    );
    let started = Instant::now();
    let err = start_mock(&base, &sample_cfg(None), &bin).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(matches!(
        err,
        SshTunnelError::StartupFailed(ref msg)
            if msg.contains("Host key verification failed.") && !msg.contains("PRIVATE KEY")
    ));
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn port_bind_race_retries_up_to_three_times() {
    let (tmp, base) = run_dir();
    let counter = tmp.path().join("attempts");
    let script = format!(
        "#!/bin/sh\nprintf x >> '{}'\nn=$(wc -c < '{}')\nif [ \"$n\" -lt 3 ]; then\n  echo 'Address already in use' >&2\n  echo 'Could not request local forwarding.' >&2\nelse\n  echo 'Permission denied (publickey).' >&2\nfi\nexit 255\n",
        counter.display(),
        counter.display()
    );
    let bin = write_script(tmp.path(), "fake-ssh-retry", &script);
    let err = start_mock(&base, &sample_cfg(None), &bin).unwrap_err();
    assert!(matches!(err, SshTunnelError::StartupFailed(ref m) if m.contains("Permission denied")));
    assert_eq!(fs::read_to_string(&counter).unwrap().len(), 3);
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn staged_secrets_have_strict_modes_and_askpass_works_with_quotes() {
    let tmp = tempfile::tempdir().unwrap();
    let work = ops::create_private_work_dir(tmp.path()).unwrap();
    let cfg = sample_cfg(Some("p@ss'word"));
    ops::stage_secrets(&work, &cfg).unwrap();
    assert_eq!(mode_of(&work), 0o700);
    for (name, mode) in [
        ("id_key", 0o600),
        ("known_hosts", 0o600),
        ("pass", 0o600),
        ("askpass", 0o700),
    ] {
        assert_eq!(mode_of(&work.join(name)), mode);
    }
    assert!(fs::read_to_string(work.join("id_key")).unwrap().ends_with('\n'));
    let _ = fs::remove_dir_all(&work);

    let base = tmp.path().join("it's-run");
    fs::create_dir(&base).unwrap();
    let out = tmp.path().join("check.out");
    let script = format!(
        "#!/bin/sh\npass_val=$(\"$SSH_ASKPASS\")\nfor arg in \"$@\"; do\n  case \"$arg\" in *p@ss\\'word*) exit 2;; esac\ndone\nprintf '%s|%s|%s' \"$pass_val\" \"$SSH_ASKPASS_REQUIRE\" \"$DISPLAY\" > '{}'\nexit 1\n",
        out.display()
    );
    let bin = write_script(tmp.path(), "fake-ssh-askpass", &script);
    let _ = start_mock(&base, &cfg, &bin);
    assert_eq!(fs::read_to_string(&out).unwrap(), "p@ss'word|force|none");
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn ready_tunnel_unlinks_secrets_writes_0600_pid_and_stops_cleanly() {
    let (tmp, base) = run_dir();
    let pid_file = tmp.path().join(SSH_EXIT_PID_FILE);
    let port = mock_listener(true);
    let bin = write_script(tmp.path(), "fake-ssh-ok", "#!/bin/sh\nexec sleep 60\n");
    let mut tunnel = SshTunnel::start_inner(
        &base,
        &sample_cfg(Some("pass123")),
        Some(&pid_file),
        bin.as_os_str(),
        Duration::from_secs(5),
        Some(port),
    )
    .unwrap();
    let child_pid = tunnel.pid().unwrap();
    assert_eq!(tunnel.local_port(), port);
    assert!(tunnel.is_alive() && mode_of(&tunnel.work_dir) == 0o700 && mode_of(&pid_file) == 0o600);
    for secret in ["id_key", "pass", "askpass"] {
        assert!(!tunnel.work_dir.join(secret).exists());
    }
    assert_eq!(
        fs::read_to_string(&pid_file).unwrap().trim(),
        child_pid.to_string()
    );

    let work_dir = tunnel.work_dir.clone();
    tunnel.stop();
    assert!(!tunnel.is_alive() && tunnel.pid().is_none() && !pid_file.exists() && !work_dir.exists());
    let pid = Pid::from_raw(i32::try_from(child_pid).unwrap()).unwrap();
    assert!(test_kill_process(pid).is_err());
}

#[test]
fn timeout_kills_child_and_cleans_work_dir() {
    let (tmp, base) = run_dir();
    let bin = write_script(tmp.path(), "fake-ssh-hang", "#!/bin/sh\nexec sleep 60\n");
    let (cfg, t) = (sample_cfg(None), Duration::from_millis(150));
    let err = SshTunnel::start_inner(&base, &cfg, None, bin.as_os_str(), t, None);
    assert!(matches!(err, Err(SshTunnelError::StartupTimeout)));
    assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
}

#[test]
fn reap_orphan_ssh_tunnel_terminates_only_matching_ssh_tunnel() {
    let tmp = tempfile::tempdir().unwrap();
    let run = tmp.path();
    let ours = format!(
        "/usr/bin/ssh -F none -N -T -D 127.0.0.1:41234 -i {}/ssh-exit-1/id_key -- u@h",
        run.display()
    );
    assert!(reap::is_ssh_tunnel_args(&ours, run));
    assert!(!reap::is_ssh_tunnel_args(&ours, Path::new("/other/run")));
    assert!(!reap::is_ssh_tunnel_args(
        "/usr/bin/ssh -D 127.0.0.1:1080 u@h",
        run
    ));
    assert!(!reap::is_ssh_tunnel_args("/usr/bin/ssh u@h", run));
    assert!(!reap::is_ssh_tunnel_args(
        &ours.replace("/usr/bin/ssh", "/usr/sbin/sshd"),
        run
    ));

    let pid_file = run.join(SSH_EXIT_PID_FILE);
    let stale = run.join("ssh-exit-stale");
    fs::create_dir(&stale).unwrap();
    fs::write(&pid_file, std::process::id().to_string()).unwrap();
    reap_orphan_ssh_tunnel(&pid_file);
    assert!(!pid_file.exists() && !stale.exists());

    // `sleep 30; :` keeps `sh` from exec-ing `sleep`, so `ps` shows these args.
    let fake_ssh = run.join("ssh");
    std::os::unix::fs::symlink("/bin/sh", &fake_ssh).unwrap();
    let key_arg = format!("{}/ssh-exit-1/id_key", run.display());
    let spawn = |args: &[&str]| {
        Command::new(&fake_ssh)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut foreign = spawn(&["-c", "sleep 30; :", "ssh", "-D", "127.0.0.1:1080", "--", "u@h"]);
    let ours_args = [
        "-c",
        "sleep 30; :",
        "ssh",
        "-D",
        "127.0.0.1:54321",
        "-i",
        &key_arg,
    ];
    let mut child = spawn(&ours_args);
    let cpid = child.id();
    for _ in 0..100 {
        if reap::is_ssh_tunnel_process(cpid, run) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::write(&pid_file, foreign.id().to_string()).unwrap();
    reap_orphan_ssh_tunnel(&pid_file);
    assert!(
        foreign.try_wait().unwrap().is_none(),
        "an unrelated ssh -D must survive"
    );
    fs::write(&pid_file, cpid.to_string()).unwrap();
    reap_orphan_ssh_tunnel(&pid_file);
    assert!(!pid_file.exists());
    assert!(!child.wait().unwrap().success());
    let _ = foreign.kill();
    let _ = foreign.wait();
}
