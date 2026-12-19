use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use anclav_domain::{
    CachedHarnessEntry, CachedHarnessManifest, Digest, EntryRoute, Exit, Harness, HarnessCacheKey,
    HarnessCacheSummary, HttpsUrl, Location, ServerId, sha256_hex,
};

use super::*;
use crate::error::AppError;
use crate::fakes::{FakeImages, FakeRuntime, FakeStore};
use crate::harnesses::HarnessService;
use crate::harnesses::tests::World;
use crate::ports::{HarnessCacheCleared, PortResult};

#[derive(Debug, Default)]
struct MemCache {
    entries: RefCell<BTreeMap<HarnessCacheKey, (CachedHarnessManifest, Vec<u8>)>>,
    corrupt_next: RefCell<bool>,
}

impl MemCache {
    fn seed(&self, harness: Harness, bytes: &[u8]) {
        let arch = std::env::consts::ARCH;
        let key = HarnessCacheKey::for_catalog_arch(harness, arch).unwrap();
        let manifest = CachedHarnessManifest {
            harness,
            arch: key.arch.clone(),
            version: key.version.clone(),
            sha256: sha256_hex(bytes),
            vendor_digest: harness.catalog_digest_for(arch),
            size: bytes.len() as u64,
        };
        self.entries.borrow_mut().insert(key, (manifest, bytes.to_vec()));
    }
}

impl HarnessCache for MemCache {
    fn summary(&self) -> PortResult<HarnessCacheSummary> {
        let entries = self
            .entries
            .borrow()
            .values()
            .map(|(m, _)| CachedHarnessEntry::from(m))
            .collect();
        Ok(HarnessCacheSummary::from_entries(entries))
    }

    fn is_cached(&self, key: &HarnessCacheKey, expected: &Digest) -> PortResult<bool> {
        Ok(self
            .entries
            .borrow()
            .get(key)
            .is_some_and(|(m, _)| m.matches(key, expected)))
    }

    fn open_verified(&self, key: &HarnessCacheKey, expected: &Digest) -> PortResult<Option<CachedArtifact>> {
        if *self.corrupt_next.borrow() {
            *self.corrupt_next.borrow_mut() = false;
            self.entries.borrow_mut().remove(key);
            return Ok(None);
        }
        let guard = self.entries.borrow();
        let Some((manifest, bytes)) = guard.get(key) else {
            return Ok(None);
        };
        if !manifest.matches(key, expected) {
            return Ok(None);
        }
        Ok(Some(CachedArtifact {
            manifest: manifest.clone(),
            reader: Box::new(Cursor::new(bytes.clone())),
        }))
    }

    fn store(
        &self,
        key: &HarnessCacheKey,
        expected: &Digest,
        source: &mut dyn Read,
    ) -> PortResult<CachedHarnessEntry> {
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes)?;
        let manifest = CachedHarnessManifest {
            harness: key.harness,
            arch: key.arch.clone(),
            version: key.version.clone(),
            sha256: sha256_hex(&bytes),
            vendor_digest: expected.clone(),
            size: bytes.len() as u64,
        };
        let entry = CachedHarnessEntry::from(&manifest);
        self.entries.borrow_mut().insert(key.clone(), (manifest, bytes));
        Ok(entry)
    }

    fn clear(&self) -> PortResult<HarnessCacheCleared> {
        let mut map = self.entries.borrow_mut();
        let count = map.len();
        let bytes = map.values().map(|(m, _)| m.size).sum();
        map.clear();
        Ok(HarnessCacheCleared { count, bytes })
    }
}

#[derive(Debug)]
struct FakeDownloader {
    payload: Vec<u8>,
    downloads: RefCell<usize>,
    fail_mode: RefCell<Option<FailMode>>,
}

#[derive(Debug, Clone, Copy)]
enum FailMode {
    DigestMismatch,
    Transport,
}

impl FakeDownloader {
    fn new(payload: &[u8]) -> Self {
        Self {
            payload: payload.to_vec(),
            downloads: RefCell::new(0),
            fail_mode: RefCell::new(None),
        }
    }
}

impl HarnessDownloader for FakeDownloader {
    fn download_to_cache(
        &self,
        _url: &HttpsUrl,
        key: &HarnessCacheKey,
        expected: &Digest,
        cache: &dyn HarnessCache,
    ) -> Result<CachedHarnessEntry, HarnessDownloadError> {
        *self.downloads.borrow_mut() += 1;
        match *self.fail_mode.borrow() {
            Some(FailMode::DigestMismatch) => return Err(HarnessDownloadError::DigestMismatch),
            Some(FailMode::Transport) => {
                return Err(HarnessDownloadError::Transport("connection refused".into()));
            }
            None => {}
        }
        let mut cursor = Cursor::new(self.payload.as_slice());
        cache
            .store(key, expected, &mut cursor)
            .map_err(|e| HarnessDownloadError::Cache(e.to_string()))
    }
}

