use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anclav_app::ProjectPlan;
use anclav_domain::{Project, ProjectName};
use anclav_vmm_protocol::VmSpec;

use super::*;

const HOST_MARKER_USER: &str = "fakehostuser";
const HOST_MARKER_HOME: &str = "/Users/fakehostuser";

struct MasterExit(Arc<SshRemote>, Server);
impl Drop for MasterExit {
    fn drop(&mut self) {
        let _ = self.0.call(&self.1, &["-O", "exit"]).command().output();
    }
}

/// Fake VMM serving `control.sock` and real `anclav_sync::serve` on `sync.sock`.
fn fake_sync_vmm(run: PathBuf, guest_home: PathBuf) {
    std::thread::spawn(move || {
        let fifo = run.join("secrets");
        while !fifo.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut got = Vec::new();
        std::fs::File::open(&fifo).unwrap().read_to_end(&mut got).unwrap();

        let _ = std::fs::remove_file(run.join("sync.sock"));
        let sync_sock = UnixListener::bind(run.join("sync.sock")).unwrap();
        let home = guest_home.clone();
        std::thread::spawn(move || {
            for conn in sync_sock.incoming().flatten() {
                let home = home.clone();
                std::thread::spawn(move || {
                    let Ok(reader) = conn.try_clone() else { return };
                    let _ = anclav_sync::serve(reader, conn, &home);
                });
            }
        });

        let control = UnixListener::bind(run.join("control.sock")).unwrap();
        for c in control.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(c.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            let req: ControlRequest = serde_json::from_str(&line).unwrap();
            let stopping = matches!(req, ControlRequest::Stop);
            let answer = ControlResponse::Status {
                status: status(if stopping { Phase::Stopping } else { Phase::Ready }),
            };
            let mut out = serde_json::to_vec(&answer).unwrap();
            out.push(b'\n');
            (&c).write_all(&out).unwrap();
            if stopping {
                std::fs::write(run.join("state"), "inactive\n").unwrap();
                let _ = std::fs::remove_file(run.join("control.sock"));
                let _ = std::fs::remove_file(run.join("sync.sock"));
                return;
            }
        }
    });
}

fn wait_until(timeout: Duration, label: &str, mut pred: impl FnMut() -> bool) {
    let start = Instant::now();
    while !pred() {
        assert!(
            start.elapsed() < timeout,
            "timed out after {timeout:?} waiting for {label}"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn make_project(name: &str, host_path: PathBuf, binding: &str) -> Project {
    Project::new(
        ProjectName::try_from(name.to_owned()).unwrap(),
        host_path,
        vec![],
        binding.to_owned(),
    )
    .unwrap()
}

struct SyncFixture {
    _dir: tempfile::TempDir,
    data: PathBuf,
    run_dir: PathBuf,
    state_root: PathBuf,
    guest_home: PathBuf,
    remote: Arc<SshRemote>,
    _sshd: Sshd,
    server: Server,
    profile: Profile,
    machines: RemoteMachines<Profiles, Servers, Vault>,
    image: BaseImage,
}

fn sync_fixture(projects: Vec<Project>) -> SyncFixture {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let (here, there) = (dir.path().join("here"), dir.path().join("srv"));
    let data = there.join("data");
    let guest_home = there.join("guest-home");
    let state_root = here.join("persistent-state");
    let run_dir = here.join("r");
    std::fs::create_dir_all(data.join("current")).unwrap();
    std::fs::create_dir_all(here.join("home")).unwrap();
    std::fs::create_dir_all(&guest_home).unwrap();
    let guest_home = guest_home.canonicalize().unwrap();
    let helper = data.join("current/anclav-remote");
    std::fs::write(&helper, FAKE_HELPER).unwrap();
    std::fs::set_permissions(&helper, PermissionsExt::from_mode(0o755)).unwrap();

    let known = here.join("known");
    let remote = Arc::new(SshRemote::new(
        pipe(dir.path()),
        run_dir.clone(),
        here.join("home"),
        move |id| known.join(format!("{id}.known_hosts")),
    ));
    let key = remote.new_key().unwrap();
    let sshd = Sshd::start(dir.path(), key.public.as_str());
    let mut server = Server::new(
        ServerId::try_from("00112233aabbccdd").unwrap(),
        ServerName::try_from("test").unwrap(),
        ServerHost::try_from("127.0.0.1").unwrap(),
        NonZeroU16::new(sshd.port).unwrap(),
        ServerUser::try_from(user()).unwrap(),
        ServerKey::Keychain(key.public.clone()),
    );
    server.folder = Some(RemoteFolder::try_from(data.to_str().unwrap()).unwrap());
    let device = Device::generate(&mut rand::rngs::StdRng::seed_from_u64(13), "");
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "id": "work", "name": "Work", "device": device,
        "resources": anclav_domain::Resources::default(), "device_revision": 1,
    }))
    .unwrap();
    profile.location = Location::Server(server.id.clone());
    // An unchecked server gives no custom CPU identity (see `fixture_with`).
    profile.persona_enabled = false;
    profile.projects = projects;

    let machines = RemoteMachines::new(
        remote.clone(),
        Profiles(profile.clone()),
        Servers(server.clone()),
        Vault {
            server: ServerSecrets {
                key: Some(key.private),
                ..ServerSecrets::default()
            },
            profiles: Arc::default(),
        },
        run_dir.clone(),
        1,
    )
    .with_sync_supervisor(
        state_root.clone(),
        vec![HOST_MARKER_HOME.into(), HOST_MARKER_USER.into()],
    );

    let local = here.join("images-root");
    let image = BaseImage {
        id: "img-1".into(),
        rootfs: file(&local, "img-1", "rootfs.raw", b"root"),
        kernel: file(&local, "img-1", "vmlinuz", b"kernel"),
        initrd: file(&local, "img-1", "initrd.img", b"initrd"),
        kernel_release: "6.12".into(),
        base_fs_uuid: "0b9c1f3e-1111-2222-3333-444455556666".into(),
        system_layer: Some(file(&local, "img-1", "system.img", b"system")),
        browser_layer: None,
        guest_protocol: Some(1),
    };
    SyncFixture {
        _dir: dir,
        data,
        run_dir,
        state_root,
        guest_home,
        remote,
        _sshd: sshd,
        server,
        profile,
        machines,
        image,
    }
}

