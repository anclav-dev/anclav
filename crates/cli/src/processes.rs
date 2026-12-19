//! `anclav process`: what runs in a profile's machine, as the app's
//! «Processes» section shows it, and ending one of its processes. Names from
//! the machine are printed with their hidden characters as `\u{…}`. With a
//! view, each process's numbers of that view come before its name (`-`: not
//! read for it).

use anclav_app::ProcessService;
use anclav_domain::{
    MachineProcess, ONE_CORE, ProcessDetail, ProcessKind, ProcessSample, ProcessSignal, ProfileId, shown,
};
use anyhow::{Context, Result, bail};
use clap::{Subcommand, ValueEnum};

use crate::ctx::Ctx;

const MIB: u64 = 1 << 20;
/// At most this many samples a second apart are waited for.
const SAMPLES_MAX: u32 = 600;

/// A view of the app's «Processes», with its numbers.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Cpu,
    Memory,
    Disk,
    Network,
}

impl View {
    fn detail(self) -> ProcessDetail {
        match self {
            Self::Cpu => ProcessDetail::Cpu,
            Self::Memory => ProcessDetail::Memory,
            Self::Disk => ProcessDetail::Disk,
            Self::Network => ProcessDetail::Network,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum ProcessCmd {
    /// A sample of the running machine's processes.
    Ls {
        id: String,
        /// The view whose numbers to read and print.
        #[arg(long, value_enum)]
        view: Option<View>,
        /// Watch this many samples, a second apart, and print the last.
        #[arg(long, default_value_t = 1)]
        samples: u32,
    },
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
    let id = |i: &str| -> Result<ProfileId> {
        let pid = ProfileId::try_from(i.to_owned()).context("profile id")?;
        ctx.prepare_secrets_for_profile_id(&pid);
        Ok(pid)
    };
    match cmd {
        ProcessCmd::Ls { id: i, view, samples } => {
            let details: Vec<ProcessDetail> = view.map(View::detail).into_iter().collect();
            print(&sample(&svc, &id(&i)?, &details, samples)?, view);
        }
        ProcessCmd::Kill { id: i, pid, force } => {
            let id = id(&i)?;
            let Some(p) = sample(&svc, &id, &[], 1)?
                .processes
                .into_iter()
                .find(|p| p.pid == pid)
            else {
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

/// The last of `samples` samples (at least one).
fn sample(
    svc: &ProcessService<'_, crate::ctx::Runtime>,
    id: &ProfileId,
    details: &[ProcessDetail],
    samples: u32,
) -> Result<ProcessSample> {
    let mut feed = svc.watch(id, details)?;
    let mut last = None;
    for _ in 0..samples.clamp(1, SAMPLES_MAX) {
        last = Some(
            feed.next()
                .context("the machine stopped before its processes were read")?,
        );
    }
    last.context("no sample")
}

fn print(s: &ProcessSample, view: Option<View>) {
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
        let numbers = view.map(|v| format!("{} ", numbers(p, v))).unwrap_or_default();
        println!(
            "{:>7} {:<10} {:>6.1} {:>6} MiB {:>7}s {:<9} {numbers}{} {}",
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

/// A process's numbers of `view`, `-` for one not read.
fn numbers(p: &MachineProcess, view: View) -> String {
    let n = |v: Option<u64>| v.map_or_else(|| "-".to_owned(), |v| v.to_string());
    let m = &p.more;
    match view {
        View::Cpu => format!(
            "time={}ms threads={} wakeups={}",
            n(m.cpu_time),
            n(m.threads.map(u64::from)),
            n(m.wakeups.map(u64::from))
        ),
        View::Memory => format!(
            "threads={} files={}",
            n(m.threads.map(u64::from)),
            n(m.open_files.map(u64::from))
        ),
        View::Disk => format!("read={} written={}", n(m.disk_read), n(m.disk_written)),
        View::Network => format!(
            "sent={} received={} out={} in={}",
            n(m.net.map(|x| x.sent)),
            n(m.net.map(|x| x.received)),
            n(m.net.map(|x| x.packets_out)),
            n(m.net.map(|x| x.packets_in))
        ),
    }
}
