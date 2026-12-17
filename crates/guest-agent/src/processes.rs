//! The machine's processes for the host while it watches them: a thread reads
//! `/proc` once a second and sends a sample, started when the host asks for
//! them and stopped when it no longer does; nothing is read otherwise. The
//! costlier numbers of the views shown (`proc-detail`) are read with each
//! sample only while the host names them. And a process ended on the
//! person's ask, never the machine's init or the agent.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use anclav_domain::{ProcessDetail, ProcessSample};
use anclav_proc_detail::{DetailReader, ProcRef};

use crate::procfs::{ProcReader, Reading, Units, sample};

/// How often a sample is sent while the host watches.
pub const PERIOD: Duration = Duration::from_secs(1);

/// Something that makes a sample each time it is asked (the first ask only
/// starts counting), with the costlier numbers of `details`.
pub trait Sampler: Send + 'static {
    fn next(&mut self, details: &[ProcessDetail]) -> Option<ProcessSample>;
}

/// Where the samples go: to the host.
pub type Sink = Box<dyn Fn(ProcessSample) + Send>;

/// The sampling thread while the host watches, and the views it reads for.
#[derive(Debug, Default)]
pub struct Watch {
    running: Mutex<Option<(Sender<()>, JoinHandle<()>)>>,
    details: Arc<Mutex<Vec<ProcessDetail>>>,
}

impl Watch {
    /// Starts sampling with what `make` gives (once, when it was off) or stops
    /// it (and waits for its thread); while on, the next samples read
    /// `details`.
    pub fn set<S: Sampler>(
        &self,
        on: bool,
        details: &[ProcessDetail],
        period: Duration,
        make: impl FnOnce() -> (S, Sink),
    ) {
        *self.details.lock().unwrap_or_else(PoisonError::into_inner) =
            ProcessDetail::union(details.iter().copied());
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if on == running.is_some() {
            return;
        }
        if let Some((stop, thread)) = running.take() {
            drop(stop);
            let _ = thread.join();
            return;
        }
        let (mut sampler, sink) = make();
        let (stop, stopped) = mpsc::channel::<()>();
        let wanted = Arc::clone(&self.details);
        let details = move || wanted.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let thread = std::thread::Builder::new()
            .name("processes".into())
            .spawn(move || {
                let _ = sampler.next(&details());
                while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(period) {
                    if let Some(s) = sampler.next(&details()) {
                        sink(s);
                    }
                }
            });
        match thread {
            Ok(thread) => *running = Some((stop, thread)),
            Err(e) => eprintln!("guest-agent: no processes thread: {e}"),
        }
    }
}

/// Samples from `/proc`.
#[derive(Debug)]
pub struct ProcSampler {
    reader: ProcReader,
    detail: DetailReader,
    units: Units,
    before: Option<Reading>,
}

impl ProcSampler {
    pub fn new(reader: ProcReader, detail: DetailReader, units: Units) -> Self {
        Self {
            reader,
            detail,
            units,
            before: None,
        }
    }
}

impl Sampler for ProcSampler {
    fn next(&mut self, details: &[ProcessDetail]) -> Option<ProcessSample> {
        let now = self
            .reader
            .read()
            .inspect_err(|e| eprintln!("guest-agent: processes not read: {e}"))
            .ok()?;
        let mut made = self.before.as_ref().map(|b| sample(b, &now, &self.units));
        if let Some(s) = made.as_mut() {
            let refs: Vec<ProcRef> = s
                .processes
                .iter()
                .map(|p| ProcRef {
                    pid: p.pid,
                    started: p.started,
                })
                .collect();
            let (numbers, reads) = self.detail.read(details, &refs);
            for (p, n) in s.processes.iter_mut().zip(numbers) {
                p.more = anclav_domain::ProcessNumbers {
                    cpu_time: p.more.cpu_time,
                    threads: p.more.threads,
                    ..n
                };
            }
            s.reads = anclav_domain::ProcessReads {
                times: s.reads.times,
                ..reads
            };
        }
        self.before = Some(now);
        made
    }
}

#[cfg(target_os = "linux")]
pub use linux::ask;

