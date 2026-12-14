use std::cell::RefCell;
use std::path::PathBuf;

use super::*;
use crate::boot::{BootMode, BootPlan};
use crate::fakes::{FakeHost, FakeRuntime, FakeStore, FakeVault, fake_image};
use crate::ports::{BaseImage, MachineState, PortResult};
use crate::profiles::ProfileService;
use anclav_domain::{Exit, Profile};
use rand::SeedableRng;
use rand::rngs::StdRng;

/// Images in `/images/<id>`, `current` the one every boot runs.
struct Catalog {
    current: &'static str,
    stored: RefCell<Vec<StoredImage>>,
}

impl Catalog {
    fn new(current: &'static str, ids: &[&str]) -> Self {
        Self {
            current,
            stored: RefCell::new(
                ids.iter()
                    .map(|id| StoredImage {
                        id: (*id).into(),
                        bytes: 1_000,
                        folder: PathBuf::from(format!("/images/{id}")),
                    })
                    .collect(),
            ),
        }
    }

    fn ids(&self) -> Vec<String> {
        self.stored.borrow().iter().map(|i| i.id.clone()).collect()
    }
}

impl ImageCatalog for Catalog {
    fn current(&self) -> PortResult<Option<BaseImage>> {
        self.get(self.current).map(Some)
    }
    fn get(&self, id: &str) -> PortResult<BaseImage> {
        Ok(BaseImage {
            kernel: format!("/images/{id}/vmlinuz").into(),
            ..fake_image(id)
        })
    }
}

impl KeptImages for Catalog {
    fn stored(&self) -> PortResult<Vec<StoredImage>> {
        Ok(self.stored.borrow().clone())
    }
    fn remove(&self, id: &str) -> PortResult<()> {
        assert_ne!(id, self.current, "the current image is never removed");
        self.stored.borrow_mut().retain(|i| i.id != id);
        Ok(())
    }
}

fn profile(store: &FakeStore, seed: u64) -> Profile {
    let (host, vault) = (FakeHost, FakeVault::default());
    ProfileService::new(store, &host, &vault)
        .create(&format!("Work {seed}"), &mut StdRng::seed_from_u64(seed))
        .unwrap()
}

/// A machine of `p` running from `image`'s kernel.
fn boot(runtime: &FakeRuntime, catalog: &Catalog, p: &Profile, image: &str) {
    let image = catalog.get(image).unwrap();
    let plan = BootPlan::new(BootMode::Run, p, Exit::None, &image, "/d".into(), "k".into(), "u");
    runtime.start(&p.id, &plan).unwrap();
}

#[test]
fn only_images_nothing_needs_are_removed() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let catalog = Catalog::new("new", &["named", "booted", "new", "unused-1", "unused-2"]);
    let stopped = profile(&store, 1);
    let state = MachineState {
        image: Some("named".into()),
        ..MachineState::default()
    };
    store.set_state(&stopped.id, &state).unwrap();
    // A running machine whose state was lost still keeps its image.
    let running = profile(&store, 2);
    boot(&runtime, &catalog, &running, "booted");
    let svc = ImageService {
        images: &catalog,
        store: &store,
        runtime: &runtime,
    };
    let unused: Vec<String> = svc.unused().unwrap().into_iter().map(|i| i.id).collect();
    assert_eq!(unused, ["unused-1", "unused-2"]);
    assert_eq!(
        svc.remove_unused().unwrap(),
        Removed {
            images: 2,
            bytes: 2_000
        }
    );
    assert_eq!(catalog.ids(), ["named", "booted", "new"]);
    assert_eq!(svc.remove_unused().unwrap(), Removed::default(), "nothing more");
}

#[test]
fn an_image_goes_once_its_last_user_moves_on() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let catalog = Catalog::new("new", &["old", "new"]);
    let p = profile(&store, 3);
    let on = |image: &str| MachineState {
        image: Some(image.into()),
        ..MachineState::default()
    };
    store.set_state(&p.id, &on("old")).unwrap();
    boot(&runtime, &catalog, &p, "old");
    let svc = ImageService {
        images: &catalog,
        store: &store,
        runtime: &runtime,
    };
    assert_eq!(svc.remove_unused().unwrap().images, 0);
    runtime.stop(&p.id, std::time::Duration::ZERO).unwrap();
    assert_eq!(svc.remove_unused().unwrap().images, 0, "its state still names it");
    store.set_state(&p.id, &on("new")).unwrap();
    assert_eq!(svc.remove_unused().unwrap().images, 1);
    assert_eq!(catalog.ids(), ["new"]);
}

#[test]
fn what_the_images_take_is_their_sum() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let catalog = Catalog::new("new", &["old", "new"]);
    let svc = ImageService {
        images: &catalog,
        store: &store,
        runtime: &runtime,
    };
    assert_eq!(svc.stored_bytes().unwrap(), 2_000);
}
