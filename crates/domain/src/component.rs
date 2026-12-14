//! Optional components a profile turns on (ADR 0018): big, read-only pieces
//! shared by every profile that uses them, each attached to its machine as a
//! layer. The browser is the only one yet; the set is stored by id, so more
//! join it without a change to stored profiles.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Component {
    /// The profile's own browser (ADR 0009, 0013).
    Browser,
}

/// The components a profile has on. A new profile has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Components(BTreeSet<Component>);

impl Components {
    /// What a profile stored before components existed has: the browser every
    /// machine had then.
    pub fn stored_before_components() -> Self {
        Self(BTreeSet::from([Component::Browser]))
    }

    pub fn has(&self, component: Component) -> bool {
        self.0.contains(&component)
    }

    /// Turns `component` on or off; whether that changed anything.
    pub fn set(&mut self, component: Component, on: bool) -> bool {
        if on {
            self.0.insert(component)
        } else {
            self.0.remove(&component)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_says_whether_it_changed() {
        let mut c = Components::default();
        assert!(!c.has(Component::Browser));
        assert!(c.set(Component::Browser, true));
        assert!(!c.set(Component::Browser, true));
        assert!(c.has(Component::Browser));
        assert!(c.set(Component::Browser, false));
        assert!(!c.has(Component::Browser));
    }
}