#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, PoisonError};

    use anclav_domain::{ProcessSignal, SignalRefusal};
    use anclav_guest_protocol::{GuestMessage, HostMessage, send};
    use rustix::process::{Pid, Signal, kill_process};
    use vsock::VsockStream;

    use anclav_proc_detail::DetailReader;

    use super::{PERIOD, ProcSampler, Sink, Units, Watch};
    use crate::procfs::{KERNEL_THREAD, ProcReader, parse_passwd, parse_stat};

    const PROC: &str = "/proc";

    fn own_program() -> Option<PathBuf> {
        std::fs::read_link("/proc/self/exe").ok()
    }

    /// The host's asks about the processes: watching them (each sample sent
    /// as it is made), or a signal (answered at once).
    pub fn ask(watch: &Watch, message: &HostMessage, writer: &Arc<Mutex<VsockStream>>) -> anyhow::Result<()> {
        match message {
            HostMessage::Processes { watch: on, details } => watch.set(*on, details, PERIOD, || {
                let writer = Arc::clone(writer);
                let sink: Sink = Box::new(move |sample| {
                    let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
                    let _ = send(&mut *w, &GuestMessage::Processes { sample });
                });
                (sampler(), sink)
            }),
            HostMessage::Signal {
                request,
                pid,
                started,
                signal: how,
            } => {
                let result = signal(*pid, *started, *how);
                let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
                send(
                    &mut *w,
                    &GuestMessage::Signalled {
                        request: *request,
                        result,
                    },
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    /// A sampler of this machine.
    fn sampler() -> ProcSampler {
        let units = Units {
            page_bytes: rustix::param::page_size() as u64,
            ticks_per_second: rustix::param::clock_ticks_per_second(),
            users: parse_passwd(&std::fs::read_to_string("/etc/passwd").unwrap_or_default()),
            own_pid: std::process::id(),
        };
        ProcSampler::new(
            ProcReader::new(PROC, own_program()),
            DetailReader::system(),
            units,
        )
    }

    /// Signals `pid` if it is still the process that started at `started`
    /// and not one that keeps the machine running.
    fn signal(pid: u32, started: u64, signal: ProcessSignal) -> Result<(), SignalRefusal> {
        if pid <= 1 || pid == std::process::id() {
            return Err(SignalRefusal::Protected);
        }
        let dir = Path::new(PROC).join(pid.to_string());
        let stat = std::fs::read_to_string(dir.join("stat")).map_err(|_| SignalRefusal::Gone)?;
        let stat = parse_stat(&stat).ok_or(SignalRefusal::Gone)?;
        if stat.started != started {
            return Err(SignalRefusal::Gone);
        }
        let program = std::fs::read_link(dir.join("exe")).ok();
        if stat.flags & KERNEL_THREAD != 0 || (program.is_some() && program == own_program()) {
            return Err(SignalRefusal::Protected);
        }
        let pid = i32::try_from(pid)
            .ok()
            .and_then(Pid::from_raw)
            .ok_or(SignalRefusal::Gone)?;
        let sig = match signal {
            ProcessSignal::End => Signal::TERM,
            ProcessSignal::Kill => Signal::KILL,
        };
        kill_process(pid, sig).map_err(|e| {
            if e == rustix::io::Errno::SRCH {
                SignalRefusal::Gone
            } else {
                SignalRefusal::Failed
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    struct Counting(Arc<AtomicU32>);

    impl Sampler for Counting {
        fn next(&mut self, details: &[ProcessDetail]) -> Option<ProcessSample> {
            let n = self.0.fetch_add(1, Ordering::SeqCst);
            (n > 0).then(|| ProcessSample {
                cpu: n,
                cores: u16::try_from(details.len()).unwrap(),
                memory_used: 0,
                memory_total: 0,
                processes: vec![],
                reads: anclav_domain::ProcessReads::default(),
            })
        }
    }

    #[test]
    fn nothing_is_read_unless_watched_and_nothing_after() {
        let reads = Arc::new(AtomicU32::new(0));
        let sent = Arc::new(AtomicU32::new(0));
        let watch = Watch::default();
        let period = PERIOD / 200;
        let make = || {
            let sent = Arc::clone(&sent);
            let sink: Sink = Box::new(move |_| {
                sent.fetch_add(1, Ordering::SeqCst);
            });
            (Counting(Arc::clone(&reads)), sink)
        };
        watch.set(false, &[], period, make);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(reads.load(Ordering::SeqCst), 0, "never started");

        watch.set(true, &[], period, make);
        watch.set(true, &[], period, make);
        std::thread::sleep(Duration::from_millis(60));
        watch.set(false, &[], period, make);
        let (read, got) = (reads.load(Ordering::SeqCst), sent.load(Ordering::SeqCst));
        assert!(read >= 3, "{read}");
        assert_eq!(got, read - 1, "the first read only starts counting");
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(reads.load(Ordering::SeqCst), read, "stopped");
    }

    #[test]
    fn the_views_named_while_watched_reach_the_next_samples() {
        let reads = Arc::new(AtomicU32::new(0));
        let views = Arc::new(AtomicU32::new(0));
        let watch = Watch::default();
        let period = PERIOD / 200;
        let make = || {
            let views = Arc::clone(&views);
            let sink: Sink = Box::new(move |s| views.store(u32::from(s.cores), Ordering::SeqCst));
            (Counting(Arc::clone(&reads)), sink)
        };
        watch.set(true, &[ProcessDetail::Disk], period, make);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(views.load(Ordering::SeqCst), 1);
        let both = [ProcessDetail::Network, ProcessDetail::Cpu, ProcessDetail::Network];
        watch.set(true, &both, period, make);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(views.load(Ordering::SeqCst), 2, "each view once");
        watch.set(false, &[], period, make);
    }

    #[test]
    fn a_proc_sampler_sends_from_its_second_reading() {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("stat", "cpu  1 0 1 8 0 0 0 0\ncpu0 1 0 1 8 0 0 0 0\n"),
            ("meminfo", "MemTotal: 4 kB\nMemAvailable: 1 kB\n"),
            ("uptime", "3.00 1.00\n"),
        ] {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let units = Units {
            page_bytes: 4096,
            ticks_per_second: 100,
            ..Units::default()
        };
        let detail = DetailReader::new(dir.path(), None);
        let mut s = ProcSampler::new(ProcReader::new(dir.path(), None), detail, units);
        assert!(s.next(&[]).is_none(), "starts counting");
        let made = s.next(&[ProcessDetail::Disk]).unwrap();
        assert_eq!((made.cores, made.memory_used, made.memory_total), (1, 3072, 4096));
        assert!(
            made.reads.times && made.reads.has(ProcessDetail::Disk),
            "the view asked for is read"
        );
    }
}
