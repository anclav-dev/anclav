//! Machines on a "server" (the local sshd, ADR 0019 Phase 4) with a fake
//! helper and a fake VMM: the start hands the secrets through the helper's
//! pipe only, the status comes over the forwarded control socket, the
//! terminal's socket reaches the machine over the connection, a dropped
//! connection is opened again with its forwards, and a server that went away
//! shows the machine as running but unreachable. No real KVM: that needs a
//! real server.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

#[path = "support/machines_browser.rs"]
mod browser_tests;
#[path = "support/machines_crypt.rs"]
mod crypt_tests;
#[path = "support/machines_direct.rs"]
mod direct_tests;
mod support;
#[path = "support/machines_sync.rs"]
mod sync_tests;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::num::NonZeroU16;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anclav_app::{
    AdapterError, BaseImage, BootMode, BootPlan, MachineDisks, MachineReach, MachineRuntime, MachineState,
    ProfileLock, ProfileStore, RemoteHost, RuntimeStatus, SecretVault, ServerStore, ServerVault,
    UnreadableProfile,
};
use anclav_domain::{
    Device, DiskKey, Exit, Location, Profile, ProfileId, ProfileSecrets, RemoteFolder, SecretValue,
    SecretVar, Server, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets, ServerUser, VaultId,
};
use anclav_remote::{RemoteMachines, SshRemote};
use anclav_vmm_protocol::{CONTROL_VERSION, ControlRequest, ControlResponse, Phase, VmStatus};
use rand::SeedableRng;
use support::{Sshd, pipe, user};

type PortResult<T> = Result<T, AdapterError>;

const EXIT_PASSWORD: &str = "exit-pass-9f3k";
const SESSION_KEY: &str = "sk-session-77q1";

/// The installed helper, as a script: what the real one does to its files,
/// with the unit's part played by the test's fake VMM (it reads the FIFO).
const FAKE_HELPER: &str = r#"#!/bin/sh
cmd=$1; id=$2; image=$3; all="$*"; shift 2
while [ "$1" != --data ]; do shift; done; D=$2
R=$D/run/$id; P=$D/profiles/$id; C=$D/profiles/$id.crypt; M=$D/profiles/$id.mounted
mkdir -p "$R"; printf '%s\n' "$all" >> "$D/calls.log"; env >> "$D/env.log"
locked() { [ -d "$C" ] && [ ! -f "$M" ]; }
case $cmd in
  init-crypt) IFS= read -r pw; [ -n "$pw" ] || exit 1; mkdir -p "$C" "$P"
              printf '%s' "$pw" | shasum -a 256 > "$C/hash" ;;
  unlock) IFS= read -r pw; [ -f "$C/hash" ] || exit 1
          got=$(printf '%s' "$pw" | shasum -a 256)
          [ "$got" = "$(cat "$C/hash")" ] || { echo "wrong key" >&2; exit 1; }
          mkdir -p "$P"; touch "$M" ;;
  lock) rm -f "$M" ;;
  start) locked && { echo "locked" >&2; exit 1; }
         IFS= read -r spec; printf '%s' "$spec" > "$R/offered.json"
         mkfifo -m 600 "$R/secrets"; echo active > "$R/state"; cat > "$R/secrets"; rm -f "$R/secrets"
         i=0; while [ ! -S "$R/control.sock" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done ;;
  start-direct) IFS= read -r spec; printf '%s' "$spec" > "$R/offered.json"; echo active > "$R/state" ;;
  stop) echo inactive > "$R/state"; rm -f "$M" ;;
  forget) [ -f "$M" ] && { echo "mounted" >&2; exit 1; }; rm -rf "$P" "$C" "$R" ;;
  disk) locked && { echo "locked" >&2; exit 1; }
        mkdir -p "$P"; [ -f "$D/images/$image/rootfs.raw" ] || { echo "no image" >&2; exit 1; }
        [ -f "$P/disk.raw" ] || cp "$D/images/$image/rootfs.raw" "$P/disk.raw" ;;
esac
crypt=plain; [ -d "$C" ] && crypt=locked; [ -f "$M" ] && crypt=unlocked
echo "data=$D"; echo "run=$R"; echo "state=$(cat "$R/state" 2>/dev/null || echo inactive)"; echo "crypt=$crypt"
[ "$crypt" != locked ] && [ -f "$P/disk.raw" ] && echo "uuid=0b9c1f3e-1111-2222-3333-444455556666" && echo "disk=$P/disk.raw"
exit 0
"#;

