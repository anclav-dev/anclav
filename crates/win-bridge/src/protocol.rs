//! Wire message types for the Windows host <-> WSL2 daemon stdio bridge.

use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::host_action::{HostActionReq, HostActionResp};

/// Wire protocol version; bumped on any incompatible change to [`Frame`].
pub const PROTOCOL_VERSION: u32 = 1;

/// Sensitive master-key bytes carried in RAM from Windows DPAPI/Credential Manager
/// to the WSL2 daemon during handshake. Never written to disk or printed in logs.
#[derive(Clone, PartialEq, Eq)]
pub struct VaultKeyMaterial(Zeroizing<Vec<u8>>);

impl VaultKeyMaterial {
    /// Wraps raw key bytes in a zeroize-on-drop buffer.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// Exposes the raw bytes for in-memory vault unlocking.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }

    /// Whether the key buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for VaultKeyMaterial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VaultKeyMaterial([redacted; {} bytes])", self.0.len())
    }
}

impl Serialize for VaultKeyMaterial {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0.as_slice())
    }
}

impl<'de> Deserialize<'de> for VaultKeyMaterial {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bytes = Vec::<u8>::deserialize(deserializer)?;
        Ok(Self::new(bytes))
    }
}

/// Capabilities reported by the WSL2 engine on startup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Whether `/dev/kvm` is accessible for hardware-virtualized local microVMs.
    pub kvm_available: bool,
    /// Human-readable reason when `kvm_available` is `false` (e.g. Win10 / BIOS SVM off).
    pub kvm_reason: Option<String>,
    /// Whether `/dev/fuse` + `gocryptfs` are available for encrypted local profiles.
    pub fuse_available: bool,
    /// Engine version baked into the WSL2 rootfs.
    pub engine_version: String,
    /// Target architecture inside WSL2 (`x86_64` or `aarch64`).
    pub arch: String,
}

/// Initial handshake from the Windows host to the WSL2 daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelloReq {
    pub protocol: u32,
    pub host_version: String,
    /// Optional master key fetched from Windows Credential Manager / DPAPI.
    pub vault_key: Option<VaultKeyMaterial>,
}

fn default_true() -> bool {
    true
}

/// Daemon's reply to [`HelloReq`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloAck {
    pub protocol: u32,
    pub capabilities: Capabilities,
    /// Whether the daemon successfully bound its canonical `vault-key.sock`.
    #[serde(default = "default_true")]
    pub vault_sock_ready: bool,
}

/// Request forwarding a Tauri desktop command to `anclav-daemon`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcRequest {
    pub id: u64,
    pub command: String,
    pub args: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<(String, String)>,
}

/// Structured error returned by the daemon (mirrors `CoreErrorData` in `web/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcError {
    pub kind: String,
    pub code: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub params: serde_json::Value,
}

/// Reply to [`RpcRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcResponse {
    pub id: u64,
    pub result: Result<serde_json::Value, RpcError>,
}

/// Kind of raw binary stream tunneled over a non-zero `stream_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StreamKind {
    /// Browser RFB/VNC socket (`view.sock`).
    View { profile_id: String },
    /// Guest SSH socket (`ssh.sock`).
    Ssh { profile_id: String },
    /// Forwarded guest loopback port.
    PortForward { profile_id: String, guest_port: u16 },
}

/// Opens a bidirectional binary stream on `stream_id` (> 0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamOpen {
    pub stream_id: u32,
    pub kind: StreamKind,
}

/// Acknowledges or rejects [`StreamOpen`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamOpened {
    pub stream_id: u32,
    pub ok: bool,
    pub error: Option<String>,
}

/// Notification from the Windows `notify` watcher that a 9p-mounted project changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDirty {
    pub profile_id: String,
    pub project: String,
}

/// Multiplexed wire frame carried over the private stdio pipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Hello(HelloReq),
    HelloAck(HelloAck),
    RpcRequest(RpcRequest),
    RpcResponse(RpcResponse),
    Event {
        name: String,
        payload: serde_json::Value,
    },
    StreamOpen(StreamOpen),
    StreamOpened(StreamOpened),
    /// Raw binary bytes for an open stream (no JSON/base64 overhead).
    StreamData {
        stream_id: u32,
        bytes: Vec<u8>,
    },
    StreamClose {
        stream_id: u32,
        reason: Option<String>,
    },
    /// Signals write-side EOF on an open stream without tearing down the reverse direction.
    StreamHalfClose {
        stream_id: u32,
    },
    ProjectDirty(ProjectDirty),
    HostAction(HostActionReq),
    HostActionResult(HostActionResp),
    Ping(u64),
    Pong(u64),
}
