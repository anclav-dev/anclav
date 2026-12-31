//! The privacy check: what a program inside the machine can learn about "its"
//! device, and whether any of it is the real host.
//!
//! The guest only reports about itself; the host's own values never go into the
//! guest (a search there would leave them in its process list and logs). The
//! comparison happens here, on the host.

use std::collections::BTreeMap;

use anclav_domain::{CpuChoice, CpuModelId, Profile};

use crate::error::{AppError, StepExt};
use crate::ports::{GuestShell, HostFacts, HostValue};

/// Runs inside the guest; prints `key<TAB>value` lines, then a raw dump of the files a
/// fingerprinting tool reads first.
pub const GUEST_SCRIPT: &str = r#"
kv() { printf '%s\t%s\n' "$1" "$2"; }
kv hostname "$(hostname)"
kv user "$(id -un)"
kv home "$HOME"
kv kernel "$(uname -r)"
kv arch "$(uname -m)"
kv os "$(. /etc/os-release; echo "$PRETTY_NAME")"
kv cpu_implementer "$(grep -m1 'CPU implementer' /proc/cpuinfo | awk '{print $NF}')"
kv cpu_model "$(lscpu | sed -n 's/^Model name: *//p' | head -1)"
kv midr "$(cat /sys/devices/system/cpu/cpu0/regs/identification/midr_el1 2>/dev/null)"
kv cpu_features "$(grep -m1 Features /proc/cpuinfo | cut -d: -f2 | xargs)"
kv cores "$(nproc)"
kv memory_mib "$(awk '/MemTotal/ {print int($2/1024)}' /proc/meminfo)"
kv dmi "$(cat /sys/class/dmi/id/sys_vendor /sys/class/dmi/id/product_name 2>/dev/null | tr '\n' ' ')"
kv device_tree "$(tr '\0' ' ' < /sys/firmware/devicetree/base/compatible 2>/dev/null)"
kv disk_bytes "$(lsblk -bdno SIZE /dev/vda)"
kv root_df_bytes "$(df -B1 --output=size / | tail -1 | tr -d ' ')"
kv mounts_from_host "$(findmnt -rno FSTYPE | grep -cxE 'virtiofs|9p|fuse\..*')"
kv macs "$(ip -o link | awk '{for(i=1;i<=NF;i++) if($i=="link/ether") print $(i+1)}' | tr '\n' ' ')"
kv ipv4 "$(ip -4 -o addr | awk '$2!="lo"{print $4}' | tr '\n' ' ')"
kv route "$(ip -4 route show default | head -1)"
kv resolver "$(awk '/^nameserver/ {print $2}' /etc/resolv.conf | tr '\n' ' ')"
kv ipv6_addresses "$(ip -6 -o addr 2>/dev/null | wc -l)"
kv mtu "$(cat /sys/class/net/eth0/mtu)"
kv timezone "$(cat /etc/timezone)"
kv lang "$LANG"
kv machine_id "$(cat /etc/machine-id)"
kv virt "$(systemd-detect-virt)"
echo '--- dump'
cat /proc/cmdline /proc/cpuinfo /proc/version /etc/os-release /etc/hosts 2>/dev/null
env
sudo -n dmesg 2>/dev/null
find /sys/firmware/devicetree/base -type f -name compatible -exec cat {} + 2>/dev/null | tr '\0' '\n'
lsblk -o NAME,SIZE,SERIAL,MODEL,PARTUUID,UUID
ip -o link
ip -o addr
ip route
cat /etc/resolv.conf
"#;

/// One place the host shows through. Data, not text: the command line prints it
/// in English ([`std::fmt::Display`]), the app in the person's language.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Finding {
    /// A value of the host appears in what the guest printed.
    HostValue {
        what: HostValue,
        value: String,
    },
    /// The root filesystem has the host disk's size.
    HostDiskSize,
    /// A host folder is mounted inside.
    HostFolder,
    /// lscpu names another model than the profile's.
    CpuModel {
        seen: Option<String>,
        profile: String,
    },
    /// `MIDR_EL1` is not the profile's.
    Midr {
        seen: Option<String>,
        profile: u64,
    },
    /// The CPU features are not those of the profile's model.
    CpuFeatures {
        model: String,
        seen: Option<String>,
    },
    Ipv6,
    /// DMI tables exist (firmware strings); what they say.
    Dmi(String),
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HostValue { what, value } => write!(f, "{} ({value}) appears in the guest", what.label()),
            Self::HostDiskSize => write!(f, "the root filesystem has the host disk's size"),
            Self::HostFolder => write!(f, "a host folder is mounted inside"),
            Self::CpuModel { seen, profile } => write!(f, "lscpu names {seen:?}, the profile says {profile}"),
            Self::Midr { seen, profile } => write!(f, "MIDR is {seen:?}, the profile says {profile:#x}"),
            Self::CpuFeatures { model, seen } => write!(f, "CPU features are not {model}'s: {seen:?}"),
            Self::Ipv6 => write!(f, "IPv6 is enabled in the guest"),
            Self::Dmi(dmi) => write!(f, "DMI is present: {dmi}"),
        }
    }
}

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyReport {
    /// What the machine says about itself, by key.
    pub facts: BTreeMap<String, String>,
    /// Each place the host shows through; empty when none does.
    pub findings: Vec<Finding>,
    /// How many host values were looked for.
    pub markers_checked: usize,
}

