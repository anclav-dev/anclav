use anclav_domain::{Credentials, Proxy, PublicExit};

use super::*;

fn test_core(dir: &std::path::Path) -> Core {
    let layout = anclav_store_fs::Layout::new(dir);
    let vault = anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    Core::new(
        layout,
        vault,
        std::path::PathBuf::new(),
        std::path::PathBuf::new(),
    )
}

fn proxy(port: u16) -> Proxy {
    let auth = Credentials {
        user: "alice".into(),
        password: "pw".into(),
    };
    Proxy::new("proxy.example.com", port, Some(auth)).unwrap()
}

#[test]
fn a_proxy_exit_binds_the_profile_through_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let profile = core.profile_service().create("work", &mut rng()).unwrap();
    let bound = set_library_exit(&core, &profile.id, ProxyKind::Socks5, &proxy(1080)).unwrap();
    let saved = core.proxy_library().list().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        bound.exit,
        PublicExit::Saved {
            id: saved[0].id.clone()
        }
    );
}

#[test]
fn a_proxy_exit_the_profile_does_not_take_leaves_no_library_entry() {
    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let kept = core.profile_service().create("work", &mut rng()).unwrap();
    set_library_exit(&core, &kept.id, ProxyKind::Socks5, &proxy(1080)).unwrap();

    let missing = ProfileId::try_from("gone".to_owned()).unwrap();
    assert!(set_library_exit(&core, &missing, ProxyKind::Socks5, &proxy(1081)).is_err());
    let other = Credentials {
        user: "alice".into(),
        password: "other".into(),
    };
    let changed = Proxy::new("proxy.example.com", 1080, Some(other)).unwrap();
    assert!(set_library_exit(&core, &missing, ProxyKind::Socks5, &changed).is_err());
    let saved = core.proxy_library().list().unwrap();
    let Exit::Socks5(kept) = core.proxy_library().resolve(&saved[0].id).unwrap() else {
        unreachable!("expected socks5");
    };
    assert_eq!(
        kept.auth().unwrap().password,
        "pw",
        "a failed change never rewrites the shared entry's password"
    );
    assert_eq!(
        saved.len(),
        1,
        "the new entry is taken back; the existing one stays"
    );
    assert_eq!(saved[0].proxy.port, 1080);
}
