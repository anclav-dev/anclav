//! Where a running machine is on the internet: its exit's public address and
//! that address's country (and city, when the echo service names it), as its
//! network last asked them through the exit (ADR 0004). Kept in the machine's
//! memory only, never on disk.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExitAddress {
    /// `country`: ISO 3166 alpha-2; `city`: its name as the service gives it;
    /// `timezone`: exact IANA zone; `coords`: `(lat, lon)` in micro-degrees,
    /// when the echo service knows them.
    Found {
        ip: IpAddr,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        country: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        city: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timezone: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        coords: Option<(i32, i32)>,
    },
    /// Not found; `why`: a code the app words (`anclav_net::Why::code`);
    /// `detail`: what happened, in the log's English (the proxy's or the
    /// service's own answer), for the person to copy.
    Unknown {
        why: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
}
