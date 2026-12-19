//! Looking for host values in what goes into the guest (ENGINEERING.md, «Privacy»).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

/// Which host values to look for: everything for files we write ourselves; for a
/// whole image only values no distribution file would contain by chance (Debian's own
/// files mention words like the host name or «enclave»/«anclav» in other senses).
#[derive(Clone, Copy, PartialEq)]
pub enum Markers {
    OurFiles,
    WholeImage,
    /// A server's remote part: our files, which may name the project (its
    /// service and folders on the server do, ADR 0019).
    ServerPart,
}

/// Account names any machine may have (as `scripts/leak_markers.py` lists them).
const GENERIC_USERS: [&str; 5] = ["admin", "root", "build", "user", "runner"];
/// Host names any machine may have (as `scripts/leak_markers.py` lists them; the
/// app itself uses `"workstation"` as the redacted guest/sandbox host name).
const GENERIC_HOSTS: [&str; 2] = ["workstation", "localhost"];

/// (label, value): who and where the host is, and the project's own name
/// (ENGINEERING.md, «Privacy»). Labels are printed, values never.
fn host_markers(kind: Markers) -> Vec<(&'static str, String)> {
    // `/Users/` as such only in our own files: a whole image is checked for homes
    // by name ([`has_mac_home`]), as Debian files say `/Users/` in other senses.
    let mut m = Vec::new();
    if kind != Markers::WholeImage {
        m.push(("a macOS home path", "/Users/".to_owned()));
    }
    if let Ok(v) = std::env::var("HOME") {
        m.push(("the host home", v));
    }
    // An account name every machine has (the Mac mini builds as `admin`) names no
    // one and is a common word in an image; its home still counts.
    if let Ok(v) = std::env::var("USER")
        && v.len() >= 4
        && !GENERIC_USERS.contains(&v.as_str())
    {
        m.push(("the host user", v));
    }
    if kind == Markers::OurFiles {
        m.push(("the project name", "anclav".to_owned()));
        m.push(("the legacy project name", "enclave".to_owned()));
    }
    if kind != Markers::WholeImage
        && let Ok(out) = Command::new("hostname").arg("-s").output()
    {
        let h = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if h.len() >= 3 && !GENERIC_HOSTS.iter().any(|g| h.eq_ignore_ascii_case(g)) {
            m.push(("the host name", h));
        }
    }
    m
}

/// A macOS home's prefix: case as macOS writes it (lower case is a URL's `/users/`).
const MAC_HOMES: &[u8] = b"/Users/";
/// Longest home name looked at after [`MAC_HOMES`].
const HOME_NAME_MAX: usize = 64;
/// Names after `/Users/` that are no one's home: root folders of macOS, which follow
/// "/Users" when string literals are packed together, and the one third-party macOS
/// path a Debian file carries (perl's `Archive::Extract` documentation).
const NOT_HOMES: [&[u8]; 9] = [
    b"private",
    b"Shared",
    b"Library",
    b"System",
    b"Applications",
    b"Volumes",
    b"usr",
    b"var",
    b"kane",
];

/// Whether `window` holds `/Users/<name>` for a `<name>` that is someone's home.
fn has_mac_home(window: &[u8]) -> bool {
    window
        .windows(MAC_HOMES.len())
        .enumerate()
        .filter(|(_, w)| *w == MAC_HOMES)
        .any(|(i, _)| {
            let rest = &window[i + MAC_HOMES.len()..];
            let len = rest
                .iter()
                .take(HOME_NAME_MAX)
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
                .count();
            let name = &rest[..len];
            !name.is_empty() && !name.starts_with(b"-") && !NOT_HOMES.contains(&name)
        })
}

/// Streams each file in chunks (images are gigabytes, mostly zeros) and reports which
/// host markers occur, and (in a whole image, whose own files may say `/Users/` in
/// other senses) any macOS home path.
pub fn scan_for_host_values(files: &[PathBuf], kind: Markers) -> Result<Vec<String>> {
    use std::io::Read;
    const CHUNK: usize = 8 << 20;
    let markers = host_markers(kind);
    let longest = markers.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
    let overlap = longest.max(MAC_HOMES.len() + HOME_NAME_MAX);
    let mut problems = Vec::new();
    for f in files {
        let mut file = fs::File::open(f).with_context(|| format!("open {}", f.display()))?;
        let mut buf = vec![0u8; CHUNK + overlap];
        let mut carry = 0;
        let mut found = vec![false; markers.len()];
        let mut home = false;
        loop {
            let n = file.read(&mut buf[carry..])?;
            if n == 0 {
                break;
            }
            let window = &buf[..carry + n];
            if window.iter().any(|&b| b != 0) {
                for (i, (_, value)) in markers.iter().enumerate() {
                    let needle = value.as_bytes();
                    if !found[i]
                        && window
                            .windows(needle.len())
                            .any(|w| w.eq_ignore_ascii_case(needle))
                    {
                        found[i] = true;
                    }
                }
                home = home || (kind == Markers::WholeImage && has_mac_home(window));
            }
            carry = overlap.min(window.len());
            let start = window.len() - carry;
            buf.copy_within(start..start + carry, 0);
        }
        for (i, (label, _)) in markers.iter().enumerate() {
            if found[i] {
                problems.push(format!("{}: contains {label}", f.display()));
            }
        }
        if home {
            problems.push(format!("{}: contains a macOS home path", f.display()));
        }
    }
    Ok(problems)
}

/// Every file of a directory tree.
pub fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p) } else { out.push(p) }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_path_is_found_but_not_packed_literals_or_known_third_party_paths() {
        assert!(has_mac_home(b"..# /Users/alice/src/x.tgz"));
        assert!(has_mac_home(b"/Users/al"));
        assert!(!has_mac_home(b"file-read*/Users/private/etc/private/var"));
        assert!(!has_mac_home(b"/usr/bin/dscl/Users/-read\0"));
        assert!(!has_mac_home(b"#  '/Users/kane/sources/p4/x.tgz'"));
        assert!(!has_mac_home(b"https://x/users/bob /Users/"));
    }

    #[test]
    fn a_whole_image_with_a_home_path_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let clean = dir.path().join("clean.raw");
        let leaky = dir.path().join("leaky.raw");
        fs::write(&clean, b"\0\0Some Networks /Users/kane/x /users/bob").expect("write");
        let mut bytes = vec![0u8; 9 << 20];
        let at = (8 << 20) - 3;
        bytes[at..at + 11].copy_from_slice(b"/Users/bob/");
        fs::write(&leaky, bytes).expect("write");
        let got = scan_for_host_values(&[clean, leaky.clone()], Markers::WholeImage).expect("scan");
        let home: Vec<_> = got.iter().filter(|p| p.ends_with("a macOS home path")).collect();
        assert_eq!(
            home,
            [&format!("{}: contains a macOS home path", leaky.display())]
        );
    }
}
