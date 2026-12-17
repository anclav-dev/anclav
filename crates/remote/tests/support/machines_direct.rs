//! A Direct VPS machine found running when the app starts again: its vault
//! proxy is attached anew, once, whoever reads its status first.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// The Direct VPS daemon's control socket: counts the proxy tokens it is handed.
fn fake_direct_daemon(run: &Path, tokens: Arc<AtomicUsize>) {
    let control = UnixListener::bind(run.join("control.sock")).unwrap();
    std::thread::spawn(move || {
        for c in control.incoming().flatten() {
            let Ok(reader) = c.try_clone() else {
                continue;
            };
            let mut line = String::new();
            if BufReader::new(reader).read_line(&mut line).is_err() || line.trim().is_empty() {
                continue;
            }
            let Ok(req) = serde_json::from_str::<ControlRequest>(&line) else {
                continue;
            };
            let answer = match req {
                ControlRequest::SessionSecrets { .. } => {
                    tokens.fetch_add(1, Ordering::SeqCst);
                    ControlResponse::Ok
                }
                _ => ControlResponse::Status {
                    status: status(Phase::Ready),
                },
            };
            let Ok(mut out) = serde_json::to_vec(&answer) else {
                continue;
            };
            out.push(b'\n');
            let _ = (&c).write_all(&out);
        }
    });
}

#[test]
fn concurrent_status_reads_of_a_running_direct_machine_attach_one_proxy_and_send_one_token() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let f = fixture();
    let mut profile = f.profile.clone();
    profile.runtime_mode = anclav_domain::ServerMode::DirectHost;
    let run = f.data.join("run").join(profile.id.as_str());
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("state"), "active\n").unwrap();
    let tokens = Arc::new(AtomicUsize::new(0));
    fake_direct_daemon(&run, tokens.clone());
    let machines = RemoteMachines::new(
        f.remote.clone(),
        Profiles(profile.clone()),
        Servers(f.server.clone()),
        Vault {
            server: f.server_secrets.clone(),
            profiles: f.secrets.clone(),
        },
        f.dir.path().join("here/r"),
        1,
    );
    std::thread::scope(|s| {
        let reads: Vec<_> = (0..3).map(|_| s.spawn(|| machines.status(&profile.id))).collect();
        for read in reads {
            assert!(matches!(
                read.join().unwrap().unwrap(),
                RuntimeStatus::Running { .. }
            ));
        }
    });
    assert_eq!(tokens.load(Ordering::SeqCst), 1, "one proxy, one token");
    let path = std::fs::read_to_string(run.join("api-proxy.path")).unwrap();
    assert!(path.trim().ends_with("api-proxy-1.sock"), "{path}");
}

/// What another process of this computer is to the server's machines: its own
/// `RemoteMachines` over the same run folder, sharing the server's connection.
fn process_of(f: &Fixture, profile: &Profile) -> RemoteMachines<Profiles, Servers, Vault> {
    RemoteMachines::new(
        f.remote.clone(),
        Profiles(profile.clone()),
        Servers(f.server.clone()),
        Vault {
            server: f.server_secrets.clone(),
            profiles: f.secrets.clone(),
        },
        f.dir.path().join("here/r"),
        1,
    )
}

#[test]
fn another_process_reading_a_running_direct_machine_leaves_its_served_keys_alone() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let f = fixture();
    let mut profile = f.profile.clone();
    profile.runtime_mode = anclav_domain::ServerMode::DirectHost;
    let run = f.data.join("run").join(profile.id.as_str());
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("state"), "active\n").unwrap();
    let tokens = Arc::new(AtomicUsize::new(0));
    fake_direct_daemon(&run, tokens.clone());
    let running = |m: &RemoteMachines<Profiles, Servers, Vault>| {
        assert!(matches!(
            m.status(&profile.id).unwrap(),
            RuntimeStatus::Running { .. }
        ));
    };

    let app = process_of(&f, &profile);
    running(&app);
    assert_eq!(tokens.load(Ordering::SeqCst), 1, "the app serves the keys");
    let published = std::fs::read_to_string(run.join("api-proxy.path")).unwrap();

    // `anclav list`, an extension popup, an MCP call: each a process of its own.
    let short_lived = process_of(&f, &profile).with_state_root(f.dir.path().join("here/r"));
    running(&short_lived);
    let long_lived = process_of(&f, &profile);
    running(&long_lived);
    assert_eq!(
        tokens.load(Ordering::SeqCst),
        1,
        "another process handed the daemon a token of its own"
    );
    assert_eq!(
        std::fs::read_to_string(run.join("api-proxy.path")).unwrap(),
        published,
        "another process published its own socket"
    );

    // The app quits while the machine runs on: a short-lived command still
    // does not take over (its proxy would die with it), the next app does.
    drop(app);
    running(&short_lived);
    assert_eq!(tokens.load(Ordering::SeqCst), 1);
    running(&long_lived);
    assert_eq!(tokens.load(Ordering::SeqCst), 2, "no one serves the keys");
}

