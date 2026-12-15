//! Pinned guest TCP ports on a profile (ADR 0023).

use anclav_domain::{Profile, ProfileId, set_pinned_port};

use crate::error::{AppError, StepExt};
use crate::ports::{HostInfo, MachineRuntime, ProfileStore, SecretVault};
use crate::profiles::ProfileService;
use crate::stored::update;

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Pins or unpins `port` on local profile `id` and pushes the updated
    /// pinned set live to any running local machine.
    pub fn set_port_pinned(
        &self,
        id: &ProfileId,
        port: u16,
        pinned: bool,
        runtime: &impl MachineRuntime,
    ) -> Result<Profile, AppError> {
        let (profile, ()) = update(self.store, id, |profile| {
            if !profile.location.is_local() && !profile.is_direct_host() {
                return Err(AppError::OnServer(id.clone()));
            }
            profile.pinned_ports = set_pinned_port(&profile.pinned_ports, port, pinned)?;
            Ok(())
        })?;
        runtime
            .set_pinned_ports(&profile.id, &profile.pinned_ports)
            .step("update pinned ports")?;
        Ok(profile)
    }
}

#[cfg(test)]
mod tests {
    use anclav_domain::{Location, PortError, ServerId};
    use rand::SeedableRng;

    use crate::fakes::{FakeHost, FakeRuntime, FakeStore, FakeVault};
    use crate::profiles::ProfileService;

    #[test]
    fn set_port_pinned_persists_pushes_live_and_rejects_server_profiles() {
        let store = FakeStore::default();
        let host = FakeHost;
        let vault = FakeVault::default();
        let runtime = FakeRuntime::default();
        let svc = ProfileService::new(&store, &host, &vault);
        let mut rng = rand::rngs::StdRng::seed_from_u64(42);

        let local = svc.create("local-dev", &mut rng).unwrap();
        assert!(local.pinned_ports.is_empty());

        let pinned = svc.set_port_pinned(&local.id, 5173, true, &runtime).unwrap();
        assert_eq!(pinned.pinned_ports, vec![5173]);
        assert_eq!(svc.get(&local.id).unwrap().pinned_ports, vec![5173]);
        assert_eq!(*runtime.pinned_ports.borrow(), vec![5173]);

        let pinned2 = svc.set_port_pinned(&local.id, 3000, true, &runtime).unwrap();
        assert_eq!(pinned2.pinned_ports, vec![3000, 5173]);
        assert_eq!(*runtime.pinned_ports.borrow(), vec![3000, 5173]);

        let unpinned = svc.set_port_pinned(&local.id, 5173, false, &runtime).unwrap();
        assert_eq!(unpinned.pinned_ports, vec![3000]);
        assert_eq!(*runtime.pinned_ports.borrow(), vec![3000]);

        assert!(matches!(
            svc.set_port_pinned(&local.id, 0, true, &runtime),
            Err(crate::AppError::Port(PortError::ZeroPort))
        ));
        assert!(matches!(
            svc.set_port_pinned(&local.id, 22, true, &runtime),
            Err(crate::AppError::Port(PortError::ReservedPort { port: 22 }))
        ));

        let sid = ServerId::try_from("0123456789abcdef").unwrap();
        let remote = svc
            .create_with(
                "remote-dev",
                svc.draw(&mut rng),
                svc.new_resources(),
                Location::Server(sid),
            )
            .unwrap();
        assert!(matches!(
            svc.set_port_pinned(&remote.id, 3000, true, &runtime),
            Err(crate::AppError::OnServer(_))
        ));
    }
}
