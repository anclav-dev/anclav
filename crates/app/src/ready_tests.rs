use std::cell::RefCell;
use std::net::{IpAddr, Ipv4Addr};

use anclav_domain::{EntryRoute, Exit, ExitAddress, Harness, HostOutcome, Profile, Reached};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::entry::BootEntry;
use crate::fakes::{FakeHost, FakeRuntime, FakeStore, FakeVault};
use crate::ports::{HostValue, PortResult};
use crate::profiles::ProfileService;

struct TestHost;
impl HostFacts for TestHost {
    fn markers(&self) -> Vec<(HostValue, String)> {
        vec![
            (HostValue::Name, "realhost".into()),
            (HostValue::User, "alice".into()),
        ]
    }
    fn root_disk_bytes(&self) -> Option<u64> {
        Some(994_662_584_320)
    }
}

struct FakeShell {
    output: String,
    calls: RefCell<usize>,
}

impl FakeShell {
    fn clean(p: &Profile) -> Self {
        let cpu = p.device.cpu;
        let model = cpu.features_model();
        Self {
            output: format!(
                "cpu_model\t{}\nmidr\t{:#018x}\ncpu_features\t{}\nipv6_addresses\t0\n\
                 mounts_from_host\t0\nroot_df_bytes\t66000000000\ndmi\t \n--- dump\nPATH=/usr/bin\n",
                model.name,
                cpu.midr(),
                model.features
            ),
            calls: RefCell::new(0),
        }
    }

    fn leaking(p: &Profile) -> Self {
        let mut s = Self::clean(p);
        s.output.push_str("USER=alice\n");
        s
    }
}

impl GuestShell for FakeShell {
    fn run_script(&self, _profile: &Profile, _script: &str) -> PortResult<String> {
        *self.calls.borrow_mut() += 1;
        Ok(self.output.clone())
    }
}

type Asked = (BootEntry, Exit, Vec<(String, u16)>);

struct FakeExits {
    refuse_host: Option<String>,
    asked: RefCell<Vec<Asked>>,
}

impl FakeExits {
    fn all_open() -> Self {
        Self {
            refuse_host: None,
            asked: RefCell::new(Vec::new()),
        }
    }

    fn refusing(host: &str) -> Self {
        Self {
            refuse_host: Some(host.to_owned()),
            asked: RefCell::new(Vec::new()),
        }
    }
}

impl ExitReachability for FakeExits {
    fn reach(&self, entry: &BootEntry, exit: &Exit, hosts: &[(String, u16)]) -> PortResult<Vec<Reached>> {
        self.asked
            .borrow_mut()
            .push((entry.clone(), exit.clone(), hosts.to_vec()));
        Ok(hosts
            .iter()
            .map(|(h, _)| {
                if self.refuse_host.as_deref() == Some(h.as_str()) {
                    Reached {
                        outcome: HostOutcome::Refused,
                        why: None,
                        detail: Some("proxy refused".into()),
                    }
                } else {
                    Reached {
                        outcome: HostOutcome::Open,
                        why: None,
                        detail: None,
                    }
                }
            })
            .collect())
    }
}

fn make_profile(store: &FakeStore, vault: &FakeVault, exit: &str, agents: bool, harness: bool) -> Profile {
    let profiles = ProfileService::new(store, &FakeHost, vault);
    let p = profiles.create("Work", &mut StdRng::seed_from_u64(7)).unwrap();
    let mut p = profiles.set_exit(&p.id, &exit.parse().unwrap()).unwrap();
    p.agents_enabled = agents;
    if harness {
        p.harnesses.insert(Harness::ClaudeCode, "1.0.0".into());
    }
    store.save(&p).unwrap();
    p
}

#[test]
fn all_pass_ready_combines_clean_probe_and_open_endpoints() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = make_profile(&store, &vault, "socks5://u:pw@proxy.example:1080", true, true);
    runtime.set_ready(&p.id);
    let shell = FakeShell::clean(&p);
    let exits = FakeExits::all_open();
    let svc = ReadyService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
        runtime: &runtime,
        shell: &shell,
        host: &TestHost,
    };
    let report = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(report.status, ReadyStatus::Ready);
    assert!(report.is_ready());
    assert_eq!(report.leaks(), 0);
    assert_eq!(report.isolation.markers_checked(), 2);
    let (open, total) = report.endpoints_counts().unwrap();
    assert!(total > 0 && open == total);
    assert_eq!(*shell.calls.borrow(), 1);
    assert_eq!(exits.asked.borrow().len(), 1);
}

#[test]
fn offline_exit_reports_ready_without_touching_network() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = make_profile(&store, &vault, "none", true, true);
    runtime.set_ready(&p.id);
    let shell = FakeShell::clean(&p);
    let exits = FakeExits::all_open();
    let svc = ReadyService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
        runtime: &runtime,
        shell: &shell,
        host: &TestHost,
    };
    let report = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(report.status, ReadyStatus::Ready);
    assert_eq!(report.leaks(), 0);
    assert_eq!(report.network, NetworkCheck::Offline);
    assert!(exits.asked.borrow().is_empty());
}

