//! Reverse host-action RPC channel (`anclav-daemon` -> Windows desktop shell):
//! clipboard writes, ephemeral clipboard clearing, native file dialogs,
//! Explorer reveal, terminal launch, and DPAPI master key persistence.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

use crate::protocol::{Frame, VaultKeyMaterial};
use crate::server::BoxFuture;
use crate::stream::{MapGuard, insert_entry};

const HOST_ACTION_TIMEOUT: Duration = Duration::from_secs(30);
const FILE_DIALOG_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) type HostActionMap = Arc<StdMutex<HashMap<u64, oneshot::Sender<HostActionResp>>>>;

/// Native file/folder picker mode requested by the WSL2 daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileDialogKind {
    OpenFile,
    OpenFiles,
    OpenFolder,
    SaveFile,
}

mod zeroizing_string {
    use serde::{Deserialize, Deserializer, Serializer};
    use zeroize::Zeroizing;

    pub fn serialize<S: Serializer>(
        value: &Zeroizing<String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(value.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Zeroizing<String>, D::Error> {
        String::deserialize(deserializer).map(Zeroizing::new)
    }
}

/// Action initiated by the WSL2 daemon and executed on the Windows desktop host.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum HostAction {
    ClipboardWrite {
        #[serde(with = "zeroizing_string")]
        text: Zeroizing<String>,
        ephemeral_ttl_ms: Option<u64>,
    },
    ClipboardClearEphemeral,
    ReadClipboardFilesOrImage,
    FileDialog {
        kind: FileDialogKind,
        title: String,
        default_name: Option<String>,
        extensions: Vec<String>,
    },
    RevealPath {
        wsl_path: String,
    },
    OpenTerminal {
        profile_id: String,
    },
    SaveVaultMasterKey {
        key: VaultKeyMaterial,
    },
}

impl fmt::Debug for HostAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClipboardWrite {
                text,
                ephemeral_ttl_ms,
            } => f
                .debug_struct("ClipboardWrite")
                .field("text", &format_args!("[redacted; {} bytes]", text.len()))
                .field("ephemeral_ttl_ms", ephemeral_ttl_ms)
                .finish(),
            Self::ClipboardClearEphemeral => f.write_str("ClipboardClearEphemeral"),
            Self::ReadClipboardFilesOrImage => f.write_str("ReadClipboardFilesOrImage"),
            Self::FileDialog {
                kind,
                title,
                default_name,
                extensions,
            } => f
                .debug_struct("FileDialog")
                .field("kind", kind)
                .field("title", title)
                .field("default_name", default_name)
                .field("extensions", extensions)
                .finish(),
            Self::RevealPath { wsl_path } => f
                .debug_struct("RevealPath")
                .field("wsl_path", wsl_path)
                .finish(),
            Self::OpenTerminal { profile_id } => f
                .debug_struct("OpenTerminal")
                .field("profile_id", profile_id)
                .finish(),
            Self::SaveVaultMasterKey { key } => f
                .debug_struct("SaveVaultMasterKey")
                .field("key", key)
                .finish(),
        }
    }
}

/// Request envelope carrying one [`HostAction`] from the WSL2 daemon to Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostActionReq {
    pub id: u64,
    pub action: HostAction,
}

/// Structured result payload returned by Windows for a [`HostAction`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostActionOutput {
    Ack,
    Paths { paths: Vec<String> },
    ClipboardFiles {
        paths: Vec<String>,
        #[serde(default)]
        ephemeral: bool,
    },
}

/// Reply envelope for [`HostActionReq`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostActionResp {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<HostActionOutput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Windows-side handler invoked when `anclav-daemon` sends [`Frame::HostAction`].
pub trait HostActionHandler: Send + Sync {
    fn handle(&self, action: HostAction) -> BoxFuture<'_, Result<HostActionOutput, String>>;
}

/// Cloneable handle passed to [`crate::BridgeHandler::on_host_action_sender`] so
/// the WSL2 daemon can invoke Windows host actions over the active stdio bridge.
#[derive(Clone)]
pub struct HostActionSender {
    outbound: mpsc::Sender<Frame>,
    next_id: Arc<AtomicU64>,
    pending: HostActionMap,
}

impl fmt::Debug for HostActionSender {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostActionSender").finish_non_exhaustive()
    }
}

impl HostActionSender {
    pub(crate) fn new(outbound: mpsc::Sender<Frame>, pending: HostActionMap) -> Self {
        Self {
            outbound,
            next_id: Arc::new(AtomicU64::new(1)),
            pending,
        }
    }

    /// Sends `action` to the Windows desktop shell and waits for its response
    /// (300s timeout for `FileDialog`, 30s timeout for all other actions).
    pub async fn request(&self, action: HostAction) -> Result<HostActionOutput, String> {
        let timeout = match action {
            HostAction::FileDialog { .. } => FILE_DIALOG_TIMEOUT,
            _ => HOST_ACTION_TIMEOUT,
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        insert_entry(&self.pending, id, tx);
        let _guard = MapGuard::new(&self.pending, id);
        self.outbound
            .send(Frame::HostAction(HostActionReq { id, action }))
            .await
            .map_err(|_| "bridge disconnected".to_owned())?;
        let resp = tokio::time::timeout(timeout, rx)
            .await
            .map_err(|_| "host action timed out".to_owned())?
            .map_err(|_| "bridge disconnected".to_owned())?;
        if resp.ok {
            Ok(resp.output.unwrap_or(HostActionOutput::Ack))
        } else {
            Err(resp.error.unwrap_or_else(|| "host action failed".to_owned()))
        }
    }
}
