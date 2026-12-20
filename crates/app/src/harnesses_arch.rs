//! Target CPU architecture resolution for harness downloads and host caching.

use anclav_domain::{Profile, ProfileId};

use crate::ports::{BaseImage, ImageCatalog, ProfileStore};

/// CPU architecture of this host (`"x86_64"` or `"aarch64"`).
pub(super) const fn host_arch() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else {
        "aarch64"
    }
}

/// Resolves the target Linux CPU architecture for `profile`:
/// - For microVM profiles (`Local` or remote KVM), inspects the booted image's
///   `kernel_release` and `id` for an explicit `amd64`/`x86_64` vs `arm64`/`aarch64`
///   marker, falling back to this host's native architecture when absent.
/// - For `DirectHost` profiles (which have no guest image), returns [`host_arch`]
///   as wire default; host cache is bypassed and `anclav-remote` on the VPS resolves
///   catalog artifacts for its own compiled CPU architecture.
pub(crate) fn target_arch<S: ProfileStore, I: ImageCatalog>(
    store: &S,
    images: &I,
    id: &ProfileId,
    profile: &Profile,
) -> &'static str {
    if !profile.is_direct_host()
        && let Ok(state) = store.state(id)
        && let Some(image_id) = state.image.as_deref()
        && let Ok(image) = images.get(image_id)
    {
        return target_arch_for_image(&image);
    }
    host_arch()
}

/// Resolves the target Linux CPU architecture from a loaded [`BaseImage`].
pub(crate) fn target_arch_for_image(image: &BaseImage) -> &'static str {
    detect_arch_hint(&image.kernel_release)
        .or_else(|| detect_arch_hint(&image.id))
        .unwrap_or_else(host_arch)
}

pub(super) fn detect_arch_hint(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    let has_x86 = lower.contains("amd64") || lower.contains("x86_64");
    let has_arm = lower.contains("arm64") || lower.contains("aarch64");
    match (has_x86, has_arm) {
        (true, false) => Some("x86_64"),
        (false, true) => Some("aarch64"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use anclav_domain::{
        CachedHarnessEntry, CachedHarnessManifest, Digest, EnvVar, Harness, HarnessCacheKey,
        HarnessCacheSummary, Install, Location, ProfileId, ServerId, sha256_hex,
    };

    use super::*;
    use crate::fakes::{FakeDisks, FakeHost, FakeRuntime, FakeStore, FakeVault, fake_image};
    use crate::harnesses::HarnessService;
    use crate::ports::{CachedArtifact, HarnessCache, HarnessCacheCleared, PortResult};
    use crate::profiles::ProfileService;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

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
    }

    impl crate::ports::MachineRuntime for CaptureRuntime {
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

    #[derive(Debug)]
    struct Arm64OnlyCache;

    impl HarnessCache for Arm64OnlyCache {
        fn summary(&self) -> PortResult<HarnessCacheSummary> {
            Ok(HarnessCacheSummary::default())
        }
        fn is_cached(&self, key: &HarnessCacheKey, _: &Digest) -> PortResult<bool> {
            Ok(key.arch.as_str() == "linux-arm64")
        }
        fn open_verified(
            &self,
            key: &HarnessCacheKey,
            expected: &Digest,
        ) -> PortResult<Option<CachedArtifact>> {
            if key.arch.as_str() != "linux-arm64" {
                return Ok(None);
            }
            let bytes = b"arm64-binary".to_vec();
            Ok(Some(CachedArtifact {
                manifest: CachedHarnessManifest {
                    harness: key.harness,
                    arch: key.arch.clone(),
                    version: key.version.clone(),
                    sha256: sha256_hex(&bytes),
                    vendor_digest: expected.clone(),
                    size: bytes.len() as u64,
                },
                reader: Box::new(std::io::Cursor::new(bytes)),
            }))
        }
        fn store(
            &self,
            _: &HarnessCacheKey,
            _: &Digest,
            _: &mut dyn std::io::Read,
        ) -> PortResult<CachedHarnessEntry> {
            Err("unused".into())
        }
        fn clear(&self) -> PortResult<HarnessCacheCleared> {
            Ok(HarnessCacheCleared::default())
        }
    }

    #[test]
    fn x86_64_kvm_server_installs_x86_64_artifact_and_skips_arm64_host_cache() {
        let store = FakeStore::default();
        let disks = FakeDisks::default();
        let vault = FakeVault::default();
        let rt = CaptureRuntime {
            inner: FakeRuntime::on(&disks),
            installed: RefCell::new(Vec::new()),
        };
        let profiles = ProfileService::new(&store, &FakeHost, &vault);
        let id = profiles
            .create("KvmX86", &mut StdRng::seed_from_u64(42))
            .unwrap()
            .id;
        profiles.set_exit(&id, &anclav_domain::Exit::System).unwrap();
        let mut p = store.load(&id).unwrap().unwrap();
        p.location = Location::Server(ServerId::try_from("0123456789abcdef").unwrap());
        store.save(&p).unwrap();

        let images = FixedArchImages {
            kernel_release: "6.12.1-deb13-amd64",
        };
        let mut state = store.state(&id).unwrap();
        state.image = Some("img".to_owned());
        store.set_state(&id, &state).unwrap();
        rt.inner.set_ready(&id);

        let svc = HarnessService {
            store: &store,
            images: &images,
            runtime: &rt,
            cache: Some(&Arm64OnlyCache),
            downloader: None,
            default_entry: None,
        };
        let done = svc.install(&id, Harness::OpenCode).unwrap();
        assert!(!done.from_cache, "must not hit arm64 host cache for x86_64 guest");
        let installed = rt.installed.borrow();
        assert_eq!(installed.len(), 1);
        assert_eq!(
            installed[0].url.as_str(),
            Harness::OpenCode.package().artifact_x86_64.url
        );
        assert_eq!(
            installed[0].digest,
            Harness::OpenCode.catalog_digest_for("x86_64")
        );
    }

    #[test]
    fn detect_arch_hint_identifies_amd64_and_arm64_kernel_releases() {
        assert_eq!(detect_arch_hint("6.12.1-deb13-amd64"), Some("x86_64"));
        assert_eq!(detect_arch_hint("6.12.1-x86_64"), Some("x86_64"));
        assert_eq!(detect_arch_hint("6.12.117+deb13-cloud-arm64"), Some("aarch64"));
        assert_eq!(detect_arch_hint("6.12.0-aarch64"), Some("aarch64"));
        assert_eq!(detect_arch_hint("6.12.0-test"), None);
    }
}
