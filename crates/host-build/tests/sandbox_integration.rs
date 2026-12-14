//! End-to-end and real macOS `sandbox-exec` integration tests for `anclav-host-build`.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use anclav_host_build::{
    HostBuildError, LogRedactor, RedactConfig, TrustDecision, create_snapshot, evaluate_directory,
};
use tempfile::TempDir;

#[cfg(target_os = "macos")]
use {
    anclav_host_build::{
        BuildRequest, BuildRunner, BuildTool, LocalSandboxedMac, LocalSandboxedMacConfig, SeatbeltConfig,
        generate_profile,
    },
    std::net::{TcpListener, UdpSocket},
    std::os::unix::fs::PermissionsExt,
    std::path::Path,
    std::process::Command,
    std::time::Duration,
};

#[cfg(target_os = "macos")]
fn write_test_profile(
    work: &Path,
    real_home: &Path,
    anclav_home: Option<PathBuf>,
    extra_ro: Vec<PathBuf>,
) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let snap = work.join("snap");
    let shome = work.join("home");
    let stmp = work.join("tmp");
    fs::create_dir_all(&snap).unwrap();
    fs::create_dir_all(&shome).unwrap();
    fs::create_dir_all(&stmp).unwrap();

    let canonical_snap = fs::canonicalize(&snap).unwrap();
    let canonical_scratch_home = fs::canonicalize(&shome).unwrap();
    let canonical_scratch_tmp = fs::canonicalize(&stmp).unwrap();
    let resolved_real_home = fs::canonicalize(real_home).unwrap();

    let profile = generate_profile(&SeatbeltConfig {
        snapshot_dir: canonical_snap.clone(),
        scratch_home: canonical_scratch_home.clone(),
        scratch_tmp: canonical_scratch_tmp.clone(),
        real_home: resolved_real_home,
        anclav_home,
        extra_readonly_roots: extra_ro,
    })
    .unwrap();

    let profile_path = work.join("test.sb");
    fs::write(&profile_path, profile).unwrap();
    (
        profile_path,
        canonical_snap,
        canonical_scratch_home,
        canonical_scratch_tmp,
    )
}

#[test]
#[cfg(target_os = "macos")]
fn seatbelt_blocks_reading_ssh_and_arbitrary_host_files() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("fake-home");
    let ssh_dir = fake_home.join(".ssh");
    fs::create_dir_all(&ssh_dir).unwrap();
    let ssh_key = ssh_dir.join("id_ed25519");
    fs::write(&ssh_key, "PRIVATE-SSH-SECRET").unwrap();

    let other_host_file = tmp.path().join("outside-host-secret.txt");
    fs::write(&other_host_file, "HOST-OUTSIDE-SECRET").unwrap();

    let work = tmp.path().join("work");
    let (profile_path, snap, _, _) = write_test_profile(&work, &fake_home, None, Vec::new());

    // Sanity check: reading a file inside the snapshot succeeds.
    let inside = snap.join("ok.txt");
    fs::write(&inside, "inside-ok").unwrap();
    let ok_out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .arg("/bin/cat")
        .arg(&inside)
        .output()
        .unwrap();
    assert!(
        ok_out.status.success(),
        "reading inside snapshot failed: {}",
        String::from_utf8_lossy(&ok_out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ok_out.stdout), "inside-ok");

    // Reading `~/.ssh/id_ed25519` must be blocked by Seatbelt.
    let ssh_out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .arg("/bin/cat")
        .arg(&ssh_key)
        .output()
        .unwrap();
    assert!(!ssh_out.status.success(), "reading ~/.ssh unexpectedly succeeded");
    assert!(!String::from_utf8_lossy(&ssh_out.stdout).contains("PRIVATE-SSH-SECRET"));

    // Reading an arbitrary host file outside snapshot must also be blocked.
    let outside_out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .arg("/bin/cat")
        .arg(&other_host_file)
        .output()
        .unwrap();
    assert!(
        !outside_out.status.success(),
        "reading outside host file unexpectedly succeeded"
    );
    assert!(!String::from_utf8_lossy(&outside_out.stdout).contains("HOST-OUTSIDE-SECRET"));

    // Reading `kern.hostname` via `gethostname`/`sysctl` must be denied by Seatbelt.
    let host_out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .arg("/bin/hostname")
        .output()
        .unwrap();
    assert!(
        !host_out.status.success(),
        "hostname unexpectedly succeeded inside Seatbelt"
    );
    assert!(
        host_out.stdout.is_empty(),
        "hostname leaked stdout inside Seatbelt"
    );
}

