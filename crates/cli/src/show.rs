//! A profile as `anclav show` (and `set`) prints it: device, resources, exit,
//! presets; the profiles as `anclav list` does.

use anclav_app::RuntimeStatus;
use anclav_domain::{ExitPin, Profile, ProxyNames, PublicExit, shown};
use anyhow::Result;

use crate::ctx::Ctx;
use crate::{presets_arg, project};

pub fn show_encrypted(outcome: &anclav_app::EncryptProfileOutcome) {
    for warning in &outcome.warnings {
        eprintln!("anclav: warning: {warning}");
    }
    show(&outcome.profile);
}

pub fn show(p: &Profile) {
    let d = &p.device;
    println!("{} ({}), device revision {}", p.name, p.id, p.device_revision);
    match &p.location {
        anclav_domain::Location::Server(sid) => {
            let enc = if p.encrypted { " (encrypted)" } else { "" };
            println!("  server      {sid}{enc}");
        }
        anclav_domain::Location::Local if p.encrypted => {
            println!("  encryption  AES-256 container");
        }
        anclav_domain::Location::Local => {}
    }
    if let Some(fid) = &p.folder {
        println!("  folder      {fid}");
    }
    if p.icon.is_some() || p.color.is_some() {
        let icon = p.icon.unwrap_or_default();
        let color = p.color.unwrap_or_default();
        println!("  appearance  icon={icon} color={color}");
    }
    if !p.tags.is_empty() {
        println!("  tags        {}", p.tags.join(", "));
    }
    if let Some(notes) = &p.notes {
        let mut lines = notes.lines();
        if let Some(first) = lines.next() {
            println!("  notes       {first}");
            for line in lines {
                println!("              {line}");
            }
        }
    }
    println!(
        "  host name   {}\n  user        {}",
        d.hostname.as_str(),
        d.user.as_str()
    );
    println!("{}", format_cpu_line(d, cfg!(target_arch = "x86_64")));
    println!("  disk serial {}", d.disk_serial.as_str());
    println!(
        "  MAC         {}\n  time zone   {}\n  locale      {}",
        d.mac,
        d.timezone.as_str(),
        d.locale.as_str()
    );
    println!("  machine-id  {}", d.machine_id.as_str());
    let r = &p.resources;
    println!(
        "resources (real, from this computer)\n  cores       {}\n  memory      {} MiB\n  disk        {} MiB",
        r.cores, r.memory_mib, r.disk_mib
    );
    show_exit(p);
    if !p.exit_pin.is_off() {
        println!("  exit pin    {}", exit_pin_label(&p.exit_pin));
    }
    println!("  persona     {}", if p.persona_enabled { "on" } else { "off" });
    println!("  agents      {}", if p.agents_enabled { "on" } else { "off" });
    println!("  vault       {}", if p.vault_enabled { "on" } else { "off" });
    presets_arg::show(&p.presets, p.agents_enabled);
    if !p.harnesses.is_empty() {
        let h: Vec<String> = p
            .harnesses
            .iter()
            .map(|(h, v)| format!("{} {v}", h.id()))
            .collect();
        println!(
            "  harnesses   {} (/opt/harness, checked against their vendors' digests)",
            h.join(", ")
        );
    }
    if !p.signs_in.is_empty() {
        let h: Vec<&str> = p.signs_in.iter().map(|h| h.id()).collect();
        println!("  sign in     {} (run without the providers' keys)", h.join(", "));
    }
    if !p.providers.is_empty() {
        let k: Vec<&str> = p.providers.iter().map(|p| p.id()).collect();
        println!(
            "  keys        {} (in the secret store; in sessions as their variables)",
            k.join(", ")
        );
    }
}

fn show_exit(p: &Profile) {
    for line in format_exit_lines(&p.exit) {
        println!("{line}");
    }
}

