//! Framed stdio multiplexer between the Windows desktop shell (`anclav-desktop.exe`)
//! and the WSL2 Linux daemon (`anclav-daemon --stdio`).
//!
//! Security invariants:
//! - Runs strictly over a private child-process stdio pipe (zero open loopback ports,
//!   immune to Windows Firewall / mirrored networking quirks).
//! - Master key bytes cross only in RAM inside [`VaultKeyMaterial`], which redacts
//!   its `Debug` output and zeroes its buffer on drop.
//! - Every frame is bounded by [`MAX_FRAME_BYTES`] before allocation.

pub mod codec;
pub mod host_action;
pub mod mux;
pub mod protocol;
pub mod server;
pub mod stream;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_limits;
#[cfg(test)]
mod tests_stream_cancel;

pub use codec::{CodecError, read_frame, write_frame};
pub use host_action::{
    FileDialogKind, HostAction, HostActionHandler, HostActionOutput, HostActionReq, HostActionResp,
    HostActionSender,
};
pub use mux::{BridgeClient, BridgeError, BridgeEvent};
pub use protocol::{
    Capabilities, Frame, HelloAck, HelloReq, PROTOCOL_VERSION, ProjectDirty, RpcError, RpcRequest,
    RpcResponse, StreamKind, StreamOpen, StreamOpened, VaultKeyMaterial,
};
pub use server::{BoxFuture, BridgeHandler, StreamStarter, serve};
pub use stream::{BridgeStream, BridgeStreamRead, BridgeStreamWrite};

/// Hard ceiling on a single wire frame payload (4 MiB).
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