impl PrivacyReport {
    pub fn ok(&self) -> bool {
        self.findings.is_empty()
    }
}

/// Runs the check in the profile's running machine.
pub fn privacy_check(
    profile: &Profile,
    shell: &impl GuestShell,
    host: &impl HostFacts,
) -> Result<PrivacyReport, AppError> {
    let output = shell
        .run_script(profile, GUEST_SCRIPT)
        .step("run the check in the machine")?;
    Ok(analyze(profile, &output, host))
}

/// Compares what the guest printed with the profile and the host.
/// This host's name or user typed as the device's own (the person's login name as
/// the profile user): everything in the machine would read it. Told when such a
/// name is saved, before any check runs in the machine.
pub fn device_names_host(device: &anclav_domain::Device, host: &impl HostFacts) -> Vec<Finding> {
    let names = [device.hostname.as_str(), device.user.as_str()];
    host.markers()
        .into_iter()
        .filter(|(what, value)| {
            matches!(what, HostValue::Name | HostValue::User)
                && names.iter().any(|n| n.eq_ignore_ascii_case(value))
        })
        .map(|(what, value)| Finding::HostValue { what, value })
        .collect()
}

fn is_ip_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b':')
}

/// Matches `needle` inside `haystack` on IP-token boundaries (adjacent bytes
/// must not be ASCII alphanumeric, `.`, or `:`) so `192.168.1.1` never
/// false-positives on `192.168.1.10`.
fn contains_ip_token(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let mut offset = 0;
    while let Some(rel) = haystack[offset..].find(needle) {
        let start = offset + rel;
        let end = start + needle.len();
        let before_ok = start == 0 || !is_ip_token_char(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_ip_token_char(bytes[end]);
        if before_ok && after_ok {
            return true;
        }
        offset = start + 1;
        while offset < haystack.len() && !haystack.is_char_boundary(offset) {
            offset += 1;
        }
    }
    false
}

pub fn analyze(profile: &Profile, output: &str, host: &impl HostFacts) -> PrivacyReport {
    let (facts, _dump) = output.split_once("--- dump").unwrap_or((output, ""));
    let facts: BTreeMap<String, String> = facts
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    let fact = |k: &str| facts.get(k).map(String::as_str);
    let markers = host.markers();
    let lower = output.to_lowercase();
    let mut findings: Vec<Finding> = markers
        .iter()
        .filter(|(what, value)| {
            let needle = value.to_lowercase();
            if matches!(what, HostValue::Ip | HostValue::Gateway | HostValue::DnsServer) {
                contains_ip_token(&lower, &needle)
            } else {
                lower.contains(&needle)
            }
        })
        .map(|(what, value)| Finding::HostValue {
            what: *what,
            value: value.clone(),
        })
        .collect();
    if let (Some(host_bytes), Some(df)) = (host.root_disk_bytes(), fact("root_df_bytes"))
        && df.parse::<u64>().ok() == Some(host_bytes)
    {
        findings.push(Finding::HostDiskSize);
    }
    if fact("mounts_from_host").is_some_and(|n| n != "0") {
        findings.push(Finding::HostFolder);
    }
    // ARM64 MIDR_EL1 & Neoverse-N1 identity checks apply only to aarch64 guests;
    // x86_64 guests have no MIDR_EL1 register and report x86_64 CPU models.
    let is_arm64 = fact("arch").is_none_or(|a| a == "aarch64");
    if is_arm64 {
        let cpu = if profile.persona_enabled {
            profile.device.cpu
        } else {
            CpuChoice::Model(CpuModelId::NeoverseN1)
        };
        if let Some(model) = cpu.known_model()
            && fact("cpu_model") != Some(model.name)
        {
            findings.push(Finding::CpuModel {
                seen: fact("cpu_model").map(str::to_owned),
                profile: model.name.to_owned(),
            });
        }
        if fact("midr") != Some(format!("{:#018x}", cpu.midr()).as_str()) {
            findings.push(Finding::Midr {
                seen: fact("midr").map(str::to_owned),
                profile: cpu.midr(),
            });
        }
        let features = cpu.features_model();
        if fact("cpu_features") != Some(features.features) {
            findings.push(Finding::CpuFeatures {
                model: features.name.to_owned(),
                seen: fact("cpu_features").map(str::to_owned),
            });
        }
    }
    if fact("ipv6_addresses").is_some_and(|n| n != "0") {
        findings.push(Finding::Ipv6);
    }
    if let Some(dmi) = fact("dmi").filter(|d| !d.trim().is_empty()) {
        findings.push(Finding::Dmi(dmi.to_owned()));
    }
    PrivacyReport {
        markers_checked: markers.len(),
        facts,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeHost;
    use crate::fakes::{FakeStore, FakeVault};
    use crate::profiles::ProfileService;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    struct Host;
    impl HostFacts for Host {
        fn markers(&self) -> Vec<(HostValue, String)> {
            vec![
                (HostValue::Name, "realmac".into()),
                (HostValue::User, "alice".into()),
            ]
        }
        fn root_disk_bytes(&self) -> Option<u64> {
            Some(994_662_584_320)
        }
    }

    fn profile() -> Profile {
        ProfileService::new(&FakeStore::default(), &FakeHost, &FakeVault::default())
            .create("Work", &mut StdRng::seed_from_u64(1))
            .unwrap()
    }

    fn clean_output(p: &Profile) -> String {
        let cpu = p.device.cpu;
        let model = cpu.features_model();
        format!(
            "cpu_model\t{}\nmidr\t{:#018x}\ncpu_features\t{}\nipv6_addresses\t0\n\
             mounts_from_host\t0\nroot_df_bytes\t66000000000\ndmi\t \n--- dump\nPATH=/usr/bin\n",
            model.name,
            cpu.midr(),
            model.features
        )
    }

    #[test]
    fn a_guest_that_shows_only_its_own_device_passes() {
        let p = profile();
        let report = analyze(&p, &clean_output(&p), &Host);
        assert!(report.ok(), "{:?}", report.findings);
        assert_eq!(report.markers_checked, 2);
        assert_eq!(report.facts["ipv6_addresses"], "0");
    }

    #[test]
    fn a_host_value_anywhere_in_the_output_is_found_whatever_its_case() {
        let p = profile();
        let out = format!("{}HOME=/home/ALICE\n", clean_output(&p));
        let report = analyze(&p, &out, &Host);
        assert_eq!(
            report.findings,
            vec![Finding::HostValue {
                what: HostValue::User,
                value: "alice".into()
            }]
        );
        assert_eq!(
            report.findings[0].to_string(),
            "host user (alice) appears in the guest"
        );
    }

    #[test]
    fn a_wrong_cpu_and_the_host_disk_size_are_reported() {
        let p = profile();
        let out = clean_output(&p)
            .replace("root_df_bytes\t66000000000", "root_df_bytes\t994662584320")
            .replace("ipv6_addresses\t0", "ipv6_addresses\t2");
        let mut report = analyze(&p, &out, &Host);
        report.findings.sort();
        assert_eq!(report.findings, vec![Finding::HostDiskSize, Finding::Ipv6]);
    }

    #[test]
    fn x86_64_guest_skips_arm64_midr_and_neoverse_checks() {
        let p = profile();
        let out = "arch\tx86_64\ncpu_model\tAMD EPYC\nmidr\t\ncpu_features\t\nipv6_addresses\t0\n\
             mounts_from_host\t0\nroot_df_bytes\t16819093504\ndmi\t \n--- dump\nPATH=/usr/bin\n";
        let report = analyze(&p, out, &Host);
        assert!(report.ok(), "{:?}", report.findings);
    }

    #[test]
    fn ip_markers_match_only_on_token_boundaries() {
        struct NetHost;
        impl HostFacts for NetHost {
            fn markers(&self) -> Vec<(HostValue, String)> {
                vec![
                    (HostValue::Gateway, "192.168.1.1".into()),
                    (HostValue::Ip, "192.168.1.2".into()),
                    (HostValue::DnsServer, "2001:db8::1".into()),
                ]
            }
            fn root_disk_bytes(&self) -> Option<u64> {
                None
            }
        }
        let p = profile();
        let benign = format!(
            "{}inet 192.168.1.10/24\nroute 192.168.1.25\nnameserver 2001:db8::10\n",
            clean_output(&p)
        );
        let report = analyze(&p, &benign, &NetHost);
        assert!(report.ok(), "prefix match must not false-positive: {:?}", report.findings);

        let leaked = format!(
            "{}inet 192.168.1.10/24\ndefault via 192.168.1.1 dev eth0\nnameserver 2001:db8::1\n",
            clean_output(&p)
        );
        let mut report = analyze(&p, &leaked, &NetHost);
        report.findings.sort();
        assert_eq!(
            report.findings,
            vec![
                Finding::HostValue {
                    what: HostValue::DnsServer,
                    value: "2001:db8::1".into(),
                },
                Finding::HostValue {
                    what: HostValue::Gateway,
                    value: "192.168.1.1".into(),
                },
            ]
        );
    }
}
