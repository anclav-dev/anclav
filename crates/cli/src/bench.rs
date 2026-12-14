//! `anclav bench`: cold starts (stop → ready → first SSH command) and commands in a
//! warm machine, repeated, with min / median / max.

use std::time::Instant;

use anclav_app::StartOutcome;
use anclav_domain::Profile;
use anyhow::{Result, bail};

use crate::ctx::Ctx;
use crate::ssh;

fn summary(name: &str, mut xs: Vec<f64>) {
    xs.sort_by(f64::total_cmp);
    let med = xs[xs.len() / 2];
    println!(
        "  {name:<28} min {:>6.3}  median {med:>6.3}  max {:>6.3}  (n={})",
        xs[0],
        xs[xs.len() - 1],
        xs.len()
    );
}

fn ssh_true(ctx: &Ctx, p: &Profile) -> Result<f64> {
    let t = Instant::now();
    let st = ssh::command(ctx, p, &["true".to_owned()])?.status()?;
    if !st.success() {
        bail!("ssh true failed");
    }
    Ok(t.elapsed().as_secs_f64())
}

pub fn run(ctx: &Ctx, p: &Profile, cold: usize, warm: usize) -> Result<()> {
    ctx.prepare_secrets();
    let m = ctx.machines();
    let (mut ready, mut first_cmd) = (Vec::new(), Vec::new());
    for _ in 0..cold {
        m.stop(&p.id)?;
        let t = Instant::now();
        match ctx.start(&p.id)? {
            StartOutcome::Started { boot_s, .. } => ready.push(boot_s),
            StartOutcome::AlreadyRunning { .. } => bail!("the machine did not stop"),
        }
        ssh_true(ctx, p)?;
        first_cmd.push(t.elapsed().as_secs_f64());
    }
    let warm_cmd: Vec<f64> = (0..warm).map(|_| ssh_true(ctx, p)).collect::<Result<_>>()?;
    println!("seconds:");
    if cold > 0 {
        summary("cold start → ready", ready);
        summary("cold start → first command", first_cmd);
    }
    if warm > 0 {
        summary("warm: ssh command", warm_cmd);
    }
    Ok(())
}
