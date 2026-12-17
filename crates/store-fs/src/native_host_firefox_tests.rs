use std::fs;
use std::os::unix::fs::PermissionsExt;

use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::native_host::install_in;

const SHIPPED_ID: &str = "transfer@anclav.dev";

#[test]
fn each_data_directory_draws_its_own_id_once_and_keeps_it_private() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    let first = firefox_addon_id(&a).unwrap();
    assert_eq!(firefox_addon_id(&a).unwrap(), first, "drawn once");
    assert_ne!(firefox_addon_id(&b).unwrap(), first);
    validate_firefox_id(&first).unwrap();
    assert!(first.starts_with('{') && first.len() == 38, "{first}");
    let mode = fs::metadata(a.join(FIREFOX_ID_FILE))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
    // Version 4, RFC 4122 variant.
    let id = random_id(&mut StdRng::seed_from_u64(7));
    assert_eq!(&id[15..16], "4");
    assert!(matches!(&id[20..21], "8" | "9" | "a" | "b"), "{id}");
}

#[test]
fn a_damaged_id_file_is_refused_not_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join(FIREFOX_ID_FILE), "*\n").unwrap();
    let e = firefox_addon_id(tmp.path()).unwrap_err();
    assert!(matches!(&e, NativeHostError::DamagedIdFile(p) if p == &tmp.path().join(FIREFOX_ID_FILE)));
    assert!(e.to_string().contains(FIREFOX_ID_FILE), "{e}");
    assert_eq!(
        fs::read_to_string(tmp.path().join(FIREFOX_ID_FILE)).unwrap(),
        "*\n"
    );
}

#[test]
fn the_native_host_lets_in_only_this_computers_id_never_the_shipped_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, data) = (tmp.path().join("home"), tmp.path().join("data"));
    let bin = tmp.path().join("anclav");
    fs::write(&bin, "#!/bin/sh\n").unwrap();
    let report = install_in(&home, &data, &bin, None, None).unwrap();
    let text = fs::read_to_string(&report.manifests[0]).unwrap();
    assert!(!text.contains(SHIPPED_ID), "{text}");
    assert!(text.contains(&firefox_addon_id(&data).unwrap()), "{text}");
}

#[test]
fn processes_drawing_the_id_at_once_all_get_the_one_kept() {
    for _ in 0..20 {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let ids: Vec<String> = std::thread::scope(|s| {
            let all: Vec<_> = (0..4)
                .map(|_| s.spawn(|| firefox_addon_id(&data).unwrap()))
                .collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let kept = fs::read_to_string(data.join(FIREFOX_ID_FILE)).unwrap();
        assert!(ids.iter().all(|id| id == kept.trim()), "{ids:?} vs {kept}");
        assert_eq!(fs::read_dir(&data).unwrap().count(), 1, "no temporary left");
    }
}
