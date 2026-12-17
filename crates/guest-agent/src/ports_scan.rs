//! Passive scanner of listening user TCP sockets in `/proc/net/tcp` and
//! `/proc/net/tcp6`, matching socket inodes to `/proc/<pid>/comm`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

use anclav_domain::{GUEST_PORTS_MAX, GuestPort, is_reserved_port, sanitize_process_name};

/// `TCP_LISTEN` in `/proc/net/tcp{,6}`.
const TCP_LISTEN: &str = "0A";
/// First non-system account UID on Debian; `NOBODY` is unprivileged system.
const FIRST_UID: u32 = 1000;
const NOBODY: u32 = 65534;

/// One listening user socket parsed from `/proc/net/tcp` or `/proc/net/tcp6`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListeningSocket {
    pub port: u16,
    pub uid: u32,
    pub inode: u64,
}

/// Whether `uid` belongs to an ordinary user account (non-root, non-nobody).
const fn is_user_uid(uid: u32) -> bool {
    uid >= FIRST_UID && uid != NOBODY
}

/// Parses a `/proc/net/tcp` table and returns listening user sockets on
/// `127.0.0.1` or `0.0.0.0`.
pub fn parse_proc_tcp(text: &str) -> Vec<ListeningSocket> {
    parse_table(text, is_loopback_or_any_v4)
}

/// Parses a `/proc/net/tcp6` table and returns listening user sockets on
/// `::1`, `::`, `::ffff:127.0.0.1`, or `::ffff:0.0.0.0`.
pub fn parse_proc_tcp6(text: &str) -> Vec<ListeningSocket> {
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
        // Skip tx_queue:rx_queue, tr:tm->when, retrnsmt (3 columns).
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

/// `/proc/net/tcp` prints `in_addr.s_addr` as an 8-digit hex host-order u32.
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

/// `/proc/net/tcp6` prints four 8-digit hex host-order u32 words.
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

/// Scans `proc_root` (`/proc`) for user listening TCP sockets and resolves each
/// socket's process name from `/proc/<pid>/fd` + `/proc/<pid>/comm`.
#[cfg(test)]
pub fn scan_proc(proc_root: &Path) -> Vec<GuestPort> {
    PortScanner::default().scan(proc_root)
}

/// The listening ports, scanned again and again: a socket's process is looked up
/// (a walk of every process's open files) only for a socket not seen before, so
/// a dev server that keeps listening costs two small reads a scan.
#[derive(Debug, Default)]
pub struct PortScanner {
    /// Process names by socket inode, for the sockets of the last scan.
    names: HashMap<u64, String>,
}

impl PortScanner {
    pub fn scan(&mut self, proc_root: &Path) -> Vec<GuestPort> {
        let sockets = listening(proc_root);
        let wanted: HashSet<u64> = sockets.iter().map(|s| s.inode).filter(|&i| i != 0).collect();
        self.names.retain(|inode, _| wanted.contains(inode));
        let new: HashSet<u64> = wanted
            .iter()
            .copied()
            .filter(|i| !self.names.contains_key(i))
            .collect();
        if !new.is_empty() {
            self.names.extend(resolve_inodes(proc_root, &new));
        }
        by_port(sockets, &self.names)
    }
}

/// The ports listening now, without their processes (no walk of open files).
pub fn ports_now(proc_root: &Path) -> Vec<GuestPort> {
    by_port(listening(proc_root), &HashMap::new())
}

/// The user listening sockets of `/proc/net/tcp{,6}`.
fn listening(proc_root: &Path) -> Vec<ListeningSocket> {
    let mut sockets = Vec::new();
    if let Ok(v4) = std::fs::read_to_string(proc_root.join("net/tcp")) {
        sockets.extend(parse_proc_tcp(&v4));
    }
    if let Ok(v6) = std::fs::read_to_string(proc_root.join("net/tcp6")) {
        sockets.extend(parse_proc_tcp6(&v6));
    }
    sockets
}

/// The ports with their processes' names, one per port, at most [`GUEST_PORTS_MAX`].
fn by_port(sockets: Vec<ListeningSocket>, names: &HashMap<u64, String>) -> Vec<GuestPort> {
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

/// Maps socket inodes in `wanted` to their owning process's sanitized `comm`.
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
