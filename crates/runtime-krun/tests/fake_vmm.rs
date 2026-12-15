//! The runtime against a fake `anclav-vmm`: this test binary itself, started through
//! a small script, plays the VMM (lock, status file, control socket) without a VM.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::io::BufReader;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anclav_app::{BaseImage, BootMode, BootPlan, MachinePhase, MachineRuntime, RuntimeStatus};
use anclav_domain::{Device, Exit, ExitSecrets, Profile, ProfileId, PublicExit};
use anclav_guest_protocol::{recv, send};
use anclav_runtime_krun::KrunRuntime;
use anclav_vmm_protocol::{
    CONTROL_SOCKET, CONTROL_VERSION, ControlRequest, ControlResponse, LOCK_FILE, PID_FILE, Phase, SPEC_FILE,
    STATUS_FILE, VmStatus, lock, write_json_atomic,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

const DIR_ENV: &str = "FAKE_VMM_DIR";
const MODE_ENV: &str = "FAKE_VMM_MODE";
const SPEC_ENV: &str = "FAKE_VMM_SPEC";
const PASSWORD: &str = "s3cret-pw";
/// Grows by a byte with every connection to the fake VMM's control socket.
const ASKED_FILE: &str = "asked";

/// The fake VMM's body. Modes: `normal`; `deaf` (ignores stop); `crash` (dies at
/// once, saying why on stderr); `old` (made before VMMs said their version).
#[test]
#[ignore = "the fake VMM; the other tests start it through a script"]
fn fake_vmm_entry() {
    let Some(dir) = std::env::var_os(DIR_ENV).map(PathBuf::from) else {
        return;
    };
    let mode = std::env::var(MODE_ENV).unwrap_or_default();
    if mode == "crash" {
        eprintln!("boom: no hypervisor here");
        std::process::exit(3);
    }
    // As the real VMM: the lock first, then this start's spec becomes spec.json.
    let offered = dir.join(std::env::var_os(SPEC_ENV).unwrap());
    let Some(_lock) = lock::lock_for_life(&dir.join(LOCK_FILE)).unwrap() else {
        let _ = std::fs::remove_file(&offered);
        eprintln!("this machine is already running");
        std::process::exit(1);
    };
    std::fs::rename(&offered, dir.join(SPEC_FILE)).unwrap();
    // The exit's secrets arrive on stdin; the test learns only whether they did.
    let mut secrets = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut secrets).unwrap();
    let secrets: ExitSecrets = serde_json::from_str(&secrets).unwrap();
    let got = secrets.proxy_password.as_deref() == Some(PASSWORD);
    std::fs::write(dir.join("got-secrets"), if got { "yes" } else { "no" }).unwrap();
    // Slow to come up, so a second start overlaps this one.
    std::thread::sleep(Duration::from_millis(100));
    let pid = std::process::id();
    std::fs::write(dir.join(PID_FILE), pid.to_string()).unwrap();
    let status = VmStatus {
        version: if mode == "old" { 0 } else { CONTROL_VERSION },
        phase: Phase::Ready,
        pid,
        phase_at_ms: 0,
        applied_revision: Some(1),
        error: None,
        fault: None,
        network: None,
        exit_why: None,
        exit_hop: None,
        pin_mismatch: None,
        projects: vec![],
        browser: None,
        stopped_idle: false,
        install: None,
        memory_given_back: 0,
        ports: vec![],
        idle: None,
    };
    write_json_atomic(&dir.join(STATUS_FILE), &status).unwrap();
    let _ = std::fs::remove_file(dir.join(CONTROL_SOCKET));
    let listener = UnixListener::bind(dir.join(CONTROL_SOCKET)).unwrap();
    for conn in listener.incoming().flatten() {
        // One mark per connection: tests count how often the VMM was woken.
        let mut asked = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(ASKED_FILE))
            .unwrap();
        std::io::Write::write_all(&mut asked, b".").unwrap();
        let mut reader = BufReader::new(conn.try_clone().unwrap());
        let mut writer = &conn;
        while let Ok(req) = recv::<ControlRequest>(&mut reader) {
            let stop = req == ControlRequest::Stop;
            let mut answer = status.clone();
            if stop {
                answer.phase = Phase::Stopping;
            }
            let _ = send(&mut writer, &ControlResponse::Status { status: answer });
            if stop && mode != "deaf" {
                std::process::exit(0);
            }
        }
    }
}

struct Machine {
    dir: tempfile::TempDir,
    runtime: KrunRuntime,
    id: ProfileId,
}

