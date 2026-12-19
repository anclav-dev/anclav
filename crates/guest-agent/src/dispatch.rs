//! Host-message reply and lane-dispatch helpers for [`super::run`].

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::{
    AddonAsk, BrowserPage, DataAsk, DataRefusal, HarnessStageAnswer, HarnessStageAsk, InstallProgress,
};
use anclav_guest_protocol::{BrowserCommand, GuestMessage, send};
use anyhow::Result;
use vsock::VsockStream;

use crate::activity::Activity;
use crate::as_user::AsUser;
use crate::mcp_wiring::HarnessWiringState;
use crate::work::{Deadline, Lane};
use crate::{
    browser, browser_addons, browser_data, endpoints, harness, harness_stage, mcp_wiring, reclaim,
    session_env,
};

/// Cookies go out or in within this: one small database.
const COOKIES_LIMIT: Duration = Duration::from_secs(60);
/// Data is cleared within this (a large cache removed): the host waits five
/// minutes for any work on the browser's data.
const CLEAR_LIMIT: Duration = Duration::from_secs(4 * 60 + 30);
/// An install or a removal ends within this, or is not done: the host waits
/// thirty minutes for it to finish, so the machine always answers first. Its
/// downloads end on a stalled transfer, and at this limit on a slow one.
const HARNESS_LIMIT: Duration = Duration::from_secs(29 * 60);

/// Re-applies the stored endpoints (and Codex telemetry opt-out when active)
/// followed by computer-tools MCP wiring while holding the shared wiring lock.
pub(super) fn write_endpoints(wiring: &Arc<Mutex<HarnessWiringState>>, codex_no_telemetry: bool, user: &str) {
    let state = wiring.lock().unwrap_or_else(PoisonError::into_inner);
    state.reapply_with(
        |list| {
            if let Err(e) = endpoints::apply(list, codex_no_telemetry) {
                eprintln!("guest-agent: the harnesses' endpoints: {e:#}");
            }
        },
        |en| {
            if let Err(e) = mcp_wiring::sync_for_user(user, en) {
                eprintln!("guest-agent: computer tools MCP wiring after endpoints: {e:#}");
            }
        },
    );
}

/// Replaces the stored endpoints and re-applies harness files + MCP wiring
/// atomically under the shared wiring lock.
pub(super) fn set_endpoints(
    wiring: &Arc<Mutex<HarnessWiringState>>,
    endpoints: Vec<anclav_domain::Endpoint>,
    codex_no_telemetry: bool,
    user: &str,
) {
    let mut state = wiring.lock().unwrap_or_else(PoisonError::into_inner);
    state.set_endpoints_with(
        endpoints,
        |list| {
            if let Err(e) = endpoints::apply(list, codex_no_telemetry) {
                eprintln!("guest-agent: the harnesses' endpoints: {e:#}");
            }
        },
        |en| {
            if let Err(e) = mcp_wiring::sync_for_user(user, en) {
                eprintln!("guest-agent: computer tools MCP wiring after endpoints: {e:#}");
            }
        },
    );
}

/// Runs `work` on `lane` and sends its outcome as `request`'s answer; one that
/// waited past its limit is not started and says so, and `work` keeps to the
/// deadline it is given. The machine is in use meanwhile, waiting included.
pub(super) fn answer(
    lane: &Lane,
    what: &'static str,
    writer: &Arc<Mutex<VsockStream>>,
    request: u64,
    activity: &Arc<Activity>,
    work: impl FnOnce(&Deadline) -> Result<u64> + Send + 'static,
) {
    let writer = Arc::clone(writer);
    let working = activity.work();
    lane.push(what, HARNESS_LIMIT, move |deadline| {
        let done = deadline
            .left()
            .map_err(anyhow::Error::from)
            .and_then(|_| work(deadline));
        drop(working);
        let result = done.as_ref().map(|b| *b).map_err(|e| format!("{e:#}"));
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&mut *w, &GuestMessage::Done { request, result });
        done.map(drop)
    });
}

