use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::Duration;

use super::*;
use crate::machine::{CONTROL, DISK, SECRETS, disk, forget, report, start, stop};
use crate::system::{UNMOUNT_ATTEMPTS, init_command_args, mount_command_args, unmount_with_retry};

const ID: &str = "p1";
const KEY: &[u8] = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[derive(Default)]
struct FakeCrypt {
    /// Cipher directories initialized with their expected passphrase.
    passphrases: RefCell<HashMap<PathBuf, Vec<u8>>>,
    /// Currently mounted mountpoints.
    mounted: RefCell<HashSet<PathBuf>>,
    /// Simulate init failure before writing gocryptfs.conf.
    fail_init: bool,
}

impl Crypt for FakeCrypt {
    fn init(&self, cipher_dir: &Path, passphrase: &[u8]) -> Result<()> {
        if self.fail_init {
            bail!("simulated gocryptfs -init failure");
        }
        fs::write(cipher_dir.join(GOCRYPTFS_CONF), "{}")?;
        self.passphrases
            .borrow_mut()
            .insert(cipher_dir.to_path_buf(), passphrase.to_vec());
        Ok(())
    }

    fn mount(&self, cipher_dir: &Path, mountpoint: &Path, passphrase: &[u8]) -> Result<()> {
        let expected = self
            .passphrases
            .borrow()
            .get(cipher_dir)
            .cloned()
            .context("uninitialized cipher dir")?;
        if expected != passphrase {
            bail!("wrong password");
        }
        self.mounted.borrow_mut().insert(mountpoint.to_path_buf());
        Ok(())
    }

    fn unmount(&self, mountpoint: &Path) -> Result<()> {
        if !self.mounted.borrow_mut().remove(mountpoint) {
            bail!("not mounted");
        }
        Ok(())
    }

    fn is_mounted(&self, mountpoint: &Path) -> Result<bool> {
        Ok(self.mounted.borrow().contains(mountpoint))
    }
}

struct FakeUnits {
    state: RefCell<String>,
    run: PathBuf,
    stop_locks: RefCell<Vec<String>>,
    on_stop_lock: Option<Box<dyn Fn()>>,
}

impl Units for FakeUnits {
    fn state(&self, _: &str) -> Result<String> {
        Ok(self.state.borrow().clone())
    }
    fn start(&self, _: &str) -> Result<()> {
        *self.state.borrow_mut() = "active".into();
        let run = self.run.clone();
        std::thread::spawn(move || {
            let mut fifo = fs::File::open(run.join(SECRETS)).unwrap();
            let mut sink = Vec::new();
            let _ = fifo.read_to_end(&mut sink);
            fs::write(run.join(CONTROL), "").unwrap();
        });
        Ok(())
    }
    fn stop(&self, _: &str) -> Result<()> {
        *self.state.borrow_mut() = "inactive".into();
        Ok(())
    }
    fn stop_lock(&self, id: &str) -> Result<()> {
        self.stop_locks.borrow_mut().push(id.to_owned());
        if let Some(hook) = &self.on_stop_lock {
            hook();
        }
        Ok(())
    }
    fn fifo(&self, path: &Path) -> Result<()> {
        let made = Command::new("mkfifo").args(["-m", "600"]).arg(path).status()?;
        assert!(made.success());
        Ok(())
    }
}

fn world() -> (tempfile::TempDir, Places, FakeUnits, FakeCrypt) {
    let dir = tempfile::tempdir().unwrap();
    let places = Places {
        data: dir.path().join("data"),
        runs: dir.path().join("runs"),
    };
    let units = FakeUnits {
        state: RefCell::new("inactive".into()),
        run: places.run(ID),
        stop_locks: RefCell::new(Vec::new()),
        on_stop_lock: None,
    };
    (dir, places, units, FakeCrypt::default())
}

fn add_image(places: &Places) {
    let folder = places.data.join("images/img1");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("rootfs.raw"), vec![1u8; 4096]).unwrap();
}