#[test]
#[cfg(target_os = "macos")]
fn seatbelt_blocks_outbound_tcp_udp_and_dns() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("fake-home");
    fs::create_dir_all(&fake_home).unwrap();
    let work = tmp.path().join("work");
    let (profile_path, _, _, _) = write_test_profile(&work, &fake_home, None, Vec::new());

    // Bind local host TCP and UDP sockets to prove Seatbelt blocks even loopback network calls.
    let tcp_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    tcp_listener.set_nonblocking(true).unwrap();
    let tcp_port = tcp_listener.local_addr().unwrap().port();

    let udp_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    udp_socket.set_nonblocking(true).unwrap();
    let udp_port = udp_socket.local_addr().unwrap().port();

    // Sanity check: perl itself executes cleanly inside the sandbox before network probes.
    let probe_ok = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .args(["/usr/bin/perl", "-e", "print 'PERL_OK'"])
        .output()
        .unwrap();
    assert!(
        probe_ok.status.success() && String::from_utf8_lossy(&probe_ok.stdout) == "PERL_OK",
        "perl baseline failed inside sandbox: status={:?} stderr={}",
        probe_ok.status,
        String::from_utf8_lossy(&probe_ok.stderr)
    );

    // 1. Outbound TCP must fail under `(deny network*)`.
    let tcp_script = format!(
        "use IO::Socket::INET; \
         my $s = IO::Socket::INET->new(PeerAddr=>'127.0.0.1', PeerPort=>{tcp_port}, Proto=>'tcp', Timeout=>1); \
         if ($s) {{ print 'TCP_ALLOWED'; exit 0; }} else {{ print 'TCP_BLOCKED'; exit 42; }}"
    );
    let tcp_out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .args(["/usr/bin/perl", "-e", &tcp_script])
        .output()
        .unwrap();
    assert_eq!(tcp_out.status.code(), Some(42), "outbound TCP was not blocked");
    assert_eq!(String::from_utf8_lossy(&tcp_out.stdout), "TCP_BLOCKED");
    assert!(
        tcp_listener.accept().is_err(),
        "host TCP listener received a connection"
    );

    // 2. Outbound UDP must fail under `(deny network*)`.
    let udp_script = format!(
        "use IO::Socket::INET; \
         my $s = IO::Socket::INET->new(PeerAddr=>'127.0.0.1', PeerPort=>{udp_port}, Proto=>'udp'); \
         if (!$s) {{ print 'UDP_BLOCKED'; exit 42; }} \
         my $n = $s->send('ping'); \
         if (defined($n) && $n > 0) {{ print 'UDP_ALLOWED'; exit 0; }} else {{ print 'UDP_BLOCKED'; exit 42; }}"
    );
    let udp_out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .args(["/usr/bin/perl", "-e", &udp_script])
        .output()
        .unwrap();
    assert_eq!(udp_out.status.code(), Some(42), "outbound UDP was not blocked");
    assert_eq!(String::from_utf8_lossy(&udp_out.stdout), "UDP_BLOCKED");
    let mut recv_buf = [0u8; 16];
    assert!(
        udp_socket.recv(&mut recv_buf).is_err(),
        "host UDP socket received a datagram"
    );

    // 3. Outbound DNS lookup must fail under `(deny network*)`.
    let dns_script = "use Socket qw(getaddrinfo); \
        my ($err, @res) = getaddrinfo('example.com', '80', {socktype => Socket::SOCK_STREAM}); \
        if (!$err && @res) { print 'DNS_ALLOWED'; exit 0; } else { print 'DNS_BLOCKED'; exit 42; }";
    let dns_out = Command::new("/usr/bin/sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .args(["/usr/bin/perl", "-e", dns_script])
        .output()
        .unwrap();
    assert_eq!(dns_out.status.code(), Some(42), "outbound DNS was not blocked");
    assert_eq!(String::from_utf8_lossy(&dns_out.stdout), "DNS_BLOCKED");
}

