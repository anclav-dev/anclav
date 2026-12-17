use super::*;
use crate::fakes::{FakeDisks, FakeHost, FakeImages, FakeKeys, FakeRuntime, FakeStore, FakeVault};
use crate::machines::MachineService;
use crate::profiles::ProfileService;
use anclav_domain::EnvVar;
use rand::SeedableRng;
use rand::rngs::StdRng;

pub(crate) struct World {
    pub store: FakeStore,
    pub runtime: FakeRuntime,
    disks: FakeDisks,
    vault: FakeVault,
}

impl World {
    pub fn new() -> Self {
        let disks = FakeDisks::default();
        Self {
            runtime: FakeRuntime::on(&disks),
            store: FakeStore::default(),
            disks,
            vault: FakeVault::default(),
        }
    }
    pub fn harnesses(&self) -> HarnessService<'_, FakeStore, FakeImages, FakeRuntime> {
        HarnessService {
            store: &self.store,
            images: &FakeImages,
            runtime: &self.runtime,
            cache: None,
            downloader: None,
            default_entry: None,
        }
    }
    pub fn start(&self, id: &ProfileId) {
        let machines = MachineService {
            store: &self.store,
            images: &FakeImages,
            disks: &self.disks,
            keys: &FakeKeys,
            runtime: &self.runtime,
            vault: &self.vault,
            proxies: &crate::NoProxies,
            crypt: &crate::NoopLocalCrypt,
            idle: crate::IdlePolicy::default(),
        };
        machines.start(id).unwrap();
    }
    /// A profile whose machine reaches the network through the host.
    pub fn profile(&self) -> ProfileId {
        let id = self.offline_profile();
        let svc = ProfileService::new(&self.store, &FakeHost, &self.vault);
        svc.set_exit(&id, &anclav_domain::Exit::System).unwrap();
        id
    }
    /// A new profile: nothing leaves its machine.
    pub fn offline_profile(&self) -> ProfileId {
        let svc = ProfileService::new(&self.store, &FakeHost, &self.vault);
        svc.create("Work", &mut StdRng::seed_from_u64(1)).unwrap().id
    }
    pub fn set_exit(&self, id: &ProfileId, exit: &anclav_domain::Exit) {
        let svc = ProfileService::new(&self.store, &FakeHost, &self.vault);
        svc.set_exit(id, exit).unwrap();
    }
}

#[test]
fn an_install_without_a_way_out_is_refused_before_any_download() {
    let w = World::new();
    let id = w.offline_profile();
    let h = w.harnesses();
    assert!(
        matches!(h.online(&id), Err(AppError::NoExit(_))),
        "stopped: the profile's exit"
    );
    w.start(&id);
    assert!(matches!(
        h.install(&id, Harness::OpenCode),
        Err(AppError::NoExit(_))
    ));
    assert!(w.runtime.calls.borrow().is_empty(), "nothing downloaded");
}

#[test]
fn an_exit_said_down_is_checked_again_before_an_install_is_refused() {
    let w = World::new();
    let id = w.profile();
    let h = w.harnesses();
    w.start(&id);
    assert!(h.online(&id).is_ok());
    assert!(
        w.runtime.calls.borrow().is_empty(),
        "an exit not said down is not checked"
    );
    *w.runtime.exit_down.borrow_mut() = Some("proxyUnreachable".into());
    assert!(h.online(&id).is_ok(), "back since it was said down");
    assert_eq!(*w.runtime.calls.borrow(), ["check exit"]);
    *w.runtime.exit_down.borrow_mut() = Some("proxyUnreachable".into());
    *w.runtime.exit_checked.borrow_mut() = Some("proxyTimedOut".into());
    assert!(matches!(h.online(&id), Err(AppError::ExitDown(_, why)) if why == "proxyTimedOut"));
}

#[test]
fn installs_need_the_machine_and_are_recorded() {
    let w = World::new();
    let id = w.profile();
    let h = w.harnesses();
    assert!(matches!(
        h.install(&id, Harness::Codex),
        Err(AppError::NotRunning(_))
    ));
    w.start(&id);
    let done = h.install(&id, Harness::OpenCode).unwrap();
    assert_eq!(done.version, "2.2.5");
    assert_eq!(*w.runtime.calls.borrow(), ["install opencode@2.2.5"]);
    let view = h.list(&id).unwrap();
    let opencode = view.iter().find(|v| v.harness == Harness::OpenCode).unwrap();
    assert_eq!(opencode.installed.as_deref(), Some("2.2.5"));
    assert!(!opencode.outdated());
    assert_eq!(h.update(&id, Harness::OpenCode).unwrap(), None, "up to date");
    assert!(matches!(
        h.update(&id, Harness::Codex),
        Err(AppError::NotInstalled(..))
    ));
}

