#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::io::{BufRead, BufReader, Write};
use std::num::NonZeroU16;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::Arc;

use anclav_app::{
    AdapterError, JournalPage, MachineReach, MachineRuntime, MachineState, ProfileLock, ProfileStore,
    RequestJournal, RuntimeStatus, SecretVault, ServerStore, ServerVault, UnreadableProfile,
};
use anclav_domain::{
    Device, JournalBody, JournalEntry, JournalRow, KeyName, Location, Outcome, Profile, ProfileId,
    ProfileSecrets, Server, ServerHost, ServerId, ServerKey, ServerName, ServerSecrets, ServerUser, Usage,
    VaultId,
};
use anclav_vmm_protocol::{
    CONTROL_SOCKET, CONTROL_VERSION, ControlRequest, ControlResponse, Phase, SSH_SOCKET, SYNC_SOCKET,
    VIEW_SOCKET, VmStatus,
};
use rand::SeedableRng;

use super::{FORWARDED, RemoteMachines};
use crate::SshRemote;

type PortResult<T> = Result<T, AdapterError>;

struct OneProfile(Profile);
impl ProfileStore for OneProfile {
    fn list(&self) -> PortResult<Vec<Profile>> {
        Ok(vec![self.0.clone()])
    }
    fn unreadable(&self) -> PortResult<Vec<UnreadableProfile>> {
        Ok(Vec::new())
    }
    fn load(&self, id: &ProfileId) -> PortResult<Option<Profile>> {
        Ok((id == &self.0.id).then(|| self.0.clone()))
    }
    fn save(&self, _: &Profile) -> PortResult<()> {
        unreachable!()
    }
    fn create(&self, _: &Profile) -> PortResult<bool> {
        unreachable!()
    }
    fn lock(&self, _: &ProfileId) -> PortResult<ProfileLock> {
        Ok(ProfileLock::new(()))
    }
    fn delete(&self, _: &ProfileId) -> PortResult<()> {
        unreachable!()
    }
    fn state(&self, _: &ProfileId) -> PortResult<MachineState> {
        Ok(MachineState::default())
    }
    fn set_state(&self, _: &ProfileId, _: &MachineState) -> PortResult<()> {
        Ok(())
    }
}

struct OneServer(Server);
impl ServerStore for OneServer {
    fn list(&self) -> PortResult<Vec<Server>> {
        Ok(vec![self.0.clone()])
    }
    fn save(&self, _: &Server) -> PortResult<()> {
        unreachable!()
    }
    fn delete(&self, _: &ServerId) -> PortResult<()> {
        unreachable!()
    }
}

struct EmptyVault;
impl ServerVault for EmptyVault {
    fn get(&self, _: &ServerId) -> PortResult<ServerSecrets> {
        Ok(ServerSecrets::default())
    }
    fn set(&self, _: &ServerId, _: &ServerSecrets) -> PortResult<()> {
        unreachable!()
    }
}
impl SecretVault for EmptyVault {
    fn get(&self, _: &VaultId) -> PortResult<ProfileSecrets> {
        Ok(ProfileSecrets::default())
    }
    fn set(&self, _: &VaultId, _: &ProfileSecrets) -> PortResult<()> {
        unreachable!()
    }
    fn keys(&self) -> PortResult<Vec<VaultId>> {
        Ok(Vec::new())
    }
}

type TestMachines = RemoteMachines<OneProfile, OneServer, EmptyVault>;

fn fixture(
    seed: u64,
    customize: impl FnOnce(&mut Profile),
) -> (tempfile::TempDir, ServerId, ProfileId, TestMachines) {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let run = dir.path().join("r");
    let server = Server::new(
        ServerId::try_from("00112233aabbccdd").unwrap(),
        ServerName::try_from("test").unwrap(),
        ServerHost::try_from("127.0.0.1").unwrap(),
        NonZeroU16::new(1).unwrap(),
        ServerUser::try_from("u").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    let device = Device::generate(&mut rand::rngs::StdRng::seed_from_u64(seed));
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "id": "work", "name": "Work", "device": device,
        "resources": anclav_domain::Resources::default(), "device_revision": 1,
    }))
    .unwrap();
    profile.location = Location::Server(server.id.clone());
    customize(&mut profile);
    let sid = server.id.clone();
    let id = profile.id.clone();
    let remote = Arc::new(SshRemote::new(
        PathBuf::from("/nonexistent-cli"),
        run.clone(),
        dir.path().to_path_buf(),
        |_| PathBuf::from("/nonexistent-known-hosts"),
    ));
    let machines = RemoteMachines::new(remote, OneProfile(profile), OneServer(server), EmptyVault, run, 1);
    (dir, sid, id, machines)
}

