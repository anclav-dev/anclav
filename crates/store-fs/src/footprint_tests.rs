use super::*;
use crate::proxies::FsProxyStore;
use crate::servers::FsServers;
use crate::settings::FsSettings;
use anclav_app::{ProxyStore, ServerStore};
use anclav_domain::{
    KeyName, ProxyId, ProxyKind, ProxyNames, PublicProxy, SSH_PORT, SavedProxy, Server, ServerHost, ServerId,
    ServerKey, ServerName, ServerUser,
};
use rand::SeedableRng;

/// A data directory as the stores write it, with a file of the person's.
fn written(dir: &Path) -> Layout {
    let layout = Layout::new(dir.join("data"));
    crate::scope::scope_of(layout.home()).unwrap();
    crate::backup::exclude_data(&layout).unwrap();
    FsSettings::new(layout.clone()).update(|_| {}).unwrap();
    let server = Server::new(
        ServerId::generate(&mut rand::rngs::StdRng::seed_from_u64(1)),
        ServerName::try_from("box").unwrap(),
        ServerHost::try_from("example.com").unwrap(),
        SSH_PORT,
        ServerUser::try_from("me").unwrap(),
        ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
    );
    let servers = FsServers::new(layout.clone());
    servers.save(&server).unwrap();
    // A server's Tor state (and its machines' links' own), and a change run once.
    fs::create_dir_all(servers.tor_state(&server.id).join("state")).unwrap();
    crate::run_once(&layout, "x-1", || Ok::<(), String>(())).unwrap();
    let proxies = FsProxyStore::new(layout.clone());
    let _proxy_lock = proxies.lock().unwrap();
    proxies
        .save(&SavedProxy {
            id: ProxyId::generate(&mut rand::rngs::StdRng::seed_from_u64(2)),
            name: None,
            kind: ProxyKind::Socks5,
            proxy: PublicProxy {
                host: "1.2.3.4".into(),
                port: 1080,
                user: None,
                names: ProxyNames::Proxy,
            },
            last_check: None,
        })
        .unwrap();
    for d in [
        layout.locks(),
        layout.terminal_scripts(),
        layout.fonts(),
        layout.browser_override(),
        layout.harness_cache(),
    ] {
        fs::create_dir_all(d).unwrap();
    }
    for f in [
        layout.app_log(),
        layout.ssh_entries(),
        layout.home().join("vault.enc"),
        layout.home().join("folders.json"),
        layout.home().join("folders.lock"),
        layout.home().join("host-build-trust.json"),
        layout.home().join("host-build-trust.lock"),
        layout.home().join("permissions.json"),
        layout.home().join("permissions.lock"),
        layout.home().join("server-autostart.json"),
        layout.home().join("server-autostart.lock"),
    ] {
        fs::write(f, "x").unwrap();
    }
    fs::write(layout.home().join("notes.txt"), "mine").unwrap();
    layout
}

