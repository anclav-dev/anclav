//! A profile's «Processes» section: what runs in its machine, a sample a
//! second, only while the section is shown (the page opens a watch when it
//! shows and closes it when it hides; the guest reads nothing otherwise), and
//! a process ended on the person's ask. A page that reloads or goes away
//! has its watches closed with it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use anclav_app::AppError;
use anclav_domain::{
    MachineProcess, PROCESS_ARGS_MAX, PROCESS_NAME_MAX, ProcessKind, ProcessSample, ProcessSignal,
    SignalRefusal, process_text,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::Shared;
use crate::error::CommandResult;
use crate::off_main;
use crate::views::profile_id;

type Closer = Box<dyn Fn() + Send + Sync>;

/// The watches open now, each with the window that opened it and what ends it.
#[derive(Default)]
pub struct Watches {
    next: AtomicU64,
    open: Mutex<HashMap<u64, (String, Closer)>>,
}

impl std::fmt::Debug for Watches {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watches").finish_non_exhaustive()
    }
}

impl Watches {
    fn open(&self) -> std::sync::MutexGuard<'_, HashMap<u64, (String, Closer)>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self, watch: u64) {
        let closer = self.open().remove(&watch);
        if let Some((_, close)) = closer {
            close();
        }
    }

    /// Closes every watch of the window `label`.
    fn close_of(&self, label: &str) {
        let of: Vec<u64> = self
            .open()
            .iter()
            .filter(|(_, (l, _))| l == label)
            .map(|(w, _)| *w)
            .collect();
        for watch in of {
            self.close(watch);
        }
    }
}

/// A page loaded anew (a reload) has no watch any more: its old ones end.
pub fn page_loaded(window: &WebviewWindow) {
    window.state::<Shared>().processes.close_of(window.label());
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessView {
    pub pid: u32,
    pub started: u64,
    pub name: String,
    pub args: String,
    pub user: String,
    /// Thousandths of one core.
    pub cpu: u32,
    pub memory: u64,
    pub up: u64,
    pub kind: ProcessKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleView {
    /// The whole machine, in thousandths of one core.
    pub cpu: u32,
    pub cores: u16,
    pub memory_used: u64,
    pub memory_total: u64,
    pub processes: Vec<ProcessView>,
}

/// What a watch's channel carries: a sample, or that the watch ended (the
/// machine stopped).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProcessEvent {
    Sample { sample: SampleView },
    Ended,
}

/// What the guest calls a process is shown as plain text, whatever it says.
fn process_view(p: MachineProcess) -> ProcessView {
    ProcessView {
        pid: p.pid,
        started: p.started,
        name: process_text(&p.name, PROCESS_NAME_MAX),
        args: process_text(&p.args, PROCESS_ARGS_MAX),
        user: process_text(&p.user, PROCESS_NAME_MAX),
        cpu: p.cpu,
        memory: p.memory,
        up: p.up,
        kind: p.kind,
    }
}

pub fn sample_view(s: ProcessSample) -> SampleView {
    SampleView {
        cpu: s.cpu,
        cores: s.cores,
        memory_used: s.memory_used,
        memory_total: s.memory_total,
        processes: s.processes.into_iter().map(process_view).collect(),
    }
}

/// Starts watching the running machine's processes; answers the watch's
/// number for [`processes_unwatch`]. A stopped machine has none to watch.
#[tauri::command]
pub async fn processes_watch(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    events: Channel<ProcessEvent>,
) -> CommandResult<u64> {
    let label = window.label().to_owned();
    off_main::run(app, move |app, shared| {
        let id = profile_id(&id)?;
        let mut feed = shared.core.processes().watch(&id)?;
        let watch = shared.processes.next.fetch_add(1, Ordering::Relaxed) + 1;
        shared.processes.open().insert(watch, (label, feed.closer()));
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("processes watch".into())
            .spawn(move || {
                while let Some(sample) = feed.next() {
                    let sample = sample_view(sample);
                    // A page that went away hears nothing more: the watch ends.
                    if events.send(ProcessEvent::Sample { sample }).is_err() {
                        break;
                    }
                }
                let _ = events.send(ProcessEvent::Ended);
                app.state::<Shared>().processes.close(watch);
            });
        Ok(watch)
    })
    .await
}

/// Ends a watch: the guest stops reading once no watch of its machine is left.
#[tauri::command]
pub async fn processes_unwatch(app: AppHandle, watch: u64) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        shared.processes.close(watch);
        Ok(())
    })
    .await
}

/// What became of an ask to end a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Signalled {
    Sent,
    /// It had ended already.
    Gone,
    /// The machine's init or its agent: never ended.
    Protected,
    Failed,
}

/// Asks process `pid` (the one that `started` then) to end; `force`: ends
/// it at once. A stopped machine's processes have all ended.
#[tauri::command]
pub async fn process_signal(
    app: AppHandle,
    id: String,
    pid: u32,
    started: u64,
    force: bool,
) -> CommandResult<Signalled> {
    off_main::run(app, move |_, shared| {
        let id = profile_id(&id)?;
        let signal = if force {
            ProcessSignal::Kill
        } else {
            ProcessSignal::End
        };
        Ok(match shared.core.processes().signal(&id, pid, started, signal) {
            Ok(Ok(())) => Signalled::Sent,
            Ok(Err(SignalRefusal::Gone)) | Err(AppError::NotRunning(_)) => Signalled::Gone,
            Ok(Err(SignalRefusal::Protected)) => Signalled::Protected,
            Ok(Err(SignalRefusal::Failed)) => Signalled::Failed,
            Err(e) => return Err(e.into()),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_names_itself_with_control_characters_is_shown_as_plain_text() {
        let p = MachineProcess {
            pid: 3,
            started: 1,
            name: "evil\u{1b}[2J".into(),
            args: "a\nb".into(),
            user: "dev".into(),
            cpu: 10,
            memory: 1,
            up: 2,
            kind: ProcessKind::User,
        };
        let v = process_view(p);
        assert_eq!((v.name.as_str(), v.args.as_str()), ("evil [2J", "a b"));
    }

    #[test]
    fn closing_a_watch_runs_its_closer_once() {
        let watches = Watches::default();
        let count = std::sync::Arc::new(AtomicU64::new(0));
        let counted = std::sync::Arc::clone(&count);
        let closer = move || {
            counted.fetch_add(1, Ordering::SeqCst);
        };
        watches
            .open()
            .insert(1, ("main".into(), Box::new(closer.clone())));
        watches
            .open()
            .insert(2, ("main".into(), Box::new(closer.clone())));
        watches.open().insert(3, ("tray".into(), Box::new(closer)));
        watches.close(1);
        watches.close(1);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        watches.close_of("main");
        assert_eq!(count.load(Ordering::SeqCst), 2, "the reloaded window's only");
        assert_eq!(watches.open().len(), 1);
    }
}
