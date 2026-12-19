//! Machines on the person's servers (ADR 0019, Phase 4): the server's systemd
//! user unit runs each VMM; the app reaches it through its sockets forwarded
//! over the server's one connection (and so its route) into a local run
//! folder of the same shape, where the control client, the terminal's
//! `anclav proxy` and the status read work as for a machine here.
//!
//! What waits for later phases: the person's fonts.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{
    AdapterError, MachineReach, MachineRuntime, ProfileStore, RemoteHost, RuntimeStatus, SecretVault,
    ServerStore, ServerVault, Unreached,
};
use anclav_domain::{
    Arch, CryptState, DiskKey, Location, MachineCommand, MachineReport, Profile, ProfileId, RemoteFolder,
    Server, ServerHealth, ServerId, UnitState, machine_command,
};
use anclav_vmm_client::machine::Machine;
use anclav_vmm_client::status;
use anclav_vmm_protocol::{CONTROL_SOCKET, ControlRequest, SSH_SOCKET, SYNC_SOCKET, VIEW_SOCKET, VmStatus};

use crate::SshRemote;
use crate::direct_vault::Served;
use crate::machine_files::Sums;
use crate::machines_status::Known;
use crate::owner::Owner;
use crate::parts::LocalParts;
use crate::remote_bridge::RemoteBridges;
use crate::sync::RemoteSync;

pub(crate) type Result<T> = std::result::Result<T, AdapterError>;

/// How often a wait asks the server again.
const POLL: Duration = Duration::from_millis(500);
/// The sockets forwarded for a running machine: its control, its ssh, its
/// browser's screen, and its projects' sync.
pub(crate) const FORWARDED: [&str; 4] = [CONTROL_SOCKET, SSH_SOCKET, VIEW_SOCKET, SYNC_SOCKET];
/// Characters of a profile's id's hash in its local run folder's name
/// (socket paths must stay under 104 bytes).
const SHORT: usize = 12;

pub struct RemoteMachines<P, S, K> {
    pub(crate) remote: Arc<SshRemote>,
    pub(crate) profiles: P,
    pub(crate) servers: S,
    pub(crate) vault: K,
    /// The local run folders of the forwarded sockets.
    run: PathBuf,
    /// Persistent root for sync state files (`sync-<name>.json`), outside `/tmp`.
    pub(crate) state_root: PathBuf,
    pub(crate) protocol: u32,
    pub(crate) sums: Arc<Sums>,
    pub(crate) known: Arc<Mutex<HashMap<ProfileId, Known>>>,
    /// Last `boot_id` reported by each server's helper (ADR 0019, Phase 6).
    pub(crate) boot_ids: Arc<Mutex<HashMap<ServerId, String>>>,
    /// Host-side project sync supervisor for server machines (ADR 0019, Phase 7b).
    pub(crate) sync: Arc<RemoteSync>,
    /// Host-side API key proxies for running `DirectHost` VPS profiles (ADR 0032).
    pub(crate) vault_proxies: Arc<Mutex<HashMap<ProfileId, Served>>>,
    /// Whether this long-lived process takes over serving Direct VPS keys and bridges.
    pub(crate) serves_vault: bool,
    /// Per `DirectHost` profile attach gate serializing vault proxy setup.
    pub(crate) direct_attach: Arc<Mutex<HashMap<ProfileId, Arc<Mutex<()>>>>>,
    /// Host-side Computer Tools bridges for running server profiles (ADR 0038).
    pub(crate) bridges: Arc<RemoteBridges>,
    /// Remote parts carried by this app for pre-start skew checks (`None`: skipped).
    pub(crate) parts: Option<LocalParts>,
    /// This install's server-ownership secret (`with_owner`), or why it is unreadable.
    pub(crate) owner: Owner,
}

impl<P: Clone, S: Clone, K: Clone> Clone for RemoteMachines<P, S, K> {
    fn clone(&self) -> Self {
        Self {
            remote: self.remote.clone(),
            profiles: self.profiles.clone(),
            servers: self.servers.clone(),
            vault: self.vault.clone(),
            run: self.run.clone(),
            state_root: self.state_root.clone(),
            protocol: self.protocol,
            sums: self.sums.clone(),
            known: self.known.clone(),
            boot_ids: self.boot_ids.clone(),
            sync: self.sync.clone(),
            vault_proxies: self.vault_proxies.clone(),
            direct_attach: self.direct_attach.clone(),
            serves_vault: self.serves_vault,
            bridges: self.bridges.clone(),
            parts: self.parts.clone(),
            owner: self.owner.clone(),
        }
    }
}

impl<P, S, K> std::fmt::Debug for RemoteMachines<P, S, K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteMachines")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

