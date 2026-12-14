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

/// (label, value): who and where the host is, and the project's own name
/// (ENGINEERING.md, «Privacy»). Labels are printed, values never.
fn host_markers(kind: Markers) -> Vec<(&'static str, String)> {
    // Any macOS home path only in our own files: Debian packages carry their
    // builders' paths (one has /Users/<someone>/...).
    let mut m = Vec::new();
    if kind != Markers::WholeImage {
        m.push(("a macOS home path", "/Users/".to_owned()));
    }
    if let Ok(v) = std::env::var("HOME") {
        m.push(("the host home", v));
    }
    if let Ok(v) = std::env::var("USER")
        && v.len() >= 4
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
        if h.len() >= 3 {
            m.push(("the host name", h));
        }
    }
    m
}

/// Streams each file in chunks (images are gigabytes, mostly zeros) and reports which
/// host markers occur.
pub fn scan_for_host_values(files: &[PathBuf], kind: Markers) -> Result<Vec<String>> {
    use std::io::Read;
    const CHUNK: usize = 8 << 20;
    let markers = host_markers(kind);
    let overlap = markers.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
    let mut problems = Vec::new();
    for f in files {
        let mut file = fs::File::open(f).with_context(|| format!("open {}", f.display()))?;
        let mut buf = vec![0u8; CHUNK + overlap];
        let mut carry = 0;
        let mut found = vec![false; markers.len()];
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