#[test]
fn non_agent_profile_is_ready_only_with_an_exit_verified_now() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = make_profile(&store, &vault, "system", false, true);
    runtime.set_ready(&p.id);
    let shell = FakeShell::clean(&p);
    let exits = FakeExits::all_open();
    let svc = ReadyService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
        runtime: &runtime,
        shell: &shell,
        host: &TestHost,
    };

    // No address found through the exit: nothing shows it carries traffic.
    let unverified = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(unverified.status, ReadyStatus::Warn);
    assert_eq!(
        unverified.network,
        NetworkCheck::ExitDown {
            why: "exitUnverified".into()
        }
    );
    assert!(exits.asked.borrow().is_empty());

    // A proxy that takes connections but refuses every request (a used-up plan):
    // the lookup through it fails, and the profile is not ready.
    *runtime.exit_addr.borrow_mut() = Some(ExitAddress::Unknown {
        why: "proxyFailed".into(),
        detail: None,
    });
    let refusing = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(refusing.status, ReadyStatus::Warn);
    assert_eq!(
        refusing.network,
        NetworkCheck::ExitDown {
            why: "proxyFailed".into()
        }
    );

    // With observed exit address: ExitVerified (no raw IP exposed in report).
    *runtime.exit_addr.borrow_mut() = Some(ExitAddress::Found {
        ip: IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)),
        country: Some("NL".into()),
        city: None,
        timezone: None,
        coords: None,
    });
    let verified = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(verified.status, ReadyStatus::Ready);
    assert_eq!(verified.network, NetworkCheck::ExitVerified);
    assert!(exits.asked.borrow().is_empty());
}

#[test]
fn stopped_profile_reports_stopped_without_ssh_or_network_calls() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = make_profile(&store, &vault, "system", true, true);
    let shell = FakeShell::clean(&p);
    let exits = FakeExits::all_open();
    let svc = ReadyService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
        runtime: &runtime,
        shell: &shell,
        host: &TestHost,
    };
    let report = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(report.status, ReadyStatus::Stopped);
    assert!(!report.is_ready());
    assert_eq!(report.isolation, IsolationCheck::Stopped);
    assert_eq!(report.network, NetworkCheck::Skipped);
    assert_eq!(*shell.calls.borrow(), 0);
    assert!(exits.asked.borrow().is_empty());
}

#[test]
fn endpoint_failure_returns_warn_when_isolation_is_clean() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = make_profile(&store, &vault, "socks5://u:pw@proxy.example:1080", true, true);
    runtime.set_ready(&p.id);
    let shell = FakeShell::clean(&p);
    let exits = FakeExits::refusing("api.anthropic.com");
    let svc = ReadyService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
        runtime: &runtime,
        shell: &shell,
        host: &TestHost,
    };
    let report = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(report.status, ReadyStatus::Warn);
    assert!(!report.is_ready());
    assert_eq!(report.leaks(), 0);
    let (open, total) = report.endpoints_counts().unwrap();
    assert!(open < total);
}

#[test]
fn leak_failure_returns_fail_even_when_all_endpoints_pass() {
    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = make_profile(&store, &vault, "system", true, true);
    runtime.set_ready(&p.id);
    let shell = FakeShell::leaking(&p);
    let exits = FakeExits::all_open();
    let svc = ReadyService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
        runtime: &runtime,
        shell: &shell,
        host: &TestHost,
    };
    let report = svc.check(&p.id, &EntryRoute::Off, None).unwrap();
    assert_eq!(report.status, ReadyStatus::Fail);
    assert!(!report.is_ready());
    assert_eq!(report.leaks(), 1);
    let (open, total) = report.endpoints_counts().unwrap();
    assert_eq!(open, total);
}

#[test]
fn unreachable_machine_short_circuits_and_pin_mismatch_uses_exit_pin_mismatch_code() {
    use crate::ports::ExitState;
    use anclav_domain::{PinMismatch, PinMode};

    let (store, vault, runtime) = (FakeStore::default(), FakeVault::default(), FakeRuntime::default());
    let p = make_profile(&store, &vault, "system", true, true);
    let shell = FakeShell::clean(&p);
    let exits = FakeExits::all_open();
    let svc = ReadyService {
        servers: &crate::fakes::FakeServers::default(),
        store: &store,
        vault: &vault,
        exits: &exits,
        proxies: &crate::NoProxies,
        runtime: &runtime,
        shell: &shell,
        host: &TestHost,
    };

    let unreachable = RuntimeStatus::Running {
        phase: MachinePhase::Ready,
        applied_revision: None,
        error: None,
        exit: None,
        identity: None,
        network: None,
        projects: Vec::new(),
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: MachineReach::Unreachable { since: 1_700_000_000 },
        ports: Vec::new(),
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };
    let err = svc
        .check_with_status(&p.id, &unreachable, &EntryRoute::Off, None)
        .unwrap_err();
    assert!(matches!(err, AppError::Late { .. }), "expected Late, got {err:?}");
    assert_eq!(*shell.calls.borrow(), 0);
    assert!(exits.asked.borrow().is_empty());

    let pinned = RuntimeStatus::Running {
        phase: MachinePhase::Ready,
        applied_revision: None,
        error: None,
        exit: None,
        identity: None,
        network: Some(ExitState {
            text: "exit pin mismatch".into(),
            down: None,
            hop: None,
            pin_mismatch: Some(PinMismatch {
                mode: PinMode::Country,
                expected: "NL".into(),
                observed: "DE".into(),
            }),
        }),
        projects: Vec::new(),
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: MachineReach::Local,
        ports: Vec::new(),
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };
    let report = svc
        .check_with_status(&p.id, &pinned, &EntryRoute::Off, None)
        .unwrap();
    assert_eq!(report.status, ReadyStatus::Warn);
    assert_eq!(
        report.network,
        NetworkCheck::ExitDown {
            why: "exitPinMismatch".into()
        }
    );
}
