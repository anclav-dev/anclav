//! The browser's data in its machine (ADR 0013): cookies out to a file and in
//! from one, data cleared. Strictly read-only cookie export works even while
//! the browser is open (via a private WAL-safe snapshot); mutating operations
//! require the browser to be closed. Cookies pass through here in memory only:
//! the caller writes an export to the file the person named, and nothing of
//! them goes to a log, an error or the profile.

use std::time::{Duration, Instant};

use anclav_domain::{
    ClearKind, Cookie, CookieFormat, DataAnswer, DataAsk, DataRefusal, ProfileId, cookie_file, parse_cookies,
};

use crate::browser::BrowserService;
use crate::browser_transfer::TransferError;
use crate::error::{AppError, StepExt};
use crate::ports::{ImageCatalog, MachineRuntime, ProfileStore};

/// Default timeout while waiting for a running profile browser to close before
/// mutating its cookie or profile databases.
pub const BROWSER_DATA_CLOSE_TIMEOUT: Duration = Duration::from_secs(15);
/// Interval between browser status polls while waiting for close.
pub const BROWSER_DATA_CLOSE_POLL: Duration = Duration::from_millis(50);

/// What an import did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    pub cookies: u32,
    /// Entries of the file that are not cookies a browser keeps.
    pub dropped: usize,
}

/// A cookie file to write, and how many cookies it holds.
pub struct Exported {
    pub text: String,
    pub cookies: usize,
}

impl std::fmt::Debug for Exported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Exported({} cookies)", self.cookies)
    }
}

impl<S: ProfileStore, R: MachineRuntime, I: ImageCatalog> BrowserService<'_, S, R, I> {
    /// Adds the cookies of `text` (JSON or Netscape) to the browser's.
    pub fn import_cookies(&self, id: &ProfileId, text: &str) -> Result<Imported, AppError> {
        let read = parse_cookies(text)?;
        let dropped = read.dropped;
        let cookies = self.import_cookie_list(id, read.list)?;
        Ok(Imported { cookies, dropped })
    }

    /// Writes validated `cookies` into the browser's profile (browser must be closed).
    pub fn import_cookie_list(&self, id: &ProfileId, cookies: Vec<Cookie>) -> Result<u32, AppError> {
        match self.data(id, DataAsk::ImportCookies { cookies })? {
            DataAnswer::Imported { count } => Ok(count),
            _ => Err(AppError::BrowserData(id.clone())),
        }
    }

    /// Reads the browser's live cookies even while the browser is open.
    pub fn export_raw_cookies(&self, id: &ProfileId) -> Result<Vec<Cookie>, AppError> {
        match self.data(id, DataAsk::ExportCookies)? {
            DataAnswer::Cookies { cookies } => Ok(cookies),
            _ => Err(AppError::BrowserData(id.clone())),
        }
    }

    /// The browser's cookies as a file of `format` (works while browser is open or closed).
    pub fn export_cookies(&self, id: &ProfileId, format: CookieFormat) -> Result<Exported, AppError> {
        let cookies = self.export_raw_cookies(id)?;
        Ok(Exported {
            text: cookie_file(&cookies, format),
            cookies: cookies.len(),
        })
    }

    pub fn clear_data(&self, id: &ProfileId, kinds: &[ClearKind]) -> Result<(), AppError> {
        self.data(
            id,
            DataAsk::Clear {
                kinds: kinds.to_vec(),
            },
        )
        .map(drop)
    }

    /// Clears selected browser data, optionally closing a running browser first.
    pub fn clear_data_with_close(
        &self,
        id: &ProfileId,
        kinds: &[ClearKind],
        close_if_open: bool,
    ) -> Result<(), AppError> {
        self.check(id)?;
        if close_if_open && self.ready(id)? {
            self.close_and_wait(id, BROWSER_DATA_CLOSE_TIMEOUT, BROWSER_DATA_CLOSE_POLL)?;
        }
        self.clear_data(id, kinds)
    }

    /// Closes an open browser cleanly and waits until it settles.
    pub(crate) fn close_and_wait(
        &self,
        id: &ProfileId,
        timeout: Duration,
        poll: Duration,
    ) -> Result<(), AppError> {
        self.close(id)?;
        let start = Instant::now();
        while self.ready(id)? {
            if start.elapsed() >= timeout {
                return Err(TransferError::BrowserCloseTimedOut.into());
            }
            std::thread::sleep(poll);
        }
        Ok(())
    }

    fn data(&self, id: &ProfileId, ask: DataAsk) -> Result<DataAnswer, AppError> {
        self.check(id)?;
        let browser_open = self.ready(id)?;
        if !matches!(ask, DataAsk::ExportCookies) && browser_open {
            return Err(AppError::BrowserOpen(id.clone()));
        }
        match self
            .runtime
            .browser_data(id, ask)
            .step("work on the browser's data")?
        {
            Ok(answer) => Ok(answer),
            Err(DataRefusal::BrowserRunning) => Err(AppError::BrowserOpen(id.clone())),
            Err(DataRefusal::NoBrowser) => Err(AppError::NoBrowser(id.clone())),
            Err(DataRefusal::Failed) => Err(AppError::BrowserData(id.clone())),
        }
    }
}
