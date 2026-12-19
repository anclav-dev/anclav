//! The guest's processes for whoever watches them on the control socket: the
//! agent samples only while at least one connection watches (told when the
//! first comes and the last goes, and again when the agent connects anew), and
//! each sample goes to every watcher. A watcher holds only the newest sample it
//! has not written yet: the guest decides how often samples come, and a watcher
//! that writes slower than that skips the older ones instead of queueing them.
//! A watcher ends when its client closes the connection or cannot be written to.
//! Each watcher names the views it shows: the agent reads the costlier numbers
//! of all of them together, and is told again whenever that set changes.

use std::io::{BufReader, Read};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use anclav_domain::{ProcessDetail, ProcessSample};
use anclav_guest_protocol::{HostMessage, send};
use anclav_vmm_protocol::ControlResponse;

use crate::guest::AgentLink;

/// What one watcher has to write next.
#[derive(Debug, Default)]
struct Slot {
    next: Mutex<Next>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Next {
    /// The newest sample not yet written; a newer one replaces it.
    sample: Option<ProcessSample>,
    /// Its client closed the connection.
    ended: bool,
}

impl Slot {
    fn lock(&self) -> std::sync::MutexGuard<'_, Next> {
        self.next.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, sample: ProcessSample) {
        self.lock().sample = Some(sample);
        self.changed.notify_one();
    }

    fn end(&self) {
        self.lock().ended = true;
        self.changed.notify_one();
    }

    /// The next sample to write; `None` once the client went.
    fn take(&self) -> Option<ProcessSample> {
        let next = self.lock();
        let mut next = self
            .changed
            .wait_while(next, |n| n.sample.is_none() && !n.ended)
            .unwrap_or_else(PoisonError::into_inner);
        if next.ended {
            return None;
        }
        next.sample.take()
    }
}

/// The connections that watch, by a number of their own.
#[derive(Debug, Default)]
pub struct Watchers {
    all: Mutex<Watching>,
}

#[derive(Debug, Default)]
struct Watching {
    last_id: u64,
    feeds: Vec<Feed>,
}

#[derive(Debug)]
struct Feed {
    id: u64,
    slot: Arc<Slot>,
    details: Vec<ProcessDetail>,
}

impl Watching {
    /// What the agent is to do for the watchers there are now.
    fn ask(&self) -> HostMessage {
        HostMessage::Processes {
            watch: !self.feeds.is_empty(),
            details: ProcessDetail::union(self.feeds.iter().flat_map(|f| f.details.iter().copied())),
        }
    }
}

impl Watchers {
    /// Adds a watcher; the first one has the agent start sampling, and one
    /// that shows another view has it read that view's numbers too.
    fn add(&self, slot: Arc<Slot>, details: Vec<ProcessDetail>, link: &AgentLink) -> u64 {
        let (id, tell) = {
            let mut all = self.all();
            let before = all.ask();
            all.last_id += 1;
            let id = all.last_id;
            all.feeds.push(Feed { id, slot, details });
            let now = all.ask();
            (id, (now != before).then_some(now))
        };
        if let Some(msg) = tell {
            link.tell(&msg);
        }
        id
    }

    /// Removes a watcher; without any left the agent stops sampling, and a
    /// view no watcher shows any more is no longer read.
    fn remove(&self, id: u64, link: &AgentLink) {
        let tell = {
            let mut all = self.all();
            let before = all.ask();
            all.feeds.retain(|f| f.id != id);
            let now = all.ask();
            (now != before).then_some(now)
        };
        if let Some(msg) = tell {
            link.tell(&msg);
        }
    }

    /// A sample from the agent, bounded, for every watcher.
    pub fn sample(&self, sample: ProcessSample) {
        let sample = sample.bounded();
        for feed in &self.all().feeds {
            feed.slot.put(sample.clone());
        }
    }

    /// What a newly connected agent is to do, when anyone watches.
    pub fn wanted(&self) -> Option<HostMessage> {
        let all = self.all();
        (!all.feeds.is_empty()).then(|| all.ask())
    }

