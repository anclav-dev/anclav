//! Host-side 15-second activity probes for the smart idle engine (ADR 0033).
//!
//! Combines four zero-`unsafe` host signals without extra wakeup loops:
//! guest NIC bytes (`>= 4096 B / 15s`), per-connection bridged SSH (`is_ssh_active`),
//! forwarded loopback ports (`>= 2048 B / 15s`), and process CPU (`>= 5%`
//! of one `vCPU` for 2 consecutive 15s windows via `rustix`).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anclav_domain::IdleReason;

use crate::ssh_bridge::{SshBridgeCounters, SshSnapshot, is_ssh_active};

/// Sampling cadence shared with the idle monitor loop.
pub const PROBE_INTERVAL: Duration = Duration::from_secs(15);
/// Minimum guest NIC byte delta per 15s window that counts as real network activity.
pub const NET_ACTIVE_BYTES: u64 = 4096;
/// Minimum port-forward byte delta per 15s window that counts as active loopback traffic.
pub const PORT_FORWARD_ACTIVE_BYTES: u64 = 2048;
/// Minimum CPU percentage of one `vCPU` required to count a window as busy.
pub const CPU_ACTIVE_PERCENT: u8 = 5;
/// Consecutive busy CPU windows required to filter brief background spikes.
pub const CPU_CONSECUTIVE_WINDOWS: u8 = 2;

/// Source of cumulative process CPU time in milliseconds (abstracted for tests).
pub trait CpuClock: Send + Sync + std::fmt::Debug {
    fn process_cpu_ms(&self) -> u64;
}

/// Zero-`unsafe` process CPU clock backed by `CLOCK_PROCESS_CPUTIME_ID` via `rustix`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessCpuClock;

impl CpuClock for ProcessCpuClock {
    fn process_cpu_ms(&self) -> u64 {
        let ts = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
        let secs = u64::try_from(ts.tv_sec).unwrap_or(0);
        let nsecs = u64::try_from(ts.tv_nsec).unwrap_or(0);
        secs.saturating_mul(1_000).saturating_add(nsecs / 1_000_000)
    }
}

/// Output of one 15-second host activity sample.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProbeOutcome {
    pub active_reason: Option<IdleReason>,
    pub cpu_percent: u8,
}

/// Computes CPU utilization as a percentage of one `vCPU`, clamped to `u8::MAX`.
pub fn compute_cpu_percent(cpu_delta_ms: u64, elapsed_ms: u64) -> u8 {
    if elapsed_ms == 0 {
        return 0;
    }
    let pct = u128::from(cpu_delta_ms).saturating_mul(100) / u128::from(elapsed_ms);
    u8::try_from(pct.min(u128::from(u8::MAX))).unwrap_or(u8::MAX)
}

/// Stateful host activity sampler invoked once per [`PROBE_INTERVAL`] by the idle loop.
#[derive(Debug)]
pub struct ActivityProbe<C: CpuClock = ProcessCpuClock> {
    net_bytes: Arc<AtomicU64>,
    ssh: Arc<SshBridgeCounters>,
    port_bytes: Arc<AtomicU64>,
    cpu_clock: C,
    last_net: u64,
    last_ssh: HashMap<u64, SshSnapshot>,
    last_port: u64,
    last_cpu_ms: u64,
    last_mono: Option<Instant>,
    high_cpu_streak: u8,
}

impl ActivityProbe<ProcessCpuClock> {
    pub fn new(net_bytes: Arc<AtomicU64>, ssh: Arc<SshBridgeCounters>, port_bytes: Arc<AtomicU64>) -> Self {
        Self::with_clock(net_bytes, ssh, port_bytes, ProcessCpuClock)
    }
}

impl<C: CpuClock> ActivityProbe<C> {
    pub fn with_clock(
        net_bytes: Arc<AtomicU64>,
        ssh: Arc<SshBridgeCounters>,
        port_bytes: Arc<AtomicU64>,
        cpu_clock: C,
    ) -> Self {
        let last_net = net_bytes.load(Ordering::Relaxed);
        let last_ssh = ssh.snapshot_and_prune().into_iter().collect();
        let last_port = port_bytes.load(Ordering::Relaxed);
        let last_cpu_ms = cpu_clock.process_cpu_ms();
        Self {
            net_bytes,
            ssh,
            port_bytes,
            cpu_clock,
            last_net,
            last_ssh,
            last_port,
            last_cpu_ms,
            last_mono: None,
            high_cpu_streak: 0,
        }
    }

    /// Re-snapshots all counters and clears the CPU streak (on `Ready` or after host sleep).
    pub fn reset(&mut self, now_mono: Instant) {
        self.last_net = self.net_bytes.load(Ordering::Relaxed);
        self.last_ssh = self.ssh.snapshot_and_prune().into_iter().collect();
        self.last_port = self.port_bytes.load(Ordering::Relaxed);
        self.last_cpu_ms = self.cpu_clock.process_cpu_ms();
        self.last_mono = Some(now_mono);
        self.high_cpu_streak = 0;
    }

