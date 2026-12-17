//! What runs in a machine, as its agent reads it for the person's «Processes»
//! section: one sample a second while the section is shown, nothing otherwise.
//! CPU is counted in thousandths of one core (1000: one core busy all the
//! time), so a sample stays whole numbers on the wire.

use serde::{Deserialize, Serialize};

use crate::process_numbers::{ProcessNumbers, ProcessReads};

/// A process's name is cut to this many characters.
pub const PROCESS_NAME_MAX: usize = 64;
/// A process's arguments are cut to this many characters.
pub const PROCESS_ARGS_MAX: usize = 256;
/// More processes than this are not sent (the busiest are kept).
pub const PROCESSES_MAX: usize = 2000;
/// One core busy all the time, in a sample's CPU unit.
pub const ONE_CORE: u32 = 1000;

/// The machine as a whole and every process in it but the kernel's own
/// threads, since the sample before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessSample {
    /// The whole machine's CPU, in thousandths of one core (at most
    /// `cores` × [`ONE_CORE`]).
    pub cpu: u32,
    pub cores: u16,
    /// Bytes in use (what is not available to programs).
    pub memory_used: u64,
    pub memory_total: u64,
    pub processes: Vec<MachineProcess>,
    /// Which of the processes' further numbers were read for this sample
    /// (none from an agent that predates them).
    #[serde(default)]
    pub reads: ProcessReads,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineProcess {
    pub pid: u32,
    /// When it started, in the kernel's ticks since boot: with the pid, which
    /// process this is (a pid is used again once its process ended).
    pub started: u64,
    pub name: String,
    /// Its command line after the program, as one line.
    pub args: String,
    pub user: String,
    /// Thousandths of one core since the sample before.
    pub cpu: u32,
    /// Resident memory, in bytes.
    pub memory: u64,
    /// Seconds since it started.
    pub up: u64,
    pub kind: ProcessKind,
    /// Its numbers beyond CPU and memory, as far as they were read.
    #[serde(default, skip_serializing_if = "ProcessNumbers::is_empty")]
    pub more: ProcessNumbers,
}

/// Who a process is to the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessKind {
    /// The profile's user's.
    User,
    /// The system's (another user): can be ended, with care.
    System,
    /// The machine's init and what keeps it reachable: never ended from here.
    Protected,
}

/// How a process is asked to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessSignal {
    /// Asked to end (SIGTERM): it may save its work, or not end.
    End,
    /// Ended at once (SIGKILL).
    Kill,
}

/// Why a process was not signalled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum SignalRefusal {
    #[error("the process keeps the machine running and cannot be ended")]
    Protected,
    #[error("the process has already ended")]
    Gone,
    #[error("the process could not be signalled")]
    Failed,
}

impl ProcessSample {
    /// The sample as the host keeps it whatever the guest sent: at most
    /// [`PROCESSES_MAX`] processes, their texts plain and cut to their limits.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        self.processes.truncate(PROCESSES_MAX);
        for p in &mut self.processes {
            p.name = process_text(&p.name, PROCESS_NAME_MAX);
            p.args = process_text(&p.args, PROCESS_ARGS_MAX);
            p.user = process_text(&p.user, PROCESS_NAME_MAX);
        }
        self
    }
}

/// `text` with control characters as spaces, cut to `max` characters: what a
/// process calls itself reaches the person as plain text.
pub fn process_text(text: &str, max: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_name_is_plain_text_of_a_bounded_length() {
        assert_eq!(process_text("a\nb\u{1b}[31m", 64), "a b [31m");
        assert_eq!(process_text(&"x".repeat(100), 5), "xxxxx");
        assert_eq!(process_text("tab\t", 64), "tab");
    }

    #[test]
    fn a_sample_the_host_keeps_is_bounded_whatever_the_guest_sent() {
        let one = MachineProcess {
            pid: 1,
            started: 0,
            name: "n\u{1b}".repeat(100),
            args: "a".repeat(10_000),
            user: "u".repeat(1000),
            cpu: 0,
            memory: 0,
            up: 0,
            kind: ProcessKind::User,
            more: ProcessNumbers::default(),
        };
        let sample = ProcessSample {
            cpu: 0,
            cores: 1,
            memory_used: 0,
            memory_total: 0,
            processes: vec![one; PROCESSES_MAX + 10],
            reads: ProcessReads::default(),
        }
        .bounded();
        assert_eq!(sample.processes.len(), PROCESSES_MAX);
        let p = &sample.processes[0];
        assert_eq!(
            p.name.chars().count(),
            PROCESS_NAME_MAX - 1,
            "control characters gone, cut"
        );
        assert_eq!(p.args.chars().count(), PROCESS_ARGS_MAX);
        assert_eq!(p.user.chars().count(), PROCESS_NAME_MAX);
    }

    #[test]
    fn a_sample_reads_back_as_written() {
        let sample = ProcessSample {
            cpu: 1500,
            cores: 2,
            memory_used: 1 << 30,
            memory_total: 2 << 30,
            processes: vec![MachineProcess {
                pid: 7,
                started: 120,
                name: "sleep".into(),
                args: "300".into(),
                user: "dev".into(),
                cpu: 0,
                memory: 4096,
                up: 3,
                kind: ProcessKind::User,
                more: ProcessNumbers {
                    threads: Some(2),
                    ..ProcessNumbers::default()
                },
            }],
            reads: ProcessReads {
                times: true,
                ..ProcessReads::default()
            },
        };
        let json = serde_json::to_string(&sample).unwrap();
        assert_eq!(serde_json::from_str::<ProcessSample>(&json).unwrap(), sample);
        // An older agent's sample, without the further numbers, still reads.
        let old = r#"{"cpu":0,"cores":1,"memory_used":0,"memory_total":0,"processes":[{"pid":1,"started":0,"name":"init","args":"","user":"root","cpu":0,"memory":0,"up":0,"kind":"protected"}]}"#;
        let old: ProcessSample = serde_json::from_str(old).unwrap();
        assert_eq!((old.reads, old.processes[0].more), Default::default());
        assert_eq!(
            serde_json::to_string(&SignalRefusal::Protected).unwrap(),
            "\"protected\""
        );
    }
}