fn report_text(places: &Places, units: &FakeUnits, crypt: &FakeCrypt) -> String {
    let mut out = Vec::new();
    report(places, ID, units, crypt, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn init_unlock_disk_start_and_stop_locks_container_cleanly() {
    let (_dir, places, units, crypt) = world();
    add_image(&places);
    assert!(report_text(&places, &units, &crypt).contains("crypt=plain\n"));

    init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&cipher_dir(&places, ID)), 0o700);
    assert_eq!(mode(&places.profile(ID)), 0o700);
    assert_eq!(state(&places, ID, &crypt).unwrap(), CryptState::Locked);
    assert!(report_text(&places, &units, &crypt).contains("crypt=locked\n"));

    // Locked container refuses both disk creation and machine start.
    assert!(disk(&places, ID, "img1", 1, &crypt).is_err());
    assert!(start(&places, ID, &units, &crypt, &mut &b"{}\n{}"[..]).is_err());

    // Wrong passphrase fails unlock; right passphrase unlocks idempotently.
    assert!(unlock(&places, ID, &units, &crypt, &mut &b"wrong-passphrase"[..]).is_err());
    unlock(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    unlock(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    assert_eq!(state(&places, ID, &crypt).unwrap(), CryptState::Unlocked);
    assert!(report_text(&places, &units, &crypt).contains("crypt=unlocked\n"));

    disk(&places, ID, "img1", 1, &crypt).unwrap();
    assert!(places.profile(ID).join(DISK).is_file());
    start(&places, ID, &units, &crypt, &mut &b"{}\n{}"[..]).unwrap();
    // Lock refuses while the machine runs.
    assert!(lock(&places, ID, &units, &crypt).is_err());

    // Stopping the unit unmounts and locks the container at rest.
    stop(&places, ID, &units, &crypt).unwrap();
    assert_eq!(state(&places, ID, &crypt).unwrap(), CryptState::Locked);
    // Repeated lock is idempotent.
    lock(&places, ID, &units, &crypt).unwrap();
}

#[test]
fn forget_refuses_while_mounted_and_removes_both_dirs_when_locked() {
    let (_dir, places, units, crypt) = world();
    init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    unlock(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    let marker = places.profile(ID).join("keep");
    fs::write(&marker, b"data").unwrap();

    let err = forget(&places, ID, &units, &crypt).unwrap_err();
    assert!(err.to_string().contains("mounted"), "{err}");
    assert!(marker.is_file(), "must never remove_dir_all a mounted FUSE dir");

    lock(&places, ID, &units, &crypt).unwrap();
    // Simulate real FUSE unmount hiding plaintext files inside the mountpoint.
    fs::remove_file(&marker).unwrap();
    forget(&places, ID, &units, &crypt).unwrap();
    assert!(!places.profile(ID).exists());
    assert!(!cipher_dir(&places, ID).exists());
}

#[test]
fn never_silently_initializes_or_overwrites_plain_profile() {
    let (_dir, places, units, mut crypt) = world();
    // Unlock must never silently initialize a missing container.
    let err = unlock(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap_err();
    assert!(err.to_string().contains("no encrypted container"), "{err}");
    assert!(!cipher_dir(&places, ID).exists());

    // Init refuses when plain profile folder already has files.
    fs::create_dir_all(places.profile(ID)).unwrap();
    fs::write(places.profile(ID).join(DISK), b"plain").unwrap();
    let err = init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap_err();
    assert!(err.to_string().contains("unencrypted files"), "{err}");
    assert!(!cipher_dir(&places, ID).exists());

    // Failed init cleans up empty .crypt so a retry can proceed.
    fs::remove_file(places.profile(ID).join(DISK)).unwrap();
    crypt.fail_init = true;
    assert!(init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).is_err());
    assert!(!cipher_dir(&places, ID).exists());

    // Re-init on an existing container is refused.
    crypt.fail_init = false;
    init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    assert!(init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).is_err());
}

#[test]
fn passphrase_validation_strips_single_newline_and_rejects_bad_input() {
    let mut with_nl: &[u8] = b"secret-key\r\n";
    assert_eq!(&*read_passphrase(&mut with_nl).unwrap(), b"secret-key");
    for bad in [&b""[..], &b"\n"[..], &b"a\nb"[..], &b"a\0b"[..]] {
        let mut cursor = bad;
        assert!(read_passphrase(&mut cursor).is_err(), "{bad:?}");
    }
    let huge = vec![b'a'; MAX_PASSPHRASE_BYTES + 1];
    assert!(read_passphrase(&mut &huge[..]).is_err());
}

#[test]
fn proc_mounts_parser_matches_exact_paths_and_octal_escapes() {
    let mounts = "\
/srv/data/profiles/p1.crypt /srv/data/profiles/p1 fuse.gocryptfs rw,nosuid 0 0\n\
/srv/data/profiles/p10.crypt /srv/data/profiles/p10 fuse.gocryptfs rw 0 0\n\
/srv/my\\040dir/p2.crypt /srv/my\\040dir/p2\\011tab\\134bs fuse.gocryptfs rw 0 0\n\
/srv/nl /srv/line\\012break fuse.gocryptfs rw 0 0\n\
malformed_only_one_field\n\
\n\
/dev/sda1 /srv/bad\\999\\400\\ ext4 rw 0 0\n";

    assert!(proc_mounts_has(mounts, Path::new("/srv/data/profiles/p1")));
    assert!(proc_mounts_has(mounts, Path::new("/srv/data/profiles/p1/")));
    assert!(!proc_mounts_has(mounts, Path::new("/srv/data/profiles/p")));
    assert!(!proc_mounts_has(mounts, Path::new("/srv/data/profiles/p1/sub")));
    assert!(!proc_mounts_has(mounts, Path::new("/srv/data/profiles/p1.crypt")));
    assert!(proc_mounts_has(mounts, Path::new("/srv/my dir/p2\ttab\\bs")));
    assert!(proc_mounts_has(mounts, Path::new("/srv/line\nbreak")));
    // Malformed octal sequences are preserved literally without panicking.
    assert!(proc_mounts_has(mounts, Path::new("/srv/bad\\999\\400\\")));
    assert!(!proc_mounts_has(mounts, Path::new("")));
}

#[test]
fn symlinks_at_cipher_or_mountpoint_are_rejected_and_non_empty_forget_refuses() {
    use std::os::unix::fs::symlink;

    let (dir, places, units, crypt) = world();
    let profiles = places.data.join("profiles");
    fs::create_dir_all(&profiles).unwrap();
    let decoy = dir.path().join("decoy");
    fs::create_dir_all(&decoy).unwrap();

    // Dangling and valid symlinks at .crypt are refused everywhere.
    symlink(dir.path().join("missing"), cipher_dir(&places, ID)).unwrap();
    assert!(init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).is_err());
    assert!(state(&places, ID, &crypt).is_err());
    fs::remove_file(cipher_dir(&places, ID)).unwrap();

    symlink(&decoy, cipher_dir(&places, ID)).unwrap();
    assert!(unlock(&places, ID, &units, &crypt, &mut &KEY[..]).is_err());
    fs::remove_file(cipher_dir(&places, ID)).unwrap();

    // Symlink at mountpoint is refused by init, state, unlock, and lock.
    symlink(&decoy, places.profile(ID)).unwrap();
    assert!(init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).is_err());
    assert!(state(&places, ID, &crypt).is_err());
    fs::remove_file(places.profile(ID)).unwrap();

    // Even if is_mounted returns false, forget uses non-recursive remove_dir on
    // the mountpoint when .crypt exists so non-empty dirs are never walked.
    init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    let stray = places.profile(ID).join("keep");
    fs::write(&stray, b"important").unwrap();
    assert!(forget(&places, ID, &units, &crypt).is_err());
    assert!(stray.is_file(), "non-empty mountpoint untouched");
    assert!(cipher_dir(&places, ID).is_dir(), "ciphertext untouched");
}