fn find_state_file(root: &Path, name: &str) -> Option<PathBuf> {
    let target = format!("sync-{name}.json");
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let p = entry.path().join(&target);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn assert_zero_leak(data: &Path, app_dir: &Path) {
    let offered_raw = std::fs::read_to_string(data.join("run/work/offered.json")).unwrap();
    let offered: VmSpec = serde_json::from_str(&offered_raw).unwrap();
    assert!(offered.projects.is_empty() && offered.host_markers.is_empty());
    assert!(holds(data, HOST_MARKER_HOME.as_bytes()).is_empty());
    assert!(holds(data, HOST_MARKER_USER.as_bytes()).is_empty());
    assert!(holds(data, app_dir.to_string_lossy().as_bytes()).is_empty());
}

fn assert_review_flow(f: &SyncFixture, id: &ProfileId, app_dir: &Path, guest_app: &Path) {
    let mcp_body = b"{\"mcpServers\":{}}\n";
    std::fs::write(guest_app.join("from-guest.txt"), b"guest-bytes").unwrap();
    std::fs::write(guest_app.join(".mcp.json"), mcp_body).unwrap();
    wait_until(Duration::from_secs(15), "guest->host + review", || {
        app_dir.join("from-guest.txt").is_file()
            && f.machines
                .project_report(id, "app")
                .unwrap()
                .is_some_and(|r| r.to_review.iter().any(|t| t.path == ".mcp.json"))
    });
    assert_eq!(
        std::fs::read(app_dir.join("from-guest.txt")).unwrap(),
        b"guest-bytes"
    );
    assert!(!app_dir.join(".mcp.json").exists());
    let ver = f.machines.guest_version(id, "app", ".mcp.json").unwrap();
    assert_eq!(ver.text.as_deref(), Some("{\"mcpServers\":{}}\n"));
    assert_eq!(ver.size, mcp_body.len() as u64);
    assert!(
        f.machines
            .accept_file(id, "app", ".mcp.json", "00000000")
            .is_err()
    );
    assert!(!app_dir.join(".mcp.json").exists());
    f.machines.accept_file(id, "app", ".mcp.json", &ver.hash).unwrap();
    wait_until(Duration::from_secs(15), "accepted .mcp.json", || {
        app_dir.join(".mcp.json").is_file()
    });
    assert_eq!(std::fs::read(app_dir.join(".mcp.json")).unwrap(), mcp_body);
}

fn assert_stop_lifecycle(
    f: &SyncFixture,
    id: &ProfileId,
    plan: &BootPlan,
    app_dir: &Path,
    guest_app: &Path,
    state_file: &Path,
) {
    std::fs::write(app_dir.join("final.txt"), b"before-stop").unwrap();
    f.machines.stop(id, Duration::from_secs(10)).unwrap();
    assert_eq!(
        std::fs::read(guest_app.join("final.txt")).unwrap(),
        b"before-stop"
    );
    assert!(f.machines.unsynced_projects(id).unwrap().is_empty());
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(state_file).unwrap()).unwrap();
    assert_eq!(saved["last_sync_complete"], serde_json::Value::Bool(true));

    fake_sync_vmm(f.data.join("run/work"), f.guest_home.clone());
    f.machines.start(id, plan).unwrap();
    f.machines.wait_settled(id, Duration::from_secs(10)).unwrap();
    wait_until(Duration::from_secs(15), "last_sync_complete=false", || {
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(state_file).unwrap())
            .ok()
            .is_some_and(|v| v["last_sync_complete"] == serde_json::Value::Bool(false))
    });
    std::fs::write(f.data.join("run/work/state"), "inactive\n").unwrap();
    let _ = std::fs::remove_file(f.data.join("run/work/control.sock"));
    let _ = std::fs::remove_file(f.data.join("run/work/sync.sock"));
    let _ = f.remote.call(&f.server, &["-O", "exit"]).command().output();
    assert!(matches!(
        f.machines.status(id).unwrap(),
        RuntimeStatus::Stopped { .. }
    ));
    assert_eq!(f.machines.unsynced_projects(id).unwrap(), vec!["app"]);
}

