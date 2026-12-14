//! The greeting the page made for a profile's next new shell: text for the
//! screen only (it is drawn as the shell's first output, `terminal::open`),
//! never sent to the machine.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// The most a greeting may be: a screenful of text.
const MAX: usize = 8 * 1024;

#[derive(Debug, Default)]
pub struct Greetings(Mutex<HashMap<String, String>>);

impl Greetings {
    /// Keeps the greeting for the profile's next new shell; too long a one is not kept.
    pub fn keep(&self, profile: &str, text: &str) {
        if text.len() <= MAX {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(profile.to_owned(), text.to_owned());
        }
    }

    /// The kept greeting, once: a shell that already runs does not use it, so
    /// it is taken (and dropped) on every ask.
    pub fn take(&self, profile: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_greeting_is_taken_once_and_a_long_one_is_not_kept() {
        let greetings = Greetings::default();
        greetings.keep("p", "hello");
        assert_eq!(greetings.take("p").as_deref(), Some("hello"));
        assert_eq!(greetings.take("p"), None);
        greetings.keep("p", &"x".repeat(MAX + 1));
        assert_eq!(greetings.take("p"), None);
    }
}