#[test]
fn symlink_escape_inside_project_is_rejected_before_snapshot() {
    let tmp = TempDir::new().unwrap();
    let secret = tmp.path().join("id_ed25519");
    fs::write(&secret, "TOP-SECRET").unwrap();

    let project = tmp.path().join("my-project");
    let scratch = tmp.path().join("scratch");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}").unwrap();
    symlink(&secret, project.join("src/stolen_key")).unwrap();

    let err = create_snapshot(&project, &scratch, "my-project").unwrap_err();
    assert!(matches!(err, HostBuildError::SymlinkEscape { .. }));
    assert!(
        !scratch.exists() || fs::read_dir(&scratch).unwrap().next().is_none(),
        "scratch dir must not retain files after symlink-escape rejection"
    );
}

#[test]
fn log_redactor_scrubs_host_identity_completely() {
    let redactor = LogRedactor::new(&RedactConfig {
        project_name: "demo-mac".to_owned(),
        host_project_dir: PathBuf::from("/Users/secretuser/Projects/demo-mac"),
        snapshot_dir: Some(PathBuf::from(
            "/private/var/folders/ab/cd/T/build-9/work/demo-mac",
        )),
        scratch_home: Some(PathBuf::from("/private/var/folders/ab/cd/T/build-9/home")),
        scratch_tmp: Some(PathBuf::from("/private/var/folders/ab/cd/T/build-9/tmp")),
        work_root: Some(PathBuf::from("/private/var/folders/ab/cd/T/build-9")),
        scratch_root: Some(PathBuf::from("/private/var/folders/ab/cd/T")),
        host_home: PathBuf::from("/Users/secretuser"),
        host_username: "secretuser".to_owned(),
        host_hostname: "Secret-MacBook-Pro.local".to_owned(),
    });

    let raw = concat!(
        "error[E0425]: /private/var/folders/ab/cd/T/build-9/work/demo-mac/src/main.rs:5\n",
        "note: host /Users/secretuser/Projects/demo-mac by secretuser@Secret-MacBook-Pro.local\n",
        "home: /Users/secretuser/.cargo/config.toml\n",
    );
    let clean = redactor.redact_text(raw);

    assert!(!clean.contains("secretuser"));
    assert!(!clean.contains("Secret-MacBook-Pro"));
    assert!(!clean.contains("/Users/"));
    assert!(!clean.contains("/var/folders/"));
    assert!(clean.contains("/work/demo-mac/src/main.rs:5"));
    assert!(clean.contains("user@workstation"));
    assert!(clean.contains("/home/user/.cargo/config.toml"));
}

