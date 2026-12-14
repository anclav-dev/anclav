use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use super::*;

struct PlainCrypt;

impl Crypt for PlainCrypt {
    fn init(&self, _: &Path, _: &[u8]) -> Result<()> {
        unreachable!()
    }
    fn mount(&self, _: &Path, _: &Path, _: &[u8]) -> Result<()> {
        unreachable!()
    }
    fn unmount(&self, _: &Path) -> Result<()> {
        unreachable!()
    }
    fn is_mounted(&self, _: &Path) -> Result<bool> {
        Ok(false)
    }
}

/// A unit that "runs" a VMM as a thread: it reads its secrets from the FIFO,
/// as systemd's `StandardInput=file:` would hand them, then opens its socket.
#[derive(Default)]
struct FakeUnits {
    state: RefCell<String>,
    run: PathBuf,
    took: Arc<Mutex<Vec<u8>>>,
    /// The VMM never comes up.
    broken: bool,
}

impl Units for FakeUnits {
    fn state(&self, _: &str) -> Result<String> {
        Ok(self.state.borrow().clone())
    }
    fn start(&self, _: &str) -> Result<()> {
        if self.broken {
            *self.state.borrow_mut() = "failed".into();
            return Ok(());
        }
        *self.state.borrow_mut() = "active".into();
        let (run, took) = (self.run.clone(), self.took.clone());
        std::thread::spawn(move || {
            let mut fifo = fs::File::open(run.join(SECRETS)).unwrap();
            let mut got = Vec::new();
            fifo.read_to_end(&mut got).unwrap();
            *took.lock().unwrap() = got;
            fs::write(run.join(CONTROL), "").unwrap();
        });
        Ok(())
    }
    fn stop(&self, _: &str) -> Result<()> {
        *self.state.borrow_mut() = "inactive".into();
        Ok(())
    }
    fn stop_lock(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn fifo(&self, path: &Path) -> Result<()> {
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "600"])
            .arg(path)
            .status()?;
        assert!(made.success());
        Ok(())
    }
}

const ID: &str = "0123456789abcdef";

fn world() -> (tempfile::TempDir, Places, FakeUnits) {
    let dir = tempfile::tempdir().unwrap();
    let places = Places {
        data: dir.path().join("data"),
        runs: dir.path().join("runs"),
    };
    let units = FakeUnits {
        state: RefCell::new("inactive".into()),
        run: places.run(ID),
        ..FakeUnits::default()
    };
    (dir, places, units)
}

fn image(places: &Places) {
    let folder = places.data.join("images/img1");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("rootfs.raw"), vec![7u8; 4096]).unwrap();
}

#[test]
fn the_secrets_reach_the_machine_only_through_the_pipe_and_leave_no_file() {
    let (dir, places, units) = world();
    image(&places);
    disk(&places, ID, "img1", 1, &PlainCrypt).unwrap();
    let mut input: &[u8] = b"{\"name\":\"m\"}\n{\"password\":\"s3cret\"}";
    start(&places, ID, &units, &PlainCrypt, &mut input).unwrap();
    assert_eq!(*units.took.lock().unwrap(), b"{\"password\":\"s3cret\"}");
    let run = places.run(ID);
    assert_eq!(fs::read_to_string(run.join(SPEC)).unwrap(), "{\"name\":\"m\"}");
    assert!(!run.join(SECRETS).exists(), "the pipe is gone once handed over");
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&run.join(SPEC)), 0o600);
    assert_eq!(mode(&run), 0o700);
    let found = walk(dir.path());
    assert!(
        found
            .iter()
            .all(|f| !fs::read(f).unwrap_or_default().windows(6).any(|w| w == b"s3cret")),
        "no file holds the secret"
    );
    let err = start(&places, ID, &units, &PlainCrypt, &mut &b"{}\n"[..]).unwrap_err();
    assert!(err.to_string().contains("already running"), "{err}");
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            all.extend(walk(&p));
        } else if p.is_file() {
            all.push(p);
        }
    }
    all
}

#[test]
fn a_machine_that_fails_to_start_says_so_and_takes_nothing() {
    let (_d, places, mut units) = world();
    units.broken = true;
    image(&places);
    disk(&places, ID, "img1", 1, &PlainCrypt).unwrap();
    let err = start(&places, ID, &units, &PlainCrypt, &mut &b"{}\n{\"k\":1}"[..]).unwrap_err();
    assert!(err.to_string().contains("did not take its secrets"), "{err}");
    assert!(!places.run(ID).join(SECRETS).exists());
    assert_eq!(*units.state.borrow(), "inactive", "not left half started");
}

#[test]
fn a_disk_is_made_from_the_image_once_and_only_grows() {
    let (_d, places, units) = world();
    assert!(
        disk(&places, ID, "img1", 1, &PlainCrypt).is_err(),
        "no image here yet"
    );
    image(&places);
    let made = disk(&places, ID, "img1", 1, &PlainCrypt).unwrap();
    assert_eq!(fs::metadata(&made).unwrap().len(), 1024 * 1024);
    fs::write(&made, b"mine").unwrap();
    disk(&places, ID, "img1", 2, &PlainCrypt).unwrap();
    let after = fs::read(&made).unwrap();
    assert!(
        after.starts_with(b"mine"),
        "never made again over the machine's own"
    );
    assert_eq!(after.len(), 2 * 1024 * 1024);
    assert!(disk(&places, ID, "../x", 1, &PlainCrypt).is_err());
    forget(&places, ID, &units, &PlainCrypt).unwrap();
    assert!(!places.profile(ID).exists());
}

#[test]
fn only_plain_ids_name_a_machine() {
    assert!(profile_id(ID).is_ok());
    for bad in ["", "a/b", "..", "a b", "x;rm", "-x"] {
        assert!(profile_id(bad).is_err(), "{bad}");
    }
}

#[test]
fn report_emits_valid_boot_id_and_skips_missing_or_malformed() {
    let (dir, places, units) = world();
    let boot_file = dir.path().join("boot_id");
    let uuid = "550e8400-e29b-41d4-a716-446655440000";

    // Missing boot_id file is skipped cleanly.
    let mut out = Vec::new();
    report_with_boot_id(&places, ID, &units, &PlainCrypt, &boot_file, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(!text.contains("boot_id="), "{text}");

    // Valid UUID is trimmed and emitted.
    fs::write(&boot_file, format!("{uuid}\n")).unwrap();
    let mut out = Vec::new();
    report_with_boot_id(&places, ID, &units, &PlainCrypt, &boot_file, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains(&format!("boot_id={uuid}\n")), "{text}");

    // Empty or malformed contents are rejected and omitted.
    let too_long = "a".repeat(65);
    for bad in ["", "  \n", "-leading", "a b", "bad;cmd", &too_long] {
        fs::write(&boot_file, bad).unwrap();
        assert_eq!(crate::system::read_boot_id(&boot_file), None, "{bad:?}");
        let mut out = Vec::new();
        report_with_boot_id(&places, ID, &units, &PlainCrypt, &boot_file, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("boot_id="), "must omit malformed {bad:?}: {text}");
    }
}
