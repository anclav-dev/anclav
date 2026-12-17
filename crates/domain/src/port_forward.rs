//! One-way host port bridge types and pinned-port validation (ADR 0023).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

/// Maximum listening TCP ports reported by the guest agent at once.
pub const GUEST_PORTS_MAX: usize = 64;
/// Maximum pinned ports saved on a single profile.
pub const PINNED_PORTS_MAX: usize = 32;
/// Maximum characters kept for a listening process's name.
pub const PORT_PROCESS_MAX: usize = 32;

/// Privileged system ports (`1..=1023`), internal guest SSH/display ports, and
/// high-risk local daemon ports never exposed for host forwarding.
const RESERVED_PRIVILEGED_END: u16 = 1023;
const RESERVED_ALT_SSH: u16 = 2222;
const RESERVED_DOCKER_PLAIN: u16 = 2375;
const RESERVED_DOCKER_TLS: u16 = 2376;
const RESERVED_VNC_START: u16 = 5900;
const RESERVED_VNC_END: u16 = 5910;
const RESERVED_DEVTOOLS: u16 = 9222;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PortError {
    #[error("port must be between 1 and 65535")]
    ZeroPort,
    #[error("port {port} is reserved for machine internals")]
    ReservedPort { port: u16 },
    #[error("at most {max} pinned ports are allowed per profile")]
    TooManyPinned { max: usize },
}

/// Privileged, internal, or high-risk service ports that are never listed, pinned, or forwarded.
pub const fn is_reserved_port(port: u16) -> bool {
    port <= RESERVED_PRIVILEGED_END
        || port == RESERVED_ALT_SSH
        || port == RESERVED_DOCKER_PLAIN
        || port == RESERVED_DOCKER_TLS
        || (port >= RESERVED_VNC_START && port <= RESERVED_VNC_END)
        || port == RESERVED_DEVTOOLS
}

/// One listening TCP server detected inside the guest. Its process name is
/// the guest's word: made plain again when the host reads it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GuestPort {
    pub port: u16,
    #[serde(deserialize_with = "plain_process_name")]
    pub process: String,
}

fn plain_process_name<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    String::deserialize(d).map(|raw| sanitize_process_name(&raw))
}

impl GuestPort {
    /// Builds a validated guest port entry with a bounded, plain-text process name.
    pub fn new(port: u16, process: &str) -> Result<Self, PortError> {
        validate_port(port)?;
        Ok(Self {
            port,
            process: sanitize_process_name(process),
        })
    }
}

/// Live state of one guest server port as observed by the VMM and shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortStatus {
    pub guest_port: u16,
    #[serde(default)]
    pub process: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_port: Option<u16>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// True when a server is currently listening on `guest_port` inside the machine.
    #[serde(default)]
    pub listening: bool,
}

/// Ensures `port` is a valid non-reserved TCP port (`1..=65535`, excluding internal SSH/VNC).
pub const fn validate_port(port: u16) -> Result<u16, PortError> {
    if port == 0 {
        return Err(PortError::ZeroPort);
    }
    if is_reserved_port(port) {
        return Err(PortError::ReservedPort { port });
    }
    Ok(port)
}

/// Unicode bidi override/isolate and zero-width format characters stripped from process names.
const fn is_hidden_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'
    )
}

/// Plain-text process name: printable characters only (no controls, bidi, or zero-width chars),
/// trimmed and bounded.
pub fn sanitize_process_name(raw: &str) -> String {
    raw.chars()
        .filter(|&c| !c.is_control() && !is_hidden_format_char(c))
        .collect::<String>()
        .trim()
        .chars()
        .take(PORT_PROCESS_MAX)
        .collect()
}

/// Validates, deduplicates, and sorts a profile's pinned TCP ports.
pub fn normalize_pinned_ports(ports: &[u16]) -> Result<Vec<u16>, PortError> {
    let mut normalized = Vec::with_capacity(ports.len());
    for &port in ports {
        normalized.push(validate_port(port)?);
    }
    normalized.sort_unstable();
    normalized.dedup();
    if normalized.len() > PINNED_PORTS_MAX {
        return Err(PortError::TooManyPinned {
            max: PINNED_PORTS_MAX,
        });
    }
    Ok(normalized)
}

/// Adds or removes `port` from `current`, returning a validated, sorted, deduplicated list.
pub fn set_pinned_port(current: &[u16], port: u16, pinned: bool) -> Result<Vec<u16>, PortError> {
    validate_port(port)?;
    let mut next: Vec<u16> = current
        .iter()
        .copied()
        .filter(|&p| !is_reserved_port(p) && p != port)
        .collect();
    if pinned {
        next.push(port);
    }
    normalize_pinned_ports(&next)
}

/// Deserializes `Profile::pinned_ports`, dropping zeroes and reserved ports, sorting,
/// deduplicating, and capping at [`PINNED_PORTS_MAX`].
pub(crate) fn deserialize_pinned_ports<'de, D>(deserializer: D) -> Result<Vec<u16>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<u16>::deserialize(deserializer)?;
    let mut out: Vec<u16> = raw.into_iter().filter(|&p| !is_reserved_port(p)).collect();
    out.sort_unstable();
    out.dedup();
    out.truncate(PINNED_PORTS_MAX);
    Ok(out)
}

