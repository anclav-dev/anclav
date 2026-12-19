//! The executable this server was started from. An update of the app replaces
//! that file while clients keep the server running: this process would go on
//! with the old version's code (and its data types) next to the new app, so it
//! stops instead and the client starts the new one (W22-01).

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rmcp::RoleServer;
use rmcp::model::{ErrorCode, ErrorData, JsonRpcMessage, ServerJsonRpcMessage};
use rmcp::service::RxJsonRpcMessage;
use rmcp::transport::Transport;

/// JSON-RPC's first implementation-defined server error.
pub(super) const ERR_REPLACED: ErrorCode = ErrorCode(-32_000);
/// What the error to the request that found it replaced says.
pub(super) const REPLACED_MSG: &str = "anclav was updated since this MCP server started: it stopped; restart the MCP server to use the new version";

/// The file and its identity (`dev`, `ino`) when this process started.
#[derive(Debug)]
pub(super) struct OwnExe {
    path: Option<PathBuf>,
    at_start: Option<(u64, u64)>,
}

impl OwnExe {
    /// This process's executable, as it is now.
    pub(super) fn now() -> Self {
        Self::at(std::env::current_exe().ok())
    }

    pub(super) fn at(path: Option<PathBuf>) -> Self {
        let at_start = path.as_deref().and_then(identity);
        Self { path, at_start }
    }

    /// Whether another file stands at its path now (or none does). One that
    /// could not be looked at when this started is never taken as replaced.
    pub(super) fn replaced(&self) -> bool {
        self.at_start.is_some() && self.path.as_deref().and_then(identity) != self.at_start
    }
}

/// A transport that ends the session at the first message after the executable
/// was replaced, answering that message when it is a request.
#[derive(Debug)]
pub(super) struct StopsWhenReplaced<T> {
    inner: T,
    own: OwnExe,
}

impl<T> StopsWhenReplaced<T> {
    pub(super) fn new(inner: T, own: OwnExe) -> Self {
        Self { inner, own }
    }
}

impl<T: Transport<RoleServer>> Transport<RoleServer> for StopsWhenReplaced<T> {
    type Error = T::Error;

    fn send(
        &mut self,
        item: ServerJsonRpcMessage,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        self.inner.send(item)
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        let message = self.inner.receive().await?;
        if !self.own.replaced() {
            return Some(message);
        }
        if let JsonRpcMessage::Request(request) = message {
            let refusal = ErrorData::new(ERR_REPLACED, REPLACED_MSG, None);
            // The session ends either way: a client that stopped reading misses only this answer.
            let _ = self
                .inner
                .send(ServerJsonRpcMessage::error(refusal, Some(request.id)))
                .await;
        }
        None
    }

    fn close(&mut self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        self.inner.close()
    }
}

fn identity(path: &Path) -> Option<(u64, u64)> {
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_executable_swapped_by_an_update_is_seen_and_an_unchanged_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("anclav");
        std::fs::write(&exe, "old").unwrap();
        let own = OwnExe::at(Some(exe.clone()));
        assert!(!own.replaced());
        // The updater moves the new bundle into place.
        let new = dir.path().join("anclav.new");
        std::fs::write(&new, "new").unwrap();
        std::fs::rename(&new, &exe).unwrap();
        assert!(own.replaced());
        std::fs::remove_file(&exe).unwrap();
        assert!(own.replaced(), "gone (as Linux shows a deleted executable)");
        assert!(!OwnExe::at(None).replaced());
    }
}
