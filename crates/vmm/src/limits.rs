//! This process's limits.

/// Desired soft `RLIMIT_NOFILE` floor for `anclav-vmm` (macOS defaults to 256).
const TARGET_NOFILE_SOFT: u64 = 4096;

/// Softly raises `RLIMIT_NOFILE` (clamped to the current hard limit) so port-forward
/// listeners, splices, sync sockets, and vsock streams do not hit macOS's 256 FD default.
pub fn raise_nofile_soft_limit() {
    let lim = rustix::process::getrlimit(rustix::process::Resource::Nofile);
    let desired = lim
        .maximum
        .map_or(TARGET_NOFILE_SOFT, |max| TARGET_NOFILE_SOFT.min(max));
    if lim.current.is_some_and(|cur| cur >= desired) {
        return;
    }
    let _ = rustix::process::setrlimit(
        rustix::process::Resource::Nofile,
        rustix::process::Rlimit {
            current: Some(desired),
            maximum: lim.maximum,
        },
    );
}
