//! The release manifest and its signature. The signature is plain Ed25519 over
//! the manifest file's exact bytes: what is checked is what was signed, so no
//! canonical form of the JSON is needed, and the same bytes give the hash a
//! build pins (ADR 0027).

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::digest::{Context, SHA256};
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

use crate::error::ReleaseError;

/// The manifest's own format; another one is refused, not guessed at.
pub const FORMAT: u32 = 1;
pub const RELEASE_FILE: &str = "release.json";
pub const SIGNATURE_FILE: &str = "release.json.sig";
const SEED_BYTES: usize = 32;
const PUBLIC_KEY_BYTES: usize = 32;
/// A file name in a release: as short as the image's own names are.
const NAME_MAX: usize = 64;
/// What `sha256_of_file` reads at a time.
const HASH_CHUNK: usize = 1 << 20;

/// The architectures an image is built for, as Rust names them.
const ARCHES: [&str; 2] = ["aarch64", "x86_64"];

/// One release: the image it is, the guest protocol its agent speaks, the
/// architecture it runs on and its files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub format: u32,
    /// The image's id (`anclav_domain::image_id` of its build time).
    pub image: String,
    pub guest_protocol: u32,
    /// The architecture, signed with the rest. Optional so that releases
    /// published before it was written still verify; one that names it must
    /// name this computer's (`Release::check_arch`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    pub artifacts: Vec<Artifact>,
}

/// One file of the image (base disk, kernel, initrd, a layer, its manifest).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// Its name in the image's folder, as `anclav image-import` takes it.
    pub name: String,
    /// Its own version: the image's today, its own once layers are
    /// published apart (ADR 0018).
    pub version: String,
    /// The published file's size and SHA-256 (packed, when it is).
    pub bytes: u64,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Packing::is_none")]
    pub packing: Packing,
    /// What a packed file unpacks to: its size and SHA-256 (the unpacking
    /// stops at that size, and the result must be that file). Not written for
    /// a file published as it is: see `unpacked_bytes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unpacked: Option<Unpacked>,
}

/// The file a packed artifact unpacks to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unpacked {
    pub bytes: u64,
    pub sha256: String,
}

/// How a file is published: as it is, or packed with zstd (the root disk is
/// mostly empty space).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Packing {
    #[default]
    None,
    Zstd,
}

impl Packing {
    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `skip_serializing_if` passes a reference"
    )]
    fn is_none(&self) -> bool {
        *self == Packing::None
    }
}

impl Artifact {
    /// The published file's name.
    pub fn file(&self) -> String {
        match self.packing {
            Packing::None => self.name.clone(),
            Packing::Zstd => format!("{}.zst", self.name),
        }
    }

    /// The size the file has once in place: the signed unpacked size of a
    /// packed one, the published size of one as it is.
    pub fn unpacked_bytes(&self) -> u64 {
        self.unpacked.as_ref().map_or(self.bytes, |u| u.bytes)
    }

    /// The SHA-256 the file has once in place.
    pub fn unpacked_sha256(&self) -> &str {
        self.unpacked.as_ref().map_or(&self.sha256, |u| &u.sha256)
    }
}

impl Release {
    /// What all of it takes on the disk once in place.
    pub fn unpacked_bytes(&self) -> u64 {
        self.artifacts
            .iter()
            .fold(0u64, |acc, a| acc.saturating_add(a.unpacked_bytes()))
    }

    /// The bytes to download for all of it.
    pub fn bytes(&self) -> u64 {
        self.artifacts
            .iter()
            .fold(0u64, |acc, a| acc.saturating_add(a.bytes))
    }

    /// Refuses a release built for another architecture than `host` (a signed
    /// aarch64 image offered as `latest-x86_64`, or the other way round).
    pub fn check_arch(&self, host: &str) -> Result<(), ReleaseError> {
        match self.arch.as_deref() {
            Some(arch) if arch != host => Err(ReleaseError::Malformed(format!(
                "release {} is for {arch}, this computer is {host}",
                self.image
            ))),
            _ => Ok(()),
        }
    }