pub(crate) fn short_dir_name(id: &ProfileId) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, id.as_str().as_bytes());
    let hex = anclav_domain::hex_encode(digest.as_ref());
    format!("m-{}", &hex[..SHORT])
}

impl<P, S, K> RemoteMachines<P, S, K> {
    /// The local run folder of profile `id`'s machine.
    pub(crate) fn dir(&self, id: &ProfileId) -> PathBuf {
        self.run.join(short_dir_name(id))
    }
}

impl<P: ProfileStore, S: ServerStore, K: ServerVault + SecretVault> RemoteMachines<P, S, K> {
    /// `run`: a private folder of this computer for the forwarded sockets
    /// (short: socket paths stay under 104 bytes); `protocol`: the guest
    /// protocol this app's VMM speaks, the servers' too (one build).
    pub fn new(
        remote: Arc<SshRemote>,
        profiles: P,
        servers: S,
        vault: K,
        run: PathBuf,
        protocol: u32,
    ) -> Self {
        Self {
            remote,
            profiles,
            servers,
            vault,
            state_root: run.clone(),
            run,
            protocol,
            sums: Arc::default(),
            known: Arc::default(),
            boot_ids: Arc::default(),
            sync: Arc::new(RemoteSync::inactive()),
            vault_proxies: Arc::default(),
            direct_attach: Arc::default(),
            serves_vault: true,
            bridges: Arc::default(),
            parts: None,
            owner: Owner::Unnamed,
        }
    }

