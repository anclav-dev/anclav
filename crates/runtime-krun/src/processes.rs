//! A running machine's processes through its VMM.

use anclav_app::{AdapterError, MachineProcesses, ProcessFeed};
use anclav_domain::{ProcessDetail, ProcessSignal, ProfileId, SignalRefusal};

use crate::KrunRuntime;

impl MachineProcesses for KrunRuntime {
    fn watch_processes(
        &self,
        id: &ProfileId,
        details: &[ProcessDetail],
    ) -> Result<Box<dyn ProcessFeed>, AdapterError> {
        self.machine(id).watch_processes(details)
    }

    fn signal_process(
        &self,
        id: &ProfileId,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> Result<Result<(), SignalRefusal>, AdapterError> {
        self.machine(id).signal_process(pid, started, signal)
    }
}
