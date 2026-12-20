//! The guest image out of the box (ADR 0027): the first run without an image
//! and Settings → Guest image ask what is published; a download runs on a
//! thread of its own, one at a time, straight from this computer (not through
//! a profile's exit), and tells every page how far it is (`IMAGE_DOWNLOAD_EVENT`)
//! until it ends, imported as `anclav image-import` would.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anclav_app::{AppError, ImageCatalog, ImageStep, ImageUpdate, MachineRuntime, ReleaseRefusal};
use anclav_release::{BuiltIn, ReleaseSource};
use serde::Serialize;
use tauri::{Emitter, Manager};
use crate::AppHandle;

use crate::Shared;
use crate::core::Core;
use crate::error::{CommandError, CommandResult};
use crate::profile_rows::Scope;
use crate::{app_log, off_main, old_images};

/// How far the download is, or how it ended.
pub const IMAGE_DOWNLOAD_EVENT: &str = "image-download";
/// The page hears of bytes arriving at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// What a download is doing, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Download {
    #[serde(rename_all = "camelCase")]
    Running {
        step: &'static str,
        done: u64,
        total: u64,
    },
    Done {
        image: String,
    },
    /// Nothing to download: the published image is the one the app has.
    UpToDate,
    Failed {
        error: CommandError,
    },
    Cancelled,
}

#[derive(Debug)]
struct ActiveDownload {
    cancel: Arc<AtomicBool>,
    progress: Option<Download>,
}

/// The download under way (its cancel switch and latest progress), under one
/// lock so a finished download clears its state atomically with emitting its
/// terminal event: a concurrent `image_offer` never sees stale `Running`, and
/// a new download cannot start ahead of the previous one's terminal event.
#[derive(Debug, Default)]
pub struct ImageDownloads {
    active: Mutex<Option<ActiveDownload>>,
}

impl ImageDownloads {
    /// Reserves the single download slot and returns its cancel switch, or
    /// `None` if a download is already running.
    fn start(&self) -> Option<Arc<AtomicBool>> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if active.is_some() {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *active = Some(ActiveDownload {
            cancel: Arc::clone(&cancel),
            progress: None,
        });
        Some(cancel)
    }

    /// How far the download under way is; none once it ended. A finished
    /// result is told once, as an event, and never again: a page asking the
    /// address later must not hear (and show) an old end.
    fn running(&self) -> Option<Download> {
        self.active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|a| a.progress.clone())
    }

    fn cancel(&self) {
        if let Some(active) = self
            .active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            active.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn clear(&self) {
        *self.active.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn tell_with(&self, d: Download, emit: impl FnOnce(&Download)) {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        match &d {
            Download::Running { .. } => {
                if let Some(run) = active.as_mut() {
                    run.progress = Some(d.clone());
                }
            }
            _ => {
                *active = None;
            }
        }
        emit(&d);
    }

    fn tell(&self, app: &AppHandle, d: Download) {
        self.tell_with(d, |event| {
            let _ = app.emit_to(crate::window::MAIN, IMAGE_DOWNLOAD_EVENT, event);
        });
    }
}

/// Clears the active download slot if the worker unwinds before finishing.
struct ClearOnDrop<'a> {
    downloads: &'a ImageDownloads,
    armed: bool,
}

impl Drop for ClearOnDrop<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.downloads.clear();
        }
    }
}

/// What is published, beside the image the app has.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageOfferView {
    /// The current image; none before the first.
    current: Option<String>,
    /// `available`, `upToDate`, `notPublished` or `otherVersion`.
    state: &'static str,
    image: Option<String>,
    bytes: Option<u64>,
    /// The download under way.
    download: Option<Download>,
}

/// The `why` of a refusal, as the page words it.
pub fn why(r: ReleaseRefusal) -> &'static str {
    match r {
        ReleaseRefusal::NotPublished => "notPublished",
        ReleaseRefusal::OtherVersion => "otherVersion",
        ReleaseRefusal::Untrusted => "untrusted",
        ReleaseRefusal::NoSpace { .. } => "noSpace",
        ReleaseRefusal::Cancelled => "cancelled",
    }
}

/// A refusal as the page's error: its `why`, and the sizes a lack of room
/// names.
pub fn refusal(r: ReleaseRefusal) -> CommandError {
    let e = CommandError::new(crate::error::Code::ImageRelease).with("why", why(r));
    match r {
        ReleaseRefusal::NoSpace { need, free } => e.with("need", need).with("free", free),
        _ => e,
    }
}

/// The releases at the person's address or the built-in one; `None`: there
/// is nowhere to fetch from yet.
fn source(core: &Core) -> CommandResult<Option<ReleaseSource>> {
    let s = core.settings()?.image_source;
    let root = core.layout.image_downloads();
    ReleaseSource::new(
        s.url.as_deref(),
        s.proxy.as_deref(),
        &BuiltIn::this_build(),
        &root,
    )
    .map_err(CommandError::failed)
}

fn update<'a>(
    core: &'a Core,
    source: Option<&'a ReleaseSource>,
) -> ImageUpdate<'a, ReleaseSource, anclav_store_fs::FsImages> {
    ImageUpdate {
        releases: source,
        images: &core.images,
        guest_protocol: core.runtime.guest_protocol(),
    }
}

