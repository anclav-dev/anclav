//! Guest changes that wait for the person: they look at the guest's version
//! ([`Engine::look_at`], its content and hash) and accept exactly that version
//! ([`Engine::accept`]); a version changed since is not taken.

use crate::client::{Conn, Seen};
use crate::engine::Engine;
use crate::tree::Entry;
use crate::wire::WireError;

/// At most this much of a guest version is shown.
pub const LOOK_LIMIT: usize = 1024 * 1024;

impl Engine {
    /// The guest's present version of a file waiting for review. The outer error
    /// means the stream broke (the caller must drop the connection); the inner
    /// error explains why this file could not be shown.
    pub fn look_at(&mut self, conn: &mut Conn, path: &str) -> Result<Result<Seen, String>, WireError> {
        let entry = match self.waiting(path) {
            Ok(entry) => entry.clone(),
            Err(reason) => return Ok(Err(reason)),
        };
        conn.look_at(path, &entry, LOOK_LIMIT, self.project.limits.max_file)
    }

    /// Takes the guest's version of a file held for review if its content still has
    /// `hash` (hex, as the review shows it); it is applied in the next cycle.
    pub fn accept(&mut self, path: &str, hash: &str) -> Result<(), String> {
        let now = self.waiting(path)?.hash().ok_or("not a file in the guest")?;
        if !now.to_string().eq_ignore_ascii_case(hash.trim()) {
            return Err(format!(
                "{path} in the machine is not the version with hash {hash} any more (now {now}); \
                 look at it again"
            ));
        }
        self.accepted.insert(path.to_owned(), now);
        self.retry.insert(path.to_owned());
        Ok(())
    }

    fn waiting(&self, path: &str) -> Result<&Entry, String> {
        if !self.marks.review.contains(path) {
            return Err(format!("{path} does not wait for review"));
        }
        self.guest
            .get(path)
            .filter(|e| e.hash().is_some())
            .ok_or_else(|| format!("{path} is not a file in the machine"))
    }
}