use crypt_tests::{Profiles, Servers, Vault};

fn status(phase: Phase) -> VmStatus {
    VmStatus {
        version: CONTROL_VERSION,
        phase,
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
        browser_tabs: 0,
        browser_unused_ms: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

/// The VMM the unit would start: takes its secrets from the FIFO, then
/// answers on its control socket and echoes on its ssh socket.
fn fake_vmm(run: PathBuf, took: Arc<Mutex<Vec<u8>>>) {
    std::thread::spawn(move || {
        let fifo = run.join("secrets");
        while !fifo.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut got = Vec::new();
        std::fs::File::open(&fifo).unwrap().read_to_end(&mut got).unwrap();
        *took.lock().unwrap() = got;
        let _ = std::fs::remove_file(run.join("ssh.sock"));
        let ssh = UnixListener::bind(run.join("ssh.sock")).unwrap();
        std::thread::spawn(move || {
            for mut c in ssh.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(c.try_clone().unwrap())
                    .read_line(&mut line)
                    .unwrap();
                c.write_all(format!("guest:{line}").as_bytes()).unwrap();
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
                return;
            }
        }
    });
}

fn file(dir: &Path, image: &str, name: &str, body: &[u8]) -> PathBuf {
    let path = dir.join("images").join(image).join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, body).unwrap();
    path
}

fn holds(dir: &Path, needle: &[u8]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let ft = e.file_type().unwrap();
        if ft.is_dir() {
            found.extend(holds(&p, needle));
        } else if ft.is_file()
            && std::fs::read(&p)
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle)
        {
            found.push(p);
        }
    }
    found
}

fn talk(sock: &Path) -> String {
    let mut s = UnixStream::connect(sock).unwrap();
    s.write_all(b"hello\n").unwrap();
    let mut back = String::new();
    BufReader::new(s).read_line(&mut back).unwrap();
    back
}

struct Fixture {
    dir: tempfile::TempDir,
    data: PathBuf,
    remote: Arc<SshRemote>,
    sshd: Option<Sshd>,
    server: Server,
    machines: RemoteMachines<Profiles, Servers, Vault>,
    secrets: Arc<Mutex<HashMap<VaultId, ProfileSecrets>>>,
    image: BaseImage,
    profile: Profile,
    server_secrets: ServerSecrets,
}

fn fixture() -> Fixture {
    fixture_with(false, None)
}

