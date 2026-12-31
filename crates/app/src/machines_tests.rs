use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault, OldImages};
use crate::profiles::ProfileService;
use rand::SeedableRng;
use rand::rngs::StdRng;

struct World {
    store: FakeStore,
    runtime: FakeRuntime,
    disks: FakeDisks,
    vault: FakeVault,
}

impl World {
    fn new() -> Self {
        let disks = FakeDisks::default();
        let runtime = FakeRuntime::on(&disks);
        Self {
            store: FakeStore::default(),
            runtime,
            disks,
            vault: FakeVault::default(),
        }
    }
    fn svc(
        &self,
    ) -> MachineService<
        '_,
        FakeStore,
        FakeImages,
        FakeDisks,
        FakeKeys,
        FakeRuntime,
        FakeVault,
        crate::NoProxies,
    > {
        self.svc_with(&FakeImages, &FakeKeys)
    }
    fn svc_with<'a, I, K>(
        &'a self,
        images: &'a I,
        keys: &'a K,
    ) -> MachineService<'a, FakeStore, I, FakeDisks, K, FakeRuntime, FakeVault, crate::NoProxies> {
        MachineService {
            store: &self.store,
            images,
            disks: &self.disks,
            keys,
            runtime: &self.runtime,
            vault: &self.vault,
            proxies: &crate::NoProxies,
            crypt: &crate::NoopLocalCrypt,
            idle: IdlePolicy::default(),
        }
    }
    fn profiles(&self) -> ProfileService<'_, FakeStore, FakeHost, FakeVault> {
        ProfileService::new(&self.store, &FakeHost, &self.vault)
    }
    /// A new profile «Work» with the device `seed` draws.
    fn work(&self, seed: u64) -> Profile {
        self.profiles()
            .create("Work", &mut StdRng::seed_from_u64(seed))
            .unwrap()
    }
}

#[test]
fn first_start_provisions_then_boots_and_second_start_reuses_the_machine() {
    let w = World::new();
    let p = w.work(1);
    let out = w.svc().start(&p.id).unwrap();
    assert!(matches!(
        out,
        StartOutcome::Started {
            provisioned: true,
            ..
        }
    ));
    assert_eq!(w.runtime.modes(), vec![BootMode::Provision, BootMode::Run]);
    let plans = w.runtime.plans();
    assert!(
        plans[0].cmdline.contains("root=UUID=base-uuid"),
        "{}",
        plans[0].cmdline
    );
    assert!(plans[1].cmdline.contains(p.device.fs_uuid.as_str()));
    assert_eq!(
        w.svc().start(&p.id).unwrap(),
        StartOutcome::AlreadyRunning {
            changed: SinceBoot::default()
        }
    );
}

/// Keys that count how often the machine's recorded host keys were dropped.
#[derive(Debug, Default)]
struct CountingKeys(std::cell::Cell<usize>);

impl SshKeys for CountingKeys {
    fn ensure(&self, id: &ProfileId) -> crate::ports::PortResult<String> {
        FakeKeys.ensure(id)
    }
    fn private_key(&self, id: &ProfileId) -> std::path::PathBuf {
        FakeKeys.private_key(id)
    }
    fn delete(&self, _: &ProfileId) -> crate::ports::PortResult<()> {
        Ok(())
    }
    fn forget_host_keys(&self, _: &ProfileId) -> crate::ports::PortResult<()> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }
}

#[test]
fn applying_identifiers_drops_the_recorded_host_keys() {
    let w = World::new();
    let p = w.work(3);
    let keys = CountingKeys::default();
    let svc = w.svc_with(&FakeImages, &keys);
    svc.start(&p.id).unwrap();
    assert_eq!(keys.0.get(), 1, "provisioned");
    svc.stop(&p.id).unwrap();
    svc.start(&p.id).unwrap();
    assert_eq!(keys.0.get(), 1, "nothing applied anew");
    let device = p.device.renewed(&mut StdRng::seed_from_u64(4), "");
    w.profiles().update_device(&p.id, device, &FakeHost).unwrap();
    svc.stop(&p.id).unwrap();
    svc.start(&p.id).unwrap();
    assert_eq!(keys.0.get(), 2, "new identifiers");
}

#[test]
fn a_stopped_machine_with_an_applied_device_boots_without_provisioning() {
    let w = World::new();
    let p = w.work(2);
    w.svc().start(&p.id).unwrap();
    w.svc().stop(&p.id).unwrap();
    let out = w.svc().start(&p.id).unwrap();
    assert!(matches!(
        out,
        StartOutcome::Started {
            provisioned: false,
            ..
        }
    ));
}