#[test]
fn mount_runs_in_systemd_user_scope_and_unmount_retries_ebusy() {
    let cipher = Path::new("/srv/data/profiles/p1.crypt");
    let plain = Path::new("/srv/data/profiles/p1");
    let (init_prog, init_args) = init_command_args(cipher);
    assert_eq!(init_prog, "gocryptfs");
    assert_eq!(init_args, ["-init", "-q", "--", "/srv/data/profiles/p1.crypt"]);

    let (mount_prog, mount_args) = mount_command_args(cipher, plain);
    assert_eq!(mount_prog, "systemd-run");
    assert_eq!(
        mount_args,
        [
            "--user",
            "--scope",
            "--quiet",
            "--",
            "gocryptfs",
            "-q",
            "--",
            "/srv/data/profiles/p1.crypt",
            "/srv/data/profiles/p1",
        ]
    );

    // Succeeds on 3rd attempt after 2 transient EBUSY failures.
    let mut tries = 0usize;
    unmount_with_retry(
        || {
            tries += 1;
            if tries < 3 {
                bail!("Device or resource busy");
            }
            Ok(())
        },
        || Ok(true),
        Duration::ZERO,
    )
    .unwrap();
    assert_eq!(tries, 3);

    // Stops early if another caller already unmounted it.
    let mut tries = 0usize;
    unmount_with_retry(
        || {
            tries += 1;
            bail!("not mounted")
        },
        || Ok(false),
        Duration::ZERO,
    )
    .unwrap();
    assert_eq!(tries, 1);

    // Fails after UNMOUNT_ATTEMPTS if mountpoint stays busy.
    let mut tries = 0usize;
    assert!(
        unmount_with_retry(
            || {
                tries += 1;
                bail!("busy")
            },
            || Ok(true),
            Duration::ZERO,
        )
        .is_err()
    );
    assert_eq!(tries, UNMOUNT_ATTEMPTS);
}