#[test]
fn forwarded_sockets_include_control_ssh_view_and_sync() {
    assert!(FORWARDED.contains(&CONTROL_SOCKET));
    assert!(FORWARDED.contains(&SSH_SOCKET));
    assert!(FORWARDED.contains(&VIEW_SOCKET));
    assert!(FORWARDED.contains(&SYNC_SOCKET));
}

#[test]
fn status_fast_path_reads_control_socket_without_invoking_ssh() {
    let (_dir, _, id, machines) = fixture(3, |_| {});

    let mdir = machines.dir(&id);
    std::fs::create_dir_all(&mdir).unwrap();
    let control = UnixListener::bind(mdir.join(CONTROL_SOCKET)).unwrap();
    let _ssh = UnixListener::bind(mdir.join(SSH_SOCKET)).unwrap();

    // Missing view.sock must prevent the fast-path so full read() can restore it.
    assert!(machines.fast_status(&id).is_none());

    let _view = UnixListener::bind(mdir.join(VIEW_SOCKET)).unwrap();
    // Missing sync.sock must also prevent the fast-path so full read() can restore it.
    assert!(machines.fast_status(&id).is_none());

    let _sync = UnixListener::bind(mdir.join(SYNC_SOCKET)).unwrap();
    let responder = std::thread::spawn(move || {
        let (c, _) = control.accept().unwrap();
        let mut line = String::new();
        BufReader::new(c.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        let req: ControlRequest = serde_json::from_str(&line).unwrap();
        assert!(matches!(req, ControlRequest::Status));
        let answer = ControlResponse::Status {
            status: VmStatus {
                version: CONTROL_VERSION,
                phase: Phase::Ready,
                pid: 42,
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
            },
        };
        let mut out = serde_json::to_vec(&answer).unwrap();
        out.push(b'\n');
        (&c).write_all(&out).unwrap();
    });

    // EmptyVault has no SSH key and port 1 has no sshd: succeeding proves 0 SSH calls.
    let status = machines.status(&id).unwrap();
    assert!(matches!(
        status,
        RuntimeStatus::Running {
            reach: MachineReach::Connected,
            ..
        }
    ));
    assert_eq!(machines.cached_status(&id), status);
    responder.join().unwrap();
}

#[test]
fn forget_boot_id_clears_cached_server_boot_id() {
    let (_dir, sid, _, machines) = fixture(4, |_| {});

    machines
        .boot_ids
        .lock()
        .unwrap()
        .insert(sid.clone(), "boot-1".into());
    assert_eq!(machines.last_boot_id(&sid).as_deref(), Some("boot-1"));
    assert_eq!(machines.seen_boot_ids(), vec![(sid.clone(), "boot-1".into())]);

    machines.forget_boot_id(&sid);
    assert_eq!(machines.last_boot_id(&sid), None);
    assert!(machines.seen_boot_ids().is_empty());
}

#[test]
fn cli_with_state_root_never_spawns_sync_on_status_and_reads_unsynced_state() {
    let host_dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let host_proj = host_dir.path().join("proj");
    let state_root = host_dir.path().join("state");
    std::fs::create_dir_all(&host_proj).unwrap();

    let (_dir, _, id, machines) = fixture(5, |profile| {
        profile.projects.push(
            anclav_domain::Project::new(
                anclav_domain::ProjectName::try_from("app".to_owned()).unwrap(),
                host_proj,
                vec![],
                "bind-cli".into(),
            )
            .unwrap(),
        );
    });
    let machines = machines.with_state_root(state_root);

    let mdir = machines.dir(&id);
    let sdir = machines.state_dir(&id);
    std::fs::create_dir_all(&mdir).unwrap();
    std::fs::create_dir_all(&sdir).unwrap();
    std::fs::write(sdir.join("sync-app.json"), r#"{"last_sync_complete": false}"#).unwrap();

    let control = UnixListener::bind(mdir.join(CONTROL_SOCKET)).unwrap();
    let _ssh = UnixListener::bind(mdir.join(SSH_SOCKET)).unwrap();
    let _view = UnixListener::bind(mdir.join(VIEW_SOCKET)).unwrap();
    let sync_listener = UnixListener::bind(mdir.join(SYNC_SOCKET)).unwrap();
    sync_listener.set_nonblocking(true).unwrap();

    let responder = std::thread::spawn(move || {
        let (c, _) = control.accept().unwrap();
        let mut line = String::new();
        BufReader::new(c.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        let answer = ControlResponse::Status {
            status: VmStatus {
                version: CONTROL_VERSION,
                phase: Phase::Ready,
                pid: 42,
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
            },
        };
        let mut out = serde_json::to_vec(&answer).unwrap();
        out.push(b'\n');
        (&c).write_all(&out).unwrap();
    });

    let status = machines.status(&id).unwrap();
    assert!(matches!(status, RuntimeStatus::Running { .. }));
    assert_eq!(
        sync_listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "CLI with_state_root must never connect to sync.sock"
    );
    assert!(!sdir.join("sync.lock").exists());
    assert_eq!(machines.unsynced_projects(&id).unwrap(), vec!["app"]);
    responder.join().unwrap();
}

#[test]
fn request_journal_queries_and_clears_over_forwarded_control_socket() {
    let (_dir, _, id, machines) = fixture(6, |_| {});

    // Stopped / no control.sock: empty page and entry, clear is a no-op.
    assert_eq!(machines.rows(&id, 0).unwrap(), JournalPage::default());
    assert_eq!(machines.entry(&id, 1).unwrap(), None);
    machines.clear(&id).unwrap();

    let mdir = machines.dir(&id);
    std::fs::create_dir_all(&mdir).unwrap();
    let control = UnixListener::bind(mdir.join(CONTROL_SOCKET)).unwrap();

    let sample_row = JournalRow {
        id: 7,
        at_ms: 1_700_000_000_000,
        duration_ms: 120,
        tool: "claude".into(),
        provider: "anthropic".into(),
        host: "api.anthropic.com".into(),
        method: "POST".into(),
        path: "/v1/messages".into(),
        model: Some("claude-sonnet".into()),
        usage: Usage::default(),
        outcome: Outcome::Done,
        status: Some(200),
        stream: true,
        stop: Some("end_turn".into()),
        note: None,
        sent: 512,
        received: 1024,
    };
    let sample_entry = JournalEntry {
        row: sample_row.clone(),
        request: JournalBody {
            text: "{\"hello\":\"world\"}".into(),
            json: true,
            ..JournalBody::default()
        },
        response: JournalBody::default(),
    };

    let row_for_server = sample_row.clone();
    let entry_for_server = sample_entry.clone();
    let responder = std::thread::spawn(move || {
        let mut rows = vec![row_for_server];
        for _ in 0..4 {
            let (c, _) = control.accept().unwrap();
            let mut line = String::new();
            BufReader::new(c.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            let req: ControlRequest = serde_json::from_str(&line).unwrap();
            let answer = match req {
                ControlRequest::Journal { after } => ControlResponse::Journal {
                    reading: true,
                    rows: rows.iter().filter(|r| r.id > after).cloned().collect(),
                },
                ControlRequest::JournalEntry { id } => ControlResponse::JournalEntry {
                    entry: (id == entry_for_server.row.id).then(|| Box::new(entry_for_server.clone())),
                },
                ControlRequest::JournalClear => {
                    rows.clear();
                    ControlResponse::Journal {
                        reading: true,
                        rows: Vec::new(),
                    }
                }
                other => panic!("unexpected control request: {other:?}"),
            };
            let mut out = serde_json::to_vec(&answer).unwrap();
            out.push(b'\n');
            (&c).write_all(&out).unwrap();
        }
    });

    let page = machines.rows(&id, 0).unwrap();
    assert!(page.running);
    assert!(page.reading);
    assert_eq!(page.rows, vec![sample_row]);

    let fetched = machines.entry(&id, 7).unwrap();
    assert_eq!(fetched, Some(sample_entry));

    machines.clear(&id).unwrap();

    let after_clear = machines.rows(&id, 0).unwrap();
    assert!(after_clear.running);
    assert!(after_clear.rows.is_empty());

    responder.join().unwrap();
}
