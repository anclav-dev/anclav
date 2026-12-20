//! Moves of the host to another network that its interfaces alone do not show
//! (ADR 0035): most home and café routers hand out the same range, so a new
//! network can look like the old one. A thread watches the default gateway's
//! identity (its address and its hardware address) and the clock: when either
//! gateway part changes, or the wall clock ran ahead of the monotonic one (the
//! host slept, and may wake anywhere), it counts a move (`networks::moved`).

#[cfg(not(target_os = "macos"))]
use std::fs;
use std::net::Ipv4Addr;
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// How often the gateway and the clock are looked at: a move without a sleep is
/// seen within this long (an exposure the networks' own one-second view covers
/// when the address range changes too).
const WATCH: Duration = Duration::from_secs(2);
/// The wall clock running ahead of the monotonic one by more than this between
/// two looks means the host slept (the monotonic clock stops in sleep).
const SLEEP_JUMP: Duration = Duration::from_secs(5);

/// The default gateway as the host sees it: its address and hardware address.
pub(crate) type Gateway = (Ipv4Addr, String);

/// Someone asked for the networks' generation since the last look: the gateway is
/// read only then, so an idle machine runs no program on a timer.
static ASKED: AtomicBool = AtomicBool::new(true);

/// Starts the watch once per process, and marks the generation as asked for.
pub(crate) fn watch() {
    static STARTED: OnceLock<()> = OnceLock::new();
    ASKED.store(true, Ordering::Relaxed);
    STARTED.get_or_init(|| {
        // Without the thread a move is still seen when the address range or the
        // host's own address changes; nothing else depends on it.
        let _ = std::thread::Builder::new()
            .name("network-moves".into())
            .spawn(run);
    });
}

fn run() {
    let mut last = Look::now(default_gateway());
    loop {
        std::thread::sleep(WATCH);
        // The clocks are always looked at; the gateway only while the rule is in use.
        let gateway = if ASKED.swap(false, Ordering::Relaxed) {
            default_gateway()
        } else {
            None
        };
        let next = Look::now(gateway).after(&last);
        if last.moved_to(&next) {
            super::networks::moved();
        }
        last = next;
    }
}

/// One look at the gateway and the clocks.
#[derive(Debug, Clone)]
pub(crate) struct Look {
    pub gateway: Option<Gateway>,
    pub wall: SystemTime,
    pub mono: Instant,
}

impl Look {
    fn now(gateway: Option<Gateway>) -> Self {
        Self {
            gateway,
            wall: SystemTime::now(),
            mono: Instant::now(),
        }
    }

    /// The same, remembering `previous`'s gateway while none is seen (the Wi-Fi
    /// reconnecting), so the next one is compared with the last one known.
    pub(crate) fn after(mut self, previous: &Self) -> Self {
        if self.gateway.is_none() {
            self.gateway.clone_from(&previous.gateway);
        }
        self
    }

    /// Whether the host moved between `self` and `next`: another gateway (a gateway
    /// that went away and came back as the same one is no move), or a sleep.
    pub(crate) fn moved_to(&self, next: &Self) -> bool {
        let gateway = match (&self.gateway, &next.gateway) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        };
        let wall = next.wall.duration_since(self.wall).unwrap_or_default();
        let mono = next.mono.saturating_duration_since(self.mono);
        gateway || wall > mono + SLEEP_JUMP
    }
}

#[cfg(target_os = "macos")]
fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(target_os = "macos")]
fn default_gateway() -> Option<Gateway> {
    let ip = route_get_gateway(&output("/sbin/route", &["-n", "get", "default"])?)?;
    let mac = arp_mac_macos(&output("/usr/sbin/arp", &["-n", &ip.to_string()])?)?;
    Some((ip, mac))
}

#[cfg(not(target_os = "macos"))]
fn default_gateway() -> Option<Gateway> {
    let ip = proc_route_gateway(&fs::read_to_string("/proc/net/route").ok()?)?;
    let mac = proc_arp_mac(&fs::read_to_string("/proc/net/arp").ok()?, ip)?;
    Some((ip, mac))
}

/// The `gateway:` line of `route -n get default`.
#[cfg(any(target_os = "macos", test))]
fn route_get_gateway(text: &str) -> Option<Ipv4Addr> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("gateway:"))
        .and_then(|g| g.trim().parse().ok())
}

