//! «1 VPS = 1 profile» (ADR 0032): a server in Direct VPS mode hosts one
//! profile and nothing else. Checked where a profile is placed (to say so
//! early, with the server's name) and again where it is made, under the
//! claims' lock, so two creations at once never both pass.

use anclav_domain::{Profile, ServerId};

/// The profile already on `server` that a new profile there conflicts with:
/// any one when the new profile is a Direct VPS one (`direct`), else a Direct
/// VPS one.
pub(crate) fn server_taken<'a>(
    profiles: &'a [Profile],
    server: &ServerId,
    direct: bool,
) -> Option<&'a Profile> {
    let mut there = profiles.iter().filter(|p| p.location.server() == Some(server));
    if direct {
        there.next()
    } else {
        there.find(|p| p.is_direct_host())
    }
}