fn service<'a>(
    w: &'a World,
    cache: &'a MemCache,
    downloader: &'a FakeDownloader,
) -> HarnessService<'a, FakeStore, FakeImages, FakeRuntime> {
    with_default_entry(w, cache, downloader, Some(EntryRoute::Off))
}

fn with_default_entry<'a>(
    w: &'a World,
    cache: &'a MemCache,
    downloader: &'a FakeDownloader,
    default_entry: Option<EntryRoute>,
) -> HarnessService<'a, FakeStore, FakeImages, FakeRuntime> {
    HarnessService {
        store: &w.store,
        images: &FakeImages,
        runtime: &w.runtime,
        cache: Some(cache),
        downloader: Some(downloader),
        default_entry,
    }
}

#[test]
fn downloads_once_on_host_then_serves_offline_profile_from_cache() {
    let w = World::new();
    let online_id = w.profile();
    let cache = MemCache::default();
    let dl = FakeDownloader::new(b"cached-kimi-binary");
    w.start(&online_id);

    let svc = service(&w, &cache, &dl);
    assert!(!svc.is_cached(Harness::Kimi).unwrap());
    let first = svc.install(&online_id, Harness::Kimi).unwrap();
    assert!(!first.from_cache);
    assert_eq!(*dl.downloads.borrow(), 1);
    assert!(svc.is_cached(Harness::Kimi).unwrap());
    assert!(
        svc.list(&online_id)
            .unwrap()
            .into_iter()
            .find(|v| v.harness == Harness::Kimi)
            .unwrap()
            .cached
    );

    // Offline profile (`exit = none`) in a second VM installs straight from the verified host cache!
    let w2 = World::new();
    let offline_id = w2.offline_profile();
    let svc_offline = service(&w2, &cache, &dl);
    assert!(svc_offline.can_install(&offline_id, Harness::Kimi).is_ok());
    assert!(matches!(
        svc_offline.can_install(&offline_id, Harness::Codex),
        Err(AppError::NoExit(_))
    ));
    w2.start(&offline_id);
    let second = svc_offline.install(&offline_id, Harness::Kimi).unwrap();
    assert!(second.from_cache);
    assert_eq!(*dl.downloads.borrow(), 1, "zero extra downloads");
    assert!(
        w2.runtime
            .calls
            .borrow()
            .iter()
            .any(|c| c == &format!("stage-install kimi@{}", Harness::Kimi.package().version))
    );
}

#[test]
fn corrupt_cache_entry_is_discarded_and_redownloaded() {
    let w = World::new();
    let id = w.profile();
    let cache = MemCache::default();
    cache.seed(Harness::OpenCode, b"corrupt-bytes");
    *cache.corrupt_next.borrow_mut() = true;
    let dl = FakeDownloader::new(b"fresh-good-bytes");
    w.start(&id);

    let done = service(&w, &cache, &dl).install(&id, Harness::OpenCode).unwrap();
    assert!(!done.from_cache, "corrupt entry forced fresh download");
    assert_eq!(*dl.downloads.borrow(), 1);
}

#[test]
fn digest_mismatch_on_local_system_exit_fails_closed() {
    let w = World::new();
    let id = w.profile();
    w.start(&id);

    let cache = MemCache::default();
    let dl = FakeDownloader::new(b"payload");
    *dl.fail_mode.borrow_mut() = Some(FailMode::DigestMismatch);
    assert!(service(&w, &cache, &dl).install(&id, Harness::Codex).is_err());
    assert_eq!(*dl.downloads.borrow(), 1);
    assert!(
        w.runtime.calls.borrow().is_empty(),
        "digest mismatch must never fall back to guest download"
    );

    *dl.fail_mode.borrow_mut() = Some(FailMode::Transport);
    assert!(service(&w, &cache, &dl).install(&id, Harness::Codex).is_err());
    assert!(
        w.runtime.calls.borrow().is_empty(),
        "local system exit transport failure must not bypass host error"
    );
}

