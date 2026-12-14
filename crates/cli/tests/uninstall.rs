//! `anclav uninstall` on a made-up home with the test build's file vault: it
//! never reaches the person's Keychain, data directory or `~/.ssh`.
#![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anclav_ssh::{HostEntries, IncludeLine};

const PERSONS_SSH: &str = "Host mine\n  HostName example.com\n";

struct Computer {
    _dir: tempfile::TempDir,
    home: PathBuf,
    data: Option<PathBuf>,
}

impl Computer {
    /// A home of its own; the data directory the platform's (`data` none) or
    /// another one.
    fn new(own_data: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let data = own_data.then(|| dir.path().join("data"));
        Self {
            _dir: dir,
            home,
            data,
        }
    }

    fn data_dir(&self) -> PathBuf {
        self.data.clone().unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                self.home.join("Library/Application Support/Anclav")
            } else {
                self.home.join(".local/share/anclav")
            }
        })
    }

    fn run(&self, args: &[&str], input: &str) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_anclav"));
        cmd.args(args)
            .env("HOME", &self.home)
            .env("ANCLAV_VAULT", "file")
            .env_remove("ANCLAV_HOME")
            .env_remove("XDG_DATA_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(d) = &self.data {
            cmd.env("ANCLAV_HOME", d);
        }
        let mut child = cmd.spawn().unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }

    fn ok(&self, args: &[&str], input: &str) -> String {
        let out = self.run(args, input);
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{args:?}: {text}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        text
    }

    /// A profile with a proxy's password in the vault, the ssh line, the
    /// app's places and things of the person's beside them.
    fn installed(&self) {
        // The file vault, never the Keychain, before any secret is written.
        let out = self.run(&["list"], "");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("ANCLAV_VAULT=file"),
            "a build that honours the file vault"
        );
        self.ok(&["new", "Un Test"], "");
        self.ok(&["set", "un-test", "--exit", "socks5://u@127.0.0.1:1080"], "pw\n");
        let ssh = self.home.join(".ssh/config");
        fs::create_dir_all(ssh.parent().unwrap()).unwrap();
        fs::write(&ssh, PERSONS_SSH).unwrap();
        let entries = HostEntries {
            path: self.data_dir().join("ssh_config"),
        };
        fs::write(&entries.path, "# entries\n").unwrap();
        IncludeLine::new(ssh, &entries).unwrap().install().unwrap();
        for p in [
            "Library/Caches/app.anclav.desktop/c",
            "Library/WebKit/anclav-desktop/w",
            "Library/Caches/someone-else/c",
        ] {
            fs::create_dir_all(self.home.join(p)).unwrap();
        }
        fs::write(self.data_dir().join("notes.txt"), "mine").unwrap();
    }
}

fn exists(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

#[test]
fn everything_anclav_wrote_is_listed_then_removed_and_nothing_else() {
    let h = Computer::new(false);
    h.installed();
    let data = h.data_dir();

    let listed = h.ok(&["uninstall"], "no\n");
    assert!(!listed.contains("running machines"), "none runs: {listed}");
    for part in [
        "profiles",
        "Keychain items",
        "anclav.exit",
        "app.anclav.desktop",
        "anclav-desktop",
        ".ssh/config",
        "kept (not anclav's)",
        "drag anclav.app to the Trash",
        "nothing removed",
    ] {
        assert!(listed.contains(part), "{part}: {listed}");
    }
    assert!(!listed.contains("someone-else"), "{listed}");
    assert!(exists(&data.join("profiles")), "nothing removed without the word");

    let removed = h.ok(&["uninstall"], "remove\n");
    assert!(!removed.contains("NOT removed"), "{removed}");
    let left: Vec<_> = fs::read_dir(&data)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left, ["notes.txt"], "only the person's file stays");
    let lib = h.home.join("Library");
    assert!(!exists(&lib.join("Caches/app.anclav.desktop")) && !exists(&lib.join("WebKit/anclav-desktop")));
    assert!(exists(&lib.join("Caches/someone-else")));
    assert_eq!(
        fs::read_to_string(h.home.join(".ssh/config")).unwrap(),
        PERSONS_SSH
    );
    let again = h.ok(&["uninstall", "--yes"], "");
    assert!(again.contains("nothing of anclav's"), "{again}");
}

#[test]
fn another_data_directory_leaves_the_apps_places_alone() {
    let h = Computer::new(true);
    h.installed();
    // The person's file there makes it a shared folder: `--yes` alone is refused.
    let refused = h.run(&["uninstall", "--yes"], "");
    assert!(!refused.status.success());
    assert!(exists(&h.data_dir().join("profiles")), "nothing removed");
    let removed = h.ok(&["uninstall", "--yes", "--shared-folder"], "");
    assert!(!removed.contains("app.anclav.desktop"), "{removed}");
    assert!(exists(&h.home.join("Library/Caches/app.anclav.desktop")));
    assert_eq!(
        fs::read_dir(h.data_dir()).unwrap().count(),
        1,
        "the person's file"
    );
}

#[test]
fn a_folder_that_is_not_anclavs_is_refused() {
    let h = Computer::new(true);
    let data = h.data_dir();
    fs::create_dir_all(data.join("images")).unwrap();
    let out = h.run(&["uninstall", "--yes"], "");
    assert!(!out.status.success());
    assert!(exists(&data.join("images")), "untouched");
}

#[test]
fn a_copied_data_directory_keeps_the_secret_items_it_shares() {
    let original = Computer::new(true);
    original.installed();
    let copy = original.data_dir().with_file_name("copy");
    let copied = Command::new("cp")
        .arg("-R")
        .arg(original.data_dir())
        .arg(&copy)
        .status()
        .unwrap();
    assert!(copied.success());
    let h = Computer {
        _dir: tempfile::tempdir().unwrap(),
        home: original.home.clone(),
        data: Some(copy.clone()),
    };
    let out = h.ok(&["uninstall", "--yes", "--shared-folder"], "");
    assert!(out.contains("kept: shared with"), "{out}");
    assert!(out.contains("anclav doctor --new-scope"), "{out}");
    assert!(!out.contains("removed Keychain item"), "{out}");
    assert!(!exists(&copy.join("profiles")), "the copy's own files go");
    let vault = original.data_dir().join("vault");
    assert_eq!(
        fs::read_dir(vault).unwrap().count(),
        1,
        "the original's secrets stay"
    );
}

#[test]
fn an_empty_home_never_names_folders_where_it_runs() {
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path().join("Library/Application Support/Anclav");
    fs::create_dir_all(here.join("profiles")).unwrap();
    fs::write(here.join("vault-scope"), "0000000000000000").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_anclav"))
        .args(["uninstall", "--yes"])
        .current_dir(dir.path())
        .env("HOME", "")
        .env("ANCLAV_VAULT", "file")
        .env_remove("ANCLAV_HOME")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(exists(&here.join("profiles")), "untouched");
}
