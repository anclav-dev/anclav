//! A profile as `anclav show` (and `set`) prints it: device, resources, exit,
//! presets; the profiles as `anclav list` does.

use anclav_app::RuntimeStatus;
use anclav_domain::{ExitPin, Profile, ProxyNames, PublicExit};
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
    let cpu = d.cpu.features_model();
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
    match d.cpu.known_model() {
        Some(m) => println!("  CPU         {} ({}), MIDR {:#x}", m.name, m.seen_in, m.midr()),
        None => println!(
            "  CPU         own MIDR {:#x} with {}'s features (no real chip has this combination)",
            d.cpu.midr(),
            cpu.name
        ),
    }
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
    match &p.exit {
        PublicExit::None => {
            println!("  exit        none: nothing leaves until one is set (anclav set --exit)");
        }
        PublicExit::WireGuard(w) => {
            println!("  exit        {}", p.exit);
            match w.dns.as_slice() {
                [] => println!(
                    "  DNS         {} through the tunnel (the configuration names no resolver)",
                    anclav_domain::DEFAULT_TUNNEL_DNS
                ),
                dns => println!("  DNS         {} through the tunnel", dns[0]),
            }
            println!("  MTU         {}", p.exit.guest_mtu());
        }
        e @ (PublicExit::Http(p) | PublicExit::Socks5(p)) => {
            println!("  exit        {e}");
            match p.names {
                ProxyNames::Host => {
                    println!("  names       resolved on this host, checked, sent as addresses");
                }
                ProxyNames::Proxy => {
                    println!("  names       resolved by the proxy");
                    if p.is_local() {
                        println!(
                            "  note        a name that resolves to loopback (e.g. localtest.me) can reach \
                             the proxy's own host; --names host prevents it"
                        );
                    }
                }
            }
        }
        PublicExit::Tor(cfg) => {
            println!("  exit        {}", p.exit);
            if !cfg.bridges.is_empty() {
                println!("  bridges     {} configured", cfg.bridges.len());
            }
            println!("  DNS         resolved over Tor (.onion v3 supported; UDP blocked)");
        }
        e => println!("  exit        {e}"),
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
        let state = match ctx.machines().status(&p.id)? {
            RuntimeStatus::Running {
                phase,
                exit,
                network,
                projects,
                outdated,
                ..
            } => {
                let exit = exit.map_or_else(|| "unknown".into(), |e| e.to_string());
                let network = network.map(|n| format!(", {}", n.text)).unwrap_or_default();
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
            RuntimeStatus::Stopped { idle: true, .. } => "stopped while unused".into(),
            RuntimeStatus::Stopped { .. } => "stopped".into(),
        };
        let enc = if p.encrypted { " [encrypted]" } else { "" };
        println!("{:<24} {:<20} {state}{enc}", p.id.as_str(), p.name);
    }
    Ok(())
}
