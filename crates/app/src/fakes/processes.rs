//! The machine's processes, as the guest would tell them.

use anclav_domain::{ProcessDetail, ProcessReads, ProcessSample, ProcessSignal, ProfileId, SignalRefusal};

use super::FakeRuntime;
use crate::ports::{MachineProcesses, PortResult, ProcessFeed};

#[derive(Debug, Default)]
pub struct FakeProcesses {
    /// Pids the guest refuses to signal.
    pub protected: Vec<u32>,
    /// Every signal asked, in order.
    pub signals: Vec<(u32, u64, ProcessSignal)>,
    /// The views each watch asked for, in order.
    pub watched: Vec<Vec<ProcessDetail>>,
}

struct OneSample(Option<ProcessSample>);

impl ProcessFeed for OneSample {
    fn next(&mut self) -> Option<ProcessSample> {
        self.0.take()
    }
    fn closer(&self) -> Box<dyn Fn() + Send + Sync> {
        Box::new(|| {})
    }
}

impl MachineProcesses for FakeRuntime {
    fn watch_processes(&self, id: &ProfileId, details: &[ProcessDetail]) -> PortResult<Box<dyn ProcessFeed>> {
        self.running(id)?;
        self.processes.borrow_mut().watched.push(details.to_vec());
        Ok(Box::new(OneSample(Some(ProcessSample {
            cpu: 0,
            cores: 1,
            memory_used: 0,
            memory_total: 0,
            processes: vec![],
            reads: ProcessReads::default(),
        }))))
    }

    fn signal_process(
        &self,
        id: &ProfileId,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> PortResult<Result<(), SignalRefusal>> {
        self.running(id)?;
        let mut p = self.processes.borrow_mut();
        p.signals.push((pid, started, signal));
        Ok(if p.protected.contains(&pid) {
            Err(SignalRefusal::Protected)
        } else {
            Ok(())
        })
    }
}
