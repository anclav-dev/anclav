//! A process's numbers beyond its CPU share and memory, for the «Processes»
//! views (CPU, Memory, Disk, Network). The cheap ones (CPU time, threads) come
//! with every sample; the costlier ones only while their view is shown
//! ([`ProcessDetail`]). An agent that predates them sends none, and each
//! may be missing for one process the reader may not look into: the page
//! shows a column only when the sample says it was read ([`ProcessReads`]),
//! and a dash where one process has no number.

use serde::{Deserialize, Serialize};

/// One of the «Processes» views whose costlier numbers are read only while it
/// is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessDetail {
    /// How often each process's threads went to sleep and woke up.
    Cpu,
    /// How many files, sockets and pipes each process holds open.
    Memory,
    /// How many bytes each process read from and wrote to storage.
    Disk,
    /// How many bytes and packets each process sent and received over TCP.
    Network,
    /// A view a newer side named that this one does not know: read as
    /// nothing, never an error that would end the link.
    #[serde(other)]
    Unknown,
}

impl ProcessDetail {
    pub const ALL: [Self; 4] = [Self::Cpu, Self::Memory, Self::Disk, Self::Network];

    /// `details` sorted, each once, the unknown ones left out: what several
    /// watchers want together.
    #[must_use]
    pub fn union(details: impl IntoIterator<Item = Self>) -> Vec<Self> {
        let mut all: Vec<Self> = details.into_iter().filter(|d| *d != Self::Unknown).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// A process's TCP traffic: of its connections open now and of those that
/// closed while its machine's processes were watched. UDP has no such
/// counters in Linux and is not in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetUse {
    pub sent: u64,
    pub received: u64,
    pub packets_out: u64,
    pub packets_in: u64,
}

impl NetUse {
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            sent: self.sent.saturating_add(other.sent),
            received: self.received.saturating_add(other.received),
            packets_out: self.packets_out.saturating_add(other.packets_out),
            packets_in: self.packets_in.saturating_add(other.packets_in),
        }
    }
}

/// One process's numbers beyond CPU and memory; `None`: not read for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessNumbers {
    /// Processor time since it started, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_time: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<u32>,
    /// Times a second its threads went to sleep on their own (and woke up).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wakeups: Option<u32>,
    /// Files, sockets and pipes it holds open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_files: Option<u32>,
    /// Bytes read from storage since it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_read: Option<u64>,
    /// Bytes written to storage since it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_written: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<NetUse>,
}

impl ProcessNumbers {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Which of the processes' further numbers a sample carries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessReads {
    /// CPU time and threads: in every sample of an agent that reads further
    /// numbers at all.
    pub times: bool,
    /// The views whose costlier numbers were read.
    pub details: Vec<ProcessDetail>,
    /// The machine's kernel keeps no per-connection byte counters (older
    /// than Linux 4.2): the network view says so instead of showing nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub network_unsupported: bool,
}

impl ProcessReads {
    /// Whether the numbers of `detail`'s view were read.
    #[must_use]
    pub fn has(&self, detail: ProcessDetail) -> bool {
        self.details.contains(&detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_watchers_want_each_detail_once_in_one_order() {
        use ProcessDetail::{Cpu, Disk, Network};
        assert_eq!(
            ProcessDetail::union([Network, Cpu, Network, Disk]),
            [Cpu, Disk, Network]
        );
        assert!(ProcessDetail::union([]).is_empty());
    }

    #[test]
    fn a_view_this_side_does_not_know_reads_as_nothing() {
        let views: Vec<ProcessDetail> = serde_json::from_str(r#"["gpu","disk"]"#).unwrap();
        assert_eq!(views, [ProcessDetail::Unknown, ProcessDetail::Disk]);
        assert_eq!(ProcessDetail::union(views), [ProcessDetail::Disk]);
        let reads: ProcessReads = serde_json::from_str(r#"{"times":true,"details":["energy"]}"#).unwrap();
        assert!(!reads.has(ProcessDetail::Cpu));
    }

    #[test]
    fn a_process_without_further_numbers_says_nothing_on_the_wire() {
        assert_eq!(serde_json::to_string(&ProcessNumbers::default()).unwrap(), "{}");
        let n = ProcessNumbers {
            threads: Some(4),
            net: Some(NetUse {
                sent: 1,
                ..NetUse::default()
            }),
            ..ProcessNumbers::default()
        };
        let json = serde_json::to_string(&n).unwrap();
        assert_eq!(
            json,
            r#"{"threads":4,"net":{"sent":1,"received":0,"packets_out":0,"packets_in":0}}"#
        );
        assert_eq!(serde_json::from_str::<ProcessNumbers>(&json).unwrap(), n);
        assert_eq!(
            serde_json::from_str::<ProcessReads>("{}").unwrap(),
            ProcessReads::default()
        );
    }
}
