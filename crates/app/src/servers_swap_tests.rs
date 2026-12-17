#![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::cell::{Cell, RefCell};
use std::path::Path;

use anclav_domain::{
    KeyName, PROBE, SSH_PORT, ServerHealth, ServerHost, ServerKey, ServerName, ServerSecrets, ServerUser,
};

use super::*;
use crate::fakes::{FakeSecrets, FakeServers, FakeStore};
use crate::ports::{HostKey, NewKey, PortResult, Ran};

const PROBE_OUT: &str = "os=Linux\nmachine=x86_64\nkernel=6.12.0\nkvm=usable\n\
                         free_kib=209715200\nsystemd_user=yes\ngocryptfs=yes\nlinger=yes\n";

/// A server with swap on until the script ran as root; `code`: how the
/// login user's command ends (0, [`SWAP_OFF_NEEDS_ROOT`], or a failure).
#[derive(Default)]
struct SwapServer {
    code: Cell<i32>,
    swap_on: Cell<bool>,
    /// (command, stdin) of every command that is not the probe.
    ran: RefCell<Vec<(String, String)>>,
}

impl RemoteHost for SwapServer {
    fn own_keys(&self) -> PortResult<Vec<KeyName>> {
        Ok(Vec::new())
    }
    fn new_key(&self) -> PortResult<NewKey> {
        Err("unused".into())
    }
    fn connect(&self, _: &Server, _: &ServerSecrets) -> PortResult<()> {
        Ok(())
    }
    fn exec(&self, _: &Server, command: &str, stdin: &[u8], _: Duration) -> PortResult<Ran> {
        let body = String::from_utf8_lossy(stdin).into_owned();
        if command == "sh -s" && body.ends_with(PROBE) {
            let swap = if self.swap_on.get() { "on" } else { "off" };
            return Ok(Ran {
                code: Some(0),
                stdout: format!("{PROBE_OUT}swap={swap}\n").into_bytes(),
                stderr: String::new(),
            });
        }
        self.ran.borrow_mut().push((command.to_owned(), body));
        let code = self.code.get();
        if code == 0 {
            self.swap_on.set(false);
        }
        let stdout = match code {
            0 => "partition=/dev/vdb1\n",
            14 => "in_swap_kib=921600 free_kib=409600\n",
            _ => "",
        };
        Ok(Ran {
            code: Some(code),
            stdout: stdout.as_bytes().to_vec(),
            stderr: if code == 13 {
                "swap is still on\n".into()
            } else {
                String::new()
            },
        })
    }
    fn upload(&self, _: &Server, _: &Path, _: &str, _: &str, _: &mut dyn FnMut(u64)) -> PortResult<()> {
        Ok(())
    }
    fn forward(&self, _: &Server, _: &Path, _: &str) -> PortResult<()> {
        Ok(())
    }
    fn disconnect(&self, _: &ServerId) -> PortResult<()> {
        Ok(())
    }
    fn host_key(&self, _: &ServerId) -> PortResult<Option<HostKey>> {
        Ok(None)
    }
}

fn world(code: i32) -> (FakeStore, FakeServers, SwapServer, FakeSecrets, ServerId) {
    let servers = FakeServers::default();
    let s = Server::new(
        ServerId::try_from("00112233445566bb").unwrap(),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("203.0.113.5").unwrap(),
        SSH_PORT,
        ServerUser::try_from("deploy").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    servers.save(&s).unwrap();
    let remote = SwapServer::default();
    remote.code.set(code);
    remote.swap_on.set(true);
    (
        FakeStore::default(),
        servers,
        remote,
        FakeSecrets::default(),
        s.id,
    )
}

#[test]
fn swap_is_turned_off_as_root_and_the_server_is_checked_again() {
    let (profiles, servers, remote, vault, id) = world(0);
    let svc = ServersService {
        profiles: &profiles,
        servers: &servers,
        remote: &remote,
        vault: &vault,
    };
    assert!(matches!(svc.check(&id).unwrap().health, ServerHealth::Checked { facts } if facts.swap));
    let s = svc.turn_off_swap(&id).unwrap();
    assert!(
        matches!(&s.server.health, ServerHealth::Checked { facts } if !facts.swap),
        "{:?}",
        s.server.health
    );
    let ran = remote.ran.borrow();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].0, swap_off_command());
    assert_eq!(
        ran[0].1,
        swap_off_script(),
        "the script goes on stdin, never the command line"
    );
}

#[test]
fn a_login_without_root_changes_nothing_and_says_so() {
    let (profiles, servers, remote, vault, id) = world(SWAP_OFF_NEEDS_ROOT);
    let svc = ServersService {
        profiles: &profiles,
        servers: &servers,
        remote: &remote,
        vault: &vault,
    };
    let err = svc.turn_off_swap(&id).unwrap_err();
    assert!(
        matches!(&err, AppError::ServerNeedsRoot { server } if server == "box"),
        "{err:?}"
    );

    remote.code.set(14);
    let err = svc.turn_off_swap(&id).unwrap_err();
    assert!(
        matches!(
            &err,
            AppError::ServerSwapNoRoom {
                in_swap_mib: 900,
                free_mib: 400,
                ..
            }
        ),
        "{err:?}"
    );

    remote.code.set(13);
    let err = svc.turn_off_swap(&id).unwrap_err();
    assert!(
        matches!(&err, AppError::ServerPartFailed { step: "turning swap off", said, .. } if said == "swap is still on"),
        "{err:?}"
    );
}
