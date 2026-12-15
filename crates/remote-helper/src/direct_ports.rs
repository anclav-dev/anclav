//! Passive zero-unsafe scanner of listening user TCP sockets in `/proc/net/tcp`
//! and `/proc/net/tcp6` for `DirectHost` VPS profiles (ADR 0032).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

use anclav_domain::{GUEST_PORTS_MAX, GuestPort, PortStatus, is_reserved_port, sanitize_process_name};

const TCP_LISTEN: &str = "0A";
const FIRST_UID: u32 = 1000;
const NOBODY: u32 = 65534;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ListeningSocket {
    pub port: u16,
    pub uid: u32,
    pub inode: u64,
}

const fn is_user_uid(uid: u32) -> bool {
    uid >= FIRST_UID && uid != NOBODY
}

pub(crate) fn parse_proc_tcp(text: &str) -> Vec<ListeningSocket> {
    parse_table(text, is_loopback_or_any_v4)
}

pub(crate) fn parse_proc_tcp6(text: &str) -> Vec<ListeningSocket> {
    parse_table(text, is_loopback_or_any_v6)
}

fn parse_table(text: &str, addr_ok: fn(&str) -> bool) -> Vec<ListeningSocket> {
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let mut fields = line.split_whitespace();
        let Some(_sl) = fields.next() else { continue };
        let Some(local) = fields.next() else { continue };
        let Some(_rem) = fields.next() else { continue };
        let Some(state) = fields.next() else { continue };
        if state != TCP_LISTEN {
            continue;
        }
        let Some(uid_str) = fields.nth(3) else { continue };
        let Some(_timeout) = fields.next() else { continue };
        let Some(inode_str) = fields.next() else { continue };
        let Ok(uid) = uid_str.parse::<u32>() else { continue };
        if !is_user_uid(uid) {
            continue;
        }
        let Some((ip_hex, port_hex)) = local.split_once(':') else {
            continue;
        };
        if !addr_ok(ip_hex) {
            continue;
        }
        let Ok(port) = u16::from_str_radix(port_hex, 16) else {
            continue;
        };
        if is_reserved_port(port) {
            continue;
        }
        let inode = inode_str.parse::<u64>().unwrap_or(0);
        out.push(ListeningSocket { port, uid, inode });
    }
    out
}

fn is_loopback_or_any_v4(hex: &str) -> bool {
    if hex.len() != 8 {
        return false;
    }
    let Ok(word) = u32::from_str_radix(hex, 16) else {
        return false;
    };
    let ip = Ipv4Addr::from(word.to_le_bytes());
    ip == Ipv4Addr::LOCALHOST || ip == Ipv4Addr::UNSPECIFIED
}

fn is_loopback_or_any_v6(hex: &str) -> bool {
    if hex.len() != 32 {
        return false;
    }
    let mut bytes = [0u8; 16];
    for (idx, chunk) in hex.as_bytes().chunks_exact(8).enumerate() {
        let Ok(s) = std::str::from_utf8(chunk) else {
            return false;
        };
        let Ok(word) = u32::from_str_radix(s, 16) else {
            return false;
        };
        bytes[idx * 4..idx * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    let ip = Ipv6Addr::from(bytes);
    if ip == Ipv6Addr::LOCALHOST || ip == Ipv6Addr::UNSPECIFIED {
        return true;
    }
    ip.to_ipv4_mapped()
        .is_some_and(|v4| v4 == Ipv4Addr::LOCALHOST || v4 == Ipv4Addr::UNSPECIFIED)
}

/// Scans `proc_root` (`/proc`) for listening user TCP sockets, skipping `ignore_port`
/// (the internal loopback bridge port for host `vault_proxy`).
pub(crate) fn scan_proc(proc_root: &Path, ignore_port: u16) -> Vec<GuestPort> {
    let mut sockets = Vec::new();
    if let Ok(v4) = std::fs::read_to_string(proc_root.join("net/tcp")) {
        sockets.extend(parse_proc_tcp(&v4));
    }
    if let Ok(v6) = std::fs::read_to_string(proc_root.join("net/tcp6")) {
        sockets.extend(parse_proc_tcp6(&v6));
    }
    sockets.retain(|s| s.port != ignore_port);
    if sockets.is_empty() {
        return Vec::new();
    }
    let wanted: HashSet<u64> = sockets.iter().map(|s| s.inode).filter(|&i| i != 0).collect();
    let names = resolve_inodes(proc_root, &wanted);
    let mut by_port: BTreeMap<u16, String> = BTreeMap::new();
    for sock in sockets {
        let name = names.get(&sock.inode).cloned().unwrap_or_default();
        by_port
            .entry(sock.port)
            .and_modify(|existing| {
                if existing.is_empty() && !name.is_empty() {
                    existing.clone_from(&name);
                }
            })
            .or_insert(name);
    }
    by_port
        .into_iter()
        .take(GUEST_PORTS_MAX)
        .filter_map(|(port, process)| GuestPort::new(port, &process).ok())
        .collect()
}

/// Merges live listening sockets with pinned ports for [`VmStatus::ports`].
pub(crate) fn merge_ports(scanned: &[GuestPort], pinned: &[u16]) -> Vec<PortStatus> {
    let pin_set: BTreeSet<u16> = pinned.iter().copied().collect();
    let mut map: BTreeMap<u16, PortStatus> = BTreeMap::new();
    for gp in scanned {
        map.insert(
            gp.port,
            PortStatus {
                guest_port: gp.port,
                process: gp.process.clone(),
                host_port: None,
                pinned: pin_set.contains(&gp.port),
                listening: true,
            },
        );
    }
    for &port in pinned {
        map.entry(port).or_insert(PortStatus {
            guest_port: port,
            process: String::new(),
            host_port: None,
            pinned: true,
            listening: false,
        });
    }
    map.into_values().collect()
}

fn resolve_inodes(proc_root: &Path, wanted: &HashSet<u64>) -> HashMap<u64, String> {
    let mut found = HashMap::new();
    if wanted.is_empty() {
        return found;
    }
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return found;
    };
    for entry in entries.flatten() {
        if found.len() >= wanted.len() {
            break;
        }
        let is_pid = entry
            .file_name()
            .to_str()
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if !is_pid {
            continue;
        }
        let dir = entry.path();
        let Ok(fds) = std::fs::read_dir(dir.join("fd")) else {
            continue;
        };
        let mut comm: Option<String> = None;
        for fd in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd.path()) else {
                continue;
            };
            let Some(inode) = target.to_str().and_then(parse_socket_link) else {
                continue;
            };
            if wanted.contains(&inode) && !found.contains_key(&inode) {
                let name = comm.get_or_insert_with(|| read_comm(&dir));
                found.insert(inode, name.clone());
            }
        }
    }
    found
}

fn parse_socket_link(target: &str) -> Option<u64> {
    target
        .strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse::<u64>()
        .ok()
}

fn read_comm(pid_dir: &Path) -> String {
    std::fs::read_to_string(pid_dir.join("comm"))
        .map(|s| sanitize_process_name(&s))
        .unwrap_or_default()
}
