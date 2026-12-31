//! Streaming `XChaCha20-Poly1305` AEAD and `Argon2id` KDF for `.anclav` bundles.
//!
//! 80-byte authenticated header (`magic || version || kdf_id || flags || m/t/p || salt || base_nonce`)
//! followed by chunks of `ct_len (u32 LE) || is_final (u8) || ciphertext_with_tag`.

use std::io::{self, Read, Write};

use anclav_domain::{
    BUNDLE_FORMAT_VERSION, BUNDLE_SPARSE_VERSION, BUNDLE_USER_DATA_VERSION, BundleError,
};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use zeroize::Zeroizing;

/// Magic bytes identifying a `.anclav` profile bundle.
pub(crate) const BUNDLE_MAGIC: [u8; 8] = *b"ANCLAV\0\0";
/// KDF algorithm identifier for Argon2id v0x13.
const KDF_ID_ARGON2ID: u8 = 1;
/// Reserved header flags (must be zero in format v1).
const HEADER_FLAGS_V1: u8 = 0;

/// Argon2id default parameters: 64 MiB memory, 3 iterations, 1 lane.
pub(crate) const DEFAULT_KDF: KdfParams = KdfParams {
    m_kib: 65_536,
    t_cost: 3,
    p_cost: 1,
};

/// Accepted KDF bounds when reading untrusted bundles (blocks memory/CPU `DoS`).
const KDF_M_RANGE: std::ops::RangeInclusive<u32> = 1_024..=262_144;
const KDF_T_RANGE: std::ops::RangeInclusive<u32> = 1..=16;
const KDF_P_RANGE: std::ops::RangeInclusive<u32> = 1..=8;
/// Combined Argon2id work ceiling (`m_kib * t_cost <= 1 GiB-pass`).
const MAX_KDF_WORK_KIB_PASSES: u64 = 1_048_576;

pub(crate) const SALT_LEN: usize = 32;
pub(crate) const NONCE_LEN: usize = 24;
pub(crate) const KEY_LEN: usize = 32;
const TAG_LEN: usize = 16;
/// Fixed header byte size: `8 + 2 + 1 + 1 + 4 + 4 + 4 + 32 + 24 = 80`.
pub(crate) const HEADER_LEN: usize = 80;
/// Maximum plaintext bytes encrypted in one AEAD chunk (64 KiB).
pub(crate) const CHUNK_PLAINTEXT_LEN: usize = 64 * 1024;
const MAX_CHUNK_CIPHERTEXT_LEN: usize = CHUNK_PLAINTEXT_LEN + TAG_LEN;
const NONCE_FINAL_FLAG_IDX: usize = 15;
const NONCE_COUNTER_START: usize = 16;
const AAD_LEN: usize = HEADER_LEN + 8 + 1;

/// KDF parameters embedded in the bundle header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KdfParams {
    pub m_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        DEFAULT_KDF
    }
}

/// Self-describing 80-byte bundle header, authenticated as part of every chunk's AAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BundleHeader {
    pub version: u16,
    pub kdf: KdfParams,
    pub salt: [u8; SALT_LEN],
    pub base_nonce: [u8; NONCE_LEN],
}

impl BundleHeader {
    /// Generates a fresh v1 header with CSPRNG salt and base nonce.
    pub(crate) fn generate(kdf: KdfParams) -> Self {
        let mut salt = [0u8; SALT_LEN];
        let mut base_nonce = [0u8; NONCE_LEN];
        let mut rng = rand::rng();
        rng.fill_bytes(&mut salt);
        rng.fill_bytes(&mut base_nonce);
        Self {
            version: BUNDLE_FORMAT_VERSION,
            kdf,
            salt,
            base_nonce,
        }
    }

