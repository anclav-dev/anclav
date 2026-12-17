//! What names this Mac beyond files and kernel values ([ADR 0030]): `(deny default)`
//! does not cover the I/O Registry's properties nor NVRAM, so without these rules a
//! build reads the serial number, hardware UUID, model and kernel build there
//! (`ioreg`, `system_profiler`, or any program through `IOKit`), and the NVRAM's
//! variables (`nvram -p`: keyboard language, Bluetooth devices, Wi-Fi). The
//! hardware UUID also comes from the `gethostuuid` call, the exact kernel build
//! from the host port's `host_kernel_version` (`hostinfo`), the person's user name
//! from `getlogin` (the kernel session keeps it), and their disks', shares' and
//! images' names from the mount table (`getfsstat`, `df`). Toolchains need none of
//! them: `tests/sandbox_toolchains.rs` and `tests/sandbox_reach.rs` build with
//! rustc, cargo, clang, `cc` and `make` under these rules and check that none of
//! these values reaches a build.
//!
//! Also denied again here, so that no rule added above ever reopens them: every
//! system service by name (`mach-lookup`: the directory service names users,
//! configd the host name and network, `lsd` the installed applications) and the
//! person's preferences.
//!
//! Not deniable: `host_info` (every program is killed without it), so a build can
//! learn the memory size and CPU count through it or `vm_stat`.
//!
//! [ADR 0030]: ../../docs/adr/0030-host-build-bridge.md

/// The rules, emitted last with the other highest-precedence denies.
pub(crate) const IDENTITY_DENIES: &[&str] = &[
    // Named one by one: `iokit*` does not reach the property reads.
    "(deny iokit-get-properties)",
    "(deny iokit-open)",
    "(deny nvram*)",
    "(deny syscall-unix (syscall-number SYS_gethostuuid))",
    // The login name stays in the kernel session (`logname`, `getlogin`).
    "(deny syscall-unix (syscall-number SYS_getlogin))",
    // The mounted volumes (`df`): names of the person's disks, shares and images.
    "(deny syscall-unix (syscall-number SYS_getfsstat SYS_getfsstat64))",
    "(deny syscall-mig (kernel-mig-routine host_kernel_version))",
    // The registry's entry names (the platform entry's is the board ID: the
    // model) and walking or searching it: property reads alone are not enough.
    "(deny syscall-mig (kernel-mig-routine io_registry_get_root_entry io_registry_entry_get_name \
     io_registry_entry_get_name_in_plane io_service_get_matching_service_bin \
     io_service_get_matching_services_bin))",
    "(deny mach-lookup)",
    "(deny user-preference-read)",
];

/// Appends [`IDENTITY_DENIES`] to `sb`.
pub(crate) fn write_denied(sb: &mut String) {
    for rule in IDENTITY_DENIES {
        sb.push_str(rule);
        sb.push('\n');
    }
}
