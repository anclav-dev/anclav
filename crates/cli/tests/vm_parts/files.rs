//! The machine's files in a real machine (part of the `vm` test binary, ADR
//! 0017): the home listed, a file of several chunks put in and taken back
//! byte for byte (private and quarantined here), renamed and removed; a folder
//! taken out as a tar; names with a newline, U+202E or `../` handled as data.

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use super::{Anclav, one_vm};

const ID: &str = "files-test";
/// A name that would turn around and break lines where shown as it is.
const EVIL: &str = "evil\n\u{202e}gpj.exe";

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn files_go_in_and_out_whole_and_odd_names_stay_data() {
    let _one = one_vm();
    let e = Anclav::new("Files Test", ID, &[]);
    e.ok(&["start", ID]);
    let home = e.ok(&["ssh", ID, "printf %s \"$HOME\""]);
    let host = tempfile::tempdir().unwrap();

    // Three chunks and a bit, every byte value.
    let bytes: Vec<u8> = (0..(3 << 20) + 123)
        .map(|i| u8::try_from(i % 256).unwrap())
        .collect();
    let src = host.path().join("data.bin");
    std::fs::write(&src, &bytes).unwrap();
    e.ok(&["files", "put", ID, src.to_str().unwrap(), &home]);
    assert!(e.ok(&["files", "ls", ID]).contains("data.bin"));
    let refused = e.run(&["files", "put", ID, src.to_str().unwrap(), &home]);
    assert!(
        !refused.status.success(),
        "an existing name stays without --overwrite"
    );
    e.ok(&["files", "put", ID, src.to_str().unwrap(), &home, "--overwrite"]);

    let back = host.path().join("back.bin");
    e.ok(&[
        "files",
        "get",
        ID,
        &format!("{home}/data.bin"),
        back.to_str().unwrap(),
    ]);
    assert!(std::fs::read(&back).unwrap() == bytes, "the same bytes");
    let mode = std::fs::metadata(&back).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let quarantine = Command::new("xattr")
        .args(["-p", "com.apple.quarantine"])
        .arg(&back)
        .output()
        .unwrap();
    assert!(quarantine.stdout.starts_with(b"0081;"), "marked as downloaded");

    e.ok(&["files", "mv", ID, &format!("{home}/data.bin"), "renamed.bin"]);
    let listed = e.ok(&["files", "ls", ID, &home]);
    assert!(
        listed.contains("renamed.bin") && !listed.contains("data.bin"),
        "{listed}"
    );
    e.ok(&["files", "rm", ID, &format!("{home}/renamed.bin")]);
    assert!(!e.ok(&["files", "ls", ID]).contains("renamed.bin"));

    // A folder comes out as a tar of it.
    e.ok(&["files", "mkdir", ID, &format!("{home}/box")]);
    e.ok(&["files", "put", ID, src.to_str().unwrap(), &format!("{home}/box")]);
    let tar = host.path().join("box.tar");
    e.ok(&["files", "get", ID, &format!("{home}/box"), tar.to_str().unwrap()]);
    let listed = Command::new("tar").arg("-tf").arg(&tar).output().unwrap();
    assert!(String::from_utf8_lossy(&listed.stdout).contains("box/data.bin"));
    e.ok(&["files", "rm", ID, &format!("{home}/box")]);

    // A hostile name made in the machine: shown by its codes, taken out to a
    // place chosen here, renamed and removed by its exact name.
    e.ok(&[
        "ssh",
        ID,
        "printf hostile > \"$HOME/$(printf 'evil\\n\\342\\200\\256gpj.exe')\"",
    ]);
    let listed = e.ok(&["files", "ls", ID]);
    assert!(listed.contains("evil\\u{a}\\u{202e}gpj.exe"), "{listed}");
    assert!(!listed.contains('\u{202e}'), "never raw");
    let got = host.path().join("chosen-here");
    e.ok(&[
        "files",
        "get",
        ID,
        &format!("{home}/{EVIL}"),
        got.to_str().unwrap(),
    ]);
    assert_eq!(std::fs::read(&got).unwrap(), b"hostile");
    assert_eq!(
        std::fs::read_dir(host.path()).unwrap().count(),
        4,
        "nothing else on this side"
    );
    e.ok(&["files", "mv", ID, &format!("{home}/{EVIL}"), "plain"]);
    e.ok(&["files", "rm", ID, &format!("{home}/plain")]);

    // Names that walk are refused before anything is asked.
    for bad in ["../escaped", "a/b", ".."] {
        let out = e.run(&["files", "put", ID, src.to_str().unwrap(), &home, "--name", bad]);
        assert!(!out.status.success(), "{bad:?}");
    }
    let up = e.run(&["files", "put", ID, src.to_str().unwrap(), &format!("{home}/../x")]);
    assert!(!up.status.success(), "a path with `..`");
    let odd = "up\n\u{202e}load";
    e.ok(&["files", "put", ID, src.to_str().unwrap(), &home, "--name", odd]);
    let inside = e.ok(&["ssh", ID, "ls -b \"$HOME\"; ls -b \"$HOME/..\""]);
    assert!(inside.contains("up\\n"), "{inside}");
    assert!(
        !inside.contains("escaped") && !inside.lines().any(|l| l == "x"),
        "{inside}"
    );
    e.ok(&["files", "rm", ID, &format!("{home}/{odd}")]);
    e.ok(&["stop", ID]);
}
