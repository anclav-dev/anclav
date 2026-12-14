use std::cell::RefCell;

use super::*;

#[derive(Default)]
struct FakeSystem {
    linger: RefCell<bool>,
    may_linger: bool,
    running: Vec<String>,
    in_use: Vec<String>,
    reloads: RefCell<u32>,
}

impl System for FakeSystem {
    fn daemon_reload(&self) -> Result<()> {
        *self.reloads.borrow_mut() += 1;
        Ok(())
    }
    fn lingering(&self) -> Result<bool> {
        Ok(*self.linger.borrow())
    }
    fn enable_linger(&self) -> Result<()> {
        if !self.may_linger {
            bail!("Access denied");
        }
        *self.linger.borrow_mut() = true;
        Ok(())
    }
    fn disable_linger(&self) -> Result<()> {
        *self.linger.borrow_mut() = false;
        Ok(())
    }
    fn running_machines(&self) -> Result<Vec<String>> {
        Ok(self.running.clone())
    }
    fn versions_in_use(&self, _: &Path) -> Result<Vec<String>> {
        Ok(self.in_use.clone())
    }
}

fn layout(dir: &Path) -> Layout {
    Layout {
        data: dir.join("data"),
        units: dir.join("units"),
    }
}

fn unpacked(l: &Layout, version: &str) -> PathBuf {
    let v = l.data.join("versions").join(version);
    fs::create_dir_all(&v).unwrap();
    fs::write(v.join(VERSION_FILE), format!("{version}\n")).unwrap();
    v
}

#[test]
fn an_install_puts_the_version_in_place_and_again_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let l = layout(dir.path());
    let v = unpacked(&l, "0.1.0");
    let sys = FakeSystem {
        may_linger: true,
        ..FakeSystem::default()
    };
    let first = install(&l, &v, &sys).unwrap();
    assert!(first.unit_changed && first.linger_turned_on);
    assert_eq!(
        fs::read_link(l.data.join("current")).unwrap(),
        Path::new("versions/0.1.0")
    );
    assert!(l.units.join(UNIT_FILE).is_file());
    assert!(l.units.join(LOCK_UNIT_FILE).is_file());
    assert!(l.data.join(LINGER_MARK).exists());
    let mode = fs::metadata(&l.data).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let again = install(&l, &v, &sys).unwrap();
    assert_eq!(
        again,
        Placed {
            version: "0.1.0".into(),
            ..Placed::default()
        }
    );
    assert_eq!(*sys.reloads.borrow(), 1);
}

#[test]
fn an_update_removes_old_versions_but_one_a_machine_runs() {
    let dir = tempfile::tempdir().unwrap();
    let l = layout(dir.path());
    unpacked(&l, "0.1.0");
    unpacked(&l, "0.2.0");
    fs::write(l.data.join("versions/0.3.0.tar.gz.part"), "x").unwrap();
    let v = unpacked(&l, "0.3.0");
    let sys = FakeSystem {
        linger: RefCell::new(true),
        in_use: vec!["0.1.0".into()],
        ..FakeSystem::default()
    };
    let placed = install(&l, &v, &sys).unwrap();
    assert_eq!(
        placed.removed,
        vec!["0.2.0".to_owned(), "0.3.0.tar.gz.part".to_owned()]
    );
    assert!(
        !placed.linger_turned_on,
        "the person's own lingering is left alone"
    );
    assert!(l.data.join("versions/0.1.0").is_dir());
    assert!(!l.data.join(LINGER_MARK).exists());
}

#[test]
fn a_user_who_may_not_linger_is_told_what_root_must_do() {
    let dir = tempfile::tempdir().unwrap();
    let l = layout(dir.path());
    let v = unpacked(&l, "0.1.0");
    let refused = install(&l, &v, &FakeSystem::default()).unwrap_err();
    assert!(
        format!("{refused:#}").contains("loginctl enable-linger"),
        "{refused:#}"
    );
    assert!(!l.data.join("current").exists());
}

#[test]
fn only_a_version_of_this_folder_is_installed() {
    let dir = tempfile::tempdir().unwrap();
    let l = layout(dir.path());
    unpacked(&l, "0.1.0");
    let stray = dir.path().join("elsewhere/0.1.0");
    fs::create_dir_all(&stray).unwrap();
    fs::write(stray.join(VERSION_FILE), "0.1.0").unwrap();
    assert!(install(&l, &stray, &FakeSystem::default()).is_err());
    let misnamed = unpacked(&l, "0.2.0");
    fs::write(misnamed.join(VERSION_FILE), "0.9.9").unwrap();
    assert!(install(&l, &misnamed, &FakeSystem::default()).is_err());
}

#[test]
fn an_uninstall_waits_for_machines_and_keeps_the_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let l = layout(dir.path());
    let v = unpacked(&l, "0.1.0");
    let sys = FakeSystem {
        may_linger: true,
        running: vec!["anclav-machine@a.service".into()],
        ..FakeSystem::default()
    };
    install(&l, &v, &sys).unwrap();
    fs::write(l.data.join("profiles/keep.txt"), "mine").unwrap();
    assert!(uninstall(&l, &sys).is_err());
    assert!(l.data.join("current").exists());
    let idle = FakeSystem {
        linger: RefCell::new(true),
        ..FakeSystem::default()
    };
    uninstall(&l, &idle).unwrap();
    assert!(!*idle.linger.borrow(), "lingering the install turned on goes");
    assert!(!l.units.join(UNIT_FILE).exists());
    assert!(!l.units.join(LOCK_UNIT_FILE).exists());
    assert!(!l.data.join("versions").exists() && !l.data.join("current").exists());
    assert!(l.data.join("profiles/keep.txt").exists());
}
