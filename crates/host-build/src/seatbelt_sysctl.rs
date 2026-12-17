//! The kernel values (`sysctl`) a sandboxed build may read ([ADR 0030]). What a
//! build prints goes back to the guest, so it reads only what toolchains need to
//! run (CPU count and features, page and cache sizes, the OS release they target),
//! never what names this Mac: its model, CPU brand and family, memory size, boot
//! time and session, hardware UUID, host name or kernel build, nor its processes. The list is Apple's
//! own for sandboxed apps (`/System/Library/Sandbox/Profiles/container.sb`) less
//! those; `tests/sandbox_toolchains.rs` checks rustc, clang and swiftc still work.
//! `uname(3)` fails as a whole while the host name is unreadable (so does swift's
//! driver unless given `-target`): as before this list, the host name stays denied.

use std::fmt::Write as _;

/// Readable by name.
const READABLE: &[&str] = &[
    "hw.activecpu",
    "hw.busfrequency",
    "hw.busfrequency_compat",
    "hw.byteorder",
    "hw.cacheconfig",
    "hw.cachelinesize",
    "hw.cachelinesize_compat",
    "hw.cachesize",
    "hw.cpu64bit_capable",
    "hw.cpufrequency",
    "hw.cpufrequency_compat",
    "hw.cpufrequency_max",
    "hw.cpusubtype",
    "hw.cputype",
    "hw.l1dcachesize",
    "hw.l1dcachesize_compat",
    "hw.l1icachesize",
    "hw.l1icachesize_compat",
    "hw.l2cachesize",
    "hw.l2cachesize_compat",
    "hw.l2settings",
    "hw.l3cachesize",
    "hw.l3cachesize_compat",
    "hw.l3settings",
    "hw.logicalcpu",
    "hw.logicalcpu_max",
    "hw.machine",
    "hw.ncpu",
    "hw.nperflevels",
    "hw.pagesize",
    "hw.pagesize_compat",
    "hw.physicalcpu",
    "hw.physicalcpu_max",
    "hw.tbfrequency",
    "hw.tbfrequency_compat",
    "hw.vectorunit",
    "kern.argmax",
    "kern.clockrate",
    "kern.hv_vmm_present",
    "kern.iossupportversion",
    "kern.ngroups",
    "kern.osproductversion",
    "kern.osrelease",
    "kern.ostype",
    "kern.osvariant_status",
    "kern.safeboot",
    "kern.saved_ids",
    "kern.secure_kernel",
    "kern.system_version_compat",
    "kern.usrstack64",
    "machdep.ptrauth_enabled",
    "machdep.virtual_address_size",
    "sysctl.proc_native",
    "sysctl.proc_translated",
    "vm.loadavg",
];

/// Readable by prefix.
/// `sysctl.name*` and `sysctl.oidfmt*` are the kernel's directory of names and
/// formats (no values), which `sysctlbyname` and `/usr/sbin/sysctl` look up first.
const READABLE_PREFIXES: &[&str] = &["hw.optional.", "sysctl.name", "sysctl.oidfmt"];

/// What names this Mac: denied last, so no allowance above (now or added later)
/// ever reaches them.
pub(crate) const IDENTIFYING: &[&str] = &[
    "hw.cpufamily",
    "hw.cpusubfamily",
    "hw.memsize",
    "hw.model",
    "hw.physmem",
    "hw.product",
    "hw.target",
    "hw.usermem",
    "kern.bootsessionuuid",
    "kern.boottime",
    "kern.hostid",
    "kern.hostname",
    "kern.osversion",
    "kern.uuid",
    "kern.version",
    "kern.waketime",
    "machdep.cpu.brand_string",
    // On Apple silicon the monotonic clock starts when the Mac was first set up,
    // not at boot: a constant per Mac (and its date). The sandbox sentinel is a
    // token per boot; vnodes, processes and files per process scale with memory;
    // the performance levels' core counts name the chip.
    "kern.maxfilesperproc",
    "kern.maxproc",
    "kern.maxvnodes",
    "kern.monotoniclock_offset_usecs",
    "security.mac.sandbox.sentinel",
];

/// Prefixes of what names this Mac (see [`IDENTIFYING`]).
pub(crate) const IDENTIFYING_PREFIXES: &[&str] = &["hw.perflevel", "kern.monotonicclock"];

/// The rule that allows [`READABLE`] and [`READABLE_PREFIXES`].
pub(crate) fn write_allowed(sb: &mut String) {
    sb.push_str("(allow sysctl-read");
    for name in READABLE {
        let _ = write!(sb, "\n  (sysctl-name \"{name}\")");
    }
    for prefix in READABLE_PREFIXES {
        let _ = write!(sb, "\n  (sysctl-name-prefix \"{prefix}\")");
    }
    sb.push_str(")\n");
}

/// Every process of the Mac, and each one's command line (`kern.proc.*`,
/// `kern.procargs`, `kern.procargs2`, `kern.procname`): read through `sysctl`,
/// which the profile's `process-info (target same-sandbox)` does not cover.
pub(crate) const PROCESS_PREFIXES: &[&str] = &["kern.proc"];

/// The rule that denies [`IDENTIFYING`] and [`PROCESS_PREFIXES`].
pub(crate) fn write_denied(sb: &mut String) {
    sb.push_str("(deny sysctl-read");
    for name in IDENTIFYING {
        let _ = write!(sb, "\n  (sysctl-name \"{name}\")");
    }
    for prefix in IDENTIFYING_PREFIXES.iter().chain(PROCESS_PREFIXES) {
        let _ = write!(sb, "\n  (sysctl-name-prefix \"{prefix}\")");
    }
    sb.push_str(")\n");
}