#[test]
fn run_boot_carries_the_profiles_exit_and_provision_boot_stays_offline() {
    let w = World::new();
    let profiles = w.profiles();
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(4)).unwrap();
    let exit: anclav_domain::Exit = "http://u:pw@proxy.example:3128".parse().unwrap();
    profiles.set_exit(&p.id, &exit).unwrap();
    w.svc().start(&p.id).unwrap();
    for plan in w.runtime.plans() {
        let expected = match plan.mode {
            BootMode::Provision => anclav_domain::Exit::None,
            BootMode::Run => exit.clone(),
        };
        assert_eq!(plan.network.exit, expected);
        assert_eq!(
            plan.network.addressing,
            anclav_domain::GuestAddressing::for_profile(p.id.as_str(), &p.device.machine_id)
                .with_mtu(expected.guest_mtu())
        );
    }
}

#[test]
fn a_failed_provisioning_is_reported_and_not_recorded() {
    let w = World::new();
    w.runtime.fail_provisioning();
    let p = w.work(3);
    let failed = w.svc().start(&p.id).unwrap_err();
    assert!(
        matches!(
            &failed,
            AppError::Machine {
                fault: Some(anclav_domain::Fault::AgentFailed),
                ..
            }
        ),
        "why, as a code: {failed:?}"
    );
    let err = failed.to_string();
    assert!(err.contains("apply its device"), "{err}");
    assert!(
        err.contains("unknown locale"),
        "the agent's own error, for the log: {err}"
    );
    assert_eq!(w.runtime.stops(), 1, "the failed machine is stopped at once");
    assert_eq!(w.store.state(&p.id).unwrap().applied_revision, None);
}

#[test]
fn a_provisioning_cut_short_after_renaming_the_disk_still_boots_next_time() {
    let w = World::new();
    let p = w.work(4);
    w.runtime.cut_provisioning_short(true);
    assert!(w.svc().start(&p.id).is_err());
    w.runtime.cut_provisioning_short(false);
    w.svc().start(&p.id).unwrap();
    let plans = w.runtime.plans();
    let last_provision = &plans[plans.len() - 2].cmdline;
    assert!(
        last_provision.contains(p.device.fs_uuid.as_str()),
        "booted the renamed disk: {last_provision}"
    );
}

#[test]
fn every_boot_runs_the_current_images_system_whatever_the_disk_came_from() {
    let w = World::new();
    let p = w.work(5);
    let mut state = w.store.state(&p.id).unwrap();
    state.image = Some("made-from-an-older-one".into());
    w.store.set_state(&p.id, &state).unwrap();
    w.svc().start(&p.id).unwrap();
    assert_eq!(w.store.state(&p.id).unwrap().image.as_deref(), Some("test"));
    for plan in w.runtime.plans() {
        assert_eq!(plan.system_layer, std::path::Path::new("/images/system.img"));
        assert_eq!(plan.kernel, std::path::Path::new("/images/vmlinuz"));
    }
}

#[test]
fn an_image_without_a_system_this_app_speaks_to_is_refused_before_booting() {
    let w = World::new();
    let p = w.work(5);
    let svc = w.svc_with(&OldImages, &FakeKeys);
    assert!(matches!(svc.start(&p.id), Err(AppError::ImageOutdated)));
    assert!(w.runtime.plans().is_empty(), "nothing booted");
    // A running machine is not stopped for a start that cannot happen.
    w.svc().start(&p.id).unwrap();
    assert!(matches!(svc.restart(&p.id), Err(AppError::ImageOutdated)));
    assert_eq!(w.runtime.stops(), 0);
    w.svc().restart(&p.id).unwrap();
    assert_eq!(w.runtime.stops(), 1);
}

#[test]
fn a_restart_holds_the_machine_lock_from_its_stop_to_the_end_of_the_boot() {
    let w = World::new();
    let p = w.work(6);
    w.svc().start(&p.id).unwrap();
    // Change the device so the restart provisions: the profile's own lock is
    // let go then, the machine's must not be.
    let device = p.device.renewed(&mut StdRng::seed_from_u64(7), "");
    w.profiles().update_device(&p.id, device, &FakeHost).unwrap();
    let log = w.store.machine.clone();
    let held_while_provisioning = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = held_while_provisioning.clone();
    w.runtime.while_provisioning.push(move || seen.set(log.held()));
    w.svc().restart(&p.id).unwrap();
    assert!(
        held_while_provisioning.get(),
        "another start could come in mid-restart"
    );
    assert_eq!(
        w.store.machine.taken(),
        2,
        "one start, one restart: each took it once"
    );
    assert!(!w.store.machine.held());
}

