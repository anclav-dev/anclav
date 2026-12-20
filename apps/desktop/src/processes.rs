//! A profile's «Processes» section: what runs in its machine, a sample a
//! second, only while the section is shown (the page opens a watch when it
//! shows and closes it when it hides; the guest reads nothing otherwise), with
//! the costlier numbers of the view shown (a view changed is a new watch), and
//! a process ended on the person's ask. A page that reloads or goes away
//! has its watches closed with it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use anclav_app::AppError;
use anclav_domain::{
    MachineProcess, PROCESS_ARGS_MAX, PROCESS_NAME_MAX, ProcessDetail, ProcessKind, ProcessReads,
    ProcessSample, ProcessSignal, SignalRefusal, process_text,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::Manager;
use crate::{AppHandle, WebviewWindow};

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

    /// Closes watch `watch` if the window `label` opened it (the main window
    /// any): a process window ends only its own.
    fn close_by(&self, watch: u64, label: &str) {
        let mine = self
            .open()
            .get(&watch)
            .is_some_and(|(l, _)| l == label || label == crate::window::MAIN);
        if mine {
            self.close(watch);
        }
    }

    /// Closes every watch of the window `label`.
    pub(crate) fn close_of(&self, label: &str) {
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

/// A window that went has no watch any more.
pub fn window_gone(app: &AppHandle, label: &str) {
    app.state::<Shared>().processes.close_of(label);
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
    /// Processor time since it started, in milliseconds; `null`: not read
    /// (as every number below).
    pub cpu_time: Option<u64>,
    pub threads: Option<u32>,
    /// Times a second its threads went to sleep and woke up.
    pub wakeups: Option<u32>,
    pub open_files: Option<u32>,
    pub disk_read: Option<u64>,
    pub disk_written: Option<u64>,
    /// TCP bytes and packets.
    pub net_sent: Option<u64>,
    pub net_received: Option<u64>,
    pub packets_out: Option<u64>,
    pub packets_in: Option<u64>,
}

/// Which further numbers the sample carries: the page offers their columns
/// only on a machine that reads them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadsView {
    /// CPU time and threads.
    pub times: bool,
    /// The views whose costlier numbers were read.
    pub details: Vec<ProcessDetail>,
    /// The kernel keeps no per-connection counters (a Direct VPS on an old kernel).
    pub network_unsupported: bool,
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
    pub reads: ReadsView,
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
    let more = p.more;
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
        cpu_time: more.cpu_time,
        threads: more.threads,
        wakeups: more.wakeups,
        open_files: more.open_files,
        disk_read: more.disk_read,
        disk_written: more.disk_written,
        net_sent: more.net.map(|n| n.sent),
        net_received: more.net.map(|n| n.received),
        packets_out: more.net.map(|n| n.packets_out),
        packets_in: more.net.map(|n| n.packets_in),
    }
}

fn reads_view(r: ProcessReads) -> ReadsView {
    ReadsView {
        times: r.times,
        details: ProcessDetail::union(r.details),
        network_unsupported: r.network_unsupported,
    }
}

pub fn sample_view(s: ProcessSample) -> SampleView {
    SampleView {
        cpu: s.cpu,
        cores: s.cores,
        memory_used: s.memory_used,
        memory_total: s.memory_total,
        processes: s.processes.into_iter().map(process_view).collect(),
        reads: reads_view(s.reads),
    }
}

#[cfg(feature = "headless-daemon")]
fn emit_win_process_event(app: &AppHandle, watch: u64, profile_str: &str, ev: &ProcessEvent) {
    use tauri::Emitter;
    let _ = app.emit(
        "win-process-event",
        serde_json::json!({ "watch": watch, "profile": profile_str, "event": ev }),
    );
}

/// Starts watching the running machine's processes, with the costlier
/// numbers of `details` (the views shown); answers the watch's number for
/// [`processes_unwatch`]. A stopped machine has none to watch.
#[tauri::command]
pub async fn processes_watch(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    details: Vec<ProcessDetail>,
    events: Channel<ProcessEvent>,
) -> CommandResult<u64> {
    let label = window.label().to_owned();
    crate::process_window::may_watch(&label, &id)?;
    off_main::run(app, move |app, shared| {
        let profile_str = id;
        let id = profile_id(&profile_str)?;
        let mut feed = shared.core.processes().watch(&id, &details)?;
        let watch = shared.processes.next.fetch_add(1, Ordering::Relaxed) + 1;
        shared.processes.open().insert(watch, (label, feed.closer()));
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("processes watch".into())
            .spawn(move || {
                #[cfg(feature = "headless-daemon")]
                let _ = events;
                while let Some(sample) = feed.next() {
                    let ev = ProcessEvent::Sample {
                        sample: sample_view(sample),
                    };
                    #[cfg(feature = "headless-daemon")]
                    emit_win_process_event(&app, watch, &profile_str, &ev);
                    #[cfg(not(feature = "headless-daemon"))]
                    // A page that went away hears nothing more: the watch ends.
                    if events.send(ev).is_err() {
                        break;
                    }
                }
                let ended = ProcessEvent::Ended;
                #[cfg(feature = "headless-daemon")]
                emit_win_process_event(&app, watch, &profile_str, &ended);
                #[cfg(not(feature = "headless-daemon"))]
                let _ = events.send(ended);
                app.state::<Shared>().processes.close(watch);
            });
        Ok(watch)
    })
    .await
}

/// Ends a watch: the guest stops reading once no watch of its machine is left.
#[tauri::command]
pub async fn processes_unwatch(app: AppHandle, window: WebviewWindow, watch: u64) -> CommandResult<()> {
    let label = window.label().to_owned();
    off_main::run(app, move |_, shared| {
        shared.processes.close_by(watch, &label);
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
    window: WebviewWindow,
    id: String,
    pid: u32,
    started: u64,
    force: bool,
) -> CommandResult<Signalled> {
    crate::process_window::may_watch(window.label(), &id)?;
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
            more: anclav_domain::ProcessNumbers {
                net: Some(anclav_domain::NetUse {
                    sent: 5,
                    ..anclav_domain::NetUse::default()
                }),
                ..anclav_domain::ProcessNumbers::default()
            },
        };
        let v = process_view(p);
        assert_eq!((v.name.as_str(), v.args.as_str()), ("evil [2J", "a b"));
        assert_eq!((v.net_sent, v.net_received, v.threads), (Some(5), Some(0), None));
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
        watches.open().insert(3, ("processes-a".into(), Box::new(closer)));
        watches.close(1);
        watches.close(1);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        watches.close_by(2, "processes-a");
        assert_eq!(
            count.load(Ordering::SeqCst),
            1,
            "a process window closes only its own"
        );
        watches.close_by(3, "processes-a");
        assert_eq!(count.load(Ordering::SeqCst), 2);
        watches.close_of("main");
        assert_eq!(count.load(Ordering::SeqCst), 3, "the reloaded window's only");
        assert!(watches.open().is_empty());
    }
}
