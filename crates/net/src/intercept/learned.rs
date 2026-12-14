//! What one boot learned about the watched hosts: the tools (by their hello's
//! shape) that refused the authority, and the hosts passed whole from now on,
//! because our own TLS could not verify them or too many tools refused there.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

use super::Passed;

/// Shapes of refusing hellos remembered per host; past them the host passes
/// whole, so a guest that varies its hello cannot grow the set without end.
const REFUSED_SHAPES: usize = 16;

#[derive(Debug, Default)]
pub(super) struct Learned(Mutex<Inner>);

#[derive(Debug, Default)]
struct Inner {
    refused: HashMap<String, HashSet<u64>>,
    whole: HashMap<String, Passed>,
}

impl Learned {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Why a connection to `host` passes whatever its hello: none when it may be opened.
    pub(super) fn host_passes(&self, host: &str) -> Option<Passed> {
        self.inner().whole.get(host).copied()
    }

    /// Whether this tool (`shape`) refused the authority at `host` before.
    pub(super) fn refused(&self, host: &str, shape: u64) -> bool {
        self.inner().refused.get(host).is_some_and(|s| s.contains(&shape))
    }

    /// A tool refused the authority at `host`.
    pub(super) fn learn_refusal(&self, host: &str, shape: u64) {
        let mut inner = self.inner();
        let shapes = inner.refused.entry(host.to_owned()).or_default();
        shapes.insert(shape);
        if shapes.len() >= REFUSED_SHAPES {
            inner.refused.remove(host);
            inner.whole.insert(host.to_owned(), Passed::Refused);
        }
    }

    /// Our own TLS could not verify `host`'s certificate (a private endpoint):
    /// the tool verifies it itself, untouched, from now on.
    pub(super) fn learn_unverified(&self, host: &str) {
        let mut inner = self.inner();
        inner.refused.remove(host);
        inner.whole.insert(host.to_owned(), Passed::Unverified);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_passes_whole_once_too_many_tools_refused_there() {
        let l = Learned::default();
        for shape in 0..REFUSED_SHAPES as u64 - 1 {
            l.learn_refusal("h", shape);
            assert!(l.refused("h", shape));
        }
        assert_eq!(l.host_passes("h"), None);
        l.learn_refusal("h", u64::MAX);
        assert_eq!(l.host_passes("h"), Some(Passed::Refused));
        assert!(l.inner().refused.is_empty(), "the shapes are let go");
    }

    #[test]
    fn an_unverified_host_passes_whole() {
        let l = Learned::default();
        l.learn_unverified("h");
        assert_eq!(l.host_passes("h"), Some(Passed::Unverified));
        assert_eq!(l.host_passes("other"), None);
    }
}