    pub(crate) fn machine<'a>(&self, id: &'a ProfileId) -> Machine<'a> {
        Machine {
            id,
            dir: self.dir(id),
        }
    }

    pub(crate) fn profile_and_server(&self, id: &ProfileId) -> Result<(Profile, Server)> {
        let profile = self
            .profiles
            .load(id)?
            .ok_or_else(|| format!("no profile {id}"))?;
        let Location::Server(sid) = &profile.location else {
            return Err(format!("{id} is not on a server").into());
        };
        let server = self
            .servers
            .list()?
            .into_iter()
            .find(|s| &s.id == sid)
            .ok_or_else(|| "its server is not in the list any more".to_owned())?;
        Ok((profile, server))
    }

    pub(crate) fn server_of(&self, id: &ProfileId) -> Result<Server> {
        self.profile_and_server(id).map(|(_, server)| server)
    }

    /// Loads the container passphrase for an encrypted profile; fails closed if absent.
    pub(crate) fn disk_key(&self, profile: &Profile) -> Result<DiskKey> {
        let vault_id = profile
            .vault_id
            .as_ref()
            .ok_or_else(|| format!("encrypted profile {} has no vault id", profile.id))?;
        let secrets = SecretVault::get(&self.vault, vault_id)?;
        secrets
            .disk_key
            .ok_or_else(|| format!("missing encryption key for profile {}", profile.id).into())
    }

    /// Verifies container state and unlocks it over stdin when `profile.encrypted`
    /// is enabled. Fails closed if the key is missing or if plain/encrypted state
    /// disagrees with the profile.
    pub(crate) fn ensure_unlocked(
        &self,
        profile: &Profile,
        server: &Server,
        report: &MachineReport,
    ) -> Result<()> {
        if !profile.encrypted {
            if report.crypt != CryptState::Plain {
                return Err(format!(
                    "profile {} is unencrypted, but an encrypted container exists on the server",
                    profile.id
                )
                .into());
            }
            return Ok(());
        }
        let key = self.disk_key(profile)?;
        match report.crypt {
            CryptState::Unlocked => Ok(()),
            CryptState::Locked => {
                self.helper(server, &profile.id, &MachineCommand::Unlock, key.as_bytes())?;
                Ok(())
            }
            CryptState::Plain => {
                if report.disk.is_some() {
                    return Err(format!(
                        "profile {} is encrypted, but an unencrypted disk exists on the server",
                        profile.id
                    )
                    .into());
                }
                self.helper(server, &profile.id, &MachineCommand::InitCrypt, key.as_bytes())?;
                self.helper(server, &profile.id, &MachineCommand::Unlock, key.as_bytes())?;
                Ok(())
            }
        }
    }

    /// Runs the helper's `command` for profile `id`; its report, or the
    /// server's words. User-initiated commands bypass back-off; status checks respect it.
    pub(crate) fn helper(
        &self,
        server: &Server,
        id: &ProfileId,
        command: &MachineCommand,
        stdin: &[u8],
    ) -> Result<MachineReport> {
        if matches!(command, MachineCommand::Status) {
            self.remote
                .reach_backed_off(server, || ServerVault::get(&self.vault, &server.id))?;
        } else {
            self.remote
                .reach(server, || ServerVault::get(&self.vault, &server.id))?;
        }
        let line = self.owned(
            server,
            id,
            command,
            machine_command(server.folder.as_ref(), id, command)?,
        )?;
        let ran = self.remote.exec(server, &line, stdin, command.limit())?;
        if ran.code != Some(0) {
            let said = ran.stderr.trim();
            let said = said.strip_prefix("Error: ").unwrap_or(said);
            return Err(format!("the server: {said}").into());
        }
        let report = MachineReport::parse(&String::from_utf8_lossy(&ran.stdout))?;
        self.note_used(id, command);
        if let Some(boot_id) = &report.boot_id {
            self.boot_ids
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(server.id.clone(), boot_id.clone());
        }
        Ok(report)
    }

    /// Forwards the machine's sockets into its local run folder.
    pub(crate) fn forward(&self, server: &Server, id: &ProfileId, run: &RemoteFolder) -> Result<()> {
        let dir = self.dir(id);
        private_dir(&dir)?;
        for socket in FORWARDED {
            self.remote
                .forward(server, &dir.join(socket), &format!("{}/{socket}", run.as_str()))?;
        }
        Ok(())
    }

    pub(crate) fn read(&self, id: &ProfileId, server: &Server) -> Result<RuntimeStatus> {
        let report = self.helper(server, id, &MachineCommand::Status, &[])?;
        let status = match report.state {
            UnitState::Running => {
                let profile = self.profiles.load(id).ok().flatten();
                if profile.as_ref().is_some_and(Profile::is_direct_host) {
                    self.forward_direct(server, id, &report.run)?;
                } else {
                    self.forward(server, id, &report.run)?;
                }
                self.ensure_bridge_attached(server, id, &report.run, profile.as_ref())?;
                let dir = self.dir(id);
                let asked = anclav_vmm_client::control::request(&dir, &ControlRequest::Status);
                let mut s = match asked.ok().flatten() {
                    Some(s) => status::running(s, &dir),
                    None => status::setting_up(&dir),
                };
                if let RuntimeStatus::Running { reach, .. } = &mut s {
                    *reach = MachineReach::Connected;
                }
                if let Some(profile) = profile {
                    self.reconcile_sync(&profile, &s);
                }
                let s = self.with_direct_ports(id, s);
                self.with_projects(id, s)
            }
            UnitState::Stopped | UnitState::Failed => {
                self.sync.stop_all(id);
                self.stop_bridge(Some(server), id);
                self.stop_vault_proxy(id);
                self.close_all_direct_ports(Some(server), id);
                self.remote.unforward_dir(Some(server), &self.dir(id));
                let vm = report
                    .vm_status
                    .as_deref()
                    .and_then(|t| serde_json::from_str::<VmStatus>(t).ok());
                status::stopped(vm, || report.log.clone().unwrap_or_default())
            }
        };
        self.remember(id, &status);
        Ok(status)
    }

    pub(crate) fn check_start_allowed(_id: &ProfileId, profile: &Profile, server: &Server) -> Result<()> {
        if profile.persona_enabled && !server.health.supports_cpu_identity() {
            return Err(Box::new(anclav_app::CpuIdentityUnsupported {
                server: server.name.to_string(),
            }));
        }
        Ok(())
    }

    /// Resolves the target CPU architecture for `server` and fails fast when the
    /// local guest image's architecture disagrees with `server`.
    pub(crate) fn target_arch(server: &Server, plan: &anclav_app::BootPlan) -> Result<Arch> {
        let server_arch = server.arch.or_else(|| match &server.health {
            ServerHealth::Checked { facts } => Arch::from_uname(&facts.machine),
            _ => None,
        });
        let image_arch = anclav_vmm_client::spec::detect_image_arch(plan);
        if let (Some(sa), Some(ia)) = (server_arch, image_arch)
            && sa != ia
        {
            return Err(format!(
                "local guest image architecture ({ia:?}) does not match server {} ({sa:?})",
                server.name
            )
            .into());
        }
        Ok(server_arch
            .or(image_arch)
            .unwrap_or_else(anclav_vmm_client::spec::host_arch))
    }

    pub(crate) fn wait_for(
        &self,
        id: &ProfileId,
        timeout: Duration,
        done: impl Fn(&RuntimeStatus) -> bool,
    ) -> Result<RuntimeStatus> {
        let t = Instant::now();
        loop {
            let s = self.status(id)?;
            if done(&s) || t.elapsed() > timeout {
                return Ok(s);
            }
            std::thread::sleep(POLL);
        }
    }
}

pub(crate) fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

pub(crate) fn is_unreached(e: &AdapterError) -> bool {
    e.downcast_ref::<Unreached>().is_some()
}

#[cfg(test)]
#[path = "machines_test_fakes.rs"]
pub(crate) mod fakes;
#[cfg(test)]
#[path = "machine_runtime_tests.rs"]
mod runtime_tests;
#[cfg(test)]
#[path = "machines_tests.rs"]
pub(crate) mod tests;
