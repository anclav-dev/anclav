//! What is asked of the browser's data in its machine (ADR 0013): its cookies
//! out and in, and data cleared. All of it works on the browser's profile
//! folder while the browser is closed.

use serde::{Deserialize, Serialize};

use super::cookies::Cookie;

/// What a «clear data» removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClearKind {
    Cookies,
    /// Pages and files kept to load faster.
    Cache,
    /// What sites keep apart from cookies: local storage, databases, service workers.
    SiteData,
    /// Visited pages (bookmarks stay), form entries, and the session: open and
    /// closed tabs, with the cookies a session keeps.
    History,
}

impl ClearKind {
    pub const ALL: [Self; 4] = [Self::Cookies, Self::Cache, Self::SiteData, Self::History];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum DataAsk {
    ExportCookies,
    /// Added to the browser's, replacing one of the same host, path and name.
    ImportCookies {
        cookies: Vec<Cookie>,
    },
    Clear {
        kinds: Vec<ClearKind>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "done", rename_all = "snake_case")]
pub enum DataAnswer {
    Cookies { cookies: Vec<Cookie> },
    Imported { count: u32 },
    Cleared,
}

/// Why it was not done, as a code: what failed may quote the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataRefusal {
    /// The browser is open: it holds its files and would write over the change.
    BrowserRunning,
    /// The machine started without the browser's layer (ADR 0018).
    NoBrowser,
    /// It failed in the machine (its log says how).
    Failed,
}