#[tauri::command]
pub async fn image_offer(app: AppHandle) -> CommandResult<ImageOfferView> {
    off_main::run(app, |_, shared| {
        let core = &shared.core;
        let current = core.images.current()?.map(|i| i.id);
        let source = source(core)?;
        let (state, offer) = match update(core, source.as_ref()).check() {
            Ok(Some(o)) => ("available", Some(o)),
            Ok(None) => ("upToDate", None),
            Err(AppError::Release(r @ (ReleaseRefusal::NotPublished | ReleaseRefusal::OtherVersion))) => {
                (why(r), None)
            }
            Err(e) => return Err(e.into()),
        };
        Ok(ImageOfferView {
            current,
            state,
            image: offer.as_ref().map(|o| o.image.clone()),
            bytes: offer.map(|o| o.bytes),
            download: shared.image_downloads.running(),
        })
    })
    .await
}

/// Starts downloading the published image unless a download runs already.
#[tauri::command]
pub async fn image_download(app: AppHandle) -> CommandResult<()> {
    off_main::run(app, |app, shared| {
        let Some(cancel) = shared.image_downloads.start() else {
            return Ok(());
        };
        let app = app.clone();
        let spawned = std::thread::Builder::new()
            .name("image download".into())
            .spawn(move || {
                let shared = app.state::<Shared>();
                let mut guard = ClearOnDrop {
                    downloads: &shared.image_downloads,
                    armed: true,
                };
                let end = download(&app, &shared, &cancel);
                guard.armed = false;
                shared.image_downloads.tell(&app, end);
            });
        if let Err(e) = spawned {
            shared.image_downloads.clear();
            return Err(e.into());
        }
        Ok(())
    })
    .await
}

/// Stops the download under way; what arrived stays for the next one.
#[tauri::command]
pub fn image_download_cancel(app: AppHandle) {
    let shared = app.state::<Shared>();
    shared.image_downloads.cancel();
}

fn download(app: &AppHandle, shared: &Shared, cancel: &AtomicBool) -> Download {
    let core = &shared.core;
    let failed = |e: CommandError| {
        if e.code == crate::error::Code::Failed {
            let _ = app_log::append(&core.layout.app_log(), "download the guest image", &e.to_string());
        }
        crate::telemetry::note_first_run_error(core, "image_download_failed");
        Download::Failed { error: e }
    };
    let source = match source(core) {
        Ok(s) => s,
        Err(e) => return failed(e),
    };
    let update = update(core, source.as_ref());
    let offer = match update.check() {
        Ok(Some(o)) => o,
        Ok(None) => return Download::UpToDate,
        Err(e) => return failed(e.into()),
    };
    let mut told = Instant::now()
        .checked_sub(PROGRESS_EVERY)
        .unwrap_or_else(Instant::now);
    let result = update.install(
        &offer,
        &mut |p| {
            if p.step != ImageStep::Download || told.elapsed() >= PROGRESS_EVERY {
                told = Instant::now();
                let step = match p.step {
                    ImageStep::Download => "download",
                    ImageStep::Check => "check",
                    ImageStep::Import => "import",
                };
                shared.image_downloads.tell(
                    app,
                    Download::Running {
                        step,
                        done: p.done,
                        total: p.total,
                    },
                );
            }
        },
        cancel,
    );
    match result {
        Ok(installed) => {
            if let Some(why) = &installed.leftover {
                let _ = app_log::append(
                    &core.layout.app_log(),
                    "remove the downloaded guest image files",
                    why,
                );
            }
            let image = installed.id;
            crate::telemetry::note_milestone(core, "image_ready");
            old_images::tidy(core);
            crate::settings::prune_stale_browser_override(core);
            // Running machines now boot from an older image than the current
            // one: the lists say so at once.
            shared.machines.publish(app, core, &Scope::All);
            Download::Done { image }
        }
        Err(AppError::Release(ReleaseRefusal::Cancelled)) => Download::Cancelled,
        Err(e) => failed(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_event_clears_running_and_serializes_against_concurrent_reads_and_starts() {
        let downloads = Arc::new(ImageDownloads::default());
        let cancel = downloads.start().expect("first start succeeds");
        assert!(
            downloads.start().is_none(),
            "second start is ignored while active"
        );
        let progress = Download::Running {
            step: "download",
            done: 50,
            total: 100,
        };
        downloads.tell_with(progress.clone(), |_| {});
        assert_eq!(downloads.running(), Some(progress));
        downloads.cancel();
        assert!(cancel.load(Ordering::Relaxed));

        // While the terminal event is being emitted, another thread asking
        // `running()` or `start()` blocks until it finishes, then sees `None`
        // (never stale `Running`) and can start a fresh download.
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (proceed_tx, proceed_rx) = std::sync::mpsc::channel();
        let d_finish = Arc::clone(&downloads);
        let finisher = std::thread::spawn(move || {
            d_finish.tell_with(Download::Cancelled, |_| {
                entered_tx.send(()).unwrap();
                proceed_rx.recv().unwrap();
            });
        });
        entered_rx.recv().unwrap();

        let d_reader = Arc::clone(&downloads);
        let reader = std::thread::spawn(move || (d_reader.running(), d_reader.start().is_some()));
        // Release the finisher; reader must see None and acquire the new slot.
        proceed_tx.send(()).unwrap();
        finisher.join().unwrap();
        let (seen_running, started_new) = reader.join().unwrap();
        assert_eq!(seen_running, None);
        assert!(started_new);
    }
}
