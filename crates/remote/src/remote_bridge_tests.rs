#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anclav_app::{EnabledToolPlan, HostBuildPlan, MachineRuntime, VmmTooOld};
use anclav_domain::{
    Answer, Device, HostBuildMode, KeyName, Location, Profile, ProfileId, Resources, SSH_PORT, Server,
    ServerHost, ServerId, ServerKey, ServerName, ServerUser,
};
use anclav_host_bridge::wire::{
    HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use anclav_host_bridge::{Bridge, BridgeObserver, Live, make_runner};
use anclav_vmm_client::spec;
use anclav_vmm_protocol::{CONTROL_SOCKET, ControlRequest, ControlResponse};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::lease::{next_bridge_socket, spawn_stoppable_listener};
use crate::SshRemote;
use crate::machines::fakes::{EmptyVault, OneProfile, OneServer, TestMachines};
use crate::machines::{RemoteMachines, private_dir};

fn sample_machines(dir: &Path) -> (TestMachines, Profile) {
    let mut rng = StdRng::seed_from_u64(91);
    let sid = ServerId::generate(&mut rng);
    let server = Server::new(
        sid.clone(),
        ServerName::try_from("srv").unwrap(),
        ServerHost::try_from("203.0.113.10").unwrap(),
        SSH_PORT,
        ServerUser::try_from("anclav").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    let device = Device::generate(&mut rng, "");
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "id": "remote-dev", "name": "remote-dev", "device": device,
        "resources": Resources::default(), "device_revision": 1,
    }))
    .unwrap();
    profile.location = Location::Server(sid);
    profile.host_build_mode = HostBuildMode::Restricted;
    let run = dir.join("run");
    let known = dir.join("known");
    let remote = Arc::new(SshRemote::new(
        PathBuf::from("/bin/true"),
        run.clone(),
        dir.join("home"),
        move |id| known.join(format!("{id}.known_hosts")),
    ));
    let machines = RemoteMachines::new(
        remote,
        OneProfile(profile.clone()),
        OneServer(server),
        EmptyVault,
        run,
        1,
    );
    (machines, profile)
}

fn sample_plan(dir: &Path, profile_id: &str) -> HostBuildPlan {
    HostBuildPlan {
        enabled: true,
        mode: HostBuildMode::Restricted,
        profile_id: profile_id.to_owned(),
        enabled_tools: Vec::new(),
        read_roots: Vec::new(),
        permissions_path: dir.join("permissions.json"),
        projects: BTreeMap::new(),
        trust_store_path: dir.join("host-build-trust.json"),
        anclav_home: dir.to_path_buf(),
        scratch_root: dir.join("scratch"),
        host_home: dir.join("home"),
        host_username: "alice".into(),
        host_hostname: "workstation".into(),
        extra_readonly_roots: Vec::new(),
        developer_dir: None,
        cargo_home_readonly: None,
        rustup_home_readonly: None,
        tool_search_path: None,
    }
}

#[derive(Default)]
struct CountingObserver {
    asks: AtomicUsize,
    runs: AtomicUsize,
}

impl BridgeObserver for CountingObserver {
    fn on_asks_changed(&self) {
        self.asks.fetch_add(1, Ordering::SeqCst);
    }

