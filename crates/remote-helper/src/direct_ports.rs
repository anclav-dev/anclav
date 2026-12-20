//! Passive zero-unsafe scanner of listening user TCP sockets in `/proc/net/tcp`
//! and `/proc/net/tcp6` for `DirectHost` VPS profiles (ADR 0032).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

use anclav_domain::{GUEST_PORTS_MAX, GuestPort, PortStatus, is_reserved_port, sanitize_process_name};

const TCP_LISTEN: &str = "0A";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ListeningSocket {
    pub port: u16,
    pub uid: u32,
    pub inode: u64,
}

pub(crate) fn parse_proc_tcp(text: &str, own_uid: u32) -> Vec<ListeningSocket> {
    parse_table(text, own_uid, is_loopback_or_any_v4)
}

pub(crate) fn parse_proc_tcp6(text: &str, own_uid: u32) -> Vec<ListeningSocket> {
    parse_table(text, own_uid, is_loopback_or_any_v6)
}

fn parse_table(text: &str, own_uid: u32, addr_ok: fn(&str) -> bool) -> Vec<ListeningSocket> {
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
        if uid != own_uid {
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

/// Scans `proc_root` (`/proc`) for listening TCP sockets owned by `own_uid`,
/// skipping `ignore_port` (the internal loopback bridge port for host `vault_proxy`).
pub(crate) fn scan_proc(proc_root: &Path, ignore_port: u16, own_uid: u32) -> Vec<GuestPort> {
    let mut sockets = Vec::new();
    if let Ok(v4) = std::fs::read_to_string(proc_root.join("net/tcp")) {
        sockets.extend(parse_proc_tcp(&v4, own_uid));
    }
    if let Ok(v6) = std::fs::read_to_string(proc_root.join("net/tcp6")) {
        sockets.extend(parse_proc_tcp6(&v6, own_uid));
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

#[cfg(test)]
mod tests {
    use super::*;

    const TCP_FIXTURE: &str = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 10001 1
   1: 0100007F:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 10002 1
   2: 00000000:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10003 1
   3: 0100007F:1F40 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 10004 1
   4: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000 65534        0 10005 1
   5: 0100007F:170C 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 10006 1
   6: 0100007F:2328 00000000:0000 01 00000000:00000000 00:00000000 00000000     0        0 10007 1
";

    const TCP6_FIXTURE: &str = "\
  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000001000000:1F41 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 20001 1
   1: 0000000000000000FFFF00000100007F:1F42 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 20002 1
   2: 00000000000000000000000000000000:1F43 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 20003 1
";

    #[test]
    fn filters_strictly_by_own_uid_including_root_and_excluding_other_users() {
        // Root (uid 0) sees its own non-reserved ports (3000, 8001), skips reserved
        // ports (22, 5900), non-listen sockets (9000), and all other UIDs.
        let v4_root: Vec<(u16, u32)> = parse_proc_tcp(TCP_FIXTURE, 0)
            .into_iter()
            .map(|s| (s.port, s.uid))
            .collect();
        assert_eq!(v4_root, vec![(3000, 0)]);

        let v6_root: Vec<(u16, u32)> = parse_proc_tcp6(TCP6_FIXTURE, 0)
            .into_iter()
            .map(|s| (s.port, s.uid))
            .collect();
        assert_eq!(v6_root, vec![(8001, 0)]);

        // Regular user (uid 1000) sees only uid 1000's ports (5173, 8002), never uid 0 or uid 1001.
        let v4_user: Vec<(u16, u32)> = parse_proc_tcp(TCP_FIXTURE, 1000)
            .into_iter()
            .map(|s| (s.port, s.uid))
            .collect();
        assert_eq!(v4_user, vec![(5173, 1000)]);

        let v6_user: Vec<(u16, u32)> = parse_proc_tcp6(TCP6_FIXTURE, 1000)
            .into_iter()
            .map(|s| (s.port, s.uid))
            .collect();
        assert_eq!(v6_user, vec![(8002, 1000)]);
    }

    #[test]
    fn scan_proc_scopes_discovered_ports_to_own_uid_and_skips_ignore_port() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("net")).unwrap();
        std::fs::write(root.join("net/tcp"), TCP_FIXTURE).unwrap();
        std::fs::write(root.join("net/tcp6"), TCP6_FIXTURE).unwrap();

        let root_pid = root.join("111");
        std::fs::create_dir_all(root_pid.join("fd")).unwrap();
        std::fs::write(root_pid.join("comm"), "root-app\n").unwrap();
        std::os::unix::fs::symlink("socket:[10002]", root_pid.join("fd/3")).unwrap();

        let user_pid = root.join("222");
        std::fs::create_dir_all(user_pid.join("fd")).unwrap();
        std::fs::write(user_pid.join("comm"), "vite\n").unwrap();
        std::os::unix::fs::symlink("socket:[10003]", user_pid.join("fd/4")).unwrap();

        assert_eq!(
            scan_proc(root, 8001, 0),
            vec![GuestPort::new(3000, "root-app").unwrap()]
        );
        assert_eq!(
            scan_proc(root, 8002, 1000),
            vec![GuestPort::new(5173, "vite").unwrap()]
        );
    }
}