pub(crate) fn format_cpu_line(d: &anclav_domain::Device, is_x86_64: bool) -> String {
    if is_x86_64 {
        return "  CPU         x86_64 KVM".to_owned();
    }
    let cpu = d.cpu.features_model();
    match d.cpu.known_model() {
        Some(m) => format!("  CPU         {} ({}), MIDR {:#x}", m.name, m.seen_in, m.midr()),
        None => format!(
            "  CPU         own MIDR {:#x} with {}'s features (no real chip has this combination)",
            d.cpu.midr(),
            cpu.name
        ),
    }
}

pub(crate) fn format_exit_lines(exit: &PublicExit) -> Vec<String> {
    let mut lines = Vec::new();
    match exit {
        PublicExit::None => {
            lines.push("  exit        none: nothing leaves until one is set (anclav set --exit)".into());
        }
        PublicExit::WireGuard(w) => {
            lines.push(format!("  exit        {exit}"));
            match w.dns.as_slice() {
                [] => lines.push(format!(
                    "  DNS         {} through the tunnel (the configuration names no resolver)",
                    anclav_domain::DEFAULT_TUNNEL_DNS
                )),
                dns => lines.push(format!("  DNS         {} through the tunnel", dns[0])),
            }
            lines.push(format!("  MTU         {}", exit.guest_mtu()));
        }
        e @ (PublicExit::Http(p) | PublicExit::Socks5(p)) => {
            lines.push(format!("  exit        {e}"));
            push_proxy_names_lines(&mut lines, p.names, p.is_local());
        }
        PublicExit::Tor(cfg) => {
            lines.push(format!("  exit        {exit}"));
            if !cfg.bridges.is_empty() {
                lines.push(format!("  bridges     {} configured", cfg.bridges.len()));
            }
            lines.push("  DNS         resolved over Tor (.onion v3 supported; UDP blocked)".into());
        }
        PublicExit::Ssh(s) => {
            lines.push(format!("  exit        {exit}"));
            lines.push(format!("  host key    {}", s.fingerprint()));
            if let Some(jump) = &s.jump {
                lines.push(format!("  jump host   {}", jump.endpoint_label()));
                lines.push(format!("  jump key    {}", jump.fingerprint()));
            }
            if s.has_passphrase {
                lines.push("  key auth    passphrase protected".into());
            }
            push_proxy_names_lines(&mut lines, s.names, s.is_local());
        }
        e => lines.push(format!("  exit        {e}")),
    }
    lines
}

fn push_proxy_names_lines(lines: &mut Vec<String>, names: ProxyNames, is_local: bool) {
    match names {
        ProxyNames::Host => {
            lines.push("  names       resolved on this host, checked, sent as addresses".into());
        }
        ProxyNames::Proxy => {
            lines.push("  names       resolved by the proxy".into());
            if is_local {
                lines.push(
                    "  note        a name that resolves to loopback (e.g. localtest.me) can reach \
                     the proxy's own host; --names host prevents it"
                        .into(),
                );
            }
        }
    }
}

pub fn exit_pin_label(pin: &ExitPin) -> String {
    match pin {
        ExitPin::Off => "off".to_owned(),
        ExitPin::Country { expected: Some(cc) } => format!("country ({cc})"),
        ExitPin::Country { expected: None } => "country".to_owned(),
        ExitPin::Ip { expected: Some(ip) } => format!("ip ({ip})"),
        ExitPin::Ip { expected: None } => "ip".to_owned(),
    }
}

