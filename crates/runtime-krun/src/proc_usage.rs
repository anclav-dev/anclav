//! What a process of this computer uses: its physical footprint (the number
//! Activity Monitor shows as «Memory», compressed pages counted at full size)
//! the CPU time it has had and when it started. One `proc_pid_rusage` and one
//! `proc_pidinfo` call each, no sampling of our own; read only while someone looks.
//!
//! The only `unsafe` outside the VMM's libkrun FFI: three calls into libSystem,
//! with buffers of the size they fill.
#![allow(unsafe_code)]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What a process uses of this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessUsage {
    /// Physical footprint in bytes.
    pub footprint: u64,
    /// CPU time it has had, user and system.
    pub cpu: Duration,
    /// When it started.
    pub started: Option<SystemTime>,
}

/// `struct mach_timebase_info` of `<mach/mach_time.h>`.
#[repr(C)]
#[derive(Default)]
struct Timebase {
    numer: u32,
    denom: u32,
}

unsafe extern "C" {
    fn mach_timebase_info(info: *mut Timebase) -> libc::c_int;
}

/// The process's usage now; none when it is gone (or not ours to read).
pub fn of(pid: u32) -> Option<ProcessUsage> {
    let pid = libc::c_int::try_from(pid).ok()?;
    // SAFETY: a struct of integers, all zero is a value of it.
    let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    // SAFETY: `info` is a `rusage_info_v2`, the struct the V2 flavour fills.
    let done = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V2,
            (&raw mut info).cast::<libc::rusage_info_t>(),
        )
    };
    if done != 0 {
        return None;
    }
    let ticks = info.ri_user_time.saturating_add(info.ri_system_time);
    Some(ProcessUsage {
        footprint: info.ri_phys_footprint,
        cpu: Duration::from_nanos(ticks_to_nanos(ticks)),
        started: started(pid),
    })
}

/// The process's start, as the system keeps it (what `ps -o lstart` shows).
fn started(pid: libc::c_int) -> Option<SystemTime> {
    // SAFETY: a struct of integers and byte arrays, all zero is a value of it.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: `info` is a `proc_bsdinfo` of `size` bytes, what this flavour fills.
    let filled = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast::<libc::c_void>(),
            size,
        )
    };
    (filled == size).then(|| {
        UNIX_EPOCH + Duration::from_secs(info.pbi_start_tvsec) + Duration::from_micros(info.pbi_start_tvusec)
    })
}

/// The CPU times come in the machine's time units (24 MHz ticks on Apple
/// silicon, nanoseconds on Intel).
fn ticks_to_nanos(ticks: u64) -> u64 {
    let mut base = Timebase::default();
    // SAFETY: `base` is the struct the call fills.
    if unsafe { mach_timebase_info(&raw mut base) } != 0 || base.denom == 0 {
        return ticks;
    }
    let nanos = u128::from(ticks) * u128::from(base.numer) / u128::from(base.denom);
    u64::try_from(nanos).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_has_a_footprint_and_spends_time() {
        let pid = std::process::id();
        let before = of(pid).unwrap();
        let mut x = 0u64;
        for i in 0..5_000_000u64 {
            x = x.wrapping_mul(31).wrapping_add(i);
        }
        std::hint::black_box(x);
        let after = of(pid).unwrap();
        assert!(before.footprint > 1 << 20, "{before:?}");
        assert!(after.cpu > before.cpu, "{before:?} {after:?}");
        assert!(
            after.cpu < Duration::from_secs(600),
            "nanoseconds, not ticks: {after:?}"
        );
        let up = SystemTime::now().duration_since(after.started.unwrap()).unwrap();
        assert!(up < Duration::from_secs(3600), "{up:?}");
        assert_eq!(of(u32::MAX), None);
    }
}