    /// Samples all four host counters over the interval ending at `now_mono`.
    pub fn sample(&mut self, now_mono: Instant) -> ProbeOutcome {
        let Some(prev_mono) = self.last_mono else {
            self.reset(now_mono);
            return ProbeOutcome::default();
        };
        let elapsed_ms =
            u64::try_from(now_mono.saturating_duration_since(prev_mono).as_millis()).unwrap_or(u64::MAX);
        self.last_mono = Some(now_mono);

        let cur_net = self.net_bytes.load(Ordering::Relaxed);
        let net_delta = cur_net.saturating_sub(self.last_net);
        self.last_net = cur_net;

        let cur_ssh = self.ssh.snapshot_and_prune();
        let ssh_active = cur_ssh.iter().any(|&(id, snap)| {
            let prev = self.last_ssh.get(&id).copied().unwrap_or_default();
            let d = snap.delta_since(prev);
            is_ssh_active(d.rx_bytes, d.tx_bytes, d.rx_writes)
        });
        self.last_ssh = cur_ssh.into_iter().collect();

        let cur_port = self.port_bytes.load(Ordering::Relaxed);
        let port_delta = cur_port.saturating_sub(self.last_port);
        self.last_port = cur_port;

        let cur_cpu_ms = self.cpu_clock.process_cpu_ms();
        let cpu_delta_ms = cur_cpu_ms.saturating_sub(self.last_cpu_ms);
        self.last_cpu_ms = cur_cpu_ms;

        let cpu_percent = compute_cpu_percent(cpu_delta_ms, elapsed_ms);
        self.high_cpu_streak = if cpu_percent >= CPU_ACTIVE_PERCENT {
            self.high_cpu_streak.saturating_add(1)
        } else {
            0
        };

        let active_reason = if ssh_active {
            Some(IdleReason::Ssh)
        } else if net_delta >= NET_ACTIVE_BYTES {
            Some(IdleReason::Network)
        } else if port_delta >= PORT_FORWARD_ACTIVE_BYTES {
            Some(IdleReason::PortForward)
        } else if self.high_cpu_streak >= CPU_CONSECUTIVE_WINDOWS {
            Some(IdleReason::Cpu)
        } else {
            None
        };
        ProbeOutcome {
            active_reason,
            cpu_percent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default)]
    struct FakeCpu(Arc<AtomicU64>);

    impl CpuClock for FakeCpu {
        fn process_cpu_ms(&self) -> u64 {
            self.0.load(Ordering::Relaxed)
        }
    }

    type TestCounters = (
        Arc<AtomicU64>,
        Arc<SshBridgeCounters>,
        Arc<AtomicU64>,
        Arc<AtomicU64>,
    );

    fn make_probe() -> (ActivityProbe<FakeCpu>, TestCounters) {
        let (net, ssh, port, cpu) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(SshBridgeCounters::default()),
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU64::new(0)),
        );
        let p = ActivityProbe::with_clock(
            Arc::clone(&net),
            Arc::clone(&ssh),
            Arc::clone(&port),
            FakeCpu(Arc::clone(&cpu)),
        );
        (p, (net, ssh, port, cpu))
    }

    #[test]
    fn cpu_requires_two_consecutive_windows_and_clamps_to_u8() {
        let (mut probe, (_, _, _, cpu_ms)) = make_probe();
        let t0 = Instant::now();
        probe.reset(t0);

        cpu_ms.fetch_add(1_500, Ordering::Relaxed);
        assert_eq!(
            probe.sample(t0 + PROBE_INTERVAL),
            ProbeOutcome {
                active_reason: None,
                cpu_percent: 10
            }
        );
        cpu_ms.fetch_add(300, Ordering::Relaxed);
        assert_eq!(
            probe.sample(t0 + PROBE_INTERVAL * 2),
            ProbeOutcome {
                active_reason: None,
                cpu_percent: 2
            }
        );
        cpu_ms.fetch_add(750, Ordering::Relaxed);
        assert_eq!(
            probe.sample(t0 + PROBE_INTERVAL * 3),
            ProbeOutcome {
                active_reason: None,
                cpu_percent: 5
            }
        );
        cpu_ms.fetch_add(900, Ordering::Relaxed);
        assert_eq!(
            probe.sample(t0 + PROBE_INTERVAL * 4),
            ProbeOutcome {
                active_reason: Some(IdleReason::Cpu),
                cpu_percent: 6
            }
        );
        assert_eq!(compute_cpu_percent(60_000, 15_000), u8::MAX);
        assert_eq!(compute_cpu_percent(500, 0), 0);
    }

    #[test]
    fn two_idle_ide_connections_do_not_sum_to_active_and_net_port_work() {
        let (mut probe, (net, ssh, port, _)) = make_probe();
        let (c1, c2) = (ssh.register(), ssh.register());
        let t0 = Instant::now();
        probe.reset(t0);

        // Two idle IDE connections: 2 heartbeats each (4 writes total!) must stay idle.
        for c in [&c1, &c2] {
            c.record_rx(120);
            c.record_rx(120);
            c.record_tx(200);
        }
        net.fetch_add(NET_ACTIVE_BYTES - 1, Ordering::Relaxed);
        port.fetch_add(PORT_FORWARD_ACTIVE_BYTES - 1, Ordering::Relaxed);
        assert_eq!(probe.sample(t0 + PROBE_INTERVAL).active_reason, None);

        net.fetch_add(NET_ACTIVE_BYTES, Ordering::Relaxed);
        assert_eq!(
            probe.sample(t0 + PROBE_INTERVAL * 2).active_reason,
            Some(IdleReason::Network)
        );
        port.fetch_add(PORT_FORWARD_ACTIVE_BYTES, Ordering::Relaxed);
        assert_eq!(
            probe.sample(t0 + PROBE_INTERVAL * 3).active_reason,
            Some(IdleReason::PortForward)
        );

        for _ in 0..4 {
            c1.record_rx(32);
        }
        assert_eq!(
            probe.sample(t0 + PROBE_INTERVAL * 4).active_reason,
            Some(IdleReason::Ssh)
        );
    }

    #[test]
    fn process_cpu_clock_is_monotonic() {
        let first = ProcessCpuClock.process_cpu_ms();
        assert!(ProcessCpuClock.process_cpu_ms() >= first);
    }
}
