//! Shared in-memory state machine for at-most-one active in-app desktop update.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;

use crate::error::CommandError;

/// Tauri event name pushed to `main` whenever app update state changes.
pub const APP_UPDATE_EVENT: &str = "app-update";

/// Live state of an in-app desktop update download / installation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum AppUpdateProgress {
    #[default]
    Idle,
    #[serde(rename_all = "camelCase")]
    Downloading {
        version: String,
        done: u64,
        total: u64,
    },
    Verifying {
        version: String,
    },
    Ready {
        version: String,
    },
    #[serde(rename_all = "camelCase")]
    Failed {
        version: String,
        error: CommandError,
    },
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct StagedAppUpdate {
    pub app_path: PathBuf,
}

#[derive(Debug, Default)]
struct Slot {
    cancel: Option<Arc<AtomicBool>>,
    progress: AppUpdateProgress,
    staged: Option<StagedAppUpdate>,
}

/// Shared coordinator for at-most-one active in-app desktop update download.
#[derive(Debug, Default)]
pub struct AppUpdates {
    slot: Mutex<Slot>,
}

impl AppUpdates {
    pub fn progress(&self) -> AppUpdateProgress {
        self.slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .progress
            .clone()
    }

    pub fn staged(&self) -> Option<StagedAppUpdate> {
        self.slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .staged
            .clone()
    }

    /// Reserves the single download slot, returning its cancel flag, or `None`
    /// if a download is already active.
    pub fn begin(&self, version: String, total: u64) -> Option<Arc<AtomicBool>> {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.cancel.is_some() {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        slot.cancel = Some(Arc::clone(&cancel));
        slot.staged = None;
        slot.progress = AppUpdateProgress::Downloading {
            version,
            done: 0,
            total,
        };
        Some(cancel)
    }

    pub fn set_progress(&self, next: AppUpdateProgress) {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner).progress = next;
    }

    pub fn finish_ready(&self, version: String, app_path: PathBuf) -> AppUpdateProgress {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        slot.cancel = None;
        slot.staged = Some(StagedAppUpdate { app_path });
        slot.progress = AppUpdateProgress::Ready { version };
        slot.progress.clone()
    }

    pub fn finish_terminal(&self, next: AppUpdateProgress) -> AppUpdateProgress {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        slot.cancel = None;
        slot.staged = None;
        slot.progress = next;
        slot.progress.clone()
    }

    pub fn cancel(&self) {
        if let Some(flag) = self
            .slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cancel
            .as_ref()
        {
            flag.store(true, Ordering::Relaxed);
        }
    }
}
