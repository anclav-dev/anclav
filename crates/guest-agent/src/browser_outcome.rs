//! How the browser fared, as the host and the journal hear it: a failure with
//! its code, how a run ended, and the browser's own last lines of errors (its
//! display server's and session bus's too), which say why a start failed.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};

use anclav_domain::BrowserFault;
use anclav_guest_protocol::BrowserState;

use crate::work::TimedOut;

/// How many of the last lines of errors are kept: the cause is rarely the last
/// one (the session bus says it closed after the browser died).
const TAIL_LINES: usize = 20;
/// Each kept line is cut to this many characters.
const LINE_CHARS: usize = 300;

/// The machine started without the layer: its profile does not have the
/// browser (ADR 0018). The host hears it as such, not as a failure.
#[derive(Debug)]
pub struct NoLayer;

impl std::fmt::Display for NoLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no browser layer attached to this machine")
    }
}

impl std::error::Error for NoLayer {}

/// A failure as the host hears it: a timeout, or a machine without the
/// browser's layer, as such.
pub fn failed(e: &anyhow::Error) -> BrowserState {
    BrowserState::Failed {
        error: format!("{e:#}"),
        why: if e.downcast_ref::<TimedOut>().is_some() {
            BrowserFault::TimedOut
        } else if e.downcast_ref::<NoLayer>().is_some() {
            BrowserFault::NotInstalled
        } else {
            BrowserFault::Failed
        },
    }
}

/// How a run ended, for the journal.
pub fn ended_how(state: &BrowserState) -> &'static str {
    match state {
        BrowserState::Failed {
            why: BrowserFault::TimedOut,
            ..
        } => "timed out",
        BrowserState::Failed { .. } => "failed",
        _ => "stopped",
    }
}

/// The last [`TAIL_LINES`] lines `from` gives until it ends, each read as it
/// comes (the browser never waits on a full pipe), cut, an address's query
/// and fragment left out.
pub fn last_lines(from: impl Read) -> Vec<String> {
    let mut tail = VecDeque::with_capacity(TAIL_LINES);
    for line in BufReader::new(from).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        if line.trim().is_empty() {
            continue;
        }
        if tail.len() == TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(plain(&line));
    }
    tail.into()
}

/// `line` cut to [`LINE_CHARS`], each web address in it without its query or
/// fragment (they may carry a sign-in's codes).
fn plain(line: &str) -> String {
    let cut: String = line.chars().take(LINE_CHARS).collect();
    cut.split(' ')
        .map(|word| match word.find("://") {
            Some(_) => word.split(['?', '#']).next().unwrap_or_default(),
            None => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cause_stays_beside_what_followed_it_and_no_query_does() {
        let mut err = String::from("XPCOMGlueLoad error: libfoo.so: cannot open shared object file\n\n");
        err.push_str("Loading https://claude.ai/oauth/authorize?code=secret#frag failed\n");
        for i in 0..5 {
            err += "dbus-daemon[479]: Monitoring connection :1.";
            err += &i.to_string();
            err += " closed.\n";
        }
        let lines = last_lines(err.as_bytes());
        assert_eq!(lines.len(), 7);
        assert!(lines[0].starts_with("XPCOMGlueLoad error"), "{lines:?}");
        assert_eq!(lines[1], "Loading https://claude.ai/oauth/authorize failed");
        let many = "x\n".repeat(100) + &"y".repeat(1000);
        let lines = last_lines(many.as_bytes());
        assert_eq!(lines.len(), TAIL_LINES);
        assert_eq!(lines.last().map(String::len), Some(LINE_CHARS));
    }
}