    /// The manifest's bytes as published: what is signed and pinned.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ReleaseError> {
        let mut out = serde_json::to_vec_pretty(self).map_err(|e| ReleaseError::Malformed(e.to_string()))?;
        out.push(b'\n');
        Ok(out)
    }

    /// Reads a manifest whose signature was checked, refusing what this
    /// version cannot take: another format, a name that is not a plain file
    /// name, a checksum that is not one, a file named twice.
    fn parse(bytes: &[u8]) -> Result<Self, ReleaseError> {
        let bad = |why: String| ReleaseError::Malformed(why);
        let r: Release = serde_json::from_slice(bytes).map_err(|e| bad(e.to_string()))?;
        if r.format != FORMAT {
            return Err(bad(format!("format {} (this version reads {FORMAT})", r.format)));
        }
        if !anclav_domain::is_image_id(&r.image) {
            return Err(bad(format!("image {:?}", r.image)));
        }
        if r.arch.as_deref().is_some_and(|a| !ARCHES.contains(&a)) {
            return Err(bad(format!("arch {:?}", r.arch)));
        }
        if r.artifacts.is_empty() {
            return Err(bad("no files".into()));
        }
        let mut seen = BTreeSet::new();
        for a in &r.artifacts {
            if !plain_name(&a.name) || !seen.insert(a.name.as_str()) {
                return Err(bad(format!("file {:?}", a.name)));
            }
            if !is_sha256(&a.sha256) {
                return Err(bad(format!("checksum of {}", a.name)));
            }
            // A packed file must say what it unpacks to (the bound its
            // unpacking is held to); one published as it is has nothing to
            // unpack.
            match (&a.packing, &a.unpacked) {
                (Packing::Zstd, Some(u)) if is_sha256(&u.sha256) => {}
                (Packing::None, None) => {}
                _ => return Err(bad(format!("unpacked size of {}", a.name))),
            }
        }
        Ok(r)
    }
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub(crate) fn is_sha256(hex: &str) -> bool {
    hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The key a build checks releases with (base64 of its 32 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey([u8; PUBLIC_KEY_BYTES]);

impl PublicKey {
    pub fn parse(text: &str) -> Result<Self, ReleaseError> {
        let bytes = STANDARD
            .decode(text.trim())
            .map_err(|_| ReleaseError::Malformed("public key".into()))?;
        Ok(Self(
            bytes
                .try_into()
                .map_err(|_| ReleaseError::Malformed("public key".into()))?,
        ))
    }

    pub fn to_text(&self) -> String {
        STANDARD.encode(self.0)
    }

    /// Verifies that `signature` (base64 Ed25519) is this key's over `bytes`.
    pub fn verify_bytes(&self, bytes: &[u8], signature: &str) -> Result<(), ReleaseError> {
        let sig = STANDARD
            .decode(signature.trim())
            .map_err(|_| ReleaseError::BadSignature)?;
        UnparsedPublicKey::new(&ED25519, self.0)
            .verify(bytes, &sig)
            .map_err(|_| ReleaseError::BadSignature)
    }

    /// The manifest in `bytes`, if `signature` (as published) is this key's
    /// over exactly them.
    pub fn verify(&self, bytes: &[u8], signature: &str) -> Result<Release, ReleaseError> {
        self.verify_bytes(bytes, signature)?;
        Release::parse(bytes)
    }
}

/// The private key releases are signed with. It lives with the person (a file
/// or the Keychain), never in the repository.
#[derive(Debug)]
pub struct SigningKey(Ed25519KeyPair);

impl SigningKey {
    /// A new key, and its secret as text to keep (base64 of the seed).
    pub fn generate() -> Result<(Self, String), ReleaseError> {
        let mut seed = [0u8; SEED_BYTES];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut seed)
            .map_err(|_| ReleaseError::Malformed("no randomness for a key".into()))?;
        let key = Self::from_seed(&seed)?;
        Ok((key, STANDARD.encode(seed)))
    }

    /// The key whose secret is `text` (as `generate` gave it).
    pub fn from_text(text: &str) -> Result<Self, ReleaseError> {
        let seed = STANDARD
            .decode(text.trim())
            .map_err(|_| ReleaseError::Malformed("signing key".into()))?;
        Self::from_seed(&seed)
    }

    fn from_seed(seed: &[u8]) -> Result<Self, ReleaseError> {
        Ed25519KeyPair::from_seed_unchecked(seed)
            .map(Self)
            .map_err(|_| ReleaseError::Malformed("signing key".into()))
    }

    pub fn public_key(&self) -> PublicKey {
        let mut out = [0u8; PUBLIC_KEY_BYTES];
        out.copy_from_slice(self.0.public_key().as_ref());
        PublicKey(out)
    }

    /// The signature file's text for `bytes`.
    pub fn sign(&self, bytes: &[u8]) -> String {
        format!("{}\n", STANDARD.encode(self.0.sign(bytes)))
    }
}

/// SHA-256 of `bytes`, lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(ring::digest::digest(&SHA256, bytes).as_ref())
}

/// SHA-256 of a file, read in chunks.
pub fn sha256_of_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut sum = Sha256::new();
    let mut buf = vec![0u8; HASH_CHUNK];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sum.update(&buf[..n]);
    }
    Ok(sum.finish_hex())
}

/// SHA-256 of what is fed to it piece by piece (a file as it is unpacked).
pub(crate) struct Sha256(Context);

impl Sha256 {
    pub(crate) fn new() -> Self {
        Self(Context::new(&SHA256))
    }

    pub(crate) fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    /// Lowercase hex of what was fed.
    pub(crate) fn finish_hex(self) -> String {
        hex(self.0.finish().as_ref())
    }
}

fn hex(bytes: &[u8]) -> String {
    anclav_domain::hex_encode(bytes)
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
pub(crate) mod tests;