/// Combines live listening/forwarded ports from a running VMM with the profile's
/// saved `pinned_ports`, so pinned ports stay visible even before their server starts.
pub fn merge_ports(live: &[PortStatus], pinned: &[u16]) -> Vec<PortStatus> {
    let mut by_port: BTreeMap<u16, PortStatus> = BTreeMap::new();
    for entry in live {
        if is_reserved_port(entry.guest_port) {
            continue;
        }
        by_port.insert(
            entry.guest_port,
            PortStatus {
                guest_port: entry.guest_port,
                process: sanitize_process_name(&entry.process),
                host_port: entry.host_port,
                pinned: entry.pinned,
                listening: entry.listening,
            },
        );
    }
    for &port in pinned {
        if is_reserved_port(port) {
            continue;
        }
        by_port
            .entry(port)
            .and_modify(|e| e.pinned = true)
            .or_insert_with(|| PortStatus {
                guest_port: port,
                process: String::new(),
                host_port: None,
                pinned: true,
                listening: false,
            });
    }
    by_port.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_port_validates_port_and_strips_control_bidi_and_zero_width_chars() {
        assert_eq!(GuestPort::new(0, "node"), Err(PortError::ZeroPort));
        assert_eq!(
            GuestPort::new(22, "sshd"),
            Err(PortError::ReservedPort { port: 22 })
        );
        assert_eq!(
            GuestPort::new(2222, "sshd"),
            Err(PortError::ReservedPort { port: 2222 })
        );
        assert_eq!(
            GuestPort::new(5900, "Xvnc"),
            Err(PortError::ReservedPort { port: 5900 })
        );
        assert_eq!(
            GuestPort::new(5910, "Xvnc"),
            Err(PortError::ReservedPort { port: 5910 })
        );
        for blocked in [1u16, 80, 443, 1023, 2375, 2376, 9222] {
            assert_eq!(
                GuestPort::new(blocked, "daemon"),
                Err(PortError::ReservedPort { port: blocked })
            );
        }
        assert!(GuestPort::new(1024, "app").is_ok());

        let entry = GuestPort::new(
            5173,
            "  vite\n\x1b[31m\u{202e}evit\u{200b}\u{2066}\u{061c}\u{feff}  ",
        )
        .unwrap();
        assert_eq!(entry.port, 5173);
        assert_eq!(entry.process, "vite[31mevit");

        let long = GuestPort::new(3000, &"a".repeat(60)).unwrap();
        assert_eq!(long.process.len(), PORT_PROCESS_MAX);
    }

    #[test]
    fn pinned_ports_normalize_dedup_sort_reject_reserved_and_cap() {
        assert_eq!(
            normalize_pinned_ports(&[8000, 3000, 5173, 3000]),
            Ok(vec![3000, 5173, 8000])
        );
        assert_eq!(normalize_pinned_ports(&[0, 3000]), Err(PortError::ZeroPort));
        assert_eq!(
            normalize_pinned_ports(&[22, 3000]),
            Err(PortError::ReservedPort { port: 22 })
        );
        assert_eq!(
            normalize_pinned_ports(&[5905]),
            Err(PortError::ReservedPort { port: 5905 })
        );

        let too_many: Vec<u16> = (3000..3000 + u16::try_from(PINNED_PORTS_MAX + 1).unwrap()).collect();
        assert_eq!(
            normalize_pinned_ports(&too_many),
            Err(PortError::TooManyPinned {
                max: PINNED_PORTS_MAX
            })
        );
    }

    #[test]
    fn set_pinned_port_adds_removes_and_rejects_reserved() {
        let added = set_pinned_port(&[8000, 3000], 5173, true).unwrap();
        assert_eq!(added, vec![3000, 5173, 8000]);
        let same = set_pinned_port(&added, 5173, true).unwrap();
        assert_eq!(same, vec![3000, 5173, 8000]);
        let removed = set_pinned_port(&same, 5173, false).unwrap();
        assert_eq!(removed, vec![3000, 8000]);
        assert_eq!(set_pinned_port(&[], 0, true), Err(PortError::ZeroPort));
        assert_eq!(
            set_pinned_port(&[], 22, true),
            Err(PortError::ReservedPort { port: 22 })
        );
    }

    #[test]
    fn a_guest_process_name_is_made_plain_when_the_host_reads_it() {
        let json = "{\"port\": 8000, \"process\": \"\\u001b]52;c;aGk=\\u0007node\\u202e\"}";
        let port: GuestPort = serde_json::from_str(json).unwrap();
        assert_eq!(port.process, "]52;c;aGk=node");
    }

    #[test]
    fn merge_ports_combines_live_and_offline_pinned_with_explicit_listening_flag() {
        let live = vec![
            PortStatus {
                guest_port: 8000,
                process: "python3".into(),
                host_port: None,
                pinned: false,
                listening: true,
            },
            PortStatus {
                guest_port: 3000,
                process: "node".into(),
                host_port: Some(3000),
                pinned: true,
                listening: true,
            },
        ];
        let merged = merge_ports(&live, &[22, 5173, 3000]);
        assert_eq!(
            merged,
            vec![
                PortStatus {
                    guest_port: 3000,
                    process: "node".into(),
                    host_port: Some(3000),
                    pinned: true,
                    listening: true,
                },
                PortStatus {
                    guest_port: 5173,
                    process: String::new(),
                    host_port: None,
                    pinned: true,
                    listening: false,
                },
                PortStatus {
                    guest_port: 8000,
                    process: "python3".into(),
                    host_port: None,
                    pinned: false,
                    listening: true,
                },
            ]
        );
    }
}
