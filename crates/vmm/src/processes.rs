//! The guest's processes for whoever watches them on the control socket: the
//! agent samples only while at least one connection watches (told when the
//! first comes and the last goes, and again when the agent connects anew), and
//! each sample goes to every watcher. A watcher ends when its client closes
//! the connection or cannot be written to.

use std::io::{BufReader, Read};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, PoisonError};

use anclav_domain::ProcessSample;
use anclav_guest_protocol::{HostMessage, send};
use anclav_vmm_protocol::ControlResponse;

use crate::guest::AgentLink;

/// What a watcher hears.
#[derive(Debug)]
pub enum Feed {
    Sample(ProcessSample),
    /// Its client closed the connection.
    End,
}

/// The connections that watch, by a number of their own.
#[derive(Debug, Default)]
pub struct Watchers {
    all: Mutex<Watching>,
}

#[derive(Debug, Default)]
struct Watching {
    last_id: u64,
    feeds: Vec<(u64, Sender<Feed>)>,
}

impl Watchers {
    /// Adds a watcher; the first one has the agent start sampling.
    fn add(&self, tx: Sender<Feed>, link: &AgentLink) -> u64 {
        let mut all = self.all();
        all.last_id += 1;
        let id = all.last_id;
        all.feeds.push((id, tx));
        if all.feeds.len() == 1 {
            link.tell(&HostMessage::Processes { watch: true });
        }
        id
    }

    /// Removes a watcher; without any left the agent stops sampling.
    fn remove(&self, id: u64, link: &AgentLink) {
        let mut all = self.all();
        let before = all.feeds.len();
        all.feeds.retain(|(i, _)| *i != id);
        if before > 0 && all.feeds.is_empty() {
            link.tell(&HostMessage::Processes { watch: false });
        }
    }

    /// A sample from the agent, passed to every watcher.
    pub fn sample(&self, sample: &ProcessSample) {
        for (_, tx) in &self.all().feeds {
            let _ = tx.send(Feed::Sample(sample.clone()));
        }
    }

    /// Whether anyone watches: a newly connected agent is told to sample.
    pub fn wanted(&self) -> bool {
        !self.all().feeds.is_empty()
    }

    fn all(&self) -> std::sync::MutexGuard<'_, Watching> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Serves one watching connection until its client goes: each sample is
/// written to it as it comes.
pub fn stream(conn: &UnixStream, reader: BufReader<UnixStream>, link: &AgentLink) {
    let (tx, rx) = mpsc::channel();
    let id = link.processes.add(tx.clone(), link);
    // The client asks for nothing more: anything it sends, or its close, ends
    // the watch.
    let _ = std::thread::Builder::new()
        .name("processes-client".into())
        .spawn(move || {
            let mut byte = [0u8; 1];
            let _ = reader.into_inner().read(&mut byte);
            let _ = tx.send(Feed::End);
        });
    let mut writer = conn;
    while let Ok(Feed::Sample(sample)) = rx.recv() {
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
        let link = std::sync::Arc::new(AgentLink::default());
        let mut told = agent(&link);
        assert!(!link.processes.wanted());

        let (served_end, mut client) = UnixStream::pair().unwrap();
        let served = {
            let link = std::sync::Arc::clone(&link);
            std::thread::spawn(move || {
                let reader = BufReader::new(served_end.try_clone().unwrap());
                stream(&served_end, reader, &link);
            })
        };
        let on: HostMessage = recv(&mut told).unwrap();
        assert_eq!(on, HostMessage::Processes { watch: true });
        while !link.processes.wanted() {
            std::thread::yield_now();
        }
        link.processes.sample(&sample(7));
        let mut from = BufReader::new(client.try_clone().unwrap());
        let ControlResponse::Processes { sample: got } = recv(&mut from).unwrap() else {
            panic!("not a sample");
        };
        assert_eq!(got.cpu, 7);

        client.write_all(b"\n").unwrap();
        client.shutdown(std::net::Shutdown::Both).unwrap();
        served.join().unwrap();
        let off: HostMessage = recv(&mut told).unwrap();
        assert_eq!(off, HostMessage::Processes { watch: false });
        assert!(!link.processes.wanted(), "no watcher left");
    }
}
