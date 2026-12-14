//! The CPU a profile presents. The guest sees it through `MIDR_EL1` (what `lscpu`
//! names) and through the feature ID registers (the `Features` line of
//! `/proc/cpuinfo`). The host's own values (implementer 0x61, Apple; ARMv8.6+
//! features) must never reach it.
//!
//! Features can be hidden, never added: a model is in the catalog only if Apple
//! silicon can show its whole feature set (so no cores with SVE). Besides the catalog
//! a profile may set any `MIDR_EL1` of its own, with the feature set of a catalog
//! model; such a combination may not exist in nature, which the settings say.

mod models;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Stable key of a catalog model, stored in profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CpuModelId {
    NeoverseN1,
    CortexA76,
    CortexA55,
    CortexA72,
    CortexA57,
    CortexA53,
    #[serde(rename = "thunderx2")]
    ThunderX2,
    #[serde(rename = "kunpeng-920")]
    Kunpeng920,
}

/// Upper bounds for the guest's feature ID registers; each 4-bit field the guest sees
/// is min(host, cap). 0xf keeps the host's field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdCaps {
    pub isar0: u64,
    pub isar1: u64,
    pub pfr0: u64,
    pub pfr1: u64,
    pub mmfr1: u64,
    pub mmfr2: u64,
}

impl IdCaps {
    /// In the order the VMM passes them on: ISAR0, ISAR1, PFR0, PFR1, MMFR1, MMFR2.
    pub fn as_array(&self) -> [u64; 6] {
        [
            self.isar0, self.isar1, self.pfr0, self.pfr1, self.mmfr1, self.mmfr2,
        ]
    }
}

/// Keeps every field of the host except the listed ones, which get the given values.
const fn keep_host_except(fields: &[(u32, u64)]) -> u64 {
    let mut v = u64::MAX;
    let mut i = 0;
    while i < fields.len() {
        let (shift, value) = fields[i];
        v = (v & !(0xf << shift)) | (value << shift);
        i += 1;
    }
    v
}

/// A catalog model as the guest sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuModel {
    pub id: CpuModelId,
    /// What `lscpu` prints as the model name.
    pub name: &'static str,
    /// What `lscpu` prints as the vendor.
    pub vendor: &'static str,
    /// Typical machines that carry it, for the settings screen: product names
    /// only, which read the same in every language.
    pub seen_in: &'static str,
    pub implementer: u8,
    pub variant: u8,
    pub part: u16,
    pub revision: u8,
    pub caps: IdCaps,
    /// The `Features` line the guest shows on Apple silicon (a real chip may list
    /// a few more the host cannot show, such as `ssbs`).
    pub features: &'static str,
}

/// `MIDR_EL1.Architecture`: 0xf means "defined by the ID registers".
const ARCHITECTURE_BY_ID_REGISTERS: u64 = 0xf;
const APPLE: u64 = 0x61;

fn midr_of(implementer: u8, variant: u8, part: u16, revision: u8) -> u64 {
    (u64::from(implementer) << 24)
        | (u64::from(variant & 0xf) << 20)
        | (ARCHITECTURE_BY_ID_REGISTERS << 16)
        | (u64::from(part & 0xfff) << 4)
        | u64::from(revision & 0xf)
}

impl CpuModel {
    pub fn all() -> &'static [CpuModel] {
        &models::MODELS
    }

    pub fn get(id: CpuModelId) -> &'static CpuModel {
        models::MODELS
            .iter()
            .find(|m| m.id == id)
            .unwrap_or(&models::MODELS[0])
    }

    /// The `MIDR_EL1` value: implementer[31:24] variant[23:20] architecture[19:16]
    /// part[15:4] revision[3:0].
    pub fn midr(&self) -> u64 {
        midr_of(self.implementer, self.variant, self.part, self.revision)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CpuError {
    #[error("MIDR must be a 32-bit value with architecture 0xf, like 0x413fd0c1")]
    BadMidr,
    #[error("implementer 0x61 is Apple: it would show the host's maker")]
    Apple,
}

/// A profile's own CPU identity: any `MIDR_EL1`, the features of a catalog model.
/// Reading one from a file runs the same checks as [`CustomCpu::new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawCustomCpu")]
pub struct CustomCpu {
    midr: u64,
    pub features_of: CpuModelId,
}

#[derive(Deserialize)]
struct RawCustomCpu {
    midr: u64,
    features_of: CpuModelId,
}

impl TryFrom<RawCustomCpu> for CustomCpu {
    type Error = CpuError;
    fn try_from(r: RawCustomCpu) -> Result<Self, CpuError> {
        Self::new(r.midr, r.features_of)
    }
}

impl CustomCpu {
    pub fn new(midr: u64, features_of: CpuModelId) -> Result<Self, CpuError> {
        let arch = (midr >> 16) & 0xf;
        let implementer = (midr >> 24) & 0xff;
        if midr > u64::from(u32::MAX) || arch != ARCHITECTURE_BY_ID_REGISTERS || implementer == 0 {
            return Err(CpuError::BadMidr);
        }
        if implementer == APPLE {
            return Err(CpuError::Apple);
        }
        Ok(Self { midr, features_of })
    }

    pub fn midr(&self) -> u64 {
        self.midr
    }
}

/// What a profile presents: a catalog model, or its own identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CpuChoice {
    Model(CpuModelId),
    Custom(CustomCpu),
}

