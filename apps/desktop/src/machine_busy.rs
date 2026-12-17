//! Which machines the app is starting or stopping, one action at a time per
//! machine. Each mark is held by a [`Busy`] guard: dropping it lets the
//! machine go and wakes whoever waits for it, also when the action panicked
//! (the app keeps running past a panic on a worker thread), so no machine
//! stays «busy» until the app restarts.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use crate::error::{Code, CommandError, CommandResult};
use crate::views::Doing;

#[derive(Debug, Default)]
struct Marks {
    doing: Mutex<HashMap<String, Doing>>,
    done: Condvar,
}

impl Marks {
    fn locked(&self) -> MutexGuard<'_, HashMap<String, Doing>> {
        self.doing.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The marks of every machine.
#[derive(Debug, Default)]
pub struct BusyMarks(Arc<Marks>);

/// A machine's mark: there while this lives.
#[derive(Debug)]
#[must_use = "the machine is busy only while its mark is held"]
pub struct Busy {
    marks: Arc<Marks>,
    id: String,
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.marks.locked().remove(&self.id);
        self.marks.done.notify_all();
    }
}

impl BusyMarks {
    pub fn doing(&self, id: &str) -> Option<Doing> {
        self.0.locked().get(id).copied()
    }

    /// Marks the machine as being started or stopped; `Busy` while it is already.
    pub fn begin(&self, id: &str, doing: Doing) -> CommandResult<Busy> {
        let mut all = self.0.locked();
        if all.contains_key(id) {
            return Err(CommandError::new(Code::Busy));
        }
        all.insert(id.to_owned(), doing);
        Ok(Busy {
            marks: Arc::clone(&self.0),
            id: id.to_owned(),
        })
    }

    /// Waits until the machine's mark goes.
    pub fn wait_idle(&self, id: &str) {
        let mut all = self.0.locked();
        while all.contains_key(id) {
            all = self.0.done.wait(all).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_mark_goes_with_its_guard_even_when_the_action_panics() {
        let marks = BusyMarks::default();
        let busy = marks.begin("work", Doing::Starting).unwrap();
        std::thread::scope(|s| {
            let waiter = s.spawn(|| marks.wait_idle("work"));
            let action = s.spawn(move || {
                let _busy = busy;
                std::thread::sleep(Duration::from_millis(20));
                std::panic::resume_unwind(Box::new("an action that panics"));
            });
            assert!(action.join().is_err());
            waiter.join().unwrap();
        });
        assert_eq!(marks.doing("work"), None, "the machine stays busy for good");
        drop(marks.begin("work", Doing::Stopping).unwrap());
    }

    #[test]
    fn one_action_at_a_time_per_machine() {
        let marks = BusyMarks::default();
        let work = marks.begin("work", Doing::Starting).unwrap();
        assert!(marks.begin("work", Doing::Stopping).is_err());
        let _other = marks.begin("other", Doing::Stopping).unwrap();
        assert_eq!(marks.doing("work"), Some(Doing::Starting));
        drop(work);
        assert_eq!(marks.doing("work"), None);
        assert!(marks.begin("work", Doing::Stopping).is_ok());
    }
}