#[test]
fn proxy_wireguard_and_remote_profiles_never_leak_host_ip_on_cache_miss() {
    let wg_conf = "\
        [Interface]\n\
        PrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n\
        Address = 10.66.0.2/32\n\
        DNS = 10.66.0.1\n\
        [Peer]\n\
        PublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\n\
        Endpoint = 198.51.100.1:51820\n\
        AllowedIPs = 0.0.0.0/0\n";
    let exits = [
        "socks5://127.0.0.1:1080".parse::<Exit>().unwrap(),
        "http://127.0.0.1:8080".parse::<Exit>().unwrap(),
        Exit::WireGuard(Box::new(anclav_domain::WireGuard::from_conf(wg_conf).unwrap())),
    ];
    for exit in exits {
        let w = World::new();
        let id = w.offline_profile();
        w.set_exit(&id, &exit);
        w.start(&id);

        let cache = MemCache::default();
        let dl = FakeDownloader::new(b"payload");
        let done = service(&w, &cache, &dl).install(&id, Harness::Codex).unwrap();
        assert!(!done.from_cache);
        assert_eq!(
            *dl.downloads.borrow(),
            0,
            "host downloader must never run for non-system exit {exit:?}"
        );
        assert!(
            w.runtime
                .calls
                .borrow()
                .iter()
                .any(|c| c.starts_with("install codex@")),
            "must install through the profile's own exit"
        );
    }

    // Remote server profile (even with Exit::System) must never trigger local host download on miss,
    // while a cache hit still serves cleanly from the local cache.
    let w = World::new();
    let id = w.profile();
    let mut profile = crate::ports::ProfileStore::load(&w.store, &id).unwrap().unwrap();
    profile.location = Location::Server(ServerId::try_from("0123456789abcdef").unwrap());
    crate::ports::ProfileStore::save(&w.store, &profile).unwrap();
    w.start(&id);

    let cache = MemCache::default();
    let dl = FakeDownloader::new(b"payload");
    let done = service(&w, &cache, &dl).install(&id, Harness::Codex).unwrap();
    assert!(!done.from_cache);
    assert_eq!(
        *dl.downloads.borrow(),
        0,
        "remote server profile must never download on local host IP on cache miss"
    );

    cache.seed(Harness::Kimi, b"cached-kimi");
    let hit = service(&w, &cache, &dl).install(&id, Harness::Kimi).unwrap();
    assert!(
        hit.from_cache,
        "remote server profile still benefits from local cache hit"
    );
    assert_eq!(*dl.downloads.borrow(), 0);
}

#[test]
fn a_system_exit_behind_an_entry_hop_never_downloads_from_this_computer() {
    let tor = EntryRoute::Tor { port: 9050 };
    // The default hop, the profile's own hop, and an unreadable default all keep
    // the download in the machine.
    for (default, own) in [
        (Some(tor.clone()), None),
        (Some(EntryRoute::Off), Some(tor.clone())),
        (None, None),
    ] {
        let w = World::new();
        let id = w.profile();
        if let Some(route) = own.clone() {
            let mut profile = crate::ports::ProfileStore::load(&w.store, &id).unwrap().unwrap();
            profile.entry = anclav_domain::EntryOverride::Custom(route);
            crate::ports::ProfileStore::save(&w.store, &profile).unwrap();
        }
        w.start(&id);
        let cache = MemCache::default();
        let dl = FakeDownloader::new(b"payload");
        let done = with_default_entry(&w, &cache, &dl, default.clone())
            .install(&id, Harness::Codex)
            .unwrap();
        assert!(!done.from_cache);
        assert_eq!(*dl.downloads.borrow(), 0, "default {default:?}, own {own:?}");
        assert!(
            w.runtime
                .calls
                .borrow()
                .iter()
                .any(|c| c.starts_with("install codex@"))
        );
    }
}

#[test]
fn cache_service_prefetch_status_and_clear() {
    let cache = MemCache::default();
    let dl = FakeDownloader::new(b"0123456789");
    let svc = HarnessCacheService {
        cache: &cache,
        downloader: &dl,
    };
    assert_eq!(svc.status().unwrap().count, 0);

    let first = svc.prefetch(Harness::Copilot).unwrap();
    assert!(matches!(first, PrefetchOutcome::Downloaded(e) if e.size == 10));
    let second = svc.prefetch(Harness::Copilot).unwrap();
    assert!(matches!(second, PrefetchOutcome::AlreadyCached(e) if e.size == 10));
    assert_eq!(*dl.downloads.borrow(), 1);

    let summary = svc.status().unwrap();
    assert_eq!(summary.count, 1);
    assert_eq!(summary.total_bytes, 10);

    let cleared = svc.clear().unwrap();
    assert_eq!(cleared, HarnessCacheCleared { count: 1, bytes: 10 });
    assert_eq!(svc.status().unwrap().count, 0);
}