/// The hardware address in `arp -n <ip>`: `? (192.168.1.1) at aa:bb:cc:dd:ee:ff on en0 …`.
#[cfg(any(target_os = "macos", test))]
fn arp_mac_macos(text: &str) -> Option<String> {
    let mac = text.split(" at ").nth(1)?.split_whitespace().next()?;
    mac.contains(':').then(|| mac.to_ascii_lowercase())
}

/// `RTF_UP | RTF_GATEWAY` in `<linux/route.h>`: an active gateway route.
#[cfg(any(not(target_os = "macos"), test))]
const RTF_UP_GATEWAY: u32 = 0x3;
/// `ATF_COM` in `<linux/if_arp.h>`: a completed ARP entry with a valid hardware address.
#[cfg(any(not(target_os = "macos"), test))]
const ATF_COM: u32 = 0x2;

/// The active default route's gateway with the lowest metric in `/proc/net/route`
/// (little-endian hex).
#[cfg(any(not(target_os = "macos"), test))]
fn proc_route_gateway(text: &str) -> Option<Ipv4Addr> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.get(1) != Some(&"00000000") || f.get(7) != Some(&"00000000") {
                return None;
            }
            let raw = u32::from_str_radix(f.get(2)?, 16).ok()?;
            if raw == 0 {
                return None;
            }
            let flags = u32::from_str_radix(f.get(3)?, 16).ok()?;
            if (flags & RTF_UP_GATEWAY) != RTF_UP_GATEWAY {
                return None;
            }
            let metric: u32 = f.get(6)?.parse().ok()?;
            Some((metric, Ipv4Addr::from(raw.to_le_bytes())))
        })
        .min_by_key(|&(metric, _)| metric)
        .map(|(_, ip)| ip)
}

