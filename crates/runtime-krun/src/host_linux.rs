//! Linux host marker collection for privacy verification: reads `/proc/cpuinfo`,
//! `/sys/class/dmi/id/*`, `/etc/resolv.conf`, `/proc/net/route`, and `ip -o addr`/`ip -o link`.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "Linux marker parsers tested on all Unix hosts")
)]

use std::net::Ipv4Addr;
#[cfg(target_os = "linux")]
use std::path::Path;

#[cfg(target_os = "linux")]
use anclav_app::HostValue;

#[cfg(target_os = "linux")]
use super::output;

#[cfg(target_os = "linux")]
pub(super) fn collect(m: &mut Vec<(HostValue, String)>) {
    if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
        for cpu in parse_cpuinfo(&cpuinfo) {
            m.push((HostValue::Cpu, cpu));
        }
    }
    for field in ["sys_vendor", "board_vendor", "product_name"] {
        if let Some(val) = read_dmi_field(field) {
            m.push((HostValue::Maker, val));
        }
    }
    for field in ["product_serial", "board_serial", "product_uuid"] {
        if let Some(val) = read_dmi_field(field) {
            m.push((HostValue::Serial, val));
        }
    }
    for resolv_path in ["/etc/resolv.conf", "/run/systemd/resolve/resolv.conf"] {
        if let Ok(text) = std::fs::read_to_string(resolv_path) {
            for dns in parse_resolv_conf(&text) {
                m.push((HostValue::DnsServer, dns));
            }
        }
    }
    if let Ok(route) = std::fs::read_to_string("/proc/net/route") {
        for gw in parse_proc_net_route(&route) {
            m.push((HostValue::Gateway, gw));
        }
    }
    for ip in parse_ip_addr(&output("ip", &["-o", "addr"])) {
        m.push((HostValue::Ip, ip));
    }
    for mac in parse_ip_link(&output("ip", &["-o", "link"])) {
        m.push((HostValue::Mac, mac));
    }
}

#[cfg(target_os = "linux")]
fn read_dmi_field(name: &str) -> Option<String> {
    let raw = std::fs::read_to_string(Path::new("/sys/class/dmi/id").join(name)).ok()?;
    clean_dmi_value(&raw)
}

pub(super) fn clean_dmi_value(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.is_empty()
        || matches!(
            v.to_ascii_lowercase().as_str(),
            "none"
                | "n/a"
                | "default string"
                | "not specified"
                | "to be filled by o.e.m."
                | "system manufacturer"
                | "system product name"
        )
    {
        return None;
    }
    Some(v.to_owned())
}

pub(super) fn parse_cpuinfo(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some((key, val)) = line.split_once(':')
            && matches!(key.trim(), "model name" | "Model" | "Hardware")
        {
            let v = val.trim();
            if !v.is_empty() {
                out.push(v.to_owned());
            }
        }
    }
    out
}

pub(super) fn parse_resolv_conf(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if parts.next() == Some("nameserver")
            && let Some(ip) = parts.next()
            && !ip.starts_with("127.")
            && ip != "::1"
        {
            out.push(ip.to_owned());
        }
    }
    out
}

pub(super) fn parse_proc_net_route(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 3
            && cols[1] == "00000000"
            && cols[2] != "00000000"
            && let Ok(raw) = u32::from_str_radix(cols[2], 16)
        {
            out.push(Ipv4Addr::from(raw.to_ne_bytes()).to_string());
        }
    }
    out
}

pub(super) fn parse_ip_addr(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        while let Some(w) = words.next() {
            if matches!(w, "inet" | "inet6")
                && let Some(cidr) = words.next()
                && let Some(ip) = cidr.split('/').next()
                && !ip.starts_with("127.")
                && ip != "::1"
            {
                out.push(ip.to_owned());
            }
        }
    }
    out
}

pub(super) fn parse_ip_link(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        while let Some(w) = words.next() {
            if w == "link/ether"
                && let Some(mac) = words.next()
                && mac != "00:00:00:00:00:00"
                && mac != "ff:ff:ff:ff:ff:ff"
            {
                out.push(mac.to_owned());
            }
        }
    }
    out
}
