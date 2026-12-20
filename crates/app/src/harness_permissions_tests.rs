//! Unit tests for boot-time harness permission reconciliation and target arch selection.

use std::cell::RefCell;

use anclav_domain::{
    EnvVar, Harness, HarnessPermissions, Install, Location, PermissionMode, ProfileId, ServerId,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::{reconcile_on_boot, record_applied_permission};
use crate::fakes::{FakeDisks, FakeHost, FakeRuntime, FakeStore, FakeVault, fake_image};
use crate::ports::{BaseImage, ImageCatalog, MachineRuntime, MachineState, PortResult, ProfileStore};
use crate::profiles::ProfileService;

#[derive(Debug)]
struct FixedArchImages {
    kernel_release: &'static str,
}

impl ImageCatalog for FixedArchImages {
    fn current(&self) -> PortResult<Option<BaseImage>> {
        Ok(Some(self.get("img")?))
    }
    fn get(&self, id: &str) -> PortResult<BaseImage> {
        Ok(BaseImage {
            kernel_release: self.kernel_release.to_owned(),
            ..fake_image(id)
        })
    }
}

#[derive(Debug)]
struct CaptureRuntime {
    inner: FakeRuntime,
    installed: RefCell<Vec<Install>>,
    fail_id: RefCell<Option<&'static str>>,
}

impl CaptureRuntime {
    fn on(disks: &FakeDisks) -> Self {
        Self {
            inner: FakeRuntime::on(disks),
            installed: RefCell::new(Vec::new()),
            fail_id: RefCell::new(None),
        }
    }
}

impl MachineRuntime for CaptureRuntime {
    fn guest_protocol(&self) -> u32 {
        self.inner.guest_protocol()
    }
    fn booted_kernel(&self, id: &ProfileId) -> PortResult<Option<std::path::PathBuf>> {
        self.inner.booted_kernel(id)
    }
    fn status(&self, id: &ProfileId) -> PortResult<crate::ports::RuntimeStatus> {
        self.inner.status(id)
    }
    fn start(&self, id: &ProfileId, plan: &crate::boot::BootPlan) -> PortResult<()> {
        self.inner.start(id, plan)
    }
    fn wait_settled(
        &self,
        id: &ProfileId,
        t: std::time::Duration,
    ) -> PortResult<crate::ports::RuntimeStatus> {
        self.inner.wait_settled(id, t)
    }
    fn wait_stopped(
        &self,
        id: &ProfileId,
        t: std::time::Duration,
    ) -> PortResult<crate::ports::RuntimeStatus> {
        self.inner.wait_stopped(id, t)
    }
    fn stop(&self, id: &ProfileId, t: std::time::Duration) -> PortResult<()> {
        self.inner.stop(id, t)
    }
    fn ssh_socket(&self, id: &ProfileId) -> std::path::PathBuf {
        self.inner.ssh_socket(id)
    }
    fn set_projects(&self, id: &ProfileId, p: &[crate::boot::ProjectPlan]) -> PortResult<()> {
        self.inner.set_projects(id, p)
    }
    fn accept_file(&self, id: &ProfileId, p: &str, path: &str, h: &str) -> PortResult<()> {
        self.inner.accept_file(id, p, path, h)
    }
    fn guest_version(
        &self,
        id: &ProfileId,
        p: &str,
        path: &str,
    ) -> PortResult<anclav_domain::GuestVersion> {
        self.inner.guest_version(id, p, path)
    }
    fn install(&self, id: &ProfileId, packages: &[Install], env: &[EnvVar]) -> PortResult<u64> {
        if let Some(target) = *self.fail_id.borrow()
            && packages.iter().any(|pkg| pkg.id.as_str() == target)
        {
            return Err(format!("simulated install failure for {target}").into());
        }
        self.installed.borrow_mut().extend_from_slice(packages);
        self.inner.install(id, packages, env)
    }
    fn uninstall(
        &self,
        id: &ProfileId,
        packages: &[anclav_domain::PlainName],
        env: &[EnvVar],
    ) -> PortResult<()> {
        self.inner.uninstall(id, packages, env)
    }
    fn set_idle(&self, id: &ProfileId, idle: crate::boot::IdlePolicy) -> PortResult<bool> {
        self.inner.set_idle(id, idle)
    }
    fn set_session_secrets(
        &self,
        id: &ProfileId,
        secrets: &[anclav_domain::SecretVar],
    ) -> PortResult<bool> {
        self.inner.set_session_secrets(id, secrets)
    }
    fn set_endpoints(&self, id: &ProfileId, ep: &[anclav_domain::Endpoint]) -> PortResult<bool> {
        self.inner.set_endpoints(id, ep)
    }
    fn list_models(
        &self,
        id: &ProfileId,
        ask: &anclav_domain::ModelsAsk,
    ) -> PortResult<Vec<anclav_domain::ModelId>> {
        self.inner.list_models(id, ask)
    }
    fn unsynced_projects(&self, id: &ProfileId) -> PortResult<Vec<String>> {
        self.inner.unsynced_projects(id)
    }
    fn browser(&self, id: &ProfileId, r: &crate::browser::BrowserRequest) -> PortResult<()> {
        self.inner.browser(id, r)
    }
    fn browser_data(
        &self,
        id: &ProfileId,
        ask: anclav_domain::DataAsk,
    ) -> PortResult<Result<anclav_domain::DataAnswer, anclav_domain::DataRefusal>> {
        self.inner.browser_data(id, ask)
    }
    fn files(
        &self,
        id: &ProfileId,
        ask: anclav_domain::FileAsk,
    ) -> PortResult<Result<anclav_domain::FileAnswer, anclav_domain::FileRefusal>> {
        self.inner.files(id, ask)
    }
    fn view_socket(&self, id: &ProfileId) -> std::path::PathBuf {
        self.inner.view_socket(id)
    }
    fn remove(&self, id: &ProfileId) -> PortResult<()> {
        self.inner.remove(id)
    }
}

fn make_profile(store: &FakeStore, vault: &FakeVault, name: &str) -> ProfileId {
    let svc = ProfileService::new(store, &FakeHost, vault);
    svc.create(name, &mut StdRng::seed_from_u64(11)).unwrap().id
}

#[test]
fn reconcile_on_boot_relinks_all_harnesses_to_ask_when_state_is_none_and_persists() {
    let store = FakeStore::default();
    let disks = FakeDisks::default();
    let vault = FakeVault::default();
    let rt = CaptureRuntime::on(&disks);
    let images = FixedArchImages {
        kernel_release: "6.12.117+deb13-cloud-arm64",
    };

    let id = make_profile(&store, &vault, "SnapshotRestored");
    let mut profile = store.load(&id).unwrap().unwrap();
    profile.harnesses.insert(Harness::ClaudeCode, "2.1.300".into());
    profile.harnesses.insert(Harness::Codex, "0.100.0".into());
    store.save(&profile).unwrap();

    // Desired permissions remain default `Ask`, while `state.harness_permissions` is `None`
    // (e.g., cleared by snapshot restore when disk may still hold a `FullAccess` launcher).
    let booted = MachineState {
        image: Some("img".to_owned()),
        harness_permissions: None,
        ..MachineState::default()
    };
    store.set_state(&id, &booted).unwrap();
    rt.inner.set_ready(&id);

    reconcile_on_boot(&store, &images, &rt, &id, &booted).unwrap();

    let installed = rt.installed.borrow();
    assert_eq!(installed.len(), 2, "must relink all installed harnesses when state is None");
    for pkg in installed.iter() {
        assert_eq!(pkg.permission_mode, PermissionMode::Ask);
        if let Some(launcher) = pkg.launcher("/opt/harness/cmd") {
            assert!(!launcher.contains("--dangerously-skip-permissions"));
            assert!(!launcher.contains("--dangerously-bypass-approvals-and-sandbox"));
        }
    }
    assert!(
        installed
            .iter()
            .any(|p| p.id.as_str() == "claude-code" && p.version.as_str() == "2.1.300")
    );
    assert!(
        installed
            .iter()
            .any(|p| p.id.as_str() == "codex" && p.version.as_str() == "0.100.0")
    );
    drop(installed);

    // Persisted applied state prevents redundant relinking on the next boot.
    let saved = store.state(&id).unwrap();
    assert_eq!(saved.harness_permissions, Some(HarnessPermissions::default()));
    rt.installed.borrow_mut().clear();
    reconcile_on_boot(&store, &images, &rt, &id, &saved).unwrap();
    assert!(
        rt.installed.borrow().is_empty(),
        "already-reconciled Ask permissions must not relink again"
    );
}

#[test]
fn reconcile_on_boot_keeps_none_state_on_partial_failure_when_disk_state_unknown() {
    let store = FakeStore::default();
    let disks = FakeDisks::default();
    let vault = FakeVault::default();
    let rt = CaptureRuntime::on(&disks);
    let images = FixedArchImages {
        kernel_release: "6.12.117+deb13-cloud-arm64",
    };

    let id = make_profile(&store, &vault, "PartialFail");
    let mut profile = store.load(&id).unwrap().unwrap();
    profile.harnesses.insert(Harness::ClaudeCode, "2.1.300".into());
    profile.harnesses.insert(Harness::Codex, "0.100.0".into());
    store.save(&profile).unwrap();

    let booted = MachineState {
        image: Some("img".to_owned()),
        harness_permissions: None,
        ..MachineState::default()
    };
    store.set_state(&id, &booted).unwrap();
    rt.inner.set_ready(&id);
    *rt.fail_id.borrow_mut() = Some("codex");

    reconcile_on_boot(&store, &images, &rt, &id, &booted).unwrap();
    assert_eq!(
        store.state(&id).unwrap().harness_permissions,
        None,
        "must keep None so the failed Ask harness retries on next boot"
    );
}

#[test]
fn reconcile_on_boot_resolves_x86_64_artifact_for_amd64_image() {
    let store = FakeStore::default();
    let disks = FakeDisks::default();
    let vault = FakeVault::default();
    let rt = CaptureRuntime::on(&disks);
    let images = FixedArchImages {
        kernel_release: "6.12.1-deb13-amd64",
    };

    let id = make_profile(&store, &vault, "KvmX86Reconcile");
    let mut profile = store.load(&id).unwrap().unwrap();
    profile.location = Location::Server(ServerId::try_from("0123456789abcdef").unwrap());
    profile
        .harnesses
        .insert(Harness::ClaudeCode, Harness::ClaudeCode.package().version.to_owned());
    store.save(&profile).unwrap();

    let booted = MachineState {
        image: Some("img".to_owned()),
        harness_permissions: None,
        ..MachineState::default()
    };
    store.set_state(&id, &booted).unwrap();
    rt.inner.set_ready(&id);

    reconcile_on_boot(&store, &images, &rt, &id, &booted).unwrap();

    let installed = rt.installed.borrow();
    assert_eq!(installed.len(), 1);
    assert_eq!(
        installed[0].url.as_str(),
        Harness::ClaudeCode.package().artifact_x86_64.url
    );
    assert!(
        installed[0].url.as_str().contains("linux-x64"),
        "expected linux-x64 artifact, got {}",
        installed[0].url.as_str()
    );
    assert!(
        !installed[0].url.as_str().contains("linux-arm64"),
        "must not hardcode linux-arm64 on amd64 image"
    );
    assert_eq!(
        installed[0].digest,
        Harness::ClaudeCode.catalog_digest_for("x86_64")
    );
    assert_eq!(installed[0].permission_mode, PermissionMode::Ask);
}

#[test]
fn record_applied_permission_preserves_none_when_sibling_harnesses_unreconciled() {
    let store = FakeStore::default();
    let vault = FakeVault::default();

    // Single installed harness promotes None -> Some(applied).
    let single_id = make_profile(&store, &vault, "SingleHarness");
    let mut single = store.load(&single_id).unwrap().unwrap();
    single.harnesses.insert(Harness::ClaudeCode, "2.1.300".into());
    store.save(&single).unwrap();
    record_applied_permission(&store, &single_id, Harness::ClaudeCode, PermissionMode::Auto).unwrap();
    let mut expected = HarnessPermissions::default();
    expected.set(Harness::ClaudeCode, PermissionMode::Auto);
    assert_eq!(store.state(&single_id).unwrap().harness_permissions, Some(expected));

    // Multiple installed harnesses with unknown disk state (None) must keep None.
    let multi_id = make_profile(&store, &vault, "MultiHarness");
    let mut multi = store.load(&multi_id).unwrap().unwrap();
    multi.harnesses.insert(Harness::ClaudeCode, "2.1.300".into());
    multi.harnesses.insert(Harness::Codex, "0.100.0".into());
    store.save(&multi).unwrap();
    record_applied_permission(&store, &multi_id, Harness::ClaudeCode, PermissionMode::FullAccess).unwrap();
    assert_eq!(
        store.state(&multi_id).unwrap().harness_permissions,
        None,
        "must not promote None -> Some while sibling Codex remains unreconciled"
    );
}
