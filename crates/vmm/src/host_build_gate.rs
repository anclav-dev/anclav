//! «Do you have this one?» (ADR 0030): the machine asks about one program name at
//! a time; the answer is yes only for the computer's developer tools
//! ([`DeveloperTools`]), and never a list.
//!
//! The questions are bounded so the machine cannot take stock of what this
//! computer has: a name already asked is answered from memory; a new one spends a
//! token from a small bucket that refills slowly ([`NEW_NAMES_BURST`], one per
//! [`REFILL_EVERY`]), and a run asks at most [`MAX_NAMES_PER_RUN`] different names.
//! Past either limit the answer is no. Questions are not logged (only that the
//! limits were reached); a program that ran is ([`crate::host_build`]).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_guest_protocol::is_program_name;
use anclav_host_build::DeveloperTools;

/// New names the machine may ask about at once.
pub(crate) const NEW_NAMES_BURST: u32 = 20;
/// One more new name may be asked after each of these.
pub(crate) const REFILL_EVERY: Duration = Duration::from_secs(30);
/// Different names one run of the machine may ask about at all.
pub(crate) const MAX_NAMES_PER_RUN: usize = 500;

/// The answers and the limits of one machine run.
pub(crate) struct ToolGate {
    tools: DeveloperTools,
    state: Mutex<State>,
}

struct State {
    answers: HashMap<String, bool>,
    tokens: u32,
    refilled_at: Instant,
}

/// What became of a question, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Found,
    NotFound,
    /// Asked too fast, or too many names this run: no, without looking.
    Limited,
    /// Not a plain program name: no, without looking.
    NotAName,
}

impl Answer {
    pub(crate) const fn found(self) -> bool {
        matches!(self, Self::Found)
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::NotFound => "not found",
            Self::Limited => "limited",
            Self::NotAName => "not a program name",
        }
    }
}

impl ToolGate {
    pub(crate) fn new(tools: DeveloperTools) -> Self {
        Self::starting_at(tools, Instant::now())
    }

    fn starting_at(tools: DeveloperTools, now: Instant) -> Self {
        Self {
            tools,
            state: Mutex::new(State {
                answers: HashMap::new(),
                tokens: NEW_NAMES_BURST,
                refilled_at: now,
            }),
        }
    }

    /// Answers «is there a program called `name`?». The name is never logged: a
    /// question may be anything typed in the machine (a password after a timed-out
    /// prompt, a token run by mistake); only that the limits were reached is.
    pub(crate) fn ask(&self, name: &str) -> Answer {
        let answer = self.ask_at(name, Instant::now());
        if answer == Answer::Limited {
            crate::diag::diag!("host-build: questions {}", answer.word());
        }
        answer
    }

    fn ask_at(&self, name: &str, now: Instant) -> Answer {
        if !is_program_name(name) {
            return Answer::NotAName;
        }
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&found) = state.answers.get(name) {
            return if found { Answer::Found } else { Answer::NotFound };
        }
        state.refill(now);
        if state.answers.len() >= MAX_NAMES_PER_RUN || state.tokens == 0 {
            return Answer::Limited;
        }
        state.tokens -= 1;
        let found = self.tools.find(name).is_some();
        state.answers.insert(name.to_owned(), found);
        if found { Answer::Found } else { Answer::NotFound }
    }
}

impl State {
    fn refill(&mut self, now: Instant) {
        let since = now.saturating_duration_since(self.refilled_at);
        let earned = since.as_secs() / REFILL_EVERY.as_secs();
        if earned == 0 {
            return;
        }
        let earned = u32::try_from(earned).unwrap_or(u32::MAX);
        self.tokens = self.tokens.saturating_add(earned).min(NEW_NAMES_BURST);
        self.refilled_at = now;
    }
}

#[cfg(test)]
#[path = "host_build_gate_tests.rs"]
mod tests;
