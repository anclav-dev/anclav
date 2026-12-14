//! The catalog: real cores the host can present faithfully. Each entry's caps are the
//! chip's published ID register values (or the fields it lacks set to 0); fields that
//! describe the virtual machine rather than the core stay the host's.
//!
//! Sources: Arm Technical Reference Manuals (Cortex-A53 r0p4 §4.3, A55 r2p0 §B2,
//! A57 r1p3 §4.3, A72 r0p3 §4.3, A76 r4p1 §B2, Neoverse N1 r3p1 §B2.62–63). Cavium
//! `ThunderX2` and `HiSilicon` Kunpeng 920 publish no TRM: their values come from the
//! feature lines Linux prints on them, mapped to the same fields; treat them as less
//! certain.

use super::{CpuModel, CpuModelId, IdCaps, keep_host_except};

const ARM: u8 = 0x41;
const CAVIUM: u8 = 0x43;
const HISILICON: u8 = 0x48;

// Field positions (Arm ARM, D19.2).
const PFR0_FP: u32 = 16;
const PFR0_ADVSIMD: u32 = 20;
const PFR0_DIT: u32 = 48;
const PFR1_BT: u32 = 0;
const PFR1_SSBS: u32 = 4;
const PFR1_MTE: u32 = 8;
const MMFR1_AFP: u32 = 44;
const MMFR2_AT: u32 = 32;

/// ARMv8.0 with the cryptographic extension: no atomics, no half precision.
const V8_0_CRYPTO: IdCaps = IdCaps {
    isar0: 0x0000_0000_0001_1120,
    isar1: 0,
    pfr0: keep_host_except(&[(PFR0_FP, 0), (PFR0_ADVSIMD, 0), (PFR0_DIT, 0)]),
    pfr1: keep_host_except(&[(PFR1_BT, 0), (PFR1_SSBS, 0), (PFR1_MTE, 0)]),
    mmfr1: keep_host_except(&[(MMFR1_AFP, 0)]),
    mmfr2: keep_host_except(&[(MMFR2_AT, 0)]),
};
const V8_0_FEATURES: &str = "fp asimd evtstrm aes pmull sha1 sha2 crc32 cpuid";

/// `ARMv8.2` as in Cortex-A55/A76 and Neoverse N1: atomics, half precision, RDM,
/// `RCpc`, DC CVAP, dot product.
const V8_2_DOTPROD: IdCaps = IdCaps {
    isar0: 0x0000_1000_1021_1120,
    isar1: 0x0000_0000_0010_0001,
    pfr0: keep_host_except(&[(PFR0_DIT, 0)]),
    pfr1: keep_host_except(&[(PFR1_BT, 0), (PFR1_MTE, 0)]),
    mmfr1: keep_host_except(&[(MMFR1_AFP, 0)]),
    mmfr2: keep_host_except(&[(MMFR2_AT, 0)]),
};
const V8_2_FEATURES: &str =
    "fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp cpuid asimdrdm lrcpc dcpop asimddp";

pub(super) const MODELS: [CpuModel; 8] = [
    CpuModel {
        id: CpuModelId::NeoverseN1,
        name: "Neoverse-N1",
        vendor: "ARM",
        seen_in: "Ampere Altra, AWS Graviton2, Hetzner CAX, Oracle A1",
        implementer: ARM,
        variant: 3,
        part: 0xd0c,
        revision: 1,
        caps: V8_2_DOTPROD,
        features: V8_2_FEATURES,
    },
    CpuModel {
        id: CpuModelId::CortexA76,
        name: "Cortex-A76",
        vendor: "ARM",
        seen_in: "Raspberry Pi 5, Rockchip RK3588",
        implementer: ARM,
        variant: 4,
        part: 0xd0b,
        revision: 1,
        caps: V8_2_DOTPROD,
        features: V8_2_FEATURES,
    },
    CpuModel {
        id: CpuModelId::CortexA55,
        name: "Cortex-A55",
        vendor: "ARM",
        seen_in: "Rockchip RK3566/RK3568, Amlogic S905X3",
        implementer: ARM,
        variant: 2,
        part: 0xd05,
        revision: 0,
        caps: V8_2_DOTPROD,
        features: V8_2_FEATURES,
    },
    CpuModel {
        id: CpuModelId::CortexA72,
        name: "Cortex-A72",
        vendor: "ARM",
        seen_in: "AWS Graviton (a1), Raspberry Pi 4",
        implementer: ARM,
        variant: 0,
        part: 0xd08,
        revision: 3,
        caps: V8_0_CRYPTO,
        features: V8_0_FEATURES,
    },
    CpuModel {
        id: CpuModelId::CortexA57,
        name: "Cortex-A57",
        vendor: "ARM",
        seen_in: "AMD Opteron A1100, NVIDIA Jetson TX1",
        implementer: ARM,
        variant: 1,
        part: 0xd07,
        revision: 3,
        caps: V8_0_CRYPTO,
        features: V8_0_FEATURES,
    },
    CpuModel {
        id: CpuModelId::CortexA53,
        name: "Cortex-A53",
        vendor: "ARM",
        seen_in: "Raspberry Pi 3, Allwinner H5",
        implementer: ARM,
        variant: 0,
        part: 0xd03,
        revision: 4,
        caps: V8_0_CRYPTO,
        features: V8_0_FEATURES,
    },
    CpuModel {
        id: CpuModelId::ThunderX2,
        name: "ThunderX2-99xx",
        vendor: "Cavium",
        seen_in: "Cavium/Marvell ThunderX2",
        implementer: CAVIUM,
        variant: 1,
        part: 0x0af,
        revision: 2,
        // ARMv8.1: atomics and RDM, no half precision.
        caps: IdCaps {
            isar0: 0x0000_0000_1021_1120,
            isar1: 0,
            pfr0: keep_host_except(&[(PFR0_FP, 0), (PFR0_ADVSIMD, 0), (PFR0_DIT, 0)]),
            pfr1: keep_host_except(&[(PFR1_BT, 0), (PFR1_SSBS, 0), (PFR1_MTE, 0)]),
            mmfr1: keep_host_except(&[(MMFR1_AFP, 0)]),
            mmfr2: keep_host_except(&[(MMFR2_AT, 0)]),
        },
        features: "fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics cpuid asimdrdm",
    },
    CpuModel {
        id: CpuModelId::Kunpeng920,
        name: "TaiShan-v110",
        vendor: "HiSilicon",
        seen_in: "Huawei Cloud Kunpeng, Huawei TaiShan",
        implementer: HISILICON,
        variant: 1,
        part: 0xd01,
        revision: 0,
        // ARMv8.2 with JSCVT, FCMA and FHM but without RCpc.
        caps: IdCaps {
            isar0: 0x0001_1000_1021_1120,
            isar1: 0x0000_0000_0001_1001,
            pfr0: keep_host_except(&[(PFR0_DIT, 0)]),
            pfr1: keep_host_except(&[(PFR1_BT, 0), (PFR1_SSBS, 0), (PFR1_MTE, 0)]),
            mmfr1: keep_host_except(&[(MMFR1_AFP, 0)]),
            mmfr2: keep_host_except(&[(MMFR2_AT, 0)]),
        },
        features: "fp asimd evtstrm aes pmull sha1 sha2 crc32 atomics fphp asimdhp cpuid asimdrdm jscvt fcma dcpop asimddp asimdfhm",
    },
];