impl Machine {
    fn new(mode: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fake-vmm");
        let exe = std::env::current_exe().unwrap();
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n{DIR_ENV}=\"$1\" {SPEC_ENV}=\"$2\" {MODE_ENV}={mode} exec '{}' fake_vmm_entry --exact --ignored --nocapture\n",
                exe.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = dir.path().join("run");
        let runtime = KrunRuntime::new(script, move |_| run.clone());
        Self {
            dir,
            runtime,
            id: ProfileId::try_from("fake").unwrap(),
        }
    }

    fn run_dir(&self) -> PathBuf {
        self.dir.path().join("run")
    }

    fn plan(&self) -> BootPlan {
        self.plan_with(Exit::System)
    }

    fn plan_with(&self, exit: Exit) -> BootPlan {
        let profile = Profile {
            id: self.id.clone(),
            name: "Fake".into(),
            device: Device::generate(&mut StdRng::seed_from_u64(1)),
            resources: anclav_domain::Resources::default(),
            device_revision: 1,
            exit: exit.public(),
            entry: anclav_domain::EntryOverride::Inherit,
            exit_pin: anclav_domain::ExitPin::Off,
            projects: vec![],
            presets: anclav_domain::Presets::default(),
            browser: None,
            components: anclav_domain::Components::default(),
            vault_id: None,
            harnesses: std::collections::BTreeMap::new(),
            providers: std::collections::BTreeSet::new(),
            signs_in: std::collections::BTreeSet::new(),
            endpoints: Vec::new(),
            claude_code_endpoint: None,
            endpoint_keys: std::collections::BTreeSet::new(),
            variables: std::collections::BTreeSet::new(),
            location: anclav_domain::Location::Local,
            runtime_mode: anclav_domain::ServerMode::MicroVm,
            encrypted: false,
            journal: anclav_domain::JournalSettings::default(),
            folder: None,
            icon: None,
            color: None,
            host_build_mode: anclav_domain::HostBuildMode::Off,
            persona_enabled: false,
            agents_enabled: true,
            vault_enabled: false,
            pinned_ports: vec![],
            ephemeral: false,
            ephemeral_expires_at: None,
            notes: None,
            tags: vec![],
            keep_awake: false,
        };
        let image = BaseImage {
            id: "test".into(),
            rootfs: "/nonexistent/rootfs.raw".into(),
            kernel: "/nonexistent/vmlinuz".into(),
            initrd: "/nonexistent/initrd.img".into(),
            kernel_release: "6.12.0-test".into(),
            base_fs_uuid: "base-uuid".into(),
            system_layer: Some("/nonexistent/system.img".into()),
            browser_layer: None,
            guest_protocol: Some(1),
        };
        let disk = self.dir.path().join("disk.raw");
        BootPlan::new(
            BootMode::Run,
            &profile,
            exit,
            &image,
            disk,
            "ssh-ed25519 AAAA".into(),
            "uuid",
        )
    }

    fn start(&self) -> Result<(), String> {
        self.runtime
            .start(&self.id, &self.plan())
            .map_err(|e| e.to_string())
    }

    fn status(&self) -> RuntimeStatus {
        self.runtime.status(&self.id).unwrap()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = self.runtime.stop(&self.id, Duration::from_millis(200));
    }
}

/// What a VMM that died would leave: a socket nobody listens on, files naming a
/// process that is gone.
fn leave_stale_files(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    drop(UnixListener::bind(dir.join(CONTROL_SOCKET)).unwrap());
    std::fs::write(dir.join(PID_FILE), "1").unwrap();
    let old = VmStatus {
        version: CONTROL_VERSION,
        phase: Phase::Ready,
        pid: 1,
        phase_at_ms: 0,
        applied_revision: Some(1),
        error: None,
        fault: None,
        network: None,
        exit_why: None,
        exit_hop: None,
        pin_mismatch: None,
        projects: vec![],
        browser: None,
        stopped_idle: false,
        install: None,
        memory_given_back: 0,
        ports: vec![],
        idle: None,
    };
    write_json_atomic(&dir.join(STATUS_FILE), &old).unwrap();
}

fn is_ready(s: &RuntimeStatus) -> bool {
    matches!(
        s,
        RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            ..
        }
    )
}

#[test]
fn a_machine_runs_once_whatever_a_dead_vmm_left() {
    let m = Machine::new("normal");
    leave_stale_files(&m.run_dir());
    assert!(matches!(m.status(), RuntimeStatus::Stopped { .. }));
    m.start().unwrap();
    assert!(is_ready(&m.status()));

    let second = m.start().unwrap_err();
    assert!(second.contains("already running"), "{second}");
    assert!(is_ready(&m.status()), "the second start left the first alone");

    m.runtime.stop(&m.id, Duration::from_secs(5)).unwrap();
    assert!(matches!(m.status(), RuntimeStatus::Stopped { .. }));
    assert!(!lock::is_held(&m.run_dir().join(LOCK_FILE)).unwrap());
}

