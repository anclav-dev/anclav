//! A connection's requests paired with their answers, in order (HTTP/1.1 answers
//! come in the order asked), each handed on as a record once its answer ends.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use super::http::{Asked, Part, Reader};
use std::sync::atomic::AtomicUsize;

use super::{BODY_READ, Exchange, Held, Journal, Kind, Record};

#[derive(Debug)]
struct Open {
    at: SystemTime,
    started: Instant,
    ex: Exchange,
    sent: u64,
    received: u64,
}

/// Both directions' readers and the requests not answered yet.
#[derive(Debug)]
pub struct Exchanges {
    journal: Arc<Journal>,
    host: String,
    requests: Reader,
    responses: Reader,
    open: VecDeque<Open>,
}

/// Requests open on one connection at most; past them it is no longer read.
const OPEN_MAX: usize = 32;

/// Keeps what of `b` the body's cap and the budget of all bodies allow.
fn keep(body: &mut Vec<u8>, cut: &mut bool, held: &mut Held, budget: &Arc<AtomicUsize>, b: &[u8]) {
    let room = BODY_READ.saturating_sub(body.len()).min(b.len());
    let got = if room == 0 { 0 } else { held.take(budget, room) };
    if got < b.len() {
        *cut = true;
    }
    body.extend_from_slice(&b[..got]);
}

impl Exchanges {
    pub fn new(journal: Arc<Journal>, host: String) -> Self {
        Self {
            journal,
            host,
            requests: Reader::requests(),
            responses: Reader::responses(),
            open: VecDeque::new(),
        }
    }

    /// Bytes the guest sent.
    pub fn sent(&mut self, data: &[u8]) {
        let budget = &Arc::clone(&self.journal.held);
        let mut overflow = false;
        let Self { requests, open, .. } = self;
        requests.feed(data, || Asked::Other, &mut |part| match part {
            Part::Head(_) if open.len() >= OPEN_MAX => overflow = true,
            Part::Head(head) => open.push_back(Open {
                at: SystemTime::now(),
                started: Instant::now(),
                ex: Exchange {
                    request: head,
                    ..Exchange::default()
                },
                sent: 0,
                received: 0,
            }),
            Part::Body(b) => {
                if let Some(o) = open.back_mut() {
                    o.sent += b.len() as u64;
                    let ex = &mut o.ex;
                    keep(&mut ex.request_body, &mut ex.request_cut, &mut ex.held, budget, b);
                }
            }
            Part::End => {}
        });
        // A client that asks and never reads the answers is no longer followed.
        if overflow {
            self.requests.stop();
            self.responses.stop();
            self.open.clear();
        }
    }

    /// Bytes the host answered.
    pub fn received(&mut self, data: &[u8]) {
        let asked = match self.open.iter().find(|o| o.ex.response.is_none()) {
            Some(o) if o.ex.request.method.eq_ignore_ascii_case("HEAD") => Asked::Head,
            _ => Asked::Other,
        };
        let mut done = Vec::new();
        let budget = &Arc::clone(&self.journal.held);
        let Self { responses, open, .. } = self;
        responses.feed(data, || asked, &mut |part| match part {
            Part::Head(head) => {
                if let Some(o) = open.iter_mut().find(|o| o.ex.response.is_none()) {
                    o.ex.response = Some(head);
                }
            }
            Part::Body(b) => {
                if let Some(o) = open.iter_mut().find(|o| o.ex.response.is_some()) {
                    o.received += b.len() as u64;
                    let ex = &mut o.ex;
                    keep(
                        &mut ex.response_body,
                        &mut ex.response_cut,
                        &mut ex.held,
                        budget,
                        b,
                    );
                }
            }
            Part::End => {
                if open.front().is_some_and(|o| o.ex.response.is_some())
                    && let Some(mut o) = open.pop_front()
                {
                    o.ex.complete = true;
                    done.push(o);
                }
            }
        });
        if self.responses.off() {
            self.requests.stop();
        }
        for o in done {
            self.emit(o);
        }
    }

    /// The connection ended: an answer that ran to the close is whole, the rest
    /// are handed on as they are.
    pub fn close(mut self) {
        let mut ended = false;
        self.responses.close(&mut |p| ended |= p == Part::End);
        let mut first = true;
        while let Some(mut o) = self.open.pop_front() {
            o.ex.complete = ended && first && o.ex.response.is_some();
            first = false;
            self.emit(o);
        }
    }

    fn emit(&self, o: Open) {
        self.journal.emit(Record {
            host: self.host.clone(),
            at: o.at,
            duration: o.started.elapsed(),
            sent: o.sent,
            received: o.received,
            kind: Kind::Exchange(Box::new(o.ex)),
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests fail on purpose")]

    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::super::BODIES_HELD;
    use super::*;

    fn journal(records: &Arc<Mutex<Vec<Record>>>) -> Arc<Journal> {
        let sink = Arc::clone(records);
        let push = move |r| sink.lock().unwrap().push(r);
        Arc::new(Journal::new(None, Vec::new(), Arc::new(AtomicBool::new(false)), Arc::new(push)).unwrap())
    }

    #[test]
    fn bodies_held_at_once_are_bounded_and_given_back_when_dropped() {
        let budget = Arc::new(AtomicUsize::new(BODIES_HELD - 10));
        let (mut body, mut cut, mut held) = (Vec::new(), false, Held::default());
        keep(&mut body, &mut cut, &mut held, &budget, &[7; 100]);
        assert_eq!((body.len(), cut), (10, true));
        assert_eq!(budget.load(Ordering::Acquire), BODIES_HELD);
        drop(held);
        assert_eq!(budget.load(Ordering::Acquire), BODIES_HELD - 10);
    }

    #[test]
    fn a_client_that_piles_up_requests_is_no_longer_followed() {
        let records = Arc::new(Mutex::new(Vec::new()));
        let mut ex = Exchanges::new(journal(&records), "h".into());
        let one = b"POST / HTTP/1.1\r\ncontent-length: 3\r\n\r\nabc";
        for _ in 0..OPEN_MAX + 5 {
            ex.sent(one);
        }
        assert!(ex.open.is_empty() && ex.requests.off());
        ex.received(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n");
        assert!(records.lock().unwrap().is_empty());
    }
}
