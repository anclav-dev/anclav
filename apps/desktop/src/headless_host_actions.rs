//! Process-wide reverse [`HostActionSender`] slot for `anclav-daemon`, routing
//! clipboard, native file dialogs, Explorer reveal, and DPAPI key persistence
//! back to the Windows desktop shell over the private stdio pipe.

use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anclav_win_bridge::{
    FileDialogKind, HostAction, HostActionOutput, HostActionSender, VaultKeyMaterial,
};
use zeroize::Zeroizing;

use crate::error::{Code, CommandError, CommandResult};

const BLOCKING_WAIT_TIMEOUT: Duration = Duration::from_secs(65);

struct ActiveHostActions {
    sender: HostActionSender,
    rt: tokio::runtime::Handle,
}

static HOST_ACTIONS: Mutex<Option<ActiveHostActions>> = Mutex::new(None);

/// Installs the active [`HostActionSender`] captured during `anclav_win_bridge::serve`.
pub(crate) fn set_sender(sender: HostActionSender) {
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    *HOST_ACTIONS.lock().unwrap_or_else(PoisonError::into_inner) =
        Some(ActiveHostActions { sender, rt });
}

/// Clears the active sender when the stdio bridge disconnects.
pub(crate) fn clear_sender() {
    *HOST_ACTIONS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn current_sender() -> Option<(HostActionSender, tokio::runtime::Handle)> {
    let guard = HOST_ACTIONS.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .as_ref()
        .map(|active| (active.sender.clone(), active.rt.clone()))
}

/// Sends a [`HostAction`] asynchronously over the active stdio bridge.
pub(crate) async fn call(action: HostAction) -> Result<HostActionOutput, String> {
    let Some((sender, _)) = current_sender() else {
        return Err("host actions unavailable".into());
    };
    sender.request(action).await
}

/// Sends a [`HostAction`] synchronously from a blocking or non-Tokio thread.
///
/// Guards against Tokio worker deadlock: refuses `current_thread` runtimes
/// explicitly, uses `tokio::task::block_in_place` on multi-threaded workers,
/// and bounds the wait with [`BLOCKING_WAIT_TIMEOUT`].
pub(crate) fn call_blocking(action: HostAction) -> Result<HostActionOutput, String> {
    let current_rt = tokio::runtime::Handle::try_current().ok();
    if let Some(ref handle) = current_rt
        && handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::CurrentThread
    {
        return Err("call_blocking cannot run on a current_thread Tokio runtime".to_owned());
    }
    let Some((sender, rt)) = current_sender() else {
        return Err("host actions unavailable".into());
    };
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    rt.spawn(async move {
        let _ = tx.send(sender.request(action).await);
    });
    let wait = || rx.recv_timeout(BLOCKING_WAIT_TIMEOUT);
    let received = if current_rt.is_some() {
        tokio::task::block_in_place(wait)
    } else {
        wait()
    };
    match received {
        Ok(res) => res,
        Err(RecvTimeoutError::Timeout) => Err("host action timed out".to_owned()),
        Err(RecvTimeoutError::Disconnected) => Err("host action task dropped".to_owned()),
    }
}

/// Routes a clipboard write to the Windows host when a bridge sender is active.
/// Returns `None` when no sender is installed (allowing unit tests to run locally).
pub(crate) fn try_clipboard_write(text: &str, ttl: Option<Duration>) -> Option<CommandResult<()>> {
    current_sender()?;
    let ephemeral_ttl_ms = ttl.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let res = call_blocking(HostAction::ClipboardWrite {
        text: Zeroizing::new(text.to_owned()),
        ephemeral_ttl_ms,
    })
    .map(|_| ())
    .map_err(|_| CommandError::new(Code::Clipboard));
    Some(res)
}

/// Routes an immediate ephemeral clipboard wipe to the Windows host when active.
pub(crate) fn try_clipboard_clear_ephemeral() -> bool {
    if current_sender().is_none() {
        return false;
    }
    let _ = call_blocking(HostAction::ClipboardClearEphemeral);
    true
}

/// Opens a native Windows file/folder dialog and returns WSL-translated paths.
pub(crate) async fn file_dialog(
    kind: FileDialogKind,
    title: String,
    default_name: Option<String>,
    extensions: Vec<String>,
) -> Vec<PathBuf> {
    match call(HostAction::FileDialog {
        kind,
        title,
        default_name,
        extensions,
    })
    .await
    {
        Ok(HostActionOutput::Paths { paths }) => paths.into_iter().map(PathBuf::from).collect(),
        _ => Vec::new(),
    }
}

/// Routes "Show in Explorer" (`project_views::reveal`) to the Windows host when active.
pub(crate) fn try_reveal_path(target: &Path) -> Option<Result<(), CommandError>> {
    current_sender()?;
    let wsl_path = target.to_string_lossy().into_owned();
    let res = call_blocking(HostAction::RevealPath { wsl_path })
        .map(|_| ())
        .map_err(|detail| CommandError::new(Code::FinderFailed).with("detail", detail));
    Some(res)
}

/// Reads copied Windows clipboard files (`CF_HDROP`) or a saved clipboard image
/// via the Windows desktop shell, returning `(paths, ephemeral)` where `paths`
/// are WSL-accessible `/mnt/...` paths and `ephemeral` marks temporary pasted
/// image files that must be deleted after upload or discard.
pub fn read_clipboard_files() -> Result<(Vec<PathBuf>, bool), String> {
    match call_blocking(HostAction::ReadClipboardFilesOrImage)? {
        HostActionOutput::ClipboardFiles { paths, ephemeral } => {
            Ok((paths.into_iter().map(PathBuf::from).collect(), ephemeral))
        }
        HostActionOutput::Paths { paths } => {
            Ok((paths.into_iter().map(PathBuf::from).collect(), false))
        }
        HostActionOutput::Ack => Ok((Vec::new(), false)),
    }
}

/// Persists a verified 32-byte vault master key to Windows DPAPI via the host shell.
pub(crate) fn save_vault_master_key(raw: &[u8; 32]) -> Result<(), String> {
    let wire_key = VaultKeyMaterial::new(raw.to_vec());
    call_blocking(HostAction::SaveVaultMasterKey { key: wire_key }).map(|_| ())
}

/// Updates the live `vault-key.sock` server in place after a verified recovery-key restore.
pub(crate) fn sync_restored_vault_key(raw: Zeroizing<[u8; 32]>) {
    crate::headless_daemon::vault_sock::update_active_key(raw);
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn call_blocking_refuses_current_thread_runtime_without_deadlock() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("current_thread runtime");
        let err = rt.block_on(async { call_blocking(HostAction::ClipboardClearEphemeral) })
            .expect_err("must reject current_thread runtime");
        assert!(err.contains("current_thread"), "{err}");
    }
}
