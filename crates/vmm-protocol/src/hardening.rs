//! What every binary of ours does first.

/// No core dumps for this process: a crash must not write the keys and passwords in
/// its memory to disk. Every binary of ours calls it first.
pub fn disable_core_dumps() {
    let none = rustix::process::Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    let _ = rustix::process::setrlimit(rustix::process::Resource::Core, none);
}