impl CpuChoice {
    pub fn midr(&self) -> u64 {
        match self {
            Self::Model(id) => CpuModel::get(*id).midr(),
            Self::Custom(c) => c.midr,
        }
    }

    /// The catalog model whose features the guest shows.
    pub fn features_model(&self) -> &'static CpuModel {
        match self {
            Self::Model(id) => CpuModel::get(*id),
            Self::Custom(c) => CpuModel::get(c.features_of),
        }
    }

    /// The catalog model with exactly this identity and these features, if any; `None`
    /// means a combination no real chip has.
    pub fn known_model(&self) -> Option<&'static CpuModel> {
        let model = self.features_model();
        (model.midr() == self.midr()).then_some(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midr_matches_published_values() {
        // As /sys/devices/system/cpu/cpu0/regs/identification/midr_el1 shows on
        // Graviton2, Graviton (a1), Raspberry Pi 5 and Kunpeng 920.
        assert_eq!(CpuModel::get(CpuModelId::NeoverseN1).midr(), 0x413f_d0c1);
        assert_eq!(CpuModel::get(CpuModelId::CortexA72).midr(), 0x410f_d083);
        assert_eq!(CpuModel::get(CpuModelId::CortexA76).midr(), 0x414f_d0b1);
        assert_eq!(CpuModel::get(CpuModelId::Kunpeng920).midr(), 0x481f_d010);
    }

    #[test]
    fn no_model_claims_apple() {
        assert!(CpuModel::all().iter().all(|m| u64::from(m.implementer) != APPLE));
    }

    #[test]
    fn every_id_has_one_model_and_a_stable_key() {
        for m in CpuModel::all() {
            assert_eq!(CpuModel::get(m.id).id, m.id);
            let key = serde_json::to_string(&m.id).unwrap();
            assert_eq!(serde_json::from_str::<CpuModelId>(&key).unwrap(), m.id);
        }
        assert_eq!(
            serde_json::to_string(&CpuModelId::Kunpeng920).unwrap(),
            "\"kunpeng-920\""
        );
    }

    #[test]
    fn caps_change_only_the_named_fields() {
        let pfr1 = CpuModel::get(CpuModelId::NeoverseN1).caps.pfr1;
        assert_eq!(pfr1 & 0xf, 0, "BTI hidden");
        assert_eq!((pfr1 >> 4) & 0xf, 0xf, "SSBS left to the host");
        assert_eq!(keep_host_except(&[]), u64::MAX);
    }

    #[test]
    fn custom_identity_is_checked_and_reads_back_from_old_profiles() {
        assert_eq!(
            CustomCpu::new(0x611f_0490, CpuModelId::NeoverseN1),
            Err(CpuError::Apple)
        );
        assert_eq!(
            CustomCpu::new(0x4100_d0c1, CpuModelId::NeoverseN1),
            Err(CpuError::BadMidr)
        );
        let c = CpuChoice::Custom(CustomCpu::new(0x481f_d010, CpuModelId::NeoverseN1).unwrap());
        assert_eq!(
            c.known_model(),
            None,
            "Kunpeng's name with N1's features is not a real chip"
        );
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<CpuChoice>(&json).unwrap(), c);
        let apple = r#"{"midr":1629422736,"features_of":"neoverse-n1"}"#;
        assert!(
            serde_json::from_str::<CpuChoice>(apple).is_err(),
            "a file cannot smuggle Apple in"
        );
        // Profiles written before custom CPUs stored the bare model key.
        let old: CpuChoice = serde_json::from_str("\"neoverse-n1\"").unwrap();
        assert_eq!(old.known_model().map(|m| m.id), Some(CpuModelId::NeoverseN1));
    }
}
