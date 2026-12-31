use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use zeroize::Zeroizing;

use super::*;

const TEST_ED25519_BLOB: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
const TEST_ED25519_FP: &str = "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU";
const TEST_RSA_BLOB: &str = "AAAAB3NzaC1yc2EAAAADAQABAAAAgQC0g+ZTxC7weoIJluafOgrm";

pub(super) fn sample_cfg(passphrase: Option<&str>) -> SshTunnelConfig {
    SshTunnelConfig {
        host: "example.com".to_owned(),
        port: 2222,
        user: "deploy".to_owned(),
        known_hosts_line: format!("[example.com]:2222 ssh-ed25519 {TEST_ED25519_BLOB}"),
        private_key: Zeroizing::new("-----BEGIN OPENSSH PRIVATE KEY-----\nTESTKEY".to_owned()),
        passphrase: passphrase.map(|p| Zeroizing::new(p.to_owned())),
        jump: None,
        route: None,
    }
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

fn files<'a>(
    socket: &'a Path,
    public_key: &'a Path,
    agent: &'a Path,
    known_hosts: &'a Path,
) -> ops::Files<'a> {
    ops::Files {
        jump: None,
        socket,
        public_key,
        agent,
        known_hosts,
    }
}

#[test]
fn key_path_percent_is_escaped_and_hosts_users_are_strict() {
    let (s, a, k) = (Path::new("/r/s"), Path::new("/r/a"), Path::new("/r/kh"));
    let args = build_ssh_args(&sample_cfg(None), &files(s, Path::new("/r/a%h/id.pub"), a, k));
    assert!(args_text(&args).contains("-i /r/a%%h/id.pub "));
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
fn build_ssh_args_listen_on_a_private_socket_and_log_in_through_the_agent() {
    let cfg = sample_cfg(Some("unused here"));
    let line = args_text(&build_ssh_args(
        &cfg,
        &files(
            Path::new("/run/x/s-1-0/s"),
            Path::new("/run/x/s-1-0/id.pub"),
            Path::new("/run/x/s-1-0/a"),
            Path::new("/run/x/s-1-0/known_hosts"),
        ),
    ));
    assert!(line.starts_with("-F none -N -T -D /run/x/s-1-0/s -p 2222 -i /run/x/s-1-0/id.pub "));
    assert!(!line.contains("127.0.0.1"), "no TCP listener: {line}");
    let required_opts = "ExitOnForwardFailure=yes IdentitiesOnly=yes IdentityAgent=/run/x/s-1-0/a \
        BatchMode=yes StreamLocalBindMask=0177 StreamLocalBindUnlink=yes PubkeyAuthentication=yes PasswordAuthentication=no KbdInteractiveAuthentication=no \
        ForwardAgent=no ForwardX11=no PermitLocalCommand=no Tunnel=no UpdateHostKeys=no \
        ServerAliveInterval=15 ServerAliveCountMax=3 ConnectTimeout=15 StrictHostKeyChecking=yes \
        UserKnownHostsFile=/run/x/s-1-0/known_hosts GlobalKnownHostsFile=/dev/null \
        ControlMaster=no ControlPath=none ControlPersist=no";
    for opt in required_opts.split_whitespace() {
        let needle = format!("-o {opt}");
        assert!(line.contains(&needle), "missing {needle} in: {line}");
    }
    assert!(line.ends_with(" -- deploy@example.com"), "bad tail: {line}");
    assert!(!line.contains("StrictHostKeyChecking=no"));
    assert!(!line.contains("ClearAllForwardings=yes"));

    assert!(!line.contains("unused here"), "no passphrase on the command line");
    let spaced = args_text(&build_ssh_args(
        &cfg,
        &files(
            Path::new("/s"),
            Path::new("/k.pub"),
            Path::new("/Users/me/Application Support/a"),
            Path::new("/Users/me/Application Support/a%b/known_hosts"),
        ),
    ));
    assert!(spaced.contains(r#"UserKnownHostsFile="/Users/me/Application Support/a%%b/known_hosts""#));
    assert!(spaced.contains(r#"IdentityAgent="/Users/me/Application Support/a""#));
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
    let key = keyscan::parse_keyscan_output(&sample).unwrap();
    assert_eq!(key.key_type, "ssh-ed25519");
    assert_eq!(key.host_key, format!("ssh-ed25519 {TEST_ED25519_BLOB}"));
    assert_eq!(key.fingerprint, TEST_ED25519_FP);

    let rsa_only = format!("# banner\nexample.com ssh-rsa {TEST_RSA_BLOB}\n");
    assert_eq!(
        keyscan::parse_keyscan_output(&rsa_only).unwrap().key_type,
        "ssh-rsa"
    );
    let sk_ed = format!("example.com sk-ssh-ed25519@openssh.com {TEST_ED25519_BLOB}\n");
    assert_eq!(
        keyscan::parse_keyscan_output(&sk_ed).unwrap().key_type,
        "sk-ssh-ed25519@openssh.com"
    );
    let sk_ecdsa = format!("example.com sk-ecdsa-sha2-nistp256@openssh.com {TEST_RSA_BLOB}\n");
    assert_eq!(
        keyscan::parse_keyscan_output(&sk_ecdsa).unwrap().key_type,
        "sk-ecdsa-sha2-nistp256@openssh.com"
    );
    assert!(matches!(
        keyscan::parse_keyscan_output("# only comments\nexample.com ssh-ed25519 !!!bad!!!\n"),
        Err(SshTunnelError::InvalidHostKey(_))
    ));
}

#[test]
fn a_socket_path_ssh_would_misread_is_refused() {
    let long = "x".repeat(120);
    for dir in ["/run/a:b", "/run/a%h", long.as_str()] {
        assert!(is_invalid(&ops::socket_path(Path::new(dir), "s")), "{dir}");
    }
    assert!(ops::socket_path(Path::new("/run/Application Support/x"), "s").is_ok());
}

#[test]
fn reap_orphan_ssh_tunnel_terminates_only_matching_ssh_tunnel() {
    let tmp = tempfile::tempdir().unwrap();
    let run = tmp.path();
    let ours = format!(
        "/usr/bin/ssh -F none -N -T -D {0}/s-1-0/s -i {0}/s-1-0/id.pub -- u@h",
        run.display()
    );
    assert!(reap::is_ssh_tunnel_args(&ours, run));
    let legacy = format!(
        "/usr/bin/ssh -F none -N -T -D {0}/ssh-exit-1-0/s -i {0}/ssh-exit-1-0/id.pub -- u@h",
        run.display()
    );
    assert!(reap::is_ssh_tunnel_args(&legacy, run));
    let agent = format!("/usr/bin/ssh-agent -D -a {}/s-1-0/a", run.display());
    assert!(reap::is_ssh_tunnel_args(&agent, run));
    assert!(!reap::is_ssh_tunnel_args(
        "/usr/bin/ssh-agent -D -a /tmp/x/a",
        run
    ));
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
    let stale = run.join("s-stale");
    let legacy_stale = run.join("ssh-exit-stale");
    fs::create_dir(&stale).unwrap();
    fs::create_dir(&legacy_stale).unwrap();
    fs::write(&pid_file, std::process::id().to_string()).unwrap();
    reap_orphan_ssh_tunnel(&pid_file);
    assert!(!pid_file.exists() && !stale.exists() && !legacy_stale.exists());

    // `sleep 30; :` keeps `sh` from exec-ing `sleep`, so `ps` shows these args.
    let fake_ssh = run.join("ssh");
    std::os::unix::fs::symlink("/bin/sh", &fake_ssh).unwrap();
    let socket_arg = format!("{}/s-1-0/s", run.display());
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
    let ours_args = ["-c", "sleep 30; :", "ssh", "-D", &socket_arg];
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

#[test]
fn a_server_with_a_route_is_reached_only_through_it() {
    let (s, a, k) = (Path::new("/r/s"), Path::new("/r/a"), Path::new("/r/kh"));
    let mut cfg = sample_cfg(None);
    let plain = args_text(&build_ssh_args(&cfg, &files(s, Path::new("/r/id.pub"), a, k)));
    assert!(!plain.contains("ProxyCommand"), "{plain}");
    cfg.route = Some(ProxyPipe {
        program: "/Apps/an clav/anclav-vmm".into(),
        verb: "--link-pipe".into(),
        socket: "/run/it's/exit-link.sock".into(),
    });
    let routed = args_text(&build_ssh_args(&cfg, &files(s, Path::new("/r/id.pub"), a, k)));
    assert!(
        routed.contains(r"ProxyCommand='/Apps/an clav/anclav-vmm' --link-pipe '/run/it'\''s/exit-link.sock'"),
        "{routed}"
    );
    assert!(routed.contains("CheckHostIP=no"), "{routed}");
}