#[test]
fn a_change_saved_while_the_machine_installs_is_kept() {
    let w = World::new();
    let id = w.profile();
    w.start(&id);
    // A key saved from the command line during the install.
    let mut other = w.store.load(&id).unwrap().unwrap();
    other.providers.insert(Provider::Anthropic);
    *w.store.saved_meanwhile.borrow_mut() = Some(other);
    w.harnesses().install(&id, Harness::OpenCode).unwrap();
    let p = w.store.load(&id).unwrap().unwrap();
    assert!(p.providers.contains(&Provider::Anthropic), "{p:?}");
    assert!(p.harnesses.contains_key(&Harness::OpenCode));
}

#[test]
fn a_harness_signed_in_to_is_relinked_without_the_keys() {
    let w = World::new();
    let id = w.profile();
    w.start(&id);
    let h = w.harnesses();
    h.install(&id, Harness::ClaudeCode).unwrap();
    h.set_credential(&id, Harness::ClaudeCode, Credential::SignIn)
        .unwrap();
    assert_eq!(w.runtime.calls.borrow().len(), 2, "relinked");
    let view = h.list(&id).unwrap();
    let claude = view.iter().find(|v| v.harness == Harness::ClaudeCode).unwrap();
    assert_eq!(claude.credential, Credential::SignIn);
    // Antigravity reads no key: it can only sign in.
    assert!(
        h.set_credential(&id, Harness::Antigravity, Credential::Key)
            .is_err()
    );
}

#[test]
fn an_outdated_harness_is_updated_and_removal_takes_its_folder() {
    let w = World::new();
    let id = w.profile();
    w.start(&id);
    let h = w.harnesses();
    h.install(&id, Harness::Copilot).unwrap();
    let names = |w: &World| {
        w.runtime
            .environment
            .borrow()
            .iter()
            .map(|v: &EnvVar| v.name().to_owned())
            .collect::<Vec<_>>()
    };
    // Turn off the Kimi telemetry preset so we isolate `harness::environment`
    // adding and removing `KIMI_CODE_NO_AUTO_UPDATE`.
    let mut p_no_kimi_preset = w.store.load(&id).unwrap().unwrap();
    p_no_kimi_preset
        .presets
        .apply(anclav_domain::PresetChange::Set {
            preset: Harness::Kimi,
            on: false,
        })
        .unwrap();
    w.store.save(&p_no_kimi_preset).unwrap();
    h.install(&id, Harness::Kimi).unwrap();
    assert!(names(&w).contains(&"KIMI_CODE_NO_AUTO_UPDATE".to_owned()));
    h.remove(&id, Harness::Kimi).unwrap();
    assert!(!names(&w).contains(&"KIMI_CODE_NO_AUTO_UPDATE".to_owned()));
    // A profile recorded at an older version.
    let mut p = w.store.load(&id).unwrap().unwrap();
    p.harnesses.insert(Harness::Copilot, "1.0.1".into());
    w.store.save(&p).unwrap();
    assert!(h.update(&id, Harness::Copilot).unwrap().is_some());
    h.remove(&id, Harness::Copilot).unwrap();
    let calls = w.runtime.calls.borrow().clone();
    assert_eq!(calls[calls.len() - 1..], ["uninstall copilot"]);
    let p = w.store.load(&id).unwrap().unwrap();
    assert!(p.harnesses.is_empty());
    assert!(
        !names(&w).contains(&"KIMI_CODE_NO_AUTO_UPDATE".to_owned()),
        "the presets' alone"
    );
}

#[test]
fn permission_mode_persists_per_harness_and_relinks_installed_tool() {
    let w = World::new();
    let id = w.profile();
    let h = w.harnesses();
    // Defaults to Ask before any change.
    let initial = h.list(&id).unwrap();
    assert!(initial.iter().all(|v| v.permission_mode == PermissionMode::Ask));

    // Changing mode before install persists without needing a running machine.
    h.set_permission_mode(&id, Harness::Codex, PermissionMode::Auto)
        .unwrap();
    let after_pre = h.list(&id).unwrap();
    let codex = after_pre.iter().find(|v| v.harness == Harness::Codex).unwrap();
    assert_eq!(codex.permission_mode, PermissionMode::Auto);

    // Installing passes the stored permission mode in the launcher; changing it while installed relinks.
    w.start(&id);
    h.install(&id, Harness::Codex).unwrap();
    assert!(w.runtime.launchers.borrow()[0].contains("--approve-for-me"));

    h.set_permission_mode(&id, Harness::Codex, PermissionMode::FullAccess)
        .unwrap();
    assert!(w.runtime.launchers.borrow()[0].contains("--dangerously-bypass-approvals-and-sandbox"));

    let after_full = h.list(&id).unwrap();
    assert_eq!(
        after_full
            .iter()
            .find(|v| v.harness == Harness::Codex)
            .unwrap()
            .permission_mode,
        PermissionMode::FullAccess
    );
}