    fn all(&self) -> std::sync::MutexGuard<'_, Watching> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Serves one watching connection until its client goes: the newest sample is
/// written to it whenever it can take one.
pub fn stream(
    conn: &UnixStream,
    reader: BufReader<UnixStream>,
    details: Vec<ProcessDetail>,
    link: &AgentLink,
) {
    let slot = Arc::new(Slot::default());
    let id = link.processes.add(Arc::clone(&slot), details, link);
    // The client asks for nothing more: anything it sends, or its close, ends
    // the watch.
    let ender = Arc::clone(&slot);
    let _ = std::thread::Builder::new()
        .name("processes-client".into())
        .spawn(move || {
            let mut byte = [0u8; 1];
            let _ = reader.into_inner().read(&mut byte);
            ender.end();
        });
    let mut writer = conn;
    while let Some(sample) = slot.take() {
        if send(&mut writer, &ControlResponse::Processes { sample }).is_err() {
            break;
        }
    }
    link.processes.remove(id, link);
    let _ = conn.shutdown(std::net::Shutdown::Both);
}

#[cfg(test)]
#[allow(clippy::panic, reason = "a test fails by panicking")]
mod tests {
    use std::io::Write;

    use anclav_guest_protocol::recv;

    use super::*;

    fn sample(cpu: u32) -> ProcessSample {
        ProcessSample {
            cpu,
            cores: 1,
            memory_used: 1,
            memory_total: 2,
            processes: vec![],
            reads: anclav_domain::ProcessReads::default(),
        }
    }

    /// An agent connected to `link`: what it is told comes out of the reader.
    fn agent(link: &AgentLink) -> BufReader<UnixStream> {
        let (ours, theirs) = UnixStream::pair().unwrap();
        link.connected_for_test(ours);
        BufReader::new(theirs)
    }

    #[test]
    fn the_agent_samples_only_while_a_client_watches() {
        let link = Arc::new(AgentLink::default());
        let mut told = agent(&link);
        assert!(link.processes.wanted().is_none());

        let (served_end, mut client) = UnixStream::pair().unwrap();
        let served = {
            let link = Arc::clone(&link);
            std::thread::spawn(move || {
                let reader = BufReader::new(served_end.try_clone().unwrap());
                stream(&served_end, reader, vec![ProcessDetail::Disk], &link);
            })
        };
        let on: HostMessage = recv(&mut told).unwrap();
        assert_eq!(
            on,
            HostMessage::Processes {
                watch: true,
                details: vec![ProcessDetail::Disk]
            }
        );
        while link.processes.wanted().is_none() {
            std::thread::yield_now();
        }
        link.processes.sample(sample(7));
        let mut from = BufReader::new(client.try_clone().unwrap());
        let ControlResponse::Processes { sample: got } = recv(&mut from).unwrap() else {
            panic!("not a sample");
        };
        assert_eq!(got.cpu, 7);

        client.write_all(b"\n").unwrap();
        client.shutdown(std::net::Shutdown::Both).unwrap();
        served.join().unwrap();
        let off: HostMessage = recv(&mut told).unwrap();
        assert_eq!(
            off,
            HostMessage::Processes {
                watch: false,
                details: vec![]
            }
        );
        assert!(link.processes.wanted().is_none(), "no watcher left");
    }

    #[test]
    fn a_watcher_that_falls_behind_holds_only_the_newest_sample() {
        let link = AgentLink::default();
        let _told = agent(&link);
        let slot = Arc::new(Slot::default());
        link.processes.add(Arc::clone(&slot), vec![], &link);
        for cpu in 0..1000 {
            link.processes.sample(sample(cpu));
        }
        assert_eq!(slot.take().map(|s| s.cpu), Some(999), "only the newest is kept");
        slot.end();
        assert_eq!(slot.take(), None, "nothing older was queued behind it");
    }

    #[test]
    fn the_agent_reads_the_views_of_every_watcher_and_is_told_when_they_change() {
        let link = AgentLink::default();
        let mut told = agent(&link);
        let mut told_next = || recv::<HostMessage>(&mut told).unwrap();
        let ask = |watch, details: &[ProcessDetail]| HostMessage::Processes {
            watch,
            details: details.to_vec(),
        };
        let cpu = link
            .processes
            .add(Arc::new(Slot::default()), vec![ProcessDetail::Cpu], &link);
        assert_eq!(told_next(), ask(true, &[ProcessDetail::Cpu]));
        let net = link
            .processes
            .add(Arc::new(Slot::default()), vec![ProcessDetail::Network], &link);
        assert_eq!(
            told_next(),
            ask(true, &[ProcessDetail::Cpu, ProcessDetail::Network])
        );
        // The same views again change nothing, so nothing is told.
        let again = link
            .processes
            .add(Arc::new(Slot::default()), vec![ProcessDetail::Cpu], &link);
        link.processes.remove(again, &link);
        link.processes.remove(cpu, &link);
        assert_eq!(told_next(), ask(true, &[ProcessDetail::Network]));
        assert_eq!(
            link.processes.wanted(),
            Some(ask(true, &[ProcessDetail::Network]))
        );
        link.processes.remove(net, &link);
        assert_eq!(told_next(), ask(false, &[]));
    }
}
