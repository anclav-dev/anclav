//! The remote parts that came with the app (ADR 0019, Phase 2): a folder with
//! one tarball per architecture and [`MANIFEST`], which `cargo xtask
//! remote-part` writes. Each tarball is checked against the manifest here
//! before it goes anywhere, and the server checks it again after the upload.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use anclav_app::{AdapterError, LocalPart, ServerParts};
use anclav_domain::{Arch, PartVersion, Sha256Hex};
use serde::Deserialize;

/// The manifest's name in the parts' folder.
pub const MANIFEST: &str = "parts.json";

#[derive(Debug, Deserialize)]
struct Manifest {
    parts: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    arch: Arch,
    version: PartVersion,
    /// The tarball's file name in the folder.
    file: String,
    sha256: Sha256Hex,
}

/// The parts in `dir`; none at all when `dir` is `None` (a build without them).
#[derive(Debug, Clone)]
pub struct LocalParts {
    dir: Option<PathBuf>,
}

impl LocalParts {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }
}

fn sha256_of(path: &std::path::Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    Ok(anclav_domain::hex_encode(ctx.finish().as_ref()))
}

impl LocalParts {
    /// The manifest's entry for `arch`; `None` without parts or one for it.
    fn entry(&self, arch: Arch) -> Result<Option<Entry>, AdapterError> {
        let Some(dir) = &self.dir else {
            return Ok(None);
        };
        let manifest = match std::fs::read(dir.join(MANIFEST)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let manifest: Manifest = serde_json::from_slice(&manifest)?;
        Ok(manifest.parts.into_iter().find(|p| p.arch == arch))
    }
    /// Carried part version and tarball byte size for `arch` without hashing the tarball.
    pub fn version_and_size(&self, arch: Arch) -> Result<Option<(PartVersion, Option<u64>)>, AdapterError> {
        let (Some(dir), Some(entry)) = (&self.dir, self.entry(arch)?) else {
            return Ok(None);
        };
        let plain_name = !entry.file.starts_with('.')
            && entry
                .file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'));
        let size = plain_name
            .then(|| std::fs::metadata(dir.join(&entry.file)).ok().map(|m| m.len()))
            .flatten();
        Ok(Some((entry.version, size)))
    }
}

impl ServerParts for LocalParts {
    fn version(&self, arch: Arch) -> Result<Option<PartVersion>, AdapterError> {
        Ok(self.entry(arch)?.map(|e| e.version))
    }

    fn part(&self, arch: Arch) -> Result<Option<LocalPart>, AdapterError> {
        let (Some(dir), Some(entry)) = (&self.dir, self.entry(arch)?) else {
            return Ok(None);
        };
        let plain_name = !entry.file.starts_with('.')
            && entry
                .file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'));
        if !plain_name {
            return Err(format!("{MANIFEST}: not a plain file name: {:?}", entry.file).into());
        }
        let path = dir.join(&entry.file);
        if sha256_of(&path)? != entry.sha256.as_str() {
            return Err(format!("{}: differs from its sha256 in {MANIFEST}", entry.file).into());
        }
        let size = std::fs::metadata(&path)?.len();
        Ok(Some(LocalPart {
            version: entry.version,
            path,
            sha256: entry.sha256,
            size,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tarball: &[u8], sha: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("p-arm64.tar.gz"), tarball).unwrap();
        let manifest = format!(
            r#"{{"parts":[{{"arch":"arm64","version":"0.1.0+abc","file":"p-arm64.tar.gz","sha256":"{sha}"}}]}}"#
        );
        std::fs::write(dir.path().join(MANIFEST), manifest).unwrap();
        dir
    }

    /// sha256("abc").
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn a_part_is_offered_only_for_its_architecture_and_as_the_manifest_says() {
        let dir = folder(b"abc", ABC);
        let parts = LocalParts::new(Some(dir.path().to_owned()));
        let part = parts.part(Arch::Arm64).unwrap().unwrap();
        assert_eq!(part.version.as_str(), "0.1.0+abc");
        assert_eq!(parts.version(Arch::Arm64).unwrap(), Some(part.version.clone()));
        assert_eq!(part.size, 3);
        assert!(parts.part(Arch::X86_64).unwrap().is_none());
        assert!(LocalParts::new(None).part(Arch::Arm64).unwrap().is_none());
        let empty = tempfile::tempdir().unwrap();
        assert!(
            LocalParts::new(Some(empty.path().to_owned()))
                .part(Arch::Arm64)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_tarball_that_differs_from_its_manifest_is_refused_here() {
        let dir = folder(b"abd", ABC);
        let parts = LocalParts::new(Some(dir.path().to_owned()));
        let refused = parts.part(Arch::Arm64).unwrap_err();
        assert!(refused.to_string().contains("differs"), "{refused}");
    }
}
