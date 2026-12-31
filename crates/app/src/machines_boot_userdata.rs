//! First-boot pending portable user-data (`pending-data.tar.gz`) application inside
//! [`MachineService`] strictly under `machine_lock`, before `forget_other_accounts`,
//! `forget_browser_data`, `reconcile_on_boot`, and reporting `StartOutcome::Started`.

use anclav_domain::{AccountAnswer, AccountAsk, EntryRoute, ProfileId};

use crate::account_sets::refused;
use crate::entry::{EntryTunnel, check_entry_ready};
use crate::error::{AppError, StepExt};
use crate::machines::{HostBuildPlanProvider, LogPolicy, MachineService, StartOutcome, bootable_image};
use crate::ports::{
    HarnessAccounts, ImageCatalog, MachineDisks, MachineRuntime, ProfileStore, ProxyStore, ProxyVault,
    SecretVault, SshKeys,
};
use crate::profiles::local_disk_key;
use crate::stored::{load, resolve_exit, update};

impl<S, I, D, K, R, V, P> MachineService<'_, S, I, D, K, R, V, P>
where
    S: ProfileStore,
    I: ImageCatalog,
    D: MachineDisks,
    K: SshKeys,
    R: MachineRuntime + HarnessAccounts,
    V: SecretVault + ProxyVault,
    P: ProxyStore,
{
    /// Starts the machine under `machine_lock`, applying any pending imported `$HOME`
    /// user data as soon as SSH is reachable and before settling `forget_other_accounts`,
    /// browser data cleanup, or harness permission reconciliation.
    pub fn start_with_user_data(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&HostBuildPlanProvider>,
        log: LogPolicy,
        apply_pending_user_data: &dyn Fn(&ProfileId) -> Result<bool, AppError>,
    ) -> Result<StartOutcome, AppError> {
        let _machine = self
            .store
            .machine_lock(id)
            .step("wait for the machine's other start")?;
        let hook = |pid: &ProfileId| self.apply_and_settle_user_data(pid, apply_pending_user_data);
        self.start_holding_machine_with(id, default_entry, tunnel, host_build, log, Some(&hook))
    }

    /// Restarts the machine under `machine_lock`, applying any pending imported `$HOME`
    /// user data before reporting ready.
    pub fn restart_with_user_data(
        &self,
        id: &ProfileId,
        default_entry: &EntryRoute,
        tunnel: &dyn EntryTunnel,
        host_build: Option<&HostBuildPlanProvider>,
        log: LogPolicy,
        apply_pending_user_data: &dyn Fn(&ProfileId) -> Result<bool, AppError>,
    ) -> Result<StartOutcome, AppError> {
        let _machine = self
            .store
            .machine_lock(id)
            .step("wait for the machine's other start")?;
        let profile = load(self.store, id)?;
        self.runtime.can_start(id).step("check the machine can start")?;
        let hook = |pid: &ProfileId| self.apply_and_settle_user_data(pid, apply_pending_user_data);
        if profile.is_direct_host() {
            self.stop(id)?;
            return self.start_holding_machine_with(id, default_entry, tunnel, host_build, log, Some(&hook));
        }
        bootable_image(self.images, self.runtime)?;
        resolve_exit(&profile, self.vault, self.proxies)?;
        check_entry_ready(&profile, default_entry, self.vault, self.proxies)?;
        if profile.location.is_local() && profile.encrypted {
            let _ = local_disk_key(self.vault, &profile)?;
        }
        self.stop(id)?;
        let _ = tunnel.stop_ssh_entry(id);
        let _ = tunnel.stop_exit_link(id);
        self.start_holding_machine_with(id, default_entry, tunnel, host_build, log, Some(&hook))
    }

    /// Unpacks `pending-data.tar.gz` first, then settles harness accounts (including
    /// `forget_other_accounts` on the newly unpacked `$HOME`) before boot completes.
    fn apply_and_settle_user_data(
        &self,
        id: &ProfileId,
        apply_pending_user_data: &dyn Fn(&ProfileId) -> Result<bool, AppError>,
    ) -> Result<(), AppError> {
        const STEP: &str = "settle accounts after restoring user data";
        let applied = apply_pending_user_data(id)?;
        if !applied {
            return Ok(());
        }
        let profile = load(self.store, id)?;
        if profile.is_direct_host() || (!profile.forget_other_accounts && profile.accounts.is_empty()) {
            return Ok(());
        }
        let ask = AccountAsk::Settle {
            sets: profile.boot_accounts().sets,
            forget: profile.forget_other_accounts,
        };
        match self.runtime.accounts(id, ask).step(STEP)? {
            AccountAnswer::Settled => {
                if profile.forget_other_accounts {
                    update(self.store, id, |p| {
                        p.forget_other_accounts = false;
                        Ok(())
                    })?;
                }
                Ok(())
            }
            answer => Err(refused(&answer, STEP)),
        }
    }
}
