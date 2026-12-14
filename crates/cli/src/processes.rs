//! `anclav process`: what runs in a profile's machine, as the app's
//! «Processes» section shows it, and ending one of its processes. Names from
//! the machine are printed with their hidden characters as `\u{…}`.

use anclav_app::ProcessService;
use anclav_domain::{ONE_CORE, ProcessKind, ProcessSample, ProcessSignal, ProfileId, shown};
use anyhow::{Context, Result, bail};
use clap::Subcommand;

use crate::ctx::Ctx;

const MIB: u64 = 1 << 20;

#[derive(Debug, Subcommand)]
pub enum ProcessCmd {
    /// One sample of the running machine's processes.
    Ls { id: String },
    /// Ask a process to end (SIGTERM), or end it at once.
    Kill {
        id: String,
        pid: u32,
        /// End it at once (SIGKILL).
        #[arg(long)]
        force: bool,
    },
}

pub fn run(ctx: &Ctx, cmd: ProcessCmd) -> Result<()> {
    let svc = ProcessService {
        runtime: &ctx.runtime,
    };
    let id = |i: &str| ProfileId::try_from(i.to_owned()).context("profile id");
    match cmd {
        ProcessCmd::Ls { id: i } => print(&sample(&svc, &id(&i)?)?),
        ProcessCmd::Kill { id: i, pid, force } => {
            let id = id(&i)?;
            let Some(p) = sample(&svc, &id)?.processes.into_iter().find(|p| p.pid == pid) else {
                bail!("no process {pid} in the machine");
            };
            let signal = if force {
                ProcessSignal::Kill
            } else {
                ProcessSignal::End
            };
            svc.signal(&id, pid, p.started, signal)?
                .map_err(|why| anyhow::anyhow!("process {pid}: {why}"))?;
        }
    }
    Ok(())
}

fn sample(svc: &ProcessService<'_, crate::ctx::Runtime>, id: &ProfileId) -> Result<ProcessSample> {
    svc.watch(id)?
        .next()
        .context("the machine stopped before its processes were read")
}

fn print(s: &ProcessSample) {
    let percent = |milli: u32| f64::from(milli) / f64::from(ONE_CORE) * 100.0;
    println!(
        "CPU {:.1}% of {} cores, memory {} of {} MiB",
        percent(s.cpu) / f64::from(s.cores.max(1)),
        s.cores,
        s.memory_used / MIB,
        s.memory_total / MIB
    );
    for p in &s.processes {
        let kind = match p.kind {
            ProcessKind::User => "",
            ProcessKind::System => "system",
            ProcessKind::Protected => "protected",
        };
        println!(
            "{:>7} {:<10} {:>6.1} {:>6} MiB {:>7}s {:<9} {} {}",
            p.pid,
            shown(&p.user),
            percent(p.cpu),
            p.memory / MIB,
            p.up,
            kind,
            shown(&p.name),
            shown(&p.args)
        );
    }
}