#[test]
fn lock_strictly_refuses_active_states_and_unlock_stops_in_flight_lock_first() {
    use std::rc::Rc;

    let (_dir, places, mut units, crypt) = world();
    init_crypt(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    unlock(&places, ID, &units, &crypt, &mut &KEY[..]).unwrap();
    assert_eq!(*units.stop_locks.borrow(), vec![ID.to_owned()]);

    for busy in ["active", "activating", "deactivating", "reloading"] {
        *units.state.borrow_mut() = busy.into();
        assert!(lock(&places, ID, &units, &crypt).is_err(), "{busy}");
    }
    assert_eq!(state(&places, ID, &crypt).unwrap(), CryptState::Unlocked);

    // Failed or inactive unit allows locking cleanly.
    *units.state.borrow_mut() = "failed".into();
    lock(&places, ID, &units, &crypt).unwrap();
    assert_eq!(state(&places, ID, &crypt).unwrap(), CryptState::Locked);

    // Simulate an in-flight `anclav-lock@<id>.service` that finishes unmounting
    // while `unlock` awaits `stop_lock`: unlock must wait first, then re-mount.
    let crypt = Rc::new(crypt);
    crypt.mounted.borrow_mut().insert(places.profile(ID));
    let crypt_for_hook = crypt.clone();
    let plain_path = places.profile(ID);
    units.on_stop_lock = Some(Box::new(move || {
        crypt_for_hook.mounted.borrow_mut().remove(&plain_path);
    }));
    unlock(&places, ID, &units, crypt.as_ref(), &mut &KEY[..]).unwrap();
    assert_eq!(state(&places, ID, crypt.as_ref()).unwrap(), CryptState::Unlocked);
}
