//! What runs in a profile's machine (the «Processes» section): watched only
//! while the person looks, and a process ended on their ask. The guest refuses
//! to end its init or its agent; the use case only checks the machine runs.
//! A machine started by an older app serves both too: the watch is the same
//! request on the wire (it reads no views' numbers there), so it is never
//! refused as outdated.

use anclav_domain::{ProcessDetail, ProcessSignal, ProfileId, SignalRefusal};

use crate::error::{AppError, StepExt};

use crate::ports::{MachineProcesses, MachineRuntime, ProcessFeed, RuntimeStatus};

/// The machine runs, on whichever VMM: the process asks are the same on the
/// wire for every control version since they came.
fn require_up(runtime: &impl MachineRuntime, id: &ProfileId) -> Result<(), AppError> {
    match runtime.status(id).step("read the machine's status")? {
        RuntimeStatus::Running { .. } => Ok(()),
        RuntimeStatus::Stopped { .. } => Err(AppError::NotRunning(id.clone())),
    }
}

#[derive(Debug)]
pub struct ProcessService<'a, R> {
    pub runtime: &'a R,
}

impl<R: MachineRuntime + MachineProcesses> ProcessService<'_, R> {
    /// A feed of the machine's processes, until it is closed, with the
    /// costlier numbers of `details` (the views shown).
    pub fn watch(&self, id: &ProfileId, details: &[ProcessDetail]) -> Result<Box<dyn ProcessFeed>, AppError> {
        require_up(self.runtime, id)?;
        self.runtime
            .watch_processes(id, details)
            .step("watch the machine's processes")
    }

    /// Asks process `pid` (the one that started at `started`) to end, or
    /// ends it at once; why not, when the guest refused.
    pub fn signal(
        &self,
        id: &ProfileId,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> Result<Result<(), SignalRefusal>, AppError> {
        require_up(self.runtime, id)?;
        self.runtime
            .signal_process(id, pid, started, signal)
            .step("end a process in the machine")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeRuntime;

    fn id() -> ProfileId {
        ProfileId::try_from("p1".to_owned()).unwrap()
    }

    #[test]
    fn a_stopped_machine_is_not_watched_nor_signalled() {
        let runtime = FakeRuntime::default();
        let svc = ProcessService { runtime: &runtime };
        assert!(matches!(svc.watch(&id(), &[]), Err(AppError::NotRunning(_))));
        assert!(matches!(
            svc.signal(&id(), 9, 1, ProcessSignal::End),
            Err(AppError::NotRunning(_))
        ));
        assert!(runtime.processes.borrow().signals.is_empty());
    }

    #[test]
    fn a_machine_an_older_app_started_is_watched_and_signalled_all_the_same() {
        let runtime = FakeRuntime::default();
        runtime.set_ready(&id());
        *runtime.outdated.borrow_mut() = true;
        let svc = ProcessService { runtime: &runtime };
        let mut feed = svc.watch(&id(), &[ProcessDetail::Disk]).unwrap();
        assert!(feed.next().is_some(), "no «restart it» for the processes");
        assert_eq!(svc.signal(&id(), 9, 5, ProcessSignal::End).unwrap(), Ok(()));
    }

    #[test]
    fn a_running_machines_feed_and_signals_pass_through() {
        let runtime = FakeRuntime::default();
        runtime.set_ready(&id());
        runtime.processes.borrow_mut().protected = vec![1];
        let svc = ProcessService { runtime: &runtime };
        let mut feed = svc.watch(&id(), &[ProcessDetail::Disk]).unwrap();
        assert_eq!(feed.next().map(|s| s.cores), Some(1));
        assert_eq!(runtime.processes.borrow().watched, [vec![ProcessDetail::Disk]]);
        assert_eq!(svc.signal(&id(), 9, 5, ProcessSignal::Kill).unwrap(), Ok(()));
        assert_eq!(
            svc.signal(&id(), 1, 0, ProcessSignal::Kill).unwrap(),
            Err(SignalRefusal::Protected)
        );
        assert_eq!(
            runtime.processes.borrow().signals,
            [(9, 5, ProcessSignal::Kill), (1, 0, ProcessSignal::Kill)]
        );
    }
}
