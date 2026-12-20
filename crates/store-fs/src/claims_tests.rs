//! Claims on what profiles share, made by two processes at once (two stores
//! of one data directory on two threads: `flock` sets them apart as it does
//! processes): only one of them gets it.

use std::path::Path;
use std::sync::Barrier;

use anclav_app::{AppError, HostInfo, NewProfileOptions, ProfileService, ProjectOptions};
use anclav_domain::{
    Device, FolderGuard, Location, ProjectError, ResourceLimits, Resources, ServerId, ServerMode,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::vault::FileVault;
use crate::{FsProfiles, Layout};

/// Tries per claim: a race lost once is not a race won.
const ROUNDS: usize = 20;

struct Roomy;
impl HostInfo for Roomy {
    fn limits(&self) -> ResourceLimits {
        ResourceLimits {
            max_cores: 8,
            max_memory_mib: 65_536,
            comfortable_memory_mib: 32_768,
            max_disk_mib: 1_048_576,
            comfortable_disk_mib: 524_288,
        }
    }
    fn login_name(&self) -> String {
        String::new()
    }
}

/// Runs `claim` on two threads at once, each with a store of its own; their results.
fn at_once<T: Send>(home: &Path, claim: impl Fn(usize, &FsProfiles, &FileVault) -> T + Sync) -> [T; 2] {
    let start = Barrier::new(2);
    std::thread::scope(|s| {
        let racers = [0, 1].map(|n| {
            let (start, claim) = (&start, &claim);
            s.spawn(move || {
                let store = FsProfiles::new(Layout::new(home));
                let vault = FileVault::new(home.join("vault"));
                start.wait();
                claim(n, &store, &vault)
            })
        });
        racers.map(|r| r.join().unwrap())
    })
}

#[test]
fn of_two_profiles_binding_one_folder_at_once_only_one_gets_it() {
    for round in 0..ROUNDS {
        let home = tempfile::tempdir().unwrap();
        let repo = home.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let repo = repo.canonicalize().unwrap();
        let (store, vault) = (
            FsProfiles::new(Layout::new(home.path())),
            FileVault::new(home.path().join("vault")),
        );
        let svc = ProfileService::new(&store, &Roomy, &vault);
        let mut rng = StdRng::seed_from_u64(round as u64);
        let ids = ["a", "b"].map(|name| svc.create(name, &mut rng).unwrap().id);
        let guard = FolderGuard {
            home: Path::new("/nonexistent-home").to_owned(),
            data_dir: home.path().join("data"),
            personal: Vec::new(),
            extra_forbidden: Vec::new(),
        };
        let bound = at_once(home.path(), |n, store, vault| {
            let options = ProjectOptions {
                name: None,
                ignore: Vec::new(),
                allow_private_keys: false,
                keep_git_identity: false,
                guard: &guard,
            };
            ProfileService::new(store, &Roomy, vault).add_project(
                &ids[n],
                repo.clone(),
                options,
                &mut StdRng::seed_from_u64(n as u64),
            )
        });
        let won = bound.iter().filter(|b| b.is_ok()).count();
        assert_eq!(won, 1, "round {round}: both machines would sync into one folder");
        assert!(
            bound
                .iter()
                .any(|b| matches!(b, Err(AppError::Project(ProjectError::Overlaps(..))))),
            "round {round}: {bound:?}"
        );
    }
}

#[test]
fn of_two_direct_vps_profiles_made_on_one_server_at_once_only_one_is_made() {
    let server = ServerId::try_from("0123456789abcdef").unwrap();
    for round in 0..ROUNDS {
        let home = tempfile::tempdir().unwrap();
        let made = at_once(home.path(), |n, store, vault| {
            let svc = ProfileService::new(store, &Roomy, vault);
            let options = NewProfileOptions {
                runtime_mode: ServerMode::DirectHost,
                ..NewProfileOptions::default()
            };
            let mut rng = StdRng::seed_from_u64((round * 2 + n) as u64);
            let device = Device::generate(&mut rng, "");
            svc.create_in_folder_with_options(
                &format!("vps-{n}"),
                device,
                Resources::default(),
                Location::Server(server.clone()),
                None,
                options,
            )
        });
        let won = made.iter().filter(|m| m.is_ok()).count();
        assert_eq!(won, 1, "round {round}: two profiles share one Direct VPS");
        assert!(
            made.iter()
                .any(|m| matches!(m, Err(AppError::ServerDirectHostLimit { .. }))),
            "round {round}: {made:?}"
        );
    }
}