#[test]
fn script_gated_policy_directory_lifecycle() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("app");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("Cargo.toml"), "[package]\nname = \"app\"\n").unwrap();
    fs::write(project.join("Package.swift"), "// swift-tools-version: 5.9\n").unwrap();
    fs::write(project.join("package.json"), "{\"name\":\"app\"}\n").unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();

    // First run without baseline requires approval.
    let (snap1, dec1) = evaluate_directory(&project, None).unwrap();
    assert!(matches!(dec1, TrustDecision::NeedsApproval { .. }));
    let approved1 = snap1.into_baseline();

    // Regular `.rs` and `.swift` edits auto-allow with zero manual clicks.
    fs::write(project.join("src/main.rs"), "fn main() { let _ = 1; }\n").unwrap();
    fs::write(project.join("src/App.swift"), "let x = 42\n").unwrap();
    let (_, dec2) = evaluate_directory(&project, Some(&approved1)).unwrap();
    assert_eq!(
        dec2,
        TrustDecision::AutoAllow {
            digest: approved1.digest.clone()
        }
    );

    // Adding `build.rs` and editing `Package.swift` + `package.json` requires approval.
    fs::write(project.join("build.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("Package.swift"), "// swift-tools-version: 6.0\n").unwrap();
    fs::write(
        project.join("package.json"),
        "{\"name\":\"app\",\"scripts\":{}}\n",
    )
    .unwrap();
    let (snap3, dec3) = evaluate_directory(&project, Some(&approved1)).unwrap();
    assert_eq!(
        dec3,
        TrustDecision::NeedsApproval {
            changed_scripts: vec![
                "Package.swift".to_owned(),
                "build.rs".to_owned(),
                "package.json".to_owned(),
            ],
            digest: snap3.digest.clone(),
        }
    );

    // Approving the new digest restores click-free source-only rebuilds.
    let approved2 = snap3.into_baseline();
    fs::write(project.join("src/App.swift"), "let x = 99\n").unwrap();
    let (_, dec4) = evaluate_directory(&project, Some(&approved2)).unwrap();
    assert_eq!(
        dec4,
        TrustDecision::AutoAllow {
            digest: approved2.digest
        }
    );
}

#[test]
#[cfg(target_os = "macos")]
fn local_sandboxed_mac_runs_scrubbed_redacted_and_enforces_policy() {
    let tmp = TempDir::new().unwrap();
    let fake_home = tmp.path().join("fake-home");
    let ssh_dir = fake_home.join(".ssh");
    let project = fake_home.join("Code/demo-mac");
    let scratch = tmp.path().join("scratch");
    let tool_bin = tmp.path().join("tool-bin");

    fs::create_dir_all(&ssh_dir).unwrap();
    fs::create_dir_all(project.join("src")).unwrap();
    fs::create_dir_all(&tool_bin).unwrap();
    fs::write(ssh_dir.join("id_ed25519"), "SSH-KEY-DATA").unwrap();
    fs::write(project.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();

    // Place a test `cargo` executable inside an isolated read-only tool dir.
    let fake_cargo = tool_bin.join("cargo");
    let script = format!(
        "#!/bin/sh\n\
         echo \"PWD=$(pwd)\"\n\
         echo \"USER=$USER OFFLINE=$CARGO_NET_OFFLINE\"\n\
         echo \"LEAK_LINE=secretowner@Owner-MacBook.local\"\n\
         /bin/cat \"{}\" 2>&1 || echo \"SSH_BLOCKED\"\n",
        fs::canonicalize(ssh_dir.join("id_ed25519")).unwrap().display()
    );
    fs::write(&fake_cargo, script).unwrap();
    fs::set_permissions(&fake_cargo, fs::Permissions::from_mode(0o755)).unwrap();

    let canonical_home = fs::canonicalize(&fake_home).unwrap();
    let canonical_tool_bin = fs::canonicalize(&tool_bin).unwrap();

    let mut cfg = LocalSandboxedMacConfig::new(
        scratch,
        canonical_home,
        "secretowner".into(),
        "Owner-MacBook.local".into(),
    );
    cfg.extra_readonly_roots = vec![canonical_tool_bin.clone()];
    cfg.tool_search_path = format!("{}:/usr/bin:/bin", canonical_tool_bin.display());
    let runner = LocalSandboxedMac::new(cfg);
    // 1. Without approval baseline, `Cargo.toml` triggers `PolicyDenied`.
    let unapproved_req = BuildRequest::new("demo-mac", &project, BuildTool::Cargo, vec!["check".into()]);
    assert!(matches!(
        runner.run(&unapproved_req),
        Err(HostBuildError::PolicyDenied { .. })
    ));
    // 2. Approve baseline and run: succeeds inside Seatbelt, blocks ~/.ssh, scrubs logs.
    let (snap, _) = evaluate_directory(&project, None).unwrap();
    let mut approved_req = BuildRequest::new("demo-mac", &project, BuildTool::Cargo, vec!["check".into()]);
    approved_req.approved_baseline = Some(snap.into_baseline());
    approved_req.timeout = Duration::from_secs(15);
    let outcome = runner.run(&approved_req).unwrap();
    assert_eq!(outcome.exit_code, 0, "stderr: {}", outcome.redacted_stderr);
    assert!(!outcome.timed_out);
    assert!(outcome.redacted_stdout.contains("PWD=/work/demo-mac"));
    assert!(outcome.redacted_stdout.contains("USER=user OFFLINE=true"));
    assert!(outcome.redacted_stdout.contains("LEAK_LINE=user@workstation"));
    assert!(outcome.redacted_stdout.contains("SSH_BLOCKED"));
    assert!(!outcome.redacted_stdout.contains("SSH-KEY-DATA"));
    assert!(!outcome.redacted_stdout.contains("secretowner"));
    assert!(!outcome.redacted_stdout.contains("Owner-MacBook"));
}