#[test]
fn a_restart_that_could_not_start_again_leaves_the_machine_running() {
    let w = World::new();
    let p = w.work(9);
    w.svc().start(&p.id).unwrap();
    *w.runtime.cannot_start.borrow_mut() = Some("the server part is another release's".into());
    let err = w.svc().restart(&p.id).unwrap_err();
    assert!(err.to_string().contains("another release"), "{err}");
    assert_eq!(w.runtime.stops(), 0, "refused before the stop");
    assert!(matches!(
        w.runtime.status(&p.id).unwrap(),
        RuntimeStatus::Running { .. }
    ));
}

#[test]
fn a_start_that_finds_a_boot_in_flight_waits_for_it_instead_of_failing() {
    let w = World::new();
    let p = w.work(8);
    w.runtime.set_phase(MachinePhase::Booting);
    *w.runtime.settles_to.borrow_mut() = Some(MachinePhase::Ready);
    let out = w.svc().start(&p.id).unwrap();
    assert!(matches!(out, StartOutcome::AlreadyRunning { .. }), "{out:?}");
    assert!(w.runtime.plans().is_empty(), "no second boot");
    assert_eq!(w.runtime.stops(), 0);
}

/// Counts the SSH entry tunnels stopped.
#[derive(Default)]
struct CountedTunnel(std::cell::Cell<u32>);

impl EntryTunnel for CountedTunnel {
    fn start_ssh_entry(
        &self,
        _: &ProfileId,
        _: &anclav_domain::ServerId,
    ) -> crate::ports::PortResult<crate::SshEntry> {
        Err("no SSH entry here".into())
    }
    fn stop_ssh_entry(&self, _: &ProfileId) -> crate::ports::PortResult<()> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }
}

#[test]
fn a_start_the_runtime_refuses_never_stops_a_machine_it_did_not_launch() {
    let w = World::new();
    let p = w.work(9);
    let tunnel = CountedTunnel::default();
    let start = |w: &World| {
        w.svc()
            .start_with_host_build(&p.id, &EntryRoute::Off, &tunnel, None)
    };
    *w.runtime.start_fails.borrow_mut() = Some(format!("{} is already running", p.id));
    assert!(start(&w).is_err());
    assert_eq!(w.runtime.stops(), 0, "the other caller's machine was stopped");
    assert_eq!(
        tunnel.0.get(),
        0,
        "the other caller's SSH entry tunnel was stopped"
    );
    assert!(matches!(
        w.svc().status(&p.id).unwrap(),
        RuntimeStatus::Running { .. }
    ));
    *w.runtime.start_fails.borrow_mut() = None;
    w.svc().stop(&p.id).unwrap();
    w.runtime.fail_provisioning();
    assert!(start(&w).is_err());
    assert_eq!(w.runtime.stops(), 2, "its own failed boot is stopped");
    assert_eq!(tunnel.0.get(), 1, "with its own SSH entry tunnel");
}

#[test]
fn restart_leaves_running_machine_untouched_when_saved_proxy_has_host_dns_and_entry() {
    use anclav_domain::{EntryError, ProxyId, ProxyKind, ProxyNames, PublicProxy, SavedProxy};

    let w = World::new();
    let proxies = crate::fakes::FakeProxies::default();
    let mut rng = StdRng::seed_from_u64(19);
    let mut saved = SavedProxy {
        id: ProxyId::generate(&mut rng),
        name: Some("Lib".into()),
        kind: ProxyKind::Socks5,
        proxy: PublicProxy {
            host: "exit.example".into(),
            port: 1080,
            user: None,
            names: ProxyNames::Proxy,
        },
        last_check: None,
    };
    proxies.save(&saved).unwrap();
    let p = w.work(19);
    w.profiles().set_saved_exit(&p.id, &saved.id, &proxies).unwrap();
    let svc = MachineService {
        store: &w.store,
        images: &FakeImages,
        disks: &w.disks,
        keys: &FakeKeys,
        runtime: &w.runtime,
        vault: &w.vault,
        proxies: &proxies,
        crypt: &crate::NoopLocalCrypt,
        idle: IdlePolicy::default(),
    };
    let tor = EntryRoute::Tor { port: 9050 };
    svc.start_with_entry(&p.id, &tor, &NoEntryTunnel).unwrap();

    saved.proxy.names = ProxyNames::Host;
    proxies.save(&saved).unwrap();
    let err = svc.restart_with_entry(&p.id, &tor, &NoEntryTunnel).unwrap_err();
    assert!(matches!(
        err,
        AppError::Entry {
            source: EntryError::IncompatibleWithHostDns,
            ..
        }
    ));
    assert_eq!(w.runtime.stops(), 0, "refused before stopping running machine");
    assert!(matches!(w.runtime.status(&p.id), Ok(RuntimeStatus::Running { .. })));
}

#[path = "machines_project_tests.rs"]
mod project_tests;