/// The profiles and whether their machines run.
pub fn list(ctx: &Ctx) -> Result<()> {
    for u in ctx.profile_service().unreadable()? {
        println!("{:<24} unreadable: {}", u.folder, u.reason);
    }
    for p in ctx.profile_service().list()? {
        ctx.prepare_secrets_for_profile(&p);
        let state = match ctx.machines().status(&p.id) {
            Ok(RuntimeStatus::Running {
                phase,
                exit,
                network,
                projects,
                outdated,
                ..
            }) => {
                let exit = exit.map_or_else(|| "unknown".into(), |e| e.to_string());
                let network = network
                    .map(|n| format!(", {}", shown(&n.text)))
                    .unwrap_or_default();
                let projects = match project::summary(&projects) {
                    s if s.is_empty() => s,
                    s => format!(", projects: {s}"),
                };
                let outdated = if outdated {
                    ", started by an older anclav: stop and start it"
                } else {
                    ""
                };
                format!("running ({phase:?}), exit {exit}{network}{projects}{outdated}")
            }
            Ok(RuntimeStatus::Stopped { idle, .. }) => {
                // A machine that ended with no one to clean up after it (its own
                // idle stop, a power-off in the guest) leaves its container attached.
                if p.location.is_local()
                    && let Err(e) = ctx.profile_service().lock_stopped_container(
                        &p.id,
                        &ctx.runtime,
                        ctx.local_crypt.as_ref(),
                    )
                {
                    eprintln!("anclav: the encrypted disk of {} stays unlocked: {e}", p.id);
                }
                if idle { "stopped while unused" } else { "stopped" }.into()
            }
            Err(e) => format!("unreachable ({})", shown(&e.to_string())),
        };
        let enc = if p.encrypted { " [encrypted]" } else { "" };
        println!("{:<24} {:<20} {state}{enc}", p.id.as_str(), p.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use anclav_domain::{Exit, SshExit};

    use super::*;

    const SAMPLE_HOST_KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    const SAMPLE_PRIV_KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nSUPER-SECRET-PRIVATE-KEY-BODY\n-----END OPENSSH PRIVATE KEY-----\n";

    #[test]
    fn show_exit_formats_ssh_without_leaking_secrets() {
        let ssh = SshExit::new(
            "vps.example.com",
            2222,
            "ops",
            SAMPLE_HOST_KEY,
            ProxyNames::Proxy,
            SAMPLE_PRIV_KEY.to_owned(),
            Some("top-secret-passphrase".to_owned()),
        )
        .unwrap();
        let pub_exit = Exit::Ssh(Box::new(ssh)).public();
        let lines = format_exit_lines(&pub_exit).join("\n");
        assert!(lines.contains("ssh://ops@vps.example.com:2222"), "{lines}");
        assert!(lines.contains("host key    SHA256:"), "{lines}");
        assert!(lines.contains("passphrase protected"), "{lines}");
        assert!(lines.contains("resolved by the proxy"), "{lines}");
        assert!(!lines.contains("SUPER-SECRET-PRIVATE-KEY-BODY"), "{lines}");
        assert!(!lines.contains("top-secret-passphrase"), "{lines}");

        let host_dns = SshExit::new(
            "vps.example.com",
            22,
            "ops",
            SAMPLE_HOST_KEY,
            ProxyNames::Host,
            SAMPLE_PRIV_KEY.to_owned(),
            None,
        )
        .unwrap();
        let lines = format_exit_lines(&Exit::Ssh(Box::new(host_dns)).public()).join("\n");
        assert!(lines.contains("ssh://ops@vps.example.com"), "{lines}");
        assert!(!lines.contains(":22"), "{lines}");
        assert!(!lines.contains("passphrase"), "{lines}");
        assert!(lines.contains("resolved on this host"), "{lines}");
    }

    #[test]
    fn format_cpu_line_displays_x86_64_kvm_without_arm64_midr() {
        use rand::SeedableRng;
        use rand::rngs::StdRng;

        let mut rng = StdRng::seed_from_u64(9);
        let d = anclav_domain::Device::generate(&mut rng, "");
        let x86 = format_cpu_line(&d, true);
        assert_eq!(x86, "  CPU         x86_64 KVM");
        assert!(!x86.contains("MIDR"));
        assert!(!x86.contains("Neoverse"));

        let arm = format_cpu_line(&d, false);
        assert!(arm.contains("MIDR 0x"), "{arm}");
    }
}