/// `ip`'s completed hardware address in `/proc/net/arp`.
#[cfg(any(not(target_os = "macos"), test))]
fn proc_arp_mac(text: &str, ip: Ipv4Addr) -> Option<String> {
    let want = ip.to_string();
    text.lines().skip(1).find_map(|l| {
        let mut f = l.split_whitespace();
        if f.next() != Some(want.as_str()) {
            return None;
        }
        let _hw_type = f.next()?;
        let flags_raw = f.next()?;
        let flags_hex = flags_raw
            .strip_prefix("0x")
            .or_else(|| flags_raw.strip_prefix("0X"))
            .unwrap_or(flags_raw);
        let flags = u32::from_str_radix(flags_hex, 16).ok()?;
        if (flags & ATF_COM) == 0 {
            return None;
        }
        let mac = f.next()?.to_ascii_lowercase();
        (mac.contains(':') && mac != "00:00:00:00:00:00").then_some(mac)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(gateway: Option<(&str, &str)>, wall_s: u64, mono: Instant) -> Look {
        Look {
            gateway: gateway.map(|(ip, mac)| (ip.parse().unwrap(), mac.to_owned())),
            wall: SystemTime::UNIX_EPOCH + Duration::from_secs(wall_s),
            mono,
        }
    }

    #[test]
    fn another_gateway_on_the_same_range_or_a_sleep_is_a_move() {
        let t = Instant::now();
        let home = look(Some(("192.168.1.1", "aa:bb:cc:00:00:01")), 1000, t);
        let still = look(Some(("192.168.1.1", "aa:bb:cc:00:00:01")), 1002, t + WATCH);
        assert!(!home.moved_to(&still));
        // Same address, another router: a café on the same default range.
        let cafe = look(Some(("192.168.1.1", "aa:bb:cc:00:00:99")), 1002, t + WATCH);
        assert!(home.moved_to(&cafe));
        let other_ip = look(Some(("192.168.0.1", "aa:bb:cc:00:00:01")), 1002, t + WATCH);
        assert!(home.moved_to(&other_ip));
        // The lid was closed for an hour: the monotonic clock barely moved.
        let woke = look(Some(("192.168.1.1", "aa:bb:cc:00:00:01")), 4600, t + WATCH);
        assert!(home.moved_to(&woke));
        // No gateway for a moment (Wi-Fi reconnecting): no move by itself, and the
        // next gateway is compared with the last one known.
        let gone = look(None, 1002, t + WATCH).after(&home);
        assert!(!home.moved_to(&gone));
        let then_cafe = look(Some(("192.168.1.1", "aa:bb:cc:00:00:99")), 1004, t + WATCH * 2).after(&gone);
        assert!(gone.moved_to(&then_cafe));
    }

    #[test]
    fn the_gateway_is_read_from_the_systems_tables() {
        let route = "   route to: default\ndestination: default\n       mask: default\n    gateway: 192.168.1.1\n  interface: en0\n";
        assert_eq!(route_get_gateway(route), Some(Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(
            arp_mac_macos("? (192.168.1.1) at AA:BB:CC:0:0:1 on en0 ifscope [ethernet]\n").as_deref(),
            Some("aa:bb:cc:0:0:1")
        );
        assert_eq!(arp_mac_macos("192.168.1.1 (192.168.1.1) -- no entry\n"), None);
        let proc_route = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
                          enp0s1\t0000A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\n\
                          enp0s1\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\n";
        assert_eq!(
            proc_route_gateway(proc_route),
            Some(Ipv4Addr::new(192, 168, 1, 1))
        );
        let arp = "IP address       HW type     Flags       HW address            Mask     Device\n\
                   192.168.1.1      0x1         0x2         aa:bb:cc:00:00:01     *        enp0s1\n";
        assert_eq!(
            proc_arp_mac(arp, Ipv4Addr::new(192, 168, 1, 1)).as_deref(),
            Some("aa:bb:cc:00:00:01")
        );
    }

    #[test]
    fn proc_arp_requires_completed_flag_and_non_zero_mac() {
        let ip = Ipv4Addr::new(192, 168, 1, 1);
        let incomplete = "IP address       HW type     Flags       HW address            Mask     Device\n\
                          192.168.1.1      0x1         0x0         00:00:00:00:00:00     *        enp0s1\n";
        assert_eq!(proc_arp_mac(incomplete, ip), None);

        let incomplete_with_mac = "IP address       HW type     Flags       HW address            Mask     Device\n\
                                   192.168.1.1      0x1         0x0         aa:bb:cc:00:00:01     *        enp0s1\n";
        assert_eq!(proc_arp_mac(incomplete_with_mac, ip), None);

        let complete_zero_mac = "IP address       HW type     Flags       HW address            Mask     Device\n\
                                 192.168.1.1      0x1         0x2         00:00:00:00:00:00     *        enp0s1\n";
        assert_eq!(proc_arp_mac(complete_zero_mac, ip), None);

        // Incomplete entry on one interface followed by a completed entry on another.
        let mixed = "IP address       HW type     Flags       HW address            Mask     Device\n\
                     192.168.1.1      0x1         0x0         00:00:00:00:00:00     *        eth0\n\
                     192.168.1.1      0x1         0x2         AA:BB:CC:00:00:02     *        wlan0\n";
        assert_eq!(proc_arp_mac(mixed, ip).as_deref(), Some("aa:bb:cc:00:00:02"));
    }

    #[test]
    fn proc_route_selects_lowest_metric_up_gateway_default_route() {
        let header = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n";
        let routes = format!(
            "{header}\
             eth0\t0000A8C0\t0103A8C0\t0003\t0\t0\t0\t00FFFFFF\n\
             tun1\t00000000\t0109000A\t0003\t0\t0\t0\t00000080\n\
             tun0\t00000000\t0100000A\t0001\t0\t0\t10\t00000000\n\
             eth2\t00000000\t0101000A\t0002\t0\t0\t5\t00000000\n\
             eth3\t00000000\t00000000\t0003\t0\t0\t1\t00000000\n\
             wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\n\
             eth1\t00000000\t0102A8C0\t0003\t0\t0\t100\t00000000\n"
        );
        assert_eq!(proc_route_gateway(&routes), Some(Ipv4Addr::new(192, 168, 2, 1)));

        // Only non-gateway or down default routes yields None.
        let no_valid = format!(
            "{header}\
             tun0\t00000000\t0100000A\t0001\t0\t0\t10\t00000000\n\
             eth2\t00000000\t0101000A\t0002\t0\t0\t5\t00000000\n"
        );
        assert_eq!(proc_route_gateway(&no_valid), None);
    }
}
