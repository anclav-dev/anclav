//! `anclav start <id>`: starts a profile's machine and reports what changed since
//! an already-running one booted.

use anclav_app::StartOutcome;
use anclav_domain::ProfileId;
use anyhow::Result;

use crate::ctx::Ctx;

pub fn run(ctx: &Ctx, id: &ProfileId) -> Result<()> {
    match ctx.start(id)? {
        StartOutcome::AlreadyRunning { changed } => {
            println!("already running");
            if changed.device {
                println!("the device changed since it booted: stop and start to apply it");
            }
            if changed.presets {
                println!(
                    "the no-telemetry presets or the block list changed since it booted: \
                     stop and start to apply them"
                );
            }
            if changed.resources {
                println!("the cores or the memory changed since it booted: stop and start to apply them");
            }
            if changed.host_build {
                println!("the host build bridge setting changed since it booted: stop and start to apply it");
            }
            if changed.browser_override {
                println!("a newer browser version was installed since it booted: stop and start to apply it");
            }
            if changed.journal {
                println!("the request journal setting changed since it booted: stop and start to apply it");
            }
            if changed.exit {
                println!(
                    "WARNING: it still sends its traffic through the exit it booted with; \
                     stop and start it to use the new one"
                );
            }
        }
        StartOutcome::Started {
            provisioned,
            provision_s,
            boot_s,
        } => {
            if provisioned {
                println!("applied the device in {provision_s:.2} s");
            }
            println!("ready in {boot_s:.2} s");
        }
    }
    Ok(())
}