    pub(crate) fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[0..8].copy_from_slice(&BUNDLE_MAGIC);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10] = KDF_ID_ARGON2ID;
        out[11] = HEADER_FLAGS_V1;
        out[12..16].copy_from_slice(&self.kdf.m_kib.to_le_bytes());
        out[16..20].copy_from_slice(&self.kdf.t_cost.to_le_bytes());
        out[20..24].copy_from_slice(&self.kdf.p_cost.to_le_bytes());
        out[24..56].copy_from_slice(&self.salt);
        out[56..80].copy_from_slice(&self.base_nonce);
        out
    }

    pub(crate) fn read_from(reader: &mut impl Read) -> Result<(Self, [u8; HEADER_LEN]), BundleError> {
        let mut raw = [0u8; HEADER_LEN];
        reader
            .read_exact(&mut raw)
            .map_err(|_| BundleError::InvalidFormat)?;
        if raw[0..8] != BUNDLE_MAGIC {
            return Err(BundleError::InvalidFormat);
        }
        let version = u16::from_le_bytes([raw[8], raw[9]]);
        if !matches!(version, BUNDLE_FORMAT_VERSION | BUNDLE_SPARSE_VERSION | BUNDLE_USER_DATA_VERSION) {
            return Err(BundleError::UnsupportedVersion(version));
        }
        let kdf = KdfParams {
            m_kib: u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]),
            t_cost: u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]),
            p_cost: u32::from_le_bytes([raw[20], raw[21], raw[22], raw[23]]),
        };
        let kdf_work = u64::from(kdf.m_kib).saturating_mul(u64::from(kdf.t_cost));
        if raw[10] != KDF_ID_ARGON2ID
            || raw[11] != HEADER_FLAGS_V1
            || !KDF_M_RANGE.contains(&kdf.m_kib)
            || !KDF_T_RANGE.contains(&kdf.t_cost)
            || !KDF_P_RANGE.contains(&kdf.p_cost)
            || kdf_work > MAX_KDF_WORK_KIB_PASSES
        {
            return Err(BundleError::InvalidFormat);
        }
        let mut salt = [0u8; SALT_LEN];
        let mut base_nonce = [0u8; NONCE_LEN];
        salt.copy_from_slice(&raw[24..56]);
        base_nonce.copy_from_slice(&raw[56..80]);
        Ok((
            Self {
                version,
                kdf,
                salt,
                base_nonce,
            },
            raw,
        ))
    }
}

/// Derives a 256-bit AEAD key from `passphrase` using the Argon2id parameters in `header`.
pub(crate) fn derive_key(
    passphrase: &str,
    header: &BundleHeader,
) -> Result<Zeroizing<[u8; KEY_LEN]>, BundleError> {
        let params = Params::new(header.kdf.m_kib, header.kdf.t_cost, header.kdf.p_cost, Some(KEY_LEN))
            .map_err(|_| BundleError::InvalidFormat)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_bytes(), &header.salt, &mut *key)
        .map_err(|_| BundleError::InvalidPassphraseOrCorrupt)?;
    Ok(key)
}

fn chunk_nonce(base_nonce: &[u8; NONCE_LEN], index: u64, is_final: bool) -> XNonce {
    let mut nonce = *base_nonce;
    if is_final {
        nonce[NONCE_FINAL_FLAG_IDX] ^= 1;
    }
    let counter = index.to_le_bytes();
    for (slot, b) in nonce[NONCE_COUNTER_START..NONCE_LEN].iter_mut().zip(counter) {
        *slot ^= b;
    }
    XNonce::from(nonce)
}

fn chunk_aad(header_raw: &[u8; HEADER_LEN], index: u64, is_final: bool) -> [u8; AAD_LEN] {
    let mut aad = [0u8; AAD_LEN];
    aad[..HEADER_LEN].copy_from_slice(header_raw);
    aad[HEADER_LEN..HEADER_LEN + 8].copy_from_slice(&index.to_le_bytes());
    aad[HEADER_LEN + 8] = u8::from(is_final);
    aad
}

/// Streaming writer that encrypts plaintext in 64 KiB `XChaCha20-Poly1305` chunks.
pub(crate) struct AeadChunkWriter<W: Write> {
    inner: W,
    cipher: XChaCha20Poly1305,
    header_raw: [u8; HEADER_LEN],
    base_nonce: [u8; NONCE_LEN],
    buf: Zeroizing<Vec<u8>>,
    chunk_index: u64,
    finished: bool,
}

impl<W: Write> AeadChunkWriter<W> {
    pub(crate) fn new(
        mut inner: W,
        header: &BundleHeader,
        key: &Zeroizing<[u8; KEY_LEN]>,
    ) -> io::Result<Self> {
        let header_raw = header.encode();
        inner.write_all(&header_raw)?;
        let key_bytes: &[u8; KEY_LEN] = key;
        Ok(Self {
            inner,
            cipher: XChaCha20Poly1305::new(key_bytes.into()),
            header_raw,
            base_nonce: header.base_nonce,
            buf: Zeroizing::new(Vec::with_capacity(CHUNK_PLAINTEXT_LEN)),
            chunk_index: 0,
            finished: false,
        })
    }

    fn flush_chunk(&mut self, is_final: bool) -> io::Result<()> {
        let nonce = chunk_nonce(&self.base_nonce, self.chunk_index, is_final);
        let aad = chunk_aad(&self.header_raw, self.chunk_index, is_final);
        let ct = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: &self.buf,
                    aad: &aad,
                },
            )
            .map_err(|_| io::Error::other("bundle chunk encryption failed"))?;
        let ct_len = u32::try_from(ct.len()).map_err(|_| io::Error::other("chunk length overflow"))?;
        self.inner.write_all(&ct_len.to_le_bytes())?;
        self.inner.write_all(&[u8::from(is_final)])?;
        self.inner.write_all(&ct)?;
        self.buf.clear();
        self.chunk_index = self
            .chunk_index
            .checked_add(1)
            .ok_or_else(|| io::Error::other("chunk counter overflow"))?;
        Ok(())
    }

    /// Writes the final authenticated chunk (`is_final = 1`) and returns the inner writer.
    pub(crate) fn finish(mut self) -> io::Result<W> {
        if !self.finished {
            self.flush_chunk(true)?;
            self.finished = true;
            self.inner.flush()?;
        }
        Ok(self.inner)
    }
}

