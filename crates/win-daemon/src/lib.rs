//! Headless WSL2 engine daemon (`anclav-daemon --stdio`).
//!
//! Runs inside the hardened `anclav-engine` WSL2 distribution under the non-root
//! `anclav` user, accepting framed requests from `anclav-desktop.exe` over
//! private `stdin`/`stdout` pipes.

pub mod daemon;
pub mod router;
#[cfg(unix)]
pub mod sockets;

#[cfg(all(test, unix))]
mod tests;

pub use daemon::{DaemonServer, DirtySink, NoopDirtySink, probe_local_capabilities};
pub use router::{RpcHandlerFn, RpcRouter};
#[cfg(unix)]
pub use sockets::{RunDirSocketResolver, SocketResolver};