#[test]
fn remote_sync_two_way_zero_leak_holdback_review_dynamic_and_stop_lifecycle() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let host_root = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let host_base = host_root.path().canonicalize().unwrap();
    let (app_dir, extra_dir) = (host_base.join("app"), host_base.join("extra"));
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(&extra_dir).unwrap();
    std::fs::write(app_dir.join("hello.txt"), b"from-host").unwrap();
    std::fs::write(app_dir.join("leak.txt"), format!("home={HOST_MARKER_HOME}")).unwrap();
    std::fs::write(
        app_dir.join("key.pem"),
        b"-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n",
    )
    .unwrap();
    std::fs::write(extra_dir.join("extra.txt"), b"dynamic-project").unwrap();

    let project_a = make_project("app", app_dir.clone(), "binding-a");
    let project_b = make_project("extra", extra_dir.clone(), "binding-b");
    let f = sync_fixture(vec![project_a.clone()]);
    let _master_exit = MasterExit(f.remote.clone(), f.server.clone());
    let profile = f.profile.clone();
    let id = profile.id.clone();

    let observer_hits = Arc::new(AtomicUsize::new(0));
    let hits = observer_hits.clone();
    f.machines.set_sync_observer(move |_| {
        hits.fetch_add(1, Ordering::SeqCst);
    });

    let disk = f.machines.ensure(&id, &f.image, 64).unwrap();
    fake_sync_vmm(f.data.join("run/work"), f.guest_home.clone());
    let plan = BootPlan::new(
        BootMode::Run,
        &profile,
        Exit::None,
        &f.image,
        disk,
        "ssh-ed25519 AAAA".into(),
        "u",
    );
    f.machines.start(&id, &plan).unwrap();
    assert_zero_leak(&f.data, &app_dir);

    let settled = f.machines.wait_settled(&id, Duration::from_secs(10)).unwrap();
    assert!(matches!(settled, RuntimeStatus::Running { .. }));
    let guest_app = f.guest_home.join("work/app");
    wait_until(Duration::from_secs(15), "host->guest + holdback", || {
        guest_app.join("hello.txt").is_file()
            && f.machines
                .project_report(&id, "app")
                .unwrap()
                .is_some_and(|r| r.held_back.contains(&"leak.txt".to_owned()))
    });
    assert_eq!(std::fs::read(guest_app.join("hello.txt")).unwrap(), b"from-host");
    assert!(!guest_app.join("leak.txt").exists() && !guest_app.join("key.pem").exists());
    let report = f.machines.project_report(&id, "app").unwrap().unwrap();
    assert!(report.held_back.contains(&"key.pem".to_owned()), "{report:?}");

    let state_file = find_state_file(&f.state_root, "app").expect("state file in state_root");
    assert!(find_state_file(&f.run_dir, "app").is_none());
    let dir_mode = std::fs::metadata(state_file.parent().unwrap())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let file_mode = std::fs::metadata(&state_file).unwrap().permissions().mode() & 0o777;
    assert_eq!((dir_mode, file_mode), (0o700, 0o600));

    assert_review_flow(&f, &id, &app_dir, &guest_app);

    let hits_before = observer_hits.load(Ordering::SeqCst);
    assert!(hits_before > 0);
    let user_name = profile.device.user.clone();
    let plan_a = ProjectPlan {
        guest_path: project_a.guest_path(user_name.as_str()),
        project: project_a,
    };
    let plan_b = ProjectPlan {
        guest_path: project_b.guest_path(user_name.as_str()),
        project: project_b,
    };
    f.machines.set_projects(&id, &[plan_a.clone(), plan_b]).unwrap();
    let guest_extra = f.guest_home.join("work/extra");
    wait_until(Duration::from_secs(15), "dynamic extra project", || {
        guest_extra.join("extra.txt").is_file()
    });
    assert_eq!(
        std::fs::read(guest_extra.join("extra.txt")).unwrap(),
        b"dynamic-project"
    );
    assert!(observer_hits.load(Ordering::SeqCst) > hits_before);
    f.machines.set_projects(&id, &[plan_a]).unwrap();
    assert!(f.machines.project_report(&id, "extra").unwrap().is_none());

    assert_stop_lifecycle(&f, &id, &plan, &app_dir, &guest_app, &state_file);
}
