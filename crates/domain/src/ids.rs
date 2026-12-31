//! Random identifiers a machine carries: machine-id, MAC address, disk serial and
//! filesystem UUIDs. Each profile draws its own so that two profiles never share one.

use std::fmt;
use std::str::FromStr;

use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IdError {
    #[error("machine-id must be 32 lowercase hex digits, not all zero")]
    MachineId,
    #[error("MAC address must look like 52:54:00:12:34:56 and be unicast")]
    Mac,
    #[error("disk serial must be 1–20 ASCII letters or digits")]
    DiskSerial,
    #[error("UUID must look like 01234567-89ab-cdef-0123-456789abcdef")]
    Uuid,
    #[error("a vault id is 32 lowercase hex digits")]
    VaultId,
}

use crate::hex_util::{hex_encode, is_lower_hex, random_hex};

/// `/etc/machine-id`: 128 bits as 32 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MachineId(String);

impl MachineId {
    /// Shaped like the ids systemd writes (a version 4 UUID without dashes): digit 13
    /// is `4` and digit 17 one of `8`–`b`. Plain random hex would give it away.
    pub fn generate(rng: &mut impl Rng) -> Self {
        Self(Uuid::generate(rng).as_str().replace('-', ""))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for MachineId {
    type Error = IdError;
    fn try_from(s: String) -> Result<Self, IdError> {
        if s.len() == 32 && is_lower_hex(&s) && s.bytes().any(|b| b != b'0') {
            Ok(Self(s))
        } else {
            Err(IdError::MachineId)
        }
    }
}

impl From<MachineId> for String {
    fn from(v: MachineId) -> Self {
        v.0
    }
}

/// Names a profile's secrets in the vault (the Keychain item's account): random, so
/// profiles of two data directories with the same id never share an item.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VaultId(String);

impl VaultId {
    /// Reserved vault id for the app's global default entry hop secrets (ADR 0029).
    pub fn default_entry() -> Self {
        Self("00000000000000000000000000000001".to_owned())
    }

    /// Reserved vault id for optional BYOK IP quality/reputation provider API keys.
    pub fn ip_reputation() -> Self {
        Self("00000000000000000000000000000002".to_owned())
    }

    pub fn generate(rng: &mut impl Rng) -> Self {
        Self(random_hex(rng, 32))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for VaultId {
    type Error = IdError;
    fn try_from(s: String) -> Result<Self, IdError> {
        if s.len() == 32 && is_lower_hex(&s) {
            Ok(Self(s))
        } else {
            Err(IdError::VaultId)
        }
    }
}

impl From<VaultId> for String {
    fn from(v: VaultId) -> Self {
        v.0
    }
}

impl fmt::Display for VaultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// QEMU/KVM's own prefix: what a NIC of a generic cloud VM carries.
const QEMU_OUI: [u8; 3] = [0x52, 0x54, 0x00];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MacAddr([u8; 6]);

impl MacAddr {
    pub fn generate(rng: &mut impl Rng) -> Self {
        let tail: [u8; 3] = rng.random();
        Self([QEMU_OUI[0], QEMU_OUI[1], QEMU_OUI[2], tail[0], tail[1], tail[2]])
    }
    pub fn octets(self) -> [u8; 6] {
        self.0
    }
}

impl FromStr for MacAddr {
    type Err = IdError;
    fn from_str(s: &str) -> Result<Self, IdError> {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() != 6 {
            return Err(IdError::Mac);
        }
        let mut out = [0u8; 6];
        for (o, p) in out.iter_mut().zip(&parts) {
            if p.len() != 2 {
                return Err(IdError::Mac);
            }
            *o = u8::from_str_radix(p, 16).map_err(|_| IdError::Mac)?;
        }
        let multicast = out[0] & 1 == 1;
        if multicast || out == [0; 6] {
            return Err(IdError::Mac);
        }
        Ok(Self(out))
    }
}

impl TryFrom<String> for MacAddr {
    type Error = IdError;
    fn try_from(s: String) -> Result<Self, IdError> {
        s.parse()
    }
}

impl fmt::Display for MacAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let o = self.0;
        write!(
            f,
            "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            o[0], o[1], o[2], o[3], o[4], o[5]
        )
    }
}

impl From<MacAddr> for String {
    fn from(v: MacAddr) -> Self {
        v.to_string()
    }
}

/// Serial number of the virtual disk (`/sys/block/vda/serial`, at most 20 bytes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DiskSerial(String);

const DISK_SERIAL_MAX: usize = 20;

impl DiskSerial {
    pub fn generate(rng: &mut impl Rng) -> Self {
        Self(random_hex(rng, DISK_SERIAL_MAX))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Derives a 20-hex serial for a secondary disk layer using a host-only
    /// `scope` so the guest cannot relate layer serials from the root serial alone.
    #[must_use]
    pub fn for_layer(&self, scope: &str, place: &str) -> Self {
        let mut h = Sha256::new();
        h.update(scope.as_bytes());
        h.update(b":");
        h.update(self.0.as_bytes());
        h.update(b":");
        h.update(place.as_bytes());
        let digest = h.finalize();
        Self(hex_encode(&digest[..DISK_SERIAL_MAX / 2]))
    }

    /// The serial of the machine's second disk (the system layer; the browser's
    /// layer had this place before): fixed for the profile, different between
    /// profiles, unrelated-looking to this one.
    #[must_use]
    pub fn second(&self) -> Self {
        self.derived(b"second")
    }

    /// The serial of the machine's third disk (the browser's layer), as
    /// [`Self::second`].
    #[must_use]
    pub fn third(&self) -> Self {
        self.derived(b"third")
    }

    /// The serial of the disk of the person's fonts (ADR 0013), as
    /// [`Self::second`].
    #[must_use]
    pub fn fonts(&self) -> Self {
        self.derived(b"fonts")
    }

    /// The serial of the optional read-only browser override disk, as
    /// [`Self::second`].
    #[must_use]
    pub fn browser_override(&self) -> Self {
        self.derived(b"browser-override")
    }

    fn derived(&self, place: &[u8]) -> Self {
        // FNV-1a, twice with different starts, for 20 hex digits; no clock, no RNG.
        let hash = |start: u64| {
            self.0
                .bytes()
                .chain(place.iter().copied())
                .fold(start, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
        };
        let (a, b) = (hash(0xcbf2_9ce4_8422_2325), hash(0x8422_2325_cbf2_9ce4));
        let mut s = format!("{a:016x}{b:016x}");
        s.truncate(DISK_SERIAL_MAX);
        Self(s)
    }
}

impl TryFrom<String> for DiskSerial {
    type Error = IdError;
    fn try_from(s: String) -> Result<Self, IdError> {
        if (1..=DISK_SERIAL_MAX).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()) {
            Ok(Self(s))
        } else {
            Err(IdError::DiskSerial)
        }
    }
}

impl From<DiskSerial> for String {
    fn from(v: DiskSerial) -> Self {
        v.0
    }
}

/// A random (version 4) UUID, lowercase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Uuid(String);

impl Uuid {
    pub fn generate(rng: &mut impl Rng) -> Self {
        let mut b: [u8; 16] = rng.random();
        b[6] = (b[6] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        let h = hex_encode(&b);
        Self(format!(
            "{}-{}-{}-{}-{}",
            &h[0..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..32]
        ))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Uuid {
    type Error = IdError;
    fn try_from(s: String) -> Result<Self, IdError> {
        let groups: Vec<&str> = s.split('-').collect();
        let lens = [8, 4, 4, 4, 12];
        let ok = groups.len() == lens.len()
            && groups
                .iter()
                .zip(lens)
                .all(|(g, n)| g.len() == n && is_lower_hex(g));
        if ok { Ok(Self(s)) } else { Err(IdError::Uuid) }
    }
}

impl From<Uuid> for String {
    fn from(v: Uuid) -> Self {
        v.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn generated_ids_validate() {
        let mut rng = StdRng::seed_from_u64(7);
        for _ in 0..100 {
            let m = MachineId::generate(&mut rng);
            assert_eq!(MachineId::try_from(m.as_str().to_owned()), Ok(m));
            let u = Uuid::generate(&mut rng);
            assert_eq!(Uuid::try_from(u.as_str().to_owned()), Ok(u));
            let s = DiskSerial::generate(&mut rng);
            assert_eq!(DiskSerial::try_from(s.as_str().to_owned()), Ok(s));
            let mac = MacAddr::generate(&mut rng);
            assert_eq!(mac.to_string().parse::<MacAddr>(), Ok(mac));
        }
    }

    #[test]
    fn machine_ids_look_like_systemds() {
        let mut rng = StdRng::seed_from_u64(9);
        for _ in 0..50 {
            let id = MachineId::generate(&mut rng);
            let b = id.as_str().as_bytes();
            assert_eq!(b[12], b'4');
            assert!(b"89ab".contains(&b[16]), "{}", id.as_str());
        }
    }

    #[test]
    fn generated_mac_is_a_qemu_unicast_address() {
        let mac = MacAddr::generate(&mut StdRng::seed_from_u64(1)).octets();
        assert_eq!(mac[..3], QEMU_OUI);
    }

    #[test]
    fn bad_values_are_rejected() {
        assert_eq!("01:00:5e:00:00:01".parse::<MacAddr>(), Err(IdError::Mac));
        assert_eq!("52:54:00:00:00".parse::<MacAddr>(), Err(IdError::Mac));
        assert_eq!(MachineId::try_from("0".repeat(32)), Err(IdError::MachineId));
        assert_eq!(MachineId::try_from("A".repeat(32)), Err(IdError::MachineId));
        assert_eq!(DiskSerial::try_from("x".repeat(21)), Err(IdError::DiskSerial));
        assert_eq!(DiskSerial::try_from("a b".to_owned()), Err(IdError::DiskSerial));
        assert_eq!(Uuid::try_from("not-a-uuid".to_owned()), Err(IdError::Uuid));
    }

    #[test]
    fn the_second_disk_gets_its_own_stable_serial() {
        let a = DiskSerial::try_from("abc123".to_owned()).unwrap();
        let b = DiskSerial::try_from("abc124".to_owned()).unwrap();
        assert_eq!(a.second(), a.second());
        assert_ne!(a.second(), a);
        assert_ne!(a.second(), b.second());
        assert_eq!(
            DiskSerial::try_from(a.second().as_str().to_owned()),
            Ok(a.second())
        );
        assert_ne!(a.third(), a.second());
        assert_eq!(a.third(), a.third());
    }

    #[test]
    fn layer_serials_depend_on_scope_and_differ_from_legacy_fnv() {
        let a = DiskSerial::try_from("0123456789abcdef0123".to_owned()).unwrap();
        let b = DiskSerial::try_from("0123456789abcdef0124".to_owned()).unwrap();
        let sys = a.for_layer("profile-a", "system");
        let brw = a.for_layer("profile-a", "browser");
        let fnt = a.for_layer("profile-a", "fonts");
        let ovr = a.for_layer("profile-a", "override");
        for s in [&sys, &brw, &fnt, &ovr] {
            assert_eq!(s.as_str().len(), DISK_SERIAL_MAX);
            assert!(is_lower_hex(s.as_str()));
            assert_eq!(DiskSerial::try_from(s.as_str().to_owned()), Ok(s.clone()));
            assert_ne!(s, &a);
        }
        assert_ne!(sys, brw);
        assert_ne!(sys, fnt);
        assert_ne!(sys, ovr);
        assert_ne!(brw, fnt);
        assert_ne!(sys, a.second());
        assert_ne!(brw, a.third());
        assert_ne!(fnt, a.fonts());
        assert_ne!(ovr, a.browser_override());
        assert_eq!(sys, a.for_layer("profile-a", "system"));
        assert_ne!(sys, a.for_layer("profile-b", "system"));
        assert_ne!(sys, b.for_layer("profile-a", "system"));
    }
}