#[test]
fn a_machine_started_by_an_older_vmm_says_so() {
    let fits = |m: &Machine| matches!(m.status(), RuntimeStatus::Running { outdated: false, .. });
    let current = Machine::new("normal");
    current.start().unwrap();
    assert!(fits(&current));
    let old = Machine::new("old");
    old.start().unwrap();
    assert!(
        matches!(old.status(), RuntimeStatus::Running { outdated: true, .. }),
        "{:?}",
        old.status()
    );
}

#[test]
fn a_vmm_that_ignores_stop_is_killed() {
    let m = Machine::new("deaf");
    m.start().unwrap();
    m.runtime.stop(&m.id, Duration::from_millis(300)).unwrap();
    assert!(matches!(m.status(), RuntimeStatus::Stopped { .. }));
}

#[test]
fn a_vmm_that_dies_at_once_says_why() {
    let m = Machine::new("crash");
    std::fs::create_dir_all(m.run_dir()).unwrap();
    let err = m.start().unwrap_err();
    assert!(err.contains("boom: no hypervisor here"), "{err}");
}

#[test]
fn two_starts_at_once_boot_one_machine_and_leave_its_files_alone() {
    let m = Machine::new("normal");
    let results: Vec<Result<(), String>> = std::thread::scope(|s| {
        let a = s.spawn(|| m.start());
        let b = s.spawn(|| m.start());
        vec![a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1, "{results:?}");
    assert!(is_ready(&m.status()));
    let left: Vec<String> = std::fs::read_dir(m.run_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("spec-") || n.starts_with("vmm-"))
        .collect();
    assert!(left.is_empty(), "files of the losing start: {left:?}");
    assert!(m.run_dir().join(SPEC_FILE).exists());
    assert!(m.run_dir().join("vmm.log").exists());
}

#[test]
fn the_exits_secrets_reach_the_vmm_on_stdin_and_no_file_holds_them() {
    let m = Machine::new("normal");
    let exit: Exit = format!("socks5://alice:{PASSWORD}@127.0.0.1:1080")
        .parse()
        .unwrap();
    m.runtime.start(&m.id, &m.plan_with(exit)).unwrap();
    assert!(is_ready(&m.status()));
    let got = std::fs::read_to_string(m.run_dir().join("got-secrets")).unwrap();
    assert_eq!(got, "yes");
    for e in std::fs::read_dir(m.run_dir()).unwrap() {
        let path = e.unwrap().path();
        if path.is_file() {
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            assert!(!text.contains(PASSWORD), "{} holds the password", path.display());
        }
    }
    let spec = std::fs::metadata(m.run_dir().join(SPEC_FILE)).unwrap();
    assert_eq!(spec.permissions().mode() & 0o777, 0o600);

    let running = m.runtime.remove(&m.id).unwrap_err().to_string();
    assert!(running.contains("running"), "{running}");
    m.runtime.stop(&m.id, Duration::from_secs(5)).unwrap();
    m.runtime.remove(&m.id).unwrap();
    assert!(!m.run_dir().exists(), "removed with the profile");
}

#[test]
fn the_reported_status_comes_from_the_files_without_waking_the_vmm() {
    let m = Machine::new("normal");
    let asked = || std::fs::read(m.run_dir().join(ASKED_FILE)).map_or(0, |b| b.len());
    assert!(matches!(
        m.runtime.reported_status(&m.id).unwrap(),
        RuntimeStatus::Stopped { .. }
    ));
    m.start().unwrap();
    // The VMM serves one connection at a time: once a status is answered,
    // the start's own connections are counted too.
    assert!(is_ready(&m.status()));
    let before = asked();
    let reported = m.runtime.reported_status(&m.id).unwrap();
    assert!(is_ready(&reported), "{reported:?}");
    assert!(
        matches!(
            reported,
            RuntimeStatus::Running {
                exit: Some(PublicExit::System),
                applied_revision: Some(1),
                ..
            }
        ),
        "{reported:?}"
    );
    assert_eq!(asked(), before, "nobody asked the VMM");
    assert!(is_ready(&m.status()));
    assert_eq!(asked(), before + 1, "asking it is one connection");
    // A status the VMM before this one left is not this one's.
    let mut old: VmStatus = anclav_vmm_protocol::read_json(&m.run_dir().join(STATUS_FILE)).unwrap();
    old.pid += 1;
    write_json_atomic(&m.run_dir().join(STATUS_FILE), &old).unwrap();
    assert!(matches!(
        m.runtime.reported_status(&m.id).unwrap(),
        RuntimeStatus::Running {
            phase: MachinePhase::Booting,
            ..
        }
    ));
}
