//! What asks for the person's attention about a profile's browser, the quiet
//! way: the Dock bounces once when a program in the machine opens a page
//! ([`Attention`]), and the profile shows a sign while such a page waits
//! unseen ([`PagesSeen`]). Neither opens, raises or focuses a window.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// However often programs in machines open pages, the Dock asks for the
/// person's attention at most this often.
const ATTENTION_EVERY: Duration = Duration::from_secs(30);

/// How many pages programs in each machine opened, as last seen, and when the
/// app last asked for attention.
#[derive(Debug, Default)]
pub struct Attention {
    opened: HashMap<String, u32>,
    asked: Option<Instant>,
}

impl Attention {
    /// The counts now: true when a profile's grew since the last list and the
    /// last ask is at least [`ATTENTION_EVERY`] ago. A machine that restarted
    /// counts from zero again.
    pub fn note<'a>(&mut self, counts: impl Iterator<Item = (&'a str, u32)>, now: Instant) -> bool {
        let mut grew = false;
        let mut seen = HashMap::new();
        for (id, n) in counts {
            grew |= self.opened.get(id).is_some_and(|before| n > *before);
            seen.insert(id.to_owned(), n);
        }
        self.opened = seen;
        if !grew
            || self
                .asked
                .is_some_and(|at| now.duration_since(at) < ATTENTION_EVERY)
        {
            return false;
        }
        self.asked = Some(now);
        true
    }
}

/// How many pages programs in each machine opened by the time the person last
/// saw its browser window.
#[derive(Debug, Default)]
pub struct PagesSeen(HashMap<String, u32>);

impl PagesSeen {
    /// The first count heard of a machine counts as seen: pages from before the
    /// app looked are no news. An open window shows its pages; a machine that
    /// restarted counts from zero again.
    pub fn unseen(&mut self, id: &str, opened: u32, window_open: bool) -> bool {
        let seen = self.0.entry(id.to_owned()).or_insert(opened);
        if window_open || opened < *seen {
            *seen = opened;
        }
        opened > *seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_a_machine_opens_ask_for_attention_at_most_once_in_a_while() {
        let mut a = Attention::default();
        let t0 = Instant::now();
        let list = |n: u32| [("work", n), ("home", 0)].into_iter();
        assert!(!a.note(list(3), t0), "the first list is how things stand");
        assert!(!a.note(list(3), t0), "nothing new");
        assert!(a.note(list(4), t0), "a new page");
        // A machine that opens pages in a loop gets one ask per while.
        for n in 5..50 {
            assert!(!a.note(list(n), t0 + Duration::from_secs(1)));
        }
        assert!(a.note(list(51), t0 + ATTENTION_EVERY));
        // Restarted: its count starts again, and only a new page asks.
        let later = t0 + ATTENTION_EVERY * 3;
        assert!(!a.note(list(0), later));
        assert!(a.note(list(1), later));
    }

    #[test]
    fn a_new_profile_or_one_seen_for_the_first_time_does_not_ask() {
        let mut a = Attention::default();
        let t0 = Instant::now();
        assert!(!a.note([("work", 0)].into_iter(), t0));
        assert!(!a.note([("work", 0), ("new", 2)].into_iter(), t0));
    }

    #[test]
    fn a_page_waits_unseen_until_its_window_is_open() {
        let mut seen = PagesSeen::default();
        assert!(!seen.unseen("a", 3, false), "pages from before the app looked");
        assert!(seen.unseen("a", 4, false), "a new one with the window closed");
        assert!(seen.unseen("a", 4, false), "until the person looks");
        assert!(!seen.unseen("a", 4, true));
        assert!(!seen.unseen("a", 5, true), "shown in the open window");
        assert!(!seen.unseen("a", 0, false), "the machine restarted");
        assert!(seen.unseen("a", 1, false));
    }
}