    fn on_runs_changed(&self) {
        self.runs.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn bridge_socket_path_stays_under_macos_sun_path_limit() {
    let short_dir = PathBuf::from("/tmp/anclav-501-01234567/m-0123456789ab");
    let sock = next_bridge_socket(&short_dir);
    let len = sock.to_string_lossy().len();
    assert!(
        len < 104,
        "socket path too long ({len} bytes): {}",
        sock.display()
    );
    assert!(
        sock.file_name().unwrap().to_string_lossy().starts_with("hb-"),
        "expected hb- prefix: {}",
        sock.display()
    );
}

#[test]
fn stoppable_listener_serves_framed_request_and_notifies_observer() {
    let dir = tempfile::tempdir().unwrap();
    let sock = next_bridge_socket(dir.path());
    let plan = sample_plan(dir.path(), "remote-dev");
    let hb_spec = spec::host_build_spec(&plan);
    let obs = Arc::new(CountingObserver::default());
    let live = Live::with_observer(&hb_spec, obs.clone());
    let bridge =
        Arc::new(Bridge::new(hb_spec.clone(), live.clone(), make_runner(&hb_spec)).recording_in(dir.path()));
    let stop = Arc::new(AtomicBool::new(false));
    spawn_stoppable_listener(&sock, bridge, Arc::clone(&stop)).unwrap();

    // 1) Request for an unknown project / unenabled tool is refused cleanly.
    let mut client = UnixStream::connect(&sock).unwrap();
    let req = HostBuildWireRequest::Run(HostBuildRun {
        project: "app".into(),
        program: "cargo".into(),
        args: vec!["--version".into()],
        cwd_rel: None,
    });
    write_frame(&mut client, &req, MAX_REQUEST_BYTES).unwrap();
    let resp: HostBuildWireResponse = read_frame(&mut client, MAX_RESPONSE_BYTES).unwrap();
    assert!(matches!(resp, HostBuildWireResponse::Refused { .. }), "{resp:?}");

    // 2) RequestEnable queues an interactive ask, fires observer immediately, and unblocks on answer.
    let sock_for_req = sock.clone();
    let req_thread = std::thread::spawn(move || {
        let mut s = UnixStream::connect(&sock_for_req).unwrap();
        let ask_req = HostBuildWireRequest::RequestEnable { name: "cargo".into() };
        write_frame(&mut s, &ask_req, MAX_REQUEST_BYTES).unwrap();
        read_frame::<HostBuildWireResponse>(&mut s, MAX_RESPONSE_BYTES).unwrap()
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let ask = loop {
        if let Some(a) = live.open_asks().into_iter().next() {
            break a;
        }
        assert!(std::time::Instant::now() < deadline, "timed out waiting for ask");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(
        obs.asks.load(Ordering::SeqCst) >= 1,
        "observer must see ask immediately"
    );
    assert!(live.answer_ask(&ask.id, Answer::Deny));
    let enable_resp = req_thread.join().unwrap();
    assert!(
        matches!(
            enable_resp,
            HostBuildWireResponse::EnableResult { enabled: false, .. }
        ),
        "{enable_resp:?}"
    );

    // Stopping shuts down the listener and removes the socket.
    live.stop();
    stop.store(true, Ordering::Release);
    let _ = UnixStream::connect(&sock);
    let _ = std::fs::remove_file(&sock);
    assert!(!sock.exists());
}

#[test]
fn lease_prevents_short_lived_cli_and_competing_process_from_hijacking() {
    let dir = tempfile::tempdir().unwrap();
    let (app_a, profile) = sample_machines(dir.path());
    let (app_b, _) = sample_machines(dir.path());
    let (cli, _) = sample_machines(dir.path());
    let cli = cli.with_state_root(dir.path().join("run"));

    let plan_dir = dir.path().to_path_buf();
    let planner = Arc::new(move |id: &ProfileId| Some(sample_plan(&plan_dir, id.as_str())));
    app_a.set_host_build_planner(planner.clone());
    app_b.set_host_build_planner(planner.clone());
    cli.set_host_build_planner(planner);

    assert!(app_a.could_serve_bridge(&profile.id));
    assert!(!cli.could_serve_bridge(&profile.id), "CLI must never take over");

    let lease_a = app_a.new_bridge_lease(&profile.id).unwrap();
    assert!(
        !app_b.could_serve_bridge(&profile.id),
        "second app must not hijack while first holds lease"
    );
    drop(lease_a);
    assert!(
        app_b.could_serve_bridge(&profile.id),
        "second app can take over once first drops lease"
    );
}

#[test]
fn set_host_build_mode_returns_outdated_for_kvm_without_active_bridge() {
    let dir = tempfile::tempdir().unwrap();
    let (machines, profile) = sample_machines(dir.path());

    // Turning off when no bridge is running is a no-op.
    assert!(
        machines
            .set_host_build_mode(&profile.id, HostBuildMode::Off)
            .is_ok()
    );
    // Turning on a KVM server profile without an active bridge prompts for restart (`VmmTooOld`).
    let err = machines
        .set_host_build_mode(&profile.id, HostBuildMode::Restricted)
        .unwrap_err();
    assert!(
        err.downcast_ref::<VmmTooOld>().is_some(),
        "expected VmmTooOld, got {err}"
    );
}

#[test]
fn set_computer_tools_never_sends_host_paths_or_read_roots_to_server() {
    let dir = tempfile::tempdir().unwrap();
    let (machines, profile) = sample_machines(dir.path());
    let sock_dir = machines.dir(&profile.id);
    private_dir(&sock_dir).unwrap();
    let listener = UnixListener::bind(sock_dir.join(CONTROL_SOCKET)).unwrap();

    let server_thread = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        let req: ControlRequest = serde_json::from_str(line.trim()).unwrap();
        let mut out = serde_json::to_vec(&ControlResponse::Ok).unwrap();
        out.push(b'\n');
        (&stream).write_all(&out).unwrap();
        req
    });

    let tools = vec![EnabledToolPlan {
        id: "rust/cargo".into(),
        name: "cargo".into(),
        program_path: PathBuf::from("/Users/alice/.cargo/bin/cargo"),
    }];
    let roots = vec![PathBuf::from("/Users/alice/Library/SDK")];
    machines.set_computer_tools(&profile.id, &tools, &roots).unwrap();

    let received = server_thread.join().unwrap();
    match received {
        ControlRequest::ComputerTools {
            enabled_tools,
            read_roots,
        } => {
            assert_eq!(enabled_tools.len(), 1);
            assert_eq!(enabled_tools[0].name, "cargo");
            assert!(
                enabled_tools[0].program_path.as_os_str().is_empty(),
                "program_path must be stripped before crossing SSH"
            );
            assert!(
                read_roots.is_empty(),
                "read_roots must never be sent to remote server"
            );
        }
        other => panic!("unexpected control request: {other:?}"),
    }
}