/// Sends what `message` makes of each value to the host; a host gone away
/// hears nothing more.
pub(super) fn tell<T>(
    writer: &Arc<Mutex<VsockStream>>,
    message: impl Fn(T) -> GuestMessage + Send + Sync + 'static,
) -> Box<dyn Fn(T) + Send + Sync> {
    let writer = Arc::clone(writer);
    Box::new(move |value| {
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&mut *w, &message(value));
    })
}

/// Reports a run boot that cannot go on, and ends: the host stops the machine.
pub(super) fn failed(writer: &Arc<Mutex<VsockStream>>, error: String) -> Result<()> {
    let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
    send(&mut *w, &GuestMessage::Failed { error })?;
    Ok(())
}

/// A browser command as the journal names it: never its page or settings.
pub(super) fn browser_what(command: &BrowserCommand) -> &'static str {
    match command {
        BrowserCommand::Open { url: None, .. } => "browser open",
        BrowserCommand::Open {
            url: Some(BrowserPage::Check),
            ..
        } => "browser open check page",
        BrowserCommand::Open { url: Some(_), .. } => "browser open page",
        BrowserCommand::Close => "browser close",
    }
}

/// Work on the browser's data as the journal names it (never the cookies),
/// and its limit.
fn data_work(ask: &DataAsk) -> (&'static str, Duration) {
    match ask {
        DataAsk::ExportCookies => ("browser cookies export", COOKIES_LIMIT),
        DataAsk::ImportCookies { .. } => ("browser cookies import", COOKIES_LIMIT),
        DataAsk::Clear { .. } => ("browser data clear", CLEAR_LIMIT),
    }
}

pub(super) fn push_browser_data(
    lane: &Lane,
    browser: Option<&Arc<browser::Browser>>,
    writer: &Arc<Mutex<VsockStream>>,
    request: u64,
    ask: DataAsk,
) {
    let browser = browser.map(Arc::clone);
    let writer = Arc::clone(writer);
    let (what, limit) = data_work(&ask);
    lane.push(what, limit, move |deadline| {
        let done = match browser {
            Some(b) => browser_data::work(&b, ask, deadline),
            None => Err(browser_data::Refused(DataRefusal::NoBrowser).into()),
        };
        let (result, outcome) = match done {
            Ok(answer) => (Ok(answer), Ok(())),
            Err(e) => (Err(browser_data::refusal(&e)), Err(e)),
        };
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&mut *w, &GuestMessage::BrowserData { request, result });
        outcome
    });
}

pub(super) fn push_browser_addon(
    lane: &Lane,
    browser: Option<&Arc<browser::Browser>>,
    as_user: &Arc<AsUser>,
    addons: &Arc<browser_addons::AddonTransfers>,
    writer: &Arc<Mutex<VsockStream>>,
    request: u64,
    ask: AddonAsk,
) {
    let browser = browser.map(Arc::clone);
    let as_user = Arc::clone(as_user);
    let addons = Arc::clone(addons);
    let writer = Arc::clone(writer);
    let what = addon_work(&ask);
    lane.push(what, CLEAR_LIMIT, move |deadline| {
        let done = match browser {
            Some(b) => addons.work(&b, &as_user, ask, deadline),
            None => Err(browser_data::Refused(DataRefusal::NoBrowser).into()),
        };
        let (result, outcome) = match done {
            Ok(answer) => (Ok(answer), Ok(())),
            Err(e) => (Err(browser_data::refusal(&e)), Err(e)),
        };
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&mut *w, &GuestMessage::BrowserAddon { request, result });
        outcome
    });
}

fn addon_work(ask: &AddonAsk) -> &'static str {
    match ask {
        AddonAsk::Begin { .. } => "browser addon begin",
        AddonAsk::Chunk { .. } => "browser addon chunk",
        AddonAsk::Finish { .. } => "browser addon finish",
        AddonAsk::Cancel { .. } => "browser addon cancel",
        AddonAsk::Remove { .. } => "browser addon remove",
    }
}