#[test]
fn permission_mode_on_stopped_vm_persists_and_reconciles_installed_version_on_start() {
    let w = World::new();
    let id = w.profile();
    let h = w.harnesses();

    // Simulate Codex installed at an older version while the VM is stopped.
    let mut p = w.store.load(&id).unwrap().unwrap();
    p.harnesses.insert(Harness::Codex, "0.100.0".into());
    w.store.save(&p).unwrap();

    // Changing permission while stopped must NOT fail with NotRunning.
    h.set_permission_mode(&id, Harness::Codex, PermissionMode::Auto)
        .unwrap();
    assert!(w.runtime.calls.borrow().is_empty());
    assert_eq!(
        w.store.harness_permissions(&id).unwrap().get(Harness::Codex),
        PermissionMode::Auto
    );

    // Starting the VM reconciles the installed version (0.100.0), not catalog latest.
    w.start(&id);
    assert_eq!(*w.runtime.calls.borrow(), ["install codex@0.100.0"]);
    assert!(w.runtime.launchers.borrow()[0].contains("--approve-for-me"));

    // Changing permission again while running also relinks 0.100.0 without upgrading.
    w.runtime.calls.borrow_mut().clear();
    h.set_permission_mode(&id, Harness::Codex, PermissionMode::FullAccess)
        .unwrap();
    assert_eq!(*w.runtime.calls.borrow(), ["install codex@0.100.0"]);
    assert!(w.runtime.launchers.borrow()[0].contains("--dangerously-bypass-approvals-and-sandbox"));
}

#[derive(Debug)]
struct NoLocalImages;

impl ImageCatalog for NoLocalImages {
    fn get(&self, _: &str) -> crate::ports::PortResult<crate::ports::BaseImage> {
        Err("no local guest image".into())
    }
    fn current(&self) -> crate::ports::PortResult<Option<crate::ports::BaseImage>> {
        Ok(None)
    }
}

#[derive(Debug)]
struct PanicOnOpenCache;

impl HarnessCache for PanicOnOpenCache {
    fn summary(&self) -> crate::ports::PortResult<anclav_domain::HarnessCacheSummary> {
        Ok(anclav_domain::HarnessCacheSummary::default())
    }
    fn is_cached(&self, _: &HarnessCacheKey, _: &anclav_domain::Digest) -> crate::ports::PortResult<bool> {
        Ok(true)
    }
    fn open_verified(
        &self,
        _: &HarnessCacheKey,
        _: &anclav_domain::Digest,
    ) -> crate::ports::PortResult<Option<CachedArtifact>> {
        Err("host cache must be bypassed for DirectHost profiles".into())
    }
    fn store(
        &self,
        _: &HarnessCacheKey,
        _: &anclav_domain::Digest,
        _: &mut dyn std::io::Read,
    ) -> crate::ports::PortResult<anclav_domain::CachedHarnessEntry> {
        Err("host cache store must not be called for DirectHost".into())
    }
    fn clear(&self) -> crate::ports::PortResult<crate::ports::HarnessCacheCleared> {
        Ok(crate::ports::HarnessCacheCleared::default())
    }
}

#[test]
fn direct_host_environment_and_install_work_without_image_and_bypass_host_cache() {
    let w = World::new();
    let profiles = ProfileService::new(&w.store, &FakeHost, &w.vault);
    let mut rng = StdRng::seed_from_u64(77);
    let direct = profiles
        .create_in_folder_with_options(
            "DirectVps",
            profiles.draw(&mut rng),
            profiles.new_resources(),
            anclav_domain::Location::Server(anclav_domain::ServerId::try_from("0123456789abcdef").unwrap()),
            None,
            crate::profiles::NewProfileOptions {
                runtime_mode: anclav_domain::ServerMode::DirectHost,
                ..crate::profiles::NewProfileOptions::default()
            },
        )
        .unwrap();
    let machines = MachineService {
        store: &w.store,
        images: &NoLocalImages,
        disks: &w.disks,
        keys: &FakeKeys,
        runtime: &w.runtime,
        vault: &w.vault,
        proxies: &crate::NoProxies,
        crypt: &crate::NoopLocalCrypt,
        idle: crate::IdlePolicy::default(),
    };
    machines.start(&direct.id).unwrap();
    assert!(w.store.state(&direct.id).unwrap().image.is_none());

    let h = HarnessService {
        store: &w.store,
        images: &NoLocalImages,
        runtime: &w.runtime,
        cache: Some(&PanicOnOpenCache),
        downloader: None,
        default_entry: None,
    };
    let env = h.environment(&direct.id, &direct).unwrap();
    assert_eq!(env, direct_host_environment(&direct));

    let installed = h.install(&direct.id, Harness::OpenCode).unwrap();
    assert!(!installed.from_cache);
    assert_eq!(*w.runtime.calls.borrow(), ["install opencode@2.2.5"]);
    assert!(
        w.store
            .load(&direct.id)
            .unwrap()
            .unwrap()
            .harnesses
            .contains_key(&Harness::OpenCode)
    );

    h.remove(&direct.id, Harness::OpenCode).unwrap();
    assert!(
        !w.store
            .load(&direct.id)
            .unwrap()
            .unwrap()
            .harnesses
            .contains_key(&Harness::OpenCode)
    );
}
