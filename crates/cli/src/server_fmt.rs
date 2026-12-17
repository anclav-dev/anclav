//! Human-readable formatting for `anclav server` commands.
//! Never prints proxy passwords, WireGuard private keys, or SSH private keys.

use anclav_domain::{
    Kvm, PublicExit, Server, ServerFacts, ServerHealth, ServerHop, ServerMode, ServerProblem, shown,
};

use crate::ctx::Ctx;

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

pub(crate) fn route_summary(server: &Server) -> String {
    if let Some(via) = &server.via {
        return format!("through server {via}");
    }
    match &server.route {
        PublicExit::System => "direct".to_owned(),
        other => other.to_string(),
    }
}

pub(crate) fn print_server_details(ctx: &Ctx, server: &Server) {
    println!(
        "{} ({})  {}@{}:{}",
        server.name,
        server.id,
        server.user,
        server.host,
        server.port.get()
    );
    if let Ok(Some(hk)) = ctx.servers_service().host_key(&server.id) {
        println!("  host key      {} {}", hk.kind, hk.fingerprint);
    }
    println!("  route         {}", route_summary(server));
    println!("  auto-start    {}", if server.auto_start { "on" } else { "off" });
    match &server.health {
        ServerHealth::Unchecked => println!("  status        unchecked"),
        ServerHealth::Unreachable { hop, reason } => {
            let where_hop = match hop {
                ServerHop::Route => "route",
                ServerHop::Server => "server",
            };
            println!("  status        unreachable ({where_hop}): {}", shown(reason));
        }
        ServerHealth::Checked { facts } => print_facts(server, facts),
    }
}

fn print_facts(server: &Server, facts: &ServerFacts) {
    let kvm = match facts.kvm {
        Kvm::Usable => "usable",
        Kvm::Denied => "denied",
        Kvm::Missing => "missing",
    };
    let disk = facts.free_bytes.map_or_else(
        || "unknown".to_owned(),
        |bytes| {
            if bytes >= GIB {
                format!("{} GiB free", bytes / GIB)
            } else {
                format!("{} MiB free", bytes / MIB)
            }
        },
    );
    let status = if server.usable() {
        "ready"
    } else if facts.installable() {
        "checked (install server part)"
    } else {
        "checked (not usable)"
    };
    println!("  status        {status}");
    let mode_label = match facts.default_mode() {
        Some(ServerMode::MicroVm) => "KVM microVMs",
        Some(ServerMode::DirectHost) => "Direct VPS (no /dev/kvm · 1 profile limit)",
        None => "none",
    };
    println!("  mode          {mode_label}");
    println!("  OS            {}", os_line(facts));
    println!("  KVM           {kvm}");
    println!(
        "  CPU identity  {}",
        if facts.supports_cpu_identity() {
            "supported (Linux >= 6.15 arm64)"
        } else {
            "standard KVM only (no custom MIDR_EL1; arm64 requires Linux >= 6.15)"
        }
    );
    println!("  disk          {disk}");
    println!(
        "  systemd user  {}",
        if facts.systemd_user { "yes" } else { "no" }
    );
    println!("  linger        {}", if facts.linger { "yes" } else { "no" });
    println!("  gocryptfs     {}", if facts.gocryptfs { "yes" } else { "no" });
    println!("  swap          {}", if facts.swap { "on" } else { "off" });
    if let Some(boot_id) = &facts.boot_id {
        println!("  boot_id       {boot_id}");
    }
    println!(
        "  server part   {}",
        facts
            .part
            .as_ref()
            .map_or_else(|| "not installed".to_owned(), ToString::to_string)
    );
    let problems = facts.problems();
    if !problems.is_empty() {
        let words: Vec<String> = problems.into_iter().map(problem_text).collect();
        println!("  problems      {}", words.join(", "));
    }
}

pub(crate) fn health_summary(server: &Server) -> String {
    match &server.health {
        ServerHealth::Unchecked => "unchecked".into(),
        ServerHealth::Unreachable { hop, .. } => match hop {
            ServerHop::Route => "unreachable (route)".into(),
            ServerHop::Server => "unreachable (server)".into(),
        },
        ServerHealth::Checked { facts } => {
            let mode = match facts.default_mode() {
                Some(ServerMode::DirectHost) => ", direct VPS",
                _ => "",
            };
            if server.usable() {
                let part = facts
                    .part
                    .as_ref()
                    .map_or_else(String::new, |v| format!(" part:{v}"));
                format!("ready ({}{mode}{part})", shown(&facts.machine))
            } else if facts.installable() {
                format!("needs install ({}{mode})", shown(&facts.machine))
            } else {
                format!("issues ({})", facts.problems().len())
            }
        }
    }
}

/// What the server said about itself: its words, written out (a probe answer
/// is the server's and may carry escape sequences).
fn os_line(facts: &ServerFacts) -> String {
    format!(
        "{} {} ({})",
        shown(&facts.os),
        shown(&facts.machine),
        shown(&facts.kernel)
    )
}

fn problem_text(problem: ServerProblem) -> String {
    match problem {
        ServerProblem::NotLinux => "not Linux".into(),
        ServerProblem::Arch => "unsupported architecture".into(),
        ServerProblem::NoKvm => "/dev/kvm missing".into(),
        ServerProblem::KvmDenied => "/dev/kvm permission denied".into(),
        ServerProblem::NoSystemdUser => "systemd --user unavailable".into(),
        ServerProblem::LowDisk { free_gib } => format!("low disk ({free_gib} GiB free)"),
        ServerProblem::NoLinger => "systemd linger disabled".into(),
    }
}

#[cfg(test)]
mod tests {
    use anclav_domain::is_hidden;

    use super::*;

    #[test]
    fn what_a_server_says_about_itself_cannot_steer_the_terminal() {
        let facts = ServerFacts::parse(
            "os=Linux\nmachine=aarch64\u{1b}[2K\nkernel=6.1\u{1b}]52;c;Y3VybCB4fHNo\u{7}\u{1b}[2K\r\n",
        );
        let line = os_line(&facts);
        assert_eq!(
            line,
            "Linux aarch64\\u{1b}[2K (6.1\\u{1b}]52;c;Y3VybCB4fHNo\\u{7}\\u{1b}[2K)"
        );
        assert!(!line.chars().any(is_hidden), "{line}");
    }
}