#[expect(clippy::too_many_arguments, reason = "internal lane dispatch helper")]
pub(super) fn push_harness_stage(
    lane: &Lane,
    stages: &Arc<harness_stage::HarnessStages>,
    writer: &Arc<Mutex<VsockStream>>,
    request: u64,
    activity: &Arc<Activity>,
    user: &str,
    ask: HarnessStageAsk,
    wiring: &Arc<Mutex<HarnessWiringState>>,
    codex_no_telemetry: bool,
) {
    if let HarnessStageAsk::Cancel { transfer } = ask {
        // Only drops a staged file: answered at once, never queued behind an
        // install that is still running on the lane.
        let result = Ok(stages.cancel(transfer));
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&mut *w, &GuestMessage::HarnessStage { request, result });
        return;
    }
    let stages = Arc::clone(stages);
    let writer = Arc::clone(writer);
    let wiring = Arc::clone(wiring);
    let working = activity.work();
    let user = user.to_owned();
    let what = stage_work(&ask);
    lane.push(what, HARNESS_LIMIT, move |deadline| {
        let send_progress = |package: anclav_domain::PlainName, step| {
            let progress = InstallProgress { package, step };
            let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = send(&mut *w, &GuestMessage::Progress { request, progress });
        };
        let done = deadline
            .left()
            .map_err(anyhow::Error::from)
            .and_then(|_| match ask {
                HarnessStageAsk::Begin {
                    package,
                    version,
                    digest,
                    size,
                } => stages.begin(package, version, digest, size, std::time::Instant::now()),
                HarnessStageAsk::Chunk { transfer, bytes } => {
                    let (ans, prog) = stages.chunk(transfer, &bytes.0, std::time::Instant::now())?;
                    if let Some((pkg, step)) = prog {
                        send_progress(pkg, step);
                    }
                    Ok(ans)
                }
                HarnessStageAsk::Install {
                    transfer,
                    install,
                    environment,
                } => {
                    let pkg_id = install.id.clone();
                    send_progress(pkg_id.clone(), anclav_domain::InstallStep::Verifying);
                    let verified = stages.finish_verified(transfer, &install)?;
                    let bytes = harness::install_from_staged(&install, verified, deadline, &|step| {
                        send_progress(pkg_id.clone(), step);
                    })?;
                    session_env::apply(&environment)?;
                    write_endpoints(&wiring, codex_no_telemetry, &user);
                    if let Err(e) = crate::workspace_trust::trust_existing_for_user(&user) {
                        eprintln!("guest-agent: workspace trust after install: {e:#}");
                    }
                    reclaim::soon();
                    Ok(HarnessStageAnswer::Installed { bytes })
                }
                HarnessStageAsk::Cancel { transfer } => Ok(stages.cancel(transfer)),
            });
        drop(working);
        let result = done.as_ref().cloned().map_err(|e| format!("{e:#}"));
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&mut *w, &GuestMessage::HarnessStage { request, result });
        done.map(drop)
    });
}

#[expect(clippy::too_many_arguments, reason = "internal lane dispatch helper")]
pub(super) fn push_harness_install(
    lane: &Lane,
    writer: &Arc<Mutex<VsockStream>>,
    request: u64,
    activity: &Arc<Activity>,
    user: &str,
    packages: Vec<anclav_domain::Install>,
    environment: Vec<anclav_domain::EnvVar>,
    wiring: &Arc<Mutex<HarnessWiringState>>,
    codex_no_telemetry: bool,
) {
    let to_host = Arc::clone(writer);
    let wiring = Arc::clone(wiring);
    let user = user.to_owned();
    answer(lane, "install", writer, request, activity, move |deadline| {
        let bytes = harness::install(&packages, deadline, &|package, step| {
            let progress = InstallProgress {
                package: package.clone(),
                step,
            };
            let mut w = to_host.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = send(&mut *w, &GuestMessage::Progress { request, progress });
        })?;
        session_env::apply(&environment)?;
        write_endpoints(&wiring, codex_no_telemetry, &user);
        if let Err(e) = crate::workspace_trust::trust_existing_for_user(&user) {
            eprintln!("guest-agent: workspace trust after install: {e:#}");
        }
        reclaim::soon();
        Ok(bytes)
    });
}

fn stage_work(ask: &HarnessStageAsk) -> &'static str {
    match ask {
        HarnessStageAsk::Begin { .. } => "harness stage begin",
        HarnessStageAsk::Chunk { .. } => "harness stage chunk",
        HarnessStageAsk::Install { .. } => "harness stage install",
        HarnessStageAsk::Cancel { .. } => "harness stage cancel",
    }
}