#[test]
fn only_the_entries_anclav_writes_are_its_own() {
    let d = tempfile::tempdir().unwrap();
    let layout = written(d.path());
    let user_home = d.path().join("home");
    let found = Footprint::with(&layout, &user_home, None).unwrap();
    assert_eq!(found.not_ours, vec![layout.home().join("notes.txt")]);
    assert!(
        found.data.contains(&layout.home().join("vault-scope")),
        "{found:?}"
    );
    assert!(found.data.contains(&layout.home().join("vault.enc")), "{found:?}");
    assert!(
        found.data.contains(&layout.home().join("folders.json")),
        "{found:?}"
    );
    assert!(
        found.data.contains(&layout.home().join("folders.lock")),
        "{found:?}"
    );
    assert!(
        found.data.contains(&layout.home().join("host-build-trust.json")),
        "{found:?}"
    );
    assert!(
        found.data.contains(&layout.home().join("host-build-trust.lock")),
        "{found:?}"
    );
    assert!(
        found.data.contains(&layout.home().join("permissions.json")),
        "{found:?}"
    );
    assert!(
        found.data.contains(&layout.home().join("permissions.lock")),
        "{found:?}"
    );
    assert!(
        found.data.contains(&layout.home().join("server-autostart.json")),
        "{found:?}"
    );
    assert!(
        found.data.contains(&layout.home().join("server-autostart.lock")),
        "{found:?}"
    );
    assert!(found.data.contains(&layout.home().join("servers")), "{found:?}");
    assert!(found.data.contains(&layout.home().join("done")), "{found:?}");
    assert!(
        found.app.is_empty(),
        "a data directory not the platform's has no app places"
    );
    for p in &found.data {
        remove_entry(p).unwrap();
    }
    assert!(
        !remove_if_empty(layout.home()).unwrap(),
        "the person's file stays"
    );
    assert_eq!(
        fs::read_to_string(layout.home().join("notes.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn a_folder_without_anclavs_marks_or_holding_the_home_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let plain = d.path().join("plain");
    fs::create_dir_all(plain.join("images")).unwrap();
    let refused = Footprint::with(&Layout::new(&plain), &d.path().join("home"), None);
    assert!(matches!(
        refused,
        Err(FootprintError::NotOurs(NotOurs::Unmarked(_)))
    ));
    let layout = written(d.path());
    let inside = layout.home().join("me");
    fs::create_dir_all(&inside).unwrap();
    let refused = Footprint::with(&layout, &inside, None);
    assert!(matches!(
        refused,
        Err(FootprintError::NotOurs(NotOurs::HoldsHome(_)))
    ));
    let none = Footprint::with(&Layout::new(d.path().join("none")), &inside, None).unwrap();
    assert_eq!(none, Footprint::default(), "no data directory: nothing to remove");
    let left = d.path().join("left");
    fs::create_dir_all(&left).unwrap();
    fs::write(left.join("notes.txt"), "mine").unwrap();
    let left = Footprint::with(&Layout::new(&left), &inside, None).unwrap();
    assert_eq!(
        left,
        Footprint::default(),
        "what an uninstall left is the person's"
    );
}

#[test]
fn the_apps_places_are_found_by_their_exact_names() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path();
    for p in [
        "Library/WebKit/app.anclav.desktop/x",
        "Library/Caches/anclav-desktop/y",
        "Library/Caches/app.anclav.desktop.other/z",
        "Library/Caches/someone-else/w",
    ] {
        fs::create_dir_all(home.join(p)).unwrap();
    }
    fs::create_dir_all(home.join("Library/Preferences")).unwrap();
    fs::write(home.join("Library/Preferences/app.anclav.desktop.plist"), "").unwrap();
    let mut found = app_places(home);
    found.sort();
    assert_eq!(
        found,
        vec![
            home.join("Library/Caches/anclav-desktop"),
            home.join("Library/Preferences/app.anclav.desktop.plist"),
            home.join("Library/WebKit/app.anclav.desktop"),
        ]
    );
}

#[test]
fn the_bundle_id_is_the_apps() {
    let conf = include_str!("../../../apps/desktop/tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(conf).unwrap();
    assert_eq!(conf["identifier"], APP_NAMES[0]);
}

#[test]
fn a_link_is_removed_not_what_it_points_to() {
    let d = tempfile::tempdir().unwrap();
    let kept = d.path().join("kept");
    fs::create_dir_all(&kept).unwrap();
    fs::write(kept.join("f"), "x").unwrap();
    let link = d.path().join("link");
    std::os::unix::fs::symlink(&kept, &link).unwrap();
    remove_entry(&link).unwrap();
    remove_entry(&link).unwrap();
    assert!(kept.join("f").exists() && link.symlink_metadata().is_err());
}

#[test]
fn a_folder_of_the_persons_with_one_of_anclavs_names_stays() {
    let d = tempfile::tempdir().unwrap();
    let layout = written(d.path());
    let home = layout.home();
    fs::create_dir_all(home.join("images/debian-13-x")).unwrap();
    fs::write(home.join("images/debian-13-x/manifest.json"), "{}").unwrap();
    fs::write(home.join("images/current"), "debian-13-x").unwrap();
    fs::create_dir_all(home.join("run/0123456789ab")).unwrap();
    fs::write(home.join("run/.metadata_never_index"), "").unwrap();
    fs::create_dir_all(home.join("profiles")).unwrap();
    fs::write(home.join("profiles/holiday.jpg"), "photo").unwrap();
    let found = Footprint::with(&layout, &d.path().join("home"), None).unwrap();
    assert!(found.data.contains(&home.join("images")) && found.data.contains(&home.join("run")));
    assert!(found.not_ours.contains(&home.join("profiles")), "{found:?}");
    fs::create_dir_all(home.join("run/My Run")).unwrap();
    let found = Footprint::with(&layout, &d.path().join("home"), None).unwrap();
    assert!(found.not_ours.contains(&home.join("run")), "{found:?}");
}

#[test]
fn an_in_progress_image_download_folder_is_anclavs_own() {
    let d = tempfile::tempdir().unwrap();
    let layout = written(d.path());
    let staging = layout.image_downloads().join("debian-13-20261210t071538z");
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join("rootfs.raw.zst.part"), "partial").unwrap();
    let found = Footprint::with(&layout, &d.path().join("home"), None).unwrap();
    assert!(found.data.contains(&layout.images()), "{found:?}");
    assert!(!found.not_ours.contains(&layout.images()), "{found:?}");

    // A regular file named `.download` is not Anclav's staging folder.
    fs::remove_dir_all(layout.image_downloads()).unwrap();
    fs::write(layout.image_downloads(), "mine").unwrap();
    let found = Footprint::with(&layout, &d.path().join("home"), None).unwrap();
    assert!(found.not_ours.contains(&layout.images()), "{found:?}");
}

#[test]
fn the_firefox_id_and_the_extension_copy_are_anclavs_own() {
    let d = tempfile::tempdir().unwrap();
    let layout = written(d.path());
    let home = layout.home();
    let id = crate::native_host::firefox_addon_id(home).unwrap();
    assert!(id.starts_with('{'), "{id}");
    let copy = home.join(EXTENSION_COPY_DIR);
    fs::create_dir_all(copy.join("firefox/_locales/en")).unwrap();
    fs::create_dir_all(copy.join("icons")).unwrap();
    for f in [
        "manifest.json",
        "popup.html",
        "popup.css",
        "background.js",
        "README.md",
    ] {
        fs::write(copy.join(f), "x").unwrap();
    }
    let found = Footprint::with(&layout, &d.path().join("home"), None).unwrap();
    assert!(found.data.contains(&home.join(FIREFOX_ID_FILE)), "{found:?}");
    assert!(found.data.contains(&copy), "{found:?}");
    // Something of the person's in it keeps the folder.
    fs::write(copy.join("notes.txt"), "mine").unwrap();
    let found = Footprint::with(&layout, &d.path().join("home"), None).unwrap();
    assert!(found.not_ours.contains(&copy), "{found:?}");
}