fn fixture_with(encrypted: bool, disk_key: Option<&str>) -> Fixture {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let (here, there) = (dir.path().join("here"), dir.path().join("srv"));
    let data = there.join("data");
    std::fs::create_dir_all(data.join("current")).unwrap();
    std::fs::create_dir_all(here.join("home")).unwrap();
    let helper = data.join("current/anclav-remote");
    std::fs::write(&helper, FAKE_HELPER).unwrap();
    std::fs::set_permissions(&helper, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let known = here.join("known");
    let remote = Arc::new(SshRemote::new(
        pipe(dir.path()),
        here.join("r"),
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
    let device = Device::generate(&mut rand::rngs::StdRng::seed_from_u64(7), "");
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "id": "work", "name": "Work", "device": device,
        "resources": anclav_domain::Resources::default(), "device_revision": 1,
    }))
    .unwrap();
    profile.location = Location::Server(server.id.clone());
    // This "server" (the Mac's own sshd) is never checked, so it cannot give a
    // machine a custom CPU identity: a profile there boots without the device
    // identity (one that asks for it is refused at start, `CpuIdentityUnsupported`).
    // Spelled out, as a stored profile without the field means it is on.
    profile.persona_enabled = false;
    profile.encrypted = encrypted;
    let secrets = Arc::new(Mutex::new(HashMap::new()));
    if encrypted {
        let vid = VaultId::generate(&mut rand::rngs::StdRng::seed_from_u64(9));
        if let Some(raw) = disk_key {
            secrets.lock().unwrap().insert(
                vid.clone(),
                ProfileSecrets {
                    disk_key: Some(DiskKey::try_from(raw).unwrap()),
                    ..ProfileSecrets::default()
                },
            );
        }
        profile.vault_id = Some(vid);
    }
    let server_secrets = ServerSecrets {
        key: Some(key.private),
        ..ServerSecrets::default()
    };
    let machines = RemoteMachines::new(
        remote.clone(),
        Profiles(profile.clone()),
        Servers(server.clone()),
        Vault {
            server: server_secrets.clone(),
            profiles: secrets.clone(),
        },
        here.join("r"),
        1,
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
    Fixture {
        dir,
        data,
        remote,
        sshd: Some(sshd),
        server,
        machines,
        secrets,
        image,
        profile,
        server_secrets,
    }
}

fn running_reach(s: RuntimeStatus) -> MachineReach {
    match s {
        RuntimeStatus::Running { reach, .. } => reach,
        other @ RuntimeStatus::Stopped { .. } => panic!("not running: {other:?}"),
    }
}

#[test]
fn a_machine_on_a_server_starts_with_its_secrets_only_in_a_pipe_and_stays_reachable_across_a_drop() {
    if !Path::new(support::SSHD).exists() {
        eprintln!("no sshd here: skipped");
        return;
    }
    let mut f = fixture();
    let id = f.profile.id.clone();

    // The image's files go up once, checked; the disk is made from its root.
    let disk = f.machines.ensure(&id, &f.image, 64).unwrap();
    assert_eq!(disk, f.data.join("profiles/work/disk.raw"));
    let took = Arc::new(Mutex::new(Vec::new()));
    fake_vmm(f.data.join("run/work"), took.clone());
    let exit: Exit = format!("socks5://u:{EXIT_PASSWORD}@10.9.8.7:1080")
        .parse()
        .unwrap();
    let secret = SecretVar {
        name: "ANTHROPIC_API_KEY".into(),
        value: SecretValue::try_from(SESSION_KEY.to_owned()).unwrap(),
    };
    let plan = BootPlan::new(
        BootMode::Run,
        &f.profile,
        exit,
        &f.image,
        disk,
        "ssh-ed25519 AAAA".into(),
        "u",
    )
    .with_secrets(vec![secret]);
    f.machines.start(&id, &plan).unwrap();

    let got = String::from_utf8(took.lock().unwrap().clone()).unwrap();
    assert!(got.contains(EXIT_PASSWORD) && got.contains(SESSION_KEY));
    let spec = std::fs::read_to_string(f.data.join("run/work/offered.json")).unwrap();
    assert!(spec.contains("images/img-1/vmlinuz"), "{spec}");
    for s in [EXIT_PASSWORD, SESSION_KEY] {
        assert!(holds(f.dir.path(), s.as_bytes()).is_empty(), "file holds {s}");
    }

    let reach = |f: &Fixture| running_reach(f.machines.status(&id).unwrap());
    let stopped = |f: &Fixture| matches!(f.machines.status(&id).unwrap(), RuntimeStatus::Stopped { .. });
    let drop_master = |f: &Fixture| f.remote.call(&f.server, &["-O", "exit"]).command().output();

    assert_eq!(reach(&f), MachineReach::Connected);
    assert_eq!(talk(&f.machines.ssh_socket(&id)), "guest:hello\n");

    // Connection drops: next read reopens it and restores forwards.
    assert!(drop_master(&f).unwrap().status.success());
    assert_eq!(reach(&f), MachineReach::Connected);
    assert_eq!(talk(&f.machines.ssh_socket(&id)), "guest:hello\n");

    f.machines.stop(&id, Duration::from_secs(10)).unwrap();
    assert!(stopped(&f));
    assert!(
        !f.machines.ssh_socket(&id).exists(),
        "stop unlinked its forwarded socket"
    );

    // Removing a profile clears its forwards and deletes its run folder so a
    // subsequent master drop and reconnect on the same server still succeeds.
    f.machines.remove(&id).unwrap();
    let _ = drop_master(&f);
    assert!(stopped(&f));

    // Seen running, then server goes away: shown running, unreachable.
    fake_vmm(f.data.join("run/work"), Arc::new(Mutex::new(Vec::new())));
    f.machines.start(&id, &plan).unwrap();
    assert_eq!(reach(&f), MachineReach::Connected);
    f.sshd.take();
    let _ = drop_master(&f);
    assert!(matches!(reach(&f), MachineReach::Unreachable { .. }));
    assert!(
        matches!(reach(&f), MachineReach::Unreachable { .. }),
        "within the back-off: not asked again, still shown"
    );
}
