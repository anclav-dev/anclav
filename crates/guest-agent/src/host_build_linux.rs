//! Which commands this machine's Linux can provide (ADR 0030): a missing command
//! a Debian package has is the machine's to install, never asked of the computer.
//!
//! The index comes with the system layer, made when the image is built
//! (`image/builder/linux-commands.sh`) from the archive's Contents files of the
//! image's own apt sources: sorted `<command>\t<package>` lines, one per package
//! with a program by that name on `PATH`, and `<command>\t` for a name Debian
//! has only in another bin folder (an alternative's target, such as `cc`).

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "dispatched from main on Linux; unit-tested on all hosts")
)]

use std::cmp::Ordering;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use crate::rules::SYSTEM_LAYER_DIR;

/// The index's file name in the system layer.
const INDEX_FILE: &str = "linux-commands";

/// The index as the machine sees it.
pub fn index_path() -> PathBuf {
    Path::new(SYSTEM_LAYER_DIR).join(INDEX_FILE)
}

/// What Debian's archive says about a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Debian {
    /// No package has a program by that name.
    Lacks,
    /// These packages have it on `PATH`; none when only an alternative names it.
    Provides(Vec<String>),
}

/// Looks `name` up in `index`. Lines are sorted bytewise, so the scan stops at
/// the first command past `name`.
pub fn lookup(index: &Path, name: &str) -> io::Result<Debian> {
    let mut packages = Vec::new();
    let mut known = false;
    for line in BufReader::new(File::open(index)?).split(b'\n') {
        let line = line?;
        let Some(tab) = line.iter().position(|&b| b == b'\t') else {
            continue;
        };
        match line[..tab].cmp(name.as_bytes()) {
            Ordering::Less => {}
            Ordering::Greater => break,
            Ordering::Equal => {
                known = true;
                let package = &line[tab + 1..];
                if is_package_name(package) {
                    packages.push(String::from_utf8_lossy(package).into_owned());
                }
            }
        }
    }
    Ok(if known {
        Debian::Provides(packages)
    } else {
        Debian::Lacks
    })
}

/// What the shell prints for a command Debian has: the packages to install it
/// from, in the words of Debian's command-not-found; a plain «not found» when
/// only an alternative names it.
pub fn write_not_found(out: &mut impl Write, name: &str, packages: &[String]) {
    if packages.is_empty() {
        let _ = writeln!(out, "{name}: command not found");
    } else {
        let _ = writeln!(out, "Command '{name}' not found, but can be installed with:");
        for package in packages {
            let _ = writeln!(out, "sudo apt install {package}");
        }
    }
    let _ = out.flush();
}

/// A Debian package name (`[a-z0-9][a-z0-9.+-]*`), safe to print.
fn is_package_name(name: &[u8]) -> bool {
    name.first()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && name
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-'))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use super::*;

    const INDEX: &str =
        "bash\tbash\ncc\t\nmake\tmake\nmake\tmake-guile\nmake-dfsg\tx\npip3\tpython3-pip\nz\tBAD;rm\n";

    fn index() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(INDEX_FILE);
        std::fs::write(&path, INDEX).unwrap();
        (dir, path)
    }

    #[test]
    fn a_name_reads_as_the_packages_that_have_it() {
        let (_dir, path) = index();
        let provides = |list: &[&str]| Debian::Provides(list.iter().map(|s| (*s).to_owned()).collect());
        assert_eq!(lookup(&path, "make").unwrap(), provides(&["make", "make-guile"]));
        assert_eq!(lookup(&path, "pip3").unwrap(), provides(&["python3-pip"]));
        assert_eq!(
            lookup(&path, "cc").unwrap(),
            provides(&[]),
            "an alternative's name"
        );
        assert_eq!(
            lookup(&path, "z").unwrap(),
            provides(&[]),
            "never print what is not a package"
        );
        for absent in ["mak", "xcrun", "makefile", "a", "zz"] {
            assert_eq!(lookup(&path, absent).unwrap(), Debian::Lacks, "{absent}");
        }
        assert!(lookup(&path.with_file_name("none"), "make").is_err());
    }

    #[test]
    fn the_shell_says_what_debian_says() {
        let mut out = Vec::new();
        write_not_found(&mut out, "make", &["make".into(), "make-guile".into()]);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "Command 'make' not found, but can be installed with:\n\
             sudo apt install make\nsudo apt install make-guile\n"
        );
        let mut out = Vec::new();
        write_not_found(&mut out, "cc", &[]);
        assert_eq!(String::from_utf8(out).unwrap(), "cc: command not found\n");
    }
}
