//! `anclav probe`: prints the privacy check (`anclav_app::privacy_check`, the same
//! one the app runs).

use anclav_app::privacy_check;
use anclav_domain::Profile;
use anclav_runtime_krun::HostMarkers;
use anclav_ssh::SshShell;
use anyhow::Result;

use crate::ctx::Ctx;

/// Fails when a value of this host shows in the machine.
pub fn run(ctx: &Ctx, profile: &Profile) -> Result<()> {
    let shell = SshShell {
        ssh: &ctx.ssh,
        runtime: &ctx.runtime,
        keys: &ctx.keys,
    };
    let report = privacy_check(profile, &shell, &HostMarkers)?;
    println!("What the machine says about itself:");
    for (k, v) in &report.facts {
        println!("  {k:<16} {v}");
    }
    println!();
    if report.ok() {
        println!(
            "No host value found in the guest ({} markers checked).",
            report.markers_checked
        );
    } else {
        for l in &report.findings {
            println!("LEAK: {l}");
        }
    }
    if !report.ok() {
        anyhow::bail!("host values found in the guest");
    }
    Ok(())
}