/// The proxy token the last start handed the server's daemon.
fn token_offered(run: &Path) -> String {
    let spec = std::fs::read_to_string(run.join("offered.json")).unwrap();
    let spec: serde_json::Value = serde_json::from_str(&spec).unwrap();
    spec["proxy_token"].as_str().unwrap().to_owned()
}

#[test]
fn a_start_is_never_kept_waiting_by_a_process_that_served_the_last_run() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let f = fixture();
    let mut profile = f.profile.clone();
    profile.runtime_mode = anclav_domain::ServerMode::DirectHost;
    let run = f.data.join("run").join(profile.id.as_str());
    std::fs::create_dir_all(&run).unwrap();
    let tokens = Arc::new(AtomicUsize::new(0));
    fake_direct_daemon(&run, tokens.clone());
    let plan = BootPlan::new(
        BootMode::Run,
        &profile,
        Exit::None,
        &f.image,
        PathBuf::from("/nowhere"),
        "ssh-ed25519 AAAA".into(),
        "u",
    );

    // An agent's MCP server starts the machine and lives on.
    let agent = process_of(&f, &profile);
    agent.start(&profile.id, &plan).unwrap();
    let first = token_offered(&run);
    // The machine stops (the person stopped it in the app); they start it
    // again there while the agent's process lives on.
    std::fs::write(run.join("state"), "inactive\n").unwrap();
    let app = process_of(&f, &profile);
    app.start(&profile.id, &plan).unwrap();
    let second = token_offered(&run);
    assert_ne!(first, second, "the new run has a token of its own");

    // The agent's next read lets its last run's proxy go and takes nothing over.
    assert!(matches!(
        agent.status(&profile.id).unwrap(),
        RuntimeStatus::Running { .. }
    ));
    assert_eq!(
        tokens.load(Ordering::SeqCst),
        0,
        "the agent handed the daemon a token"
    );
    // Nor does the app, which serves this run already.
    assert!(matches!(
        app.status(&profile.id).unwrap(),
        RuntimeStatus::Running { .. }
    ));
    assert_eq!(tokens.load(Ordering::SeqCst), 0);
}

/// Another process with a connection object of its own (it shares the
/// server's one connection only through its control socket, as the command
/// line does with the app).
fn process_with_own_connection(f: &Fixture, profile: &Profile) -> RemoteMachines<Profiles, Servers, Vault> {
    let here = f.dir.path().join("here");
    let known = here.join("known");
    let remote = Arc::new(SshRemote::new(
        pipe(f.dir.path()),
        here.join("r"),
        here.join("home"),
        move |id| known.join(format!("{id}.known_hosts")),
    ));
    RemoteMachines::new(
        remote,
        Profiles(profile.clone()),
        Servers(f.server.clone()),
        Vault {
            server: f.server_secrets.clone(),
            profiles: f.secrets.clone(),
        },
        here.join("r"),
        1,
    )
}

fn reachable(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

#[test]
fn a_port_forward_one_process_opened_is_closed_by_another() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let f = fixture();
    let mut profile = f.profile.clone();
    profile.runtime_mode = anclav_domain::ServerMode::DirectHost;
    // The service in the "machine": this computer's sshd is the server.
    let service = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let guest_port = service.local_addr().unwrap().port();

    let mcp = process_with_own_connection(&f, &profile);
    let host_port = mcp.port_open(&profile.id, guest_port).unwrap();
    assert!(reachable(host_port));
    drop(mcp);

    let cli = process_with_own_connection(&f, &profile);
    cli.port_close(&profile.id, guest_port).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while reachable(host_port) {
        assert!(
            std::time::Instant::now() < deadline,
            "the forward outlives its close from another process"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(service);
}

#[test]
fn a_forward_whose_connection_went_is_made_again_even_where_another_program_listens() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let f = fixture();
    let mut profile = f.profile.clone();
    profile.runtime_mode = anclav_domain::ServerMode::DirectHost;
    let service = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let guest_port = service.local_addr().unwrap().port();
    let mcp = process_with_own_connection(&f, &profile);
    let first = mcp.port_open(&profile.id, guest_port).unwrap();
    drop(mcp);
    // The connection idles out; the person's own dev server takes the port.
    let exited = f
        .remote
        .call(&f.server, &["-O", "exit"])
        .command()
        .output()
        .unwrap();
    assert!(exited.status.success());
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let squatter = loop {
        if let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", first)) {
            break l;
        }
        assert!(std::time::Instant::now() < deadline, "the port stayed taken");
        std::thread::sleep(Duration::from_millis(50));
    };
    let cli = process_with_own_connection(&f, &profile);
    let again = cli.port_open(&profile.id, guest_port).unwrap();
    assert_ne!(
        again, first,
        "the other program's port was given out as the forward"
    );
    assert!(reachable(again));
    drop((squatter, service));
}