impl<W: Write> Write for AeadChunkWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.finished {
            return Err(io::Error::other("bundle writer already finished"));
        }
        let mut offset = 0;
        while offset < data.len() {
            let space = CHUNK_PLAINTEXT_LEN - self.buf.len();
            let take = space.min(data.len() - offset);
            self.buf.extend_from_slice(&data[offset..offset + take]);
            offset += take;
            if self.buf.len() == CHUNK_PLAINTEXT_LEN {
                self.flush_chunk(false)?;
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Streaming reader that decrypts and authenticates 64 KiB `XChaCha20-Poly1305` chunks.
pub(crate) struct AeadChunkReader<R: Read> {
    inner: R,
    cipher: XChaCha20Poly1305,
    header_raw: [u8; HEADER_LEN],
    base_nonce: [u8; NONCE_LEN],
    buf: Zeroizing<Vec<u8>>,
    pos: usize,
    chunk_index: u64,
    reached_final: bool,
    ct_buf: Vec<u8>,
}

fn corrupt_io() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        BundleError::InvalidPassphraseOrCorrupt,
    )
}

impl<R: Read> AeadChunkReader<R> {
    pub(crate) fn new(
        inner: R,
        header: &BundleHeader,
        header_raw: [u8; HEADER_LEN],
        key: &Zeroizing<[u8; KEY_LEN]>,
    ) -> Self {
        let key_bytes: &[u8; KEY_LEN] = key;
        Self {
            inner,
            cipher: XChaCha20Poly1305::new(key_bytes.into()),
            header_raw,
            base_nonce: header.base_nonce,
            buf: Zeroizing::new(Vec::new()),
            pos: 0,
            chunk_index: 0,
            reached_final: false,
            ct_buf: Vec::new(),
        }
    }

    fn read_next_chunk(&mut self) -> io::Result<bool> {
        if self.reached_final {
            return Ok(false);
        }
        let mut prefix = [0u8; 5];
        self.inner.read_exact(&mut prefix).map_err(|_| corrupt_io())?;
        let ct_len = u32::from_le_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]) as usize;
        let is_final = match prefix[4] {
            0 => false,
            1 => true,
            _ => return Err(corrupt_io()),
        };
        if !(TAG_LEN..=MAX_CHUNK_CIPHERTEXT_LEN).contains(&ct_len) {
            return Err(corrupt_io());
        }
        self.ct_buf.resize(ct_len, 0);
        self.inner
            .read_exact(&mut self.ct_buf)
            .map_err(|_| corrupt_io())?;
        let nonce = chunk_nonce(&self.base_nonce, self.chunk_index, is_final);
        let aad = chunk_aad(&self.header_raw, self.chunk_index, is_final);
        let pt = self
            .cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: &self.ct_buf,
                    aad: &aad,
                },
            )
            .map_err(|_| corrupt_io())?;
        self.buf = Zeroizing::new(pt);
        self.pos = 0;
        self.chunk_index = self.chunk_index.checked_add(1).ok_or_else(corrupt_io)?;
        self.reached_final = is_final;
        Ok(true)
    }

    /// Verifies that the authenticated final chunk was reached and zero trailing bytes remain.
    pub(crate) fn verify_eof(&mut self) -> Result<(), BundleError> {
        if self.pos < self.buf.len() {
            return Err(BundleError::InvalidPassphraseOrCorrupt);
        }
        while !self.reached_final {
            if !self.read_next_chunk().map_err(io_to_bundle_err)? || !self.buf.is_empty() {
                return Err(BundleError::InvalidPassphraseOrCorrupt);
            }
        }
        let mut trailing = [0u8; 1];
        if matches!(self.inner.read(&mut trailing), Ok(0)) {
            Ok(())
        } else {
            Err(BundleError::InvalidPassphraseOrCorrupt)
        }
    }
}

impl<R: Read> Read for AeadChunkReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.pos < self.buf.len() {
                let avail = &self.buf[self.pos..];
                let take = avail.len().min(out.len());
                out[..take].copy_from_slice(&avail[..take]);
                self.pos += take;
                return Ok(take);
            }
            if !self.read_next_chunk()? {
                return Ok(0);
            }
        }
    }
}

/// Extracts an embedded [`BundleError`] from an [`io::Error`], defaulting to corrupt/auth error.
pub(crate) fn io_to_bundle_err(err: io::Error) -> BundleError {
    err.into_inner()
        .and_then(|inner| inner.downcast::<BundleError>().ok())
        .map_or(BundleError::InvalidPassphraseOrCorrupt, |b| *b)
}

#[cfg(test)]
#[path = "bundle_crypto_tests.rs"]
mod tests;
